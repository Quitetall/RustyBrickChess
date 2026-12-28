//! A session is an immutable snapshot plus an append-only cursor. Both the
//! cursor and the native trainer grade commit in the same transaction.
use crate::{
    Db, Refusal,
    repetition::{self, ExerciseRef},
};
use anyhow::{Result, ensure};
use rbc_wire::plans::*;
use rusqlite::{Connection, OptionalExtension, params};
use shakmaty::{
    CastlingMode, Chess, EnPassantMode, Position, fen::Fen, san::SanPlus, uci::UciMove,
};
use std::collections::{HashSet, VecDeque};

pub(crate) fn migrate_v21(c: &Connection) -> Result<()> {
    crate::migrate::add_column(c, "training_log", "seconds", "INTEGER")?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS lesson_history(id INTEGER PRIMARY KEY,title TEXT NOT NULL COLLATE NOCASE,payload TEXT NOT NULL);")?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS training_retention(owner TEXT COLLATE NOCASE NOT NULL,mode TEXT NOT NULL,item TEXT NOT NULL,attempts INTEGER NOT NULL,retained INTEGER NOT NULL,PRIMARY KEY(owner,mode,item)) WITHOUT ROWID;")?;
    Ok(())
}
pub(crate) fn migrate_v19(c: &Connection) -> Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS daily_sessions(id INTEGER PRIMARY KEY,owner TEXT COLLATE NOCASE UNIQUE NOT NULL,payload TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS training_log(session INTEGER NOT NULL,step INTEGER NOT NULL,owner TEXT COLLATE NOCASE NOT NULL,day TEXT NOT NULL,mode TEXT NOT NULL,grade TEXT NOT NULL,PRIMARY KEY(session,step));
 CREATE INDEX IF NOT EXISTS training_days ON training_log(owner,day);

 CREATE TABLE IF NOT EXISTS local_lessons(title TEXT PRIMARY KEY COLLATE NOCASE,payload TEXT NOT NULL);")?;
    Ok(())
}
pub(crate) fn migrate_v20(c: &Connection) -> Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS lesson_packs(id INTEGER PRIMARY KEY AUTOINCREMENT,metadata TEXT NOT NULL,payload TEXT NOT NULL);")?;
    Ok(())
}
fn invalid(reason: &str) -> Refusal {
    Refusal::Invalid(reason.into())
}
fn stale() -> Refusal {
    invalid("Training changed. Refresh the plan or start a new session.")
}
fn position(fen: &str) -> Result<Chess> {
    Fen::from_ascii(fen.as_bytes())
        .ok()
        .and_then(|f| f.into_position(CastlingMode::Standard).ok())
        .ok_or_else(|| invalid("Invalid standard chess position.").into())
}
fn plan_advance(pos: &mut Chess, token: &str) -> Result<String> {
    let m = UciMove::from_ascii(token.as_bytes())
        .ok()
        .and_then(|u| u.to_move(pos).ok())
        .or_else(|| {
            SanPlus::from_ascii(token.as_bytes())
                .ok()?
                .san
                .to_move(pos)
                .ok()
        })
        .ok_or_else(|| invalid("Illegal lesson move. Use SAN or UCI."))?;
    let uci = UciMove::from_move(m, CastlingMode::Standard).to_string();
    pos.play_unchecked(m);
    Ok(uci)
}
fn plan_validate(mut l: Lesson) -> Result<Lesson> {
    l.title = l.title.trim().to_string();
    ensure!(
        !l.title.is_empty()
            && l.title.len() <= 160
            && l.hint.len() <= 500
            && l.explanation.len() <= 4000
            && (1..=128).contains(&l.line.len()),
        invalid("Provide a title and 1–128 legal moves. Check the note lengths.")
    );
    let mut pos = position(&l.fen)?;
    l.fen = Fen::from_position(&pos, EnPassantMode::Legal).to_string();
    ensure!(
        l.alternatives.len() <= 16 && l.prerequisite.len() <= 160,
        invalid("Too many alternatives or prerequisite too long.")
    );
    ensure!(
        l.alternatives.is_empty()
            || (l.line.len() == 1 && !matches!(l.mode, Mode::Calculation | Mode::Vision)),
        invalid("Alternatives require a one-move board exercise.")
    );
    for token in &mut l.alternatives {
        *token = plan_advance(&mut pos.clone(), token)?;
    }
    l.course = l.course.trim().to_owned();
    ensure!(
        l.course.len() <= 120
            && l.branches.len() <= 12
            && (l.branches.is_empty() || l.mode == Mode::Lesson),
        invalid("Use up to 12 branches in guided lessons.")
    );
    for route in &mut l.branches {
        ensure!(
            (1..=128).contains(&route.len()),
            invalid("Check branch length.")
        );
        let mut start = pos.clone();
        for token in route {
            *token = plan_advance(&mut start, token)?;
        }
    }
    for token in &mut l.line {
        *token = plan_advance(&mut pos, token)?;
    }
    // An opponent reply must be unambiguous until the student diverges.
    for (i, a) in l.branches.iter().enumerate() {
        for b in std::iter::once(&l.line).chain(&l.branches[..i]) {
            let common = a.iter().zip(b).take_while(|(x, y)| x == y).count();
            ensure!(
                common < a.len().min(b.len()) && common.is_multiple_of(2),
                invalid("Branches must diverge on a learner move.")
            );
        }
    }
    Ok(l)
}
fn lesson(mode: Mode, title: &str, fen: &str, line: &str) -> Lesson {
    Lesson {
        mode,
        title: title.into(),
        fen: fen.into(),
        line: line.split_whitespace().map(String::from).collect(),
        alternatives: vec![],
        course: String::new(),
        branches: vec![],
        prerequisite: String::new(),
        hint: String::new(),
        explanation: String::new(),
    }
}
fn plan_local(l: Lesson) -> Card {
    Card {
        alternatives: l.alternatives.clone(),
        lesson: l,
        source: Source::Local,
    }
}
fn plan_puzzle(id: String, fen: String, moves: String) -> Result<Card> {
    let mut l = lesson(Mode::Puzzle, &id, &fen, &moves);
    if l.line.len() > 1 {
        let mut pos = position(&fen)?;
        plan_advance(&mut pos, &l.line.remove(0))?;
        l.fen = Fen::from_position(&pos, EnPassantMode::Legal).to_string();
    }
    Ok(Card {
        lesson: plan_validate(l)?,
        source: Source::Puzzle(id),
        alternatives: vec![],
    })
}
fn builtin() -> Vec<Lesson> {
    let start = knightlm_core::state::START_FEN;
    vec![
        lesson(
            Mode::Endgame,
            "KQ–K",
            "7k/8/5KQ1/8/8/8/8/8 w - - 0 1",
            "Qg7#",
        ),
        lesson(
            Mode::Endgame,
            "KR–K",
            "7k/5K2/8/8/8/8/8/R7 w - - 0 1",
            "Rh1#",
        ),
        lesson(
            Mode::Endgame,
            "KP–K",
            "7k/P7/8/8/8/8/8/1K6 w - - 0 1",
            "a8=Q+",
        ),
        lesson(
            Mode::Calculation,
            "#1",
            "rnbqkbnr/pppp1ppp/8/4p3/6P1/5P2/PPPPP2P/RNBQKBNR b KQkq - 0 2",
            "Qh4#",
        ),
        lesson(
            Mode::Calculation,
            "#1",
            "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
            "Qxf7#",
        ),
        lesson(
            Mode::Calculation,
            "#2",
            "4r1k1/5ppp/8/8/8/8/3R1PPP/3R2K1 w - - 0 1",
            "Rd8 Rxd8 Rxd8#",
        ),
        lesson(
            Mode::Endgame,
            "KBB–K",
            "7k/5K2/8/8/8/8/8/1B4B1 w - - 0 1",
            "Bd4#",
        ),
        lesson(
            Mode::Endgame,
            "KBN–K",
            "7k/5K2/8/6N1/8/6B1/8/8 w - - 0 1",
            "Be5#",
        ),
        lesson(Mode::Vision, "1. d4 d5 2. c4", start, "d4 d5 c4"),
        lesson(
            Mode::Vision,
            "1. e4 c5 2. Nf3 d6 3. d4",
            start,
            "e4 c5 Nf3 d6 d4",
        ),
        lesson(
            Mode::Tactics,
            "#1",
            "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
            "Qxf7#",
        ),
        lesson(
            Mode::Tactics,
            "#1",
            "6k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1",
            "Re8#",
        ),
    ]
}
fn deck(
    c: &Connection,
    names: &[String],
    mode: Mode,
    lessons: &[Lesson],
    size: (usize, usize),
    options: &Options,
    owner: &str,
) -> Result<Vec<Card>> {
    let (goal, offset) = size;
    let mut groups: Vec<VecDeque<Card>> = vec![];
    let want = |m| {
        m == mode
            || (mode == Mode::Mixed && (options.sources.is_empty() || options.sources.contains(&m)))
    };
    let limit = goal as i64;
    let mut fresh = VecDeque::new();
    let mut scheduled = VecDeque::new();
    if want(Mode::Mistake) && !names.is_empty() {
        let sql = format!(
            "SELECT x.game_id,x.ply,x.fen,x.best,x.played,x.position,CASE WHEN x.white THEN g.white ELSE g.black END {} AND x.variant='standard' AND (coalesce(p.solved,0)=0 OR r.due_at<=datetime('now')) ORDER BY r.due_at IS NULL,r.due_at,coalesce(r.lapses,0) DESC,coalesce(p.attempts,0) DESC,x.game_id DESC,x.ply LIMIT {}",
            crate::exercises::eligible_sources(names),
            limit * 10
        );
        let mut stmt = c.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(names))?;
        let mut seen = HashSet::new();
        let mut list = VecDeque::new();
        while let Some(r) = rows.next()? {
            let best: String = r.get(3)?;
            if !seen.insert((
                r.get::<_, String>(6)?.to_ascii_lowercase(),
                r.get::<_, String>(5)?,
                best.clone(),
            )) {
                continue;
            }
            let game = r.get(0)?;
            if let Ok(l) = plan_validate(lesson(
                Mode::Mistake,
                &format!("#{game}"),
                &r.get::<_, String>(2)?,
                &best,
            )) {
                list.push_back(Card {
                    lesson: l,
                    source: Source::Mistake {
                        game,
                        ply: r.get::<_, i64>(1)? as usize,
                        played: r.get(4)?,
                    },
                    alternatives: vec![],
                });
            }
            if list.len() == goal {
                break;
            }
        }
        groups.push(list);
    }
    if want(Mode::Recall) {
        let mut stmt=c.prepare("SELECT c.id,r.name,c.fen,c.uci,r.id FROM repertoire_cards c JOIN repertoires r ON r.id=c.repertoire_id WHERE c.due_at<=datetime('now') AND instr(c.fen,'|')=0 ORDER BY c.due_at,c.lapses DESC,c.id LIMIT ?")?;
        let mut rows = stmt.query([limit])?;
        let mut list = VecDeque::new();
        while let Some(r) = rows.next()? {
            let key: String = r.get(2)?;
            let fen = format!("{key} 0 1");
            let l = plan_validate(lesson(
                Mode::Recall,
                &r.get::<_, String>(1)?,
                &fen,
                &r.get::<_, String>(3)?,
            ))?;
            let mut alt = c.prepare(
                "SELECT uci FROM repertoire_cards WHERE repertoire_id=? AND fen=? AND id<>?",
            )?;
            let alternatives = alt
                .query_map(
                    params![r.get::<_, i64>(4)?, key, r.get::<_, i64>(0)?],
                    |a| a.get(0),
                )?
                .collect::<rusqlite::Result<_>>()?;
            list.push_back(Card {
                lesson: l,
                source: Source::Recall(r.get(0)?),
                alternatives,
            });
        }
        groups.push(list);
    }
    if want(Mode::Study) {
        let mut stmt=c.prepare("SELECT ch.study_id,ch.id,b.id,b.revision,ch.title,b.start_fen,b.content_json FROM study_chapters ch JOIN boards b ON b.id=ch.primary_board_id OR EXISTS(SELECT 1 FROM json_each(ch.board_ids_json) WHERE value=b.id)
 LEFT JOIN repetition r ON r.kind='study' AND r.owner='you' AND r.item=b.id AND r.answer=CAST(b.revision AS TEXT)
 WHERE b.variant IN ('','standard','chess') AND CASE WHEN json_valid(b.content_json) THEN json_array_length(b.content_json,'$.moves')>0 ELSE 0 END AND (r.due_at IS NULL OR r.due_at<=datetime('now')) ORDER BY r.due_at IS NULL,r.due_at,ch.id,b.id LIMIT ?")?;
        let mut rows = stmt.query([limit])?;
        let mut list = VecDeque::new();
        while let Some(r) = rows.next()? {
            let content: serde_json::Value = serde_json::from_str(&r.get::<_, String>(6)?)?;
            let Ok(moves) = serde_json::from_value::<Vec<String>>(content["moves"].clone()) else {
                continue;
            };
            if let Ok(l) = plan_validate(lesson(
                Mode::Study,
                &r.get::<_, String>(4)?,
                &r.get::<_, String>(5)?,
                &moves.join(" "),
            )) {
                list.push_back(Card {
                    lesson: l,
                    source: Source::Study {
                        study: r.get(0)?,
                        chapter: r.get(1)?,
                        board: r.get(2)?,
                        revision: r.get(3)?,
                    },
                    alternatives: vec![],
                });
            }
        }
        groups.push(list);
    }
    if want(Mode::Puzzle) {
        let mut list = VecDeque::new();
        let target = match options.rating {
            Some(r) => r,
            None => c
                .query_row(
                    "SELECT CAST(value AS INTEGER) FROM settings WHERE key='puzzle_rating'",
                    [],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(1500),
        };
        for (due, query) in [
            (
                true,
                "SELECT p.id,p.fen,p.moves FROM repetition r JOIN puzzles p ON p.id=r.item WHERE r.kind='puzzle' AND r.due_at<=datetime('now') AND (?1='' OR instr(' '||p.themes||' ',' '||?1||' ')>0) ORDER BY r.due_at,abs(p.rating-?2),r.item LIMIT ?3",
            ),
            (
                false,
                "SELECT id,fen,moves FROM puzzles p WHERE NOT EXISTS(SELECT 1 FROM repetition r WHERE r.kind='puzzle' AND r.owner='' AND r.item=p.id AND r.answer='') AND (?1='' OR instr(' '||p.themes||' ',' '||?1||' ')>0) ORDER BY abs(p.rating-?2),p.rowid LIMIT ?3",
            ),
        ] {
            let mut stmt = c.prepare(query)?;
            let mut rows = stmt.query(params![options.theme.trim(), target, limit])?;
            while let Some(r) = rows.next()? {
                if let Ok(card) = plan_puzzle(r.get(0)?, r.get(1)?, r.get(2)?) {
                    if due {
                        scheduled.push_back(card)
                    } else {
                        fresh.push_back(card)
                    }
                }
            }
        }
        // Honor the requested puzzle mix while either pool still has items.
        for i in 0..goal {
            let prefer_new = options.new_percent == 100
                || i * options.new_percent as usize / 100
                    < (i + 1) * options.new_percent as usize / 100;
            let card = if prefer_new {
                fresh.pop_front().or_else(|| scheduled.pop_front())
            } else {
                scheduled.pop_front().or_else(|| fresh.pop_front())
            };
            if let Some(card) = card {
                list.push_back(card)
            }
        }
        groups.push(list);
    }
    let mut due = HashSet::new();
    let mut completed = HashSet::new();
    let mut stmt=c.prepare("SELECT r.item,r.due_at<=datetime('now'),r.reviews>r.lapses FROM repetition r LEFT JOIN local_lessons l ON l.title=r.item WHERE r.owner=? AND r.kind='lesson' AND (r.answer=l.payload OR l.title IS NULL)")?;
    let mut rows = stmt.query([owner])?;
    while let Some(row) = rows.next()? {
        if row.get::<_, bool>(1)? {
            due.insert(row.get::<_, String>(0)?);
        }
        if row.get::<_, bool>(2)? {
            completed.insert(row.get::<_, String>(0)?);
        }
    }
    let mut local_items = lessons
        .iter()
        .cloned()
        .chain(builtin())
        .filter(|l| {
            want(l.mode) && (l.prerequisite.is_empty() || completed.contains(&l.prerequisite))
        })
        .map(plan_validate)
        .collect::<Result<Vec<_>>>()?;
    if !local_items.is_empty() {
        let n = local_items.len();
        local_items.rotate_left(offset % n);
    }
    local_items.sort_by_key(|l| !due.contains(&l.title));
    groups.push(local_items.into_iter().map(plan_local).collect());
    let mut cards = Vec::new();
    while cards.len() < goal {
        let before = cards.len();
        for list in &mut groups {
            if let Some(card) = list.pop_front() {
                cards.push(card);
                if cards.len() == goal {
                    break;
                }
            }
        }
        if cards.len() == before {
            break;
        }
    }
    ensure!(
        !cards.is_empty(),
        invalid("No eligible exercises. Try Mixed or import a lesson.")
    );
    Ok(cards)
}

fn plan_apply(
    c: &Connection,
    owner: &str,
    card: &Card,
    grade: Grade,
    answers: &[String],
) -> Result<()> {
    if grade == Grade::Skipped {
        return Ok(());
    }
    let l = &card.lesson;
    let correct = grade == Grade::Correct;
    if correct || grade == Grade::Assisted {
        ensure!(
            card.route(answers)
                .is_some_and(|line| line.len().div_ceil(2) == answers.len()),
            invalid("The submitted answer does not match this exercise.")
        );
    }
    match &card.source {
        Source::Local => {
            repetition::record(
                c,
                ExerciseRef::Lesson {
                    owner,
                    title: &l.title,
                    line: &serde_json::to_string(l)?,
                },
                correct.into(),
            )?;
        }
        Source::Puzzle(id) => {
            let (fen, moves): (String, String) = c
                .query_row("SELECT fen,moves FROM puzzles WHERE id=?", [id], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()?
                .ok_or_else(stale)?;
            ensure!(plan_puzzle(id.clone(), fen, moves)? == *card, stale());
            crate::puzzles::record_in(c, id, correct)?;
        }
        Source::Mistake { game, ply, played } => {
            crate::exercises::record_in(
                c,
                &rbc_wire::ExerciseAttempt {
                    game_id: *game,
                    ply: *ply,
                    fen: l.fen.clone(),
                    best: l.line[0].clone(),
                    played: played.clone(),
                    variant: "standard".into(),
                    result: if correct {
                        rbc_wire::ExerciseResult::Solved
                    } else {
                        rbc_wire::ExerciseResult::Revealed
                    },
                },
            )?;
        }
        Source::Recall(id) => {
            let key = l.fen.rsplitn(3, ' ').last().unwrap_or_default();
            ensure!(
                c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM repertoire_cards WHERE id=? AND fen=? AND uci=?)",
                    params![id, key, l.line[0]],
                    |r| r.get::<_, bool>(0)
                )?,
                stale()
            );
            repetition::record(
                c,
                ExerciseRef::Repertoire {
                    card_id: *id,
                    only_due: true,
                },
                correct.into(),
            )?;
        }
        Source::Study {
            study,
            chapter,
            board,
            revision,
        } => {
            let moves = l.line.len().div_ceil(2) as u32;
            crate::studies::record_in(
                c,
                study,
                &rbc_wire::PracticeRun {
                    chapter_id: chapter.clone(),
                    board_id: board.clone(),
                    user: "you".into(),
                    moves,
                    missed: if correct { 0 } else { moves },
                    hints: u32::from(grade == Grade::Assisted),
                },
                Some(*revision),
            )?;
        }
    }
    Ok(())
}
fn plan_put(c: &Connection, l: Lesson) -> Result<()> {
    ensure!(
        matches!(
            l.mode,
            Mode::Lesson | Mode::Tactics | Mode::Calculation | Mode::Vision | Mode::Endgame
        ),
        invalid("Unsupported lesson type.")
    );
    let l = plan_validate(l)?;
    if l.mode == Mode::Endgame {
        ensure!(
            position(&l.fen)?.board().occupied().count() <= 7,
            invalid("Endgames require seven pieces or fewer.")
        )
    }
    ensure!(
        c.execute(
            "INSERT OR IGNORE INTO local_lessons(title,payload) VALUES(?,?)",
            params![l.title, serde_json::to_string(&l)?]
        )? == 1,
        invalid("A lesson with this title already exists.")
    );
    Ok(())
}
fn plan_remove(c: &Connection, l: &Lesson) -> Result<()> {
    ensure!(
        c.execute(
            "DELETE FROM local_lessons WHERE title=? AND payload=?",
            params![l.title, serde_json::to_string(l)?]
        )? == 1,
        stale()
    );
    Ok(())
}
fn lessons(c: &Connection) -> Result<Vec<Lesson>> {
    let mut stmt = c.prepare(
        "SELECT payload FROM local_lessons ORDER BY json_extract(payload,'$.course'),title",
    )?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
}
fn plan_load(c: &Connection, owner: &str) -> Result<Option<Session>> {
    let row: Option<String> = c
        .query_row(
            "SELECT payload FROM daily_sessions WHERE owner=?",
            [owner],
            |r| r.get(0),
        )
        .optional()?;
    Ok(row.map(|s| serde_json::from_str(&s)).transpose()?)
}
fn plan_count(c: &Connection, owner: &str, day: &str) -> Result<i64> {
    Ok(c.query_row(
        "SELECT count(*) FROM training_log WHERE owner=? AND day=? AND grade!='skipped'",
        params![owner, day],
        |r| r.get(0),
    )?)
}
fn mode_name(m: Mode) -> Result<String> {
    Ok(serde_json::to_string(&m)?.trim_matches('"').to_string())
}
impl Db {
    pub fn plan(&self, names: &[String], owner: &str, action: Action) -> Result<Overview> {
        self.write(|tx| plan_in(tx, names, owner, action))
    }
}

fn plan_in(tx: &Connection, names: &[String], owner: &str, action: Action) -> Result<Overview> {
    let day: String = tx.query_row("SELECT date('now','localtime')", [], |r| r.get(0))?;
    let mut current = plan_load(tx, owner)?;
    match action {
        Action::Read => {}
        Action::Checkpoint { id, index, state } => {
            let s = current
                .as_mut()
                .filter(|s| s.id == id && s.results.len() == index)
                .ok_or_else(stale)?;
            let card = s.cards.get(index).ok_or_else(stale)?;
            let old = &s.checkpoint;
            ensure!(
                state.seq == old.seq.saturating_add(1)
                    && state.seconds >= old.seconds
                    && state.seconds <= 86400
                    && state.draft.len() <= 4096
                    && state.answers.starts_with(&old.answers)
                    && (!old.helped || state.helped),
                stale()
            );
            let route = card.route(&state.answers).ok_or_else(stale)?;
            let done = state.answers.len() == route.len().div_ceil(2);
            ensure!(
                (!done || state.finished.is_some())
                    && (!matches!(state.finished, Some(Grade::Correct | Grade::Assisted)) || done)
                    && (old.finished.is_none() || old.finished == state.finished),
                stale()
            );
            s.checkpoint = state;
            tx.execute(
                "UPDATE daily_sessions SET payload=? WHERE id=?",
                params![serde_json::to_string(s)?, id],
            )?;
        }
        Action::Prepare {
            fen,
            uci,
            repertoire,
        } => {
            let pos = position(&fen)?;
            let first = if pos.turn() == shakmaty::Color::White {
                "white"
            } else {
                "black"
            };
            ensure!(
                tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM repertoires WHERE id=? AND color=?)",
                    params![repertoire, first],
                    |r| r.get::<_, bool>(0)
                )?,
                invalid("Choose a repertoire for the side to move.")
            );
            let start = Fen::from_position(&pos, EnPassantMode::Legal).to_string();
            let chess_move = UciMove::from_ascii(uci.as_bytes())
                .ok()
                .and_then(|m| m.to_move(&pos).ok())
                .ok_or_else(|| invalid("Enter a legal reply in UCI."))?;
            let mv = SanPlus::from_move(pos, chess_move);
            let pgn = format!("[SetUp \"1\"]\n[FEN \"{start}\"]\n\n{mv} *");
            crate::repertoire::import_in(tx, repertoire, &pgn)?;
        }
        Action::Start {
            options,
            mode,
            goal,
            previous,
            index,
        } => {
            ensure!((1..=50).contains(&goal), invalid("Choose 1–50 exercises."));
            ensure!(
                current.as_ref().map(|s| s.id) == previous
                    && current.as_ref().map_or(0, |s| s.results.len()) == index,
                stale()
            );
            let done = plan_count(tx, owner, &day)?;
            ensure!(
                options.minutes <= 180
                    && options.new_percent <= 100
                    && options.rating.is_none_or(|r| (100..=3500).contains(&r))
                    && options.theme.len() <= 64,
                invalid("Check duration, puzzle rating or theme.")
            );
            let cards = deck(
                tx,
                names,
                mode,
                &lessons(tx)?,
                (goal, done as usize),
                &options,
                owner,
            )?;
            let id: i64 = tx.query_row(
                "SELECT coalesce(max(id),0)+1 FROM daily_sessions",
                [],
                |r| r.get(0),
            )?;
            let session = Session {
                checkpoint: Checkpoint::default(),
                options,
                seconds: vec![],
                id,
                day: day.clone(),
                mode,
                cards,
                results: vec![],
            };
            tx.execute("INSERT INTO daily_sessions(id,owner,payload) VALUES(?,?,?) ON CONFLICT(owner) DO UPDATE SET id=excluded.id,payload=excluded.payload",params![id,owner,serde_json::to_string(&session)?])?;
            tx.execute(
                "INSERT OR REPLACE INTO settings(key,value) VALUES(?,?)",
                params![
                    format!("daily.goal.{}", owner.to_ascii_lowercase()),
                    goal.to_string()
                ],
            )?;
            current = Some(session);
        }
        Action::Grade {
            seq,
            seconds,
            id,
            index,
            grade,
            answers,
        } => {
            let s = current
                .as_mut()
                .filter(|s| s.id == id && s.results.len() == index)
                .ok_or_else(stale)?;
            ensure!(
                s.options.minutes == 0 || s.seconds.iter().sum::<u32>() < s.options.minutes * 60,
                stale()
            );
            let card = s.cards.get(index).ok_or_else(stale)?;
            ensure!(
                seq == s.checkpoint.seq
                    && seconds >= s.checkpoint.seconds
                    && (!s.checkpoint.helped || grade != Grade::Correct)
                    && (grade == Grade::Skipped
                        || (answers.starts_with(&s.checkpoint.answers)
                            && s.checkpoint.finished.is_none_or(|prior| prior == grade))),
                stale()
            );
            plan_apply(tx, owner, card, grade, &answers)?;
            let identity = serde_json::to_string(&(&card.lesson.fen, &card.lesson.line))?;
            if grade != Grade::Skipped {
                tx.execute("INSERT INTO training_retention(owner,mode,item,attempts,retained) VALUES(?,?,?,1,0)
             ON CONFLICT(owner,mode,item) DO UPDATE SET attempts=attempts+1,retained=retained+?4",
             params![owner,mode_name(card.lesson.mode)?,identity,grade==Grade::Correct])?;
            }
            s.checkpoint = Checkpoint::default();
            tx.execute(
                "INSERT INTO training_log(session,step,owner,day,mode,grade,seconds) VALUES(?,?,?,?,?,?,?)",
                params![
                    id,
                    index as i64,
                    owner,
                    day,
                    mode_name(card.lesson.mode)?,
                    serde_json::to_string(&grade)?.trim_matches('"'),seconds.min(86400)
                ],
            )?;
            s.results.push(grade);
            s.seconds.push(seconds.min(86400));
            tx.execute(
                "UPDATE daily_sessions SET payload=? WHERE id=?",
                params![serde_json::to_string(s)?, id],
            )?;
        }
        Action::Uninstall { receipt } => {
            let payload: String = tx
                .query_row(
                    "SELECT payload FROM lesson_packs WHERE id=?",
                    [receipt],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(stale)?;
            let pack: Pack = serde_json::from_str(&payload)?;
            for l in &pack.lessons {
                // A customized lesson belongs to the user; never remove it with the original pack.
                tx.execute(
                    "DELETE FROM local_lessons WHERE title=? AND payload=?",
                    params![l.title, serde_json::to_string(l)?],
                )?;
            }
            tx.execute("DELETE FROM lesson_packs WHERE id=?", [receipt])?;
        }
        Action::Import { mut pack, metadata } => {
            ensure!(
                pack.version == 1 && (1..=200).contains(&pack.lessons.len()),
                invalid("Use a version 1 pack with 1–200 lessons.")
            );
            ensure!(
                metadata.iter().all(|v| v.len() <= 1000),
                invalid("Pack metadata too long.")
            );
            for item in &mut pack.lessons {
                *item = plan_validate(item.clone())?;
                plan_put(tx, item.clone())?;
            }
            tx.execute(
                "INSERT INTO lesson_packs(metadata,payload) VALUES(?,?)",
                params![
                    serde_json::to_string(&metadata)?,
                    serde_json::to_string(&pack)?
                ],
            )?;
        }
        Action::Save { lesson, previous } => {
            if let Some(old) = previous {
                plan_remove(tx, &old)?;
                let title = lesson.title.trim();
                if !title.eq_ignore_ascii_case(&old.title) {
                    tx.execute(
                        "UPDATE lesson_history SET title=? WHERE title=?",
                        params![title, old.title],
                    )?;
                }
                tx.execute(
                    "INSERT INTO lesson_history(title,payload) VALUES(?,?)",
                    params![title, serde_json::to_string(&old)?],
                )?;
                tx.execute("DELETE FROM lesson_history WHERE title=?1 AND id NOT IN (SELECT id FROM lesson_history WHERE title=?1 ORDER BY id DESC LIMIT 5)",[title])?;
            }
            plan_put(tx, lesson)?;
        }
        Action::Remove { lesson } => {
            plan_remove(tx, &lesson)?;
            tx.execute("DELETE FROM lesson_history WHERE title=?", [lesson.title])?;
        }
    }
    let mut packs=tx.prepare("SELECT id,metadata,length(CAST(payload AS BLOB)),json_array_length(payload,'$.lessons'),json_extract(payload,'$.version') FROM lesson_packs ORDER BY id DESC")?;
    let installed = packs
        .query_map([], |r| {
            Ok(Installed {
                id: r.get(0)?,
                metadata: serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or_default(),
                bytes: r.get::<_, i64>(2)? as usize,
                count: r.get::<_, i64>(3)? as usize,
                version: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let all = lessons(tx)?;
    for l in &all {
        let mut cursor = l;
        for n in 0..=all.len() {
            if cursor.prerequisite.is_empty() {
                break;
            }
            ensure!(n < all.len(), invalid("Lesson prerequisites form a cycle."));
            cursor = all
                .iter()
                .find(|other| other.title == cursor.prerequisite)
                .ok_or_else(|| invalid("Missing lesson prerequisite."))?;
        }
    }
    let mut stmt=tx.prepare("SELECT mode,count(*) FILTER(WHERE grade!='skipped'),sum(grade='correct'),sum(grade='assisted'),sum(grade='skipped'),sum(seconds) FROM training_log WHERE owner=? AND day>=date('now','localtime','-29 days') GROUP BY mode ORDER BY mode")?;
    let stats = stmt
        .query_map([owner], |r| {
            Ok(Stat {
                mode: r.get(0)?,
                attempts: r.get(1)?,
                correct: r.get(2)?,
                assisted: r.get(3)?,
                skipped: r.get(4)?,
                seconds: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let goal = tx
        .query_row(
            "SELECT value FROM settings WHERE key=?",
            [format!("daily.goal.{}", owner.to_ascii_lowercase())],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|n| n.parse().ok())
        .unwrap_or(10);
    let rating = tx
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM settings WHERE key='puzzle_rating'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let days=tx.query_row("SELECT count(distinct day) FROM training_log WHERE owner=? AND day>=date('now','localtime','-29 days') AND grade!='skipped'",[owner],|r|r.get(0))?;
    let prior=tx.query_row("SELECT count(*),coalesce(sum(grade='correct'),0) FROM training_log WHERE owner=? AND grade!='skipped' AND day BETWEEN date('now','localtime','-59 days') AND date('now','localtime','-30 days')",[owner],|r|Ok((r.get(0)?,r.get(1)?)))?;
    let mut daily=tx.prepare("SELECT day,count(*),sum(grade='correct') FROM training_log WHERE owner=? AND grade!='skipped' AND day>=date('now','localtime','-29 days') GROUP BY day ORDER BY day DESC")?;
    let daily = daily
        .query_map([owner], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut stmt=tx.prepare("SELECT mode,sum(attempts-1),sum(retained) FROM training_retention WHERE owner=? AND attempts>1 GROUP BY mode ORDER BY mode")?;
    let retention = stmt
        .query_map([owner], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut history=tx.prepare("SELECT title,payload FROM lesson_history WHERE title IN (SELECT title FROM local_lessons) ORDER BY id DESC LIMIT 100")?;
    let revisions = history
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .map(|row| {
            let (title, data) = row?;
            Ok((title, serde_json::from_str(&data)?))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Overview {
        revisions,
        retention,
        prior,
        daily,
        today: plan_count(tx, owner, &day)?,
        day,
        session: current,
        goal,
        stats,
        days,
        installed,
        lessons: all,
        rating,
        ..Default::default()
    })
}

impl Db {
    pub fn weak_branches(&self) -> Result<Vec<rbc_wire::plans::BranchStat>> {
        let conn = self.read();
        let mut stmt=conn.prepare("SELECT r.name,c.fen,c.san,c.reviews,c.lapses FROM repertoire_cards c JOIN repertoires r ON r.id=c.repertoire_id WHERE c.reviews>0 AND instr(c.fen,'|')=0 ORDER BY c.lapses DESC,c.reviews DESC,c.id LIMIT 20")?;
        Ok(stmt
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
}

impl Db {
    pub fn reference_moves(
        &self,
        fen: &str,
        collection: Option<i64>,
    ) -> Result<Vec<(String, i64)>> {
        let id = collection;
        let pos = position(fen)?;
        let key = crate::positions::position_key(&pos);
        let conn = self.read();
        let mut stmt=conn.prepare("SELECT p2.uci,count(DISTINCT p1.game_id) AS n FROM positions p1 JOIN positions p2 ON p1.game_id=p2.game_id AND p2.ply=p1.ply+1 JOIN games g ON g.id=p1.game_id WHERE (?1 IS NULL OR EXISTS(SELECT 1 FROM collection_games cg WHERE cg.game_id=g.id AND cg.collection_id=?1)) AND p1.key=?2 AND p2.uci IS NOT NULL GROUP BY p2.uci ORDER BY n DESC,p2.uci LIMIT 12")?;
        let mut rows = stmt.query(params![id, key])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let token: String = row.get(0)?;
            if let Some(m) = UciMove::from_ascii(token.as_bytes())
                .ok()
                .and_then(|u| u.to_move(&pos).ok())
            {
                out.push((SanPlus::from_move(pos.clone(), m).to_string(), row.get(1)?));
            }
        }
        Ok(out)
    }
}
