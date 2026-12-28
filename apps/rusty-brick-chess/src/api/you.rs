//! Your own chess, for Home: your record, how accurately you have been playing,
//! the openings you get and the moves you could have played better.
//!
//! "You" is the name Play gives a person, the player chosen as your account in
//! your profile, and the accounts you linked. The record counts every game
//! under those names; recent games and openings come from your newest
//! games under each. Accuracy and mistakes come from the reviews kept in the
//! database; nothing here runs an engine.

use super::*;
use brick_chess_analysis::{GameReport, LabelCounts};
use rbc_wire::{You, YouQuery, YourGame, YourOpening};

/// Your latest games shown one by one.
const RECENT: usize = 20;
const OPENINGS: usize = 6;
/// Openings are named within the first moves.
const BOOK_PLIES: usize = 30;

/// The review's counts as the page reads them.
fn wire_counts(counts: &LabelCounts) -> rbc_wire::LabelCounts {
    let &LabelCounts {
        best,
        excellent,
        good,
        inaccuracy,
        mistake,
        blunder,
    } = counts;
    rbc_wire::LabelCounts {
        best,
        excellent,
        good,
        inaccuracy,
        mistake,
        blunder,
    }
}

fn outcome(result: &str, as_white: bool) -> &'static str {
    match (result, as_white) {
        ("1-0", true) | ("0-1", false) => "won",
        ("1-0", false) | ("0-1", true) => "lost",
        ("1/2-1/2", _) => "drawn",
        _ => "unfinished",
    }
}

/// A standard game's positions, the start first, up to the first move that does
/// not play. Empty for a variant.
fn positions(game: &Game, plies: usize) -> Vec<String> {
    let standard = game
        .variant
        .as_deref()
        .is_none_or(|v| v.is_empty() || v == "standard");
    if !standard {
        return Vec::new();
    }
    let Ok((mut pos, _)) = knightlm_core::state::parse_chess(&game.fen) else {
        return Vec::new();
    };
    let fen = |pos: &Chess| Fen::from_position(pos, EnPassantMode::Legal).to_string();
    let mut out = vec![fen(&pos)];
    for san in game.moves.split_whitespace().take(plies) {
        let Some(next) = SanPlus::from_ascii(san.as_bytes())
            .ok()
            .and_then(|s| s.san.to_move(&pos).ok())
            .and_then(|m| pos.clone().play(m).ok())
        else {
            break;
        };
        pos = next;
        out.push(fen(&pos));
    }
    out
}

/// The opening family: "Sicilian Defense: Najdorf Variation" is a Sicilian.
fn opening(fens: &[String]) -> Option<String> {
    let name = fens
        .iter()
        .skip(1)
        .take(BOOK_PLIES)
        .rev()
        .find_map(|fen| rbc_db::classify_opening(fen))?
        .name;
    Some(name.split(':').next().unwrap_or(&name).to_owned())
}

/// The review of a game, if one is kept and is about these moves. Reviews
/// stored before a review was checked against its game can be about older moves.
fn review(db: &Db, game: &Game) -> anyhow::Result<Option<GameReport>> {
    let report = db
        .review(game.id)?
        .and_then(|json| serde_json::from_str::<GameReport>(&json).ok());
    Ok(report.filter(|r| {
        r.moves
            .iter()
            .map(|m| m.san.as_str())
            .eq(game.moves.split_whitespace())
    }))
}

pub async fn exercise_attempt(
    State(state): State<AppState>,
    on: OnOpenDatabase,
    Json(body): Json<rbc_wire::ExerciseAttempt>,
) -> Result<StatusCode, ApiError> {
    state
        .with_db(move |db| {
            let _guard = on.require(db)?;
            db.record_exercise(&body)
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

fn your_names(db: &Db, player: Option<String>) -> anyhow::Result<Vec<String>> {
    let stored = db.settings()?;
    let mut names = vec!["You".to_owned()];
    names.extend(player.or_else(|| stored.get("profile_player").cloned()));
    for key in ["lichess_user", "chesscom_user"] {
        names.extend(stored.get(key).cloned());
    }
    // The account's own spelling of the name, which is what its games carry.
    for key in ["lichess_profile", "chesscom_profile"] {
        names.extend(
            stored
                .get(key)
                .and_then(|raw| serde_json::from_str::<rbc_wire::AccountProfile>(raw).ok())
                .map(|profile| profile.username),
        );
    }
    names.retain(|name| !name.trim().is_empty());
    names.sort();
    names.dedup();
    Ok(names)
}

pub async fn review_queue(
    State(state): State<AppState>,
    on: OnOpenDatabase,
    Query(q): Query<YouQuery>,
) -> Result<Json<rbc_wire::repetition::Queue>, ApiError> {
    Ok(Json(
        state
            .with_db(move |db| {
                let _guard = on.hold(db)?;
                db.review_queue(&your_names(db, q.player)?, "you")
            })
            .await?,
    ))
}

pub async fn you(
    State(state): State<AppState>,
    Query(q): Query<YouQuery>,
) -> Result<Json<You>, ApiError> {
    Ok(Json(
        state.with_db(move |db| your_chess(db, q.player)).await?,
    ))
}

fn your_chess(db: &Db, player: Option<String>) -> anyhow::Result<You> {
    let names = your_names(db, player)?;
    let is_you = |name: &str| names.iter().any(|n| n.eq_ignore_ascii_case(name));
    let mut games: BTreeMap<i64, Game> = BTreeMap::new();
    for name in &names {
        let found = db.query(&GameQuery {
            player: Some(name.clone()),
            limit: Some(500),
            ..Default::default()
        })?;
        games.extend(found.games.into_iter().map(|g| (g.id, g)));
    }
    let record = db.player_record(&names)?;
    let count = |n: i64| usize::try_from(n).unwrap_or(0);
    let mut out = You {
        mistakes: db.exercises(&names)?,
        wins: count(record.wins),
        draws: count(record.draws),
        losses: count(record.losses),
        ..You::default()
    };
    let mut openings: BTreeMap<(String, bool), YourOpening> = BTreeMap::new();
    for game in games.values().rev() {
        let as_white = is_you(&game.white);
        if as_white && is_you(&game.black) {
            continue;
        }
        let outcome = outcome(&game.result, as_white);
        let name = opening(&positions(game, BOOK_PLIES));
        let tally = match outcome {
            "won" => Some([1, 0, 0]),
            "drawn" => Some([0, 1, 0]),
            "lost" => Some([0, 0, 1]),
            _ => None,
        };
        if let (Some([w, d, l]), Some(name)) = (tally, &name) {
            let row = openings
                .entry((name.clone(), as_white))
                .or_insert_with(|| YourOpening {
                    name: name.clone(),
                    as_white,
                    wins: 0,
                    draws: 0,
                    losses: 0,
                });
            row.wins += w;
            row.draws += d;
            row.losses += l;
        }
        let listed = out.recent.len() < RECENT;
        if listed {
            let report = review(db, game)?;
            let counts = report.as_ref().map(|r| {
                wire_counts(if as_white {
                    &r.white_counts
                } else {
                    &r.black_counts
                })
            });
            let (white, black) =
                report.map_or((None, None), |r| (r.white_accuracy, r.black_accuracy));
            let (accuracy, their_accuracy) = if as_white {
                (white, black)
            } else {
                (black, white)
            };
            out.recent.push(YourGame {
                id: game.id,
                white: game.white.clone(),
                black: game.black.clone(),
                as_white,
                date: game.date.clone(),
                outcome: outcome.into(),
                opening: name,
                accuracy,
                their_accuracy,
                fen: positions(game, usize::MAX).pop(),
                counts,
            });
        }
    }
    out.openings = openings.into_values().collect();
    out.openings
        .sort_by_key(|o| std::cmp::Reverse(o.wins + o.draws + o.losses));
    out.openings.truncate(OPENINGS);
    Ok(out)
}

use rbc_wire::repetition::{BoardPreview, Dashboard, DashboardQuery, Reading};

pub async fn training_dashboard(
    State(state): State<AppState>,
    on: OnOpenDatabase,
    Query(q): Query<DashboardQuery>,
) -> Result<Json<Dashboard>, ApiError> {
    Ok(Json(
        state
            .with_db(move |db| {
                let _guard = on.hold(db)?;
                dashboard(db, q)
            })
            .await?,
    ))
}

// Each section can fail independently. Never replace cached repertoires on error.
fn dashboard(db: &Db, mut q: DashboardQuery) -> anyhow::Result<Dashboard> {
    let names = your_names(db, q.player.take())?;
    let mut d = Dashboard::default();
    let mut partial = || {
        d.failed = true;
    };
    match db.review_queue(&names, "you") {
        Ok(queue) => d.queue = queue,
        Err(_) => partial(),
    }
    match db.repertoires() {
        Ok(sets) => {
            if let Some(rep) = sets
                .iter()
                .filter(|s| s.due > 0)
                .min_by_key(|s| Some(s.id) != d.queue.repertoire)
            {
                match db.next_repertoire_card(rep.id) {
                    Ok(card) => d.due = card.map(|c| (rep.clone(), c)),
                    Err(_) => partial(),
                }
            }
            d.sets = Some(sets);
        }
        Err(_) => partial(),
    }
    match db.suggested_exercise(&names, d.queue.mistake) {
        Ok(item) => d.mistake = item,
        Err(_) => partial(),
    }
    match reading(db, &q) {
        Ok(r) => d.reading = r,
        Err(_) => partial(),
    }
    if d.due.is_none() && d.mistake.is_none() && d.queue.puzzle.is_none() {
        match db.next_puzzle(Some(q.rating), q.theme.as_deref().filter(|s| !s.is_empty())) {
            Ok(p) => d.puzzle = p,
            Err(_) => partial(),
        }
    }
    Ok(d)
}

fn reading(db: &Db, q: &DashboardQuery) -> anyhow::Result<Option<Reading>> {
    let Some(item) = db
        .studies()?
        .into_iter()
        .find(|s| q.study.as_ref().is_none_or(|id| id == &s.id))
    else {
        return Ok(None);
    };
    let id = item.id;
    let list = db.chapters(&id)?;
    let progress = db.study_progress(&id, "you")?;
    let pending =
        |c: &&rbc_wire::Chapter| !progress.iter().any(|p| p.chapter_id == c.id && p.completed);
    let Some(ch) = list
        .iter()
        .filter(pending)
        .find(|c| Some(&c.id) == q.chapter.as_ref())
        .or_else(|| list.iter().find(pending))
        .or_else(|| list.first())
    else {
        return Ok(None);
    };
    let board_id = q
        .board
        .clone()
        .filter(|b| ch.board_ids().contains(b) || ch.primary_board_id == *b)
        .unwrap_or_else(|| {
            ch.board_ids()
                .into_iter()
                .next()
                .unwrap_or_else(|| ch.primary_board_id.clone())
        });
    if board_id.is_empty() {
        return Ok(None);
    }
    let board = db
        .board(&board_id)?
        .ok_or_else(|| anyhow::anyhow!("missing study board"))?;
    Ok(Some(Reading {
        id,
        title: item.title,
        chapter: ch.id.clone(),
        name: ch.title.clone(),
        done: list.len() - list.iter().filter(pending).count(),
        total: list.len(),
        board: BoardPreview {
            id: board.id,
            revision: board.revision,
            start_fen: board.start_fen,
        },
    }))
}

#[test]
#[ignore = "opt-in synthetic training benchmark"]
fn training_baseline() {
    use std::time::Instant;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("training.db");
    let db = Db::open(path.to_str().unwrap()).unwrap();
    let study = db.create_study("Study", "").unwrap();
    for n in 0..300 {
        db.add_chapter(
            &study.id,
            &format!("Chapter {n}"),
            knightlm_core::state::START_FEN,
            "1. e4",
        )
        .unwrap();
    }
    let rep = db.create_repertoire("Tree", "white").unwrap();
    let mut lines = String::new();
    for a in 'a'..='h' {
        for b in 'a'..='h' {
            for c in 'a'..='h' {
                if a != c {
                    lines.push_str(&format!(
                        "[Event \"Line {a}{b}{c}\"]\n\n1. {a}3 {b}6 2. {c}3 *\n\n"
                    ));
                }
            }
        }
    }
    db.import_repertoire_pgn(rep.id, &lines).unwrap();
    db.connection_for_test().execute_batch("BEGIN;
 WITH RECURSIVE ids(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM ids WHERE i<100000)
 INSERT INTO puzzles(id,fen,moves,rating,rating_deviation,popularity,nb_plays)
 SELECT 'bench-'||i,'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1','e2e4',1200+i%600,50,90,50 FROM ids;
 INSERT INTO puzzle_attempts(puzzle_id,solved,rating_before,rating_after) SELECT id,1,1500,1500 FROM puzzles WHERE id LIKE 'bench-%';
 DROP TABLE repetition; UPDATE schema_meta SET value='17' WHERE key='version'; COMMIT;").unwrap();
    drop(db);
    let started = Instant::now();
    let db = Db::open(path.to_str().unwrap()).unwrap();
    let migration = started.elapsed();
    db.connection_for_test()
        .execute(
            "UPDATE repetition SET due_at=datetime('now','-1 day') WHERE kind='puzzle'",
            [],
        )
        .unwrap();
    let mut times = vec![];
    for _ in 0..11 {
        let start = Instant::now();
        let d = dashboard(
            &db,
            DashboardQuery {
                player: None,
                study: None,
                chapter: None,
                board: None,
                rating: 1500,
                theme: None,
            },
        )
        .unwrap();
        let size = serde_json::to_vec(&d).unwrap().len();
        times.push(start.elapsed());
        assert!(!d.failed);
        assert_eq!(d.queue.puzzles, 100000);
        assert!(d.queue.cards >= 400);
        assert_eq!(d.reading.unwrap().total, 300);
        if times.len() == 1 {
            println!(
                "cards={} response_bytes={size} migration={migration:?}",
                d.queue.cards
            );
        }
    }
    times.sort();
    println!("dashboard_median={:?} max={:?}", times[5], times[10]);
}

pub async fn training_plan(
    State(state): State<AppState>,
    on: OnOpenDatabase,
    Json(req): Json<rbc_wire::plans::Request>,
) -> Result<Json<rbc_wire::plans::Overview>, ApiError> {
    Ok(Json(
        state
            .with_db(move |db| {
                let _guard = on.require(db)?;
                let names = your_names(db, req.player.clone())?;
                let player = req
                    .player
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "You".into());
                anyhow::ensure!(
                    player.len() <= 256,
                    rbc_db::Refusal::Invalid("Player name too long".into())
                );
                db.plan(&names, player.trim(), req.action)
            })
            .await?,
    ))
}

pub async fn training_insights(
    State(state): State<AppState>,
    on: OnOpenDatabase,
    Query(q): Query<rbc_wire::plans::Filters>,
) -> Result<Json<rbc_wire::plans::Overview>, ApiError> {
    Ok(Json(
        state
            .with_db(move |db| {
                let _guard = on.hold(db)?;
                let names = your_names(db, q.player)?;
                insights(db, &names, q.repertoire, q.collection)
            })
            .await?,
    ))
}
fn clock_seconds(text: &str) -> Option<f64> {
    let clock = text.split_once("[%clk ")?.1.split_once(']')?.0;
    let mut parts = clock.trim().split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    (parts.next().is_none()
        && hours >= 0.
        && (0.0..60.).contains(&minutes)
        && (0.0..60.).contains(&seconds))
    .then_some(hours * 3600. + minutes * 60. + seconds)
}
fn insights(
    db: &Db,
    names: &[String],
    repertoire: Option<i64>,
    collection: Option<i64>,
) -> anyhow::Result<rbc_wire::plans::Overview> {
    use rbc_wire::plans::{Gap, Overview};
    let mut prepared: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut opponent: BTreeMap<(bool, String), Vec<String>> = BTreeMap::new();

    for rep in db
        .repertoires()?
        .into_iter()
        .filter(|r| repertoire.is_none_or(|id| id == r.id))
    {
        for (key, node) in db.repertoire_book(rep.id)?.nodes {
            if !key.contains('|')
                && !rbc_wire::book::ours(&key, &rep.color)
                && !node.moves.is_empty()
            {
                opponent
                    .entry((rep.color == "white", key.clone()))
                    .or_default()
                    .extend(node.moves.iter().map(|m| m.san.clone()));
            }
            if !key.contains('|') && rbc_wire::book::ours(&key, &rep.color) {
                let moves = prepared.entry(key).or_default();
                for branch in node.moves {
                    if !moves.contains(&branch.san) {
                        moves.push(branch.san);
                    }
                }
            }
        }
    }
    let mut games = BTreeMap::new();
    for name in names {
        for g in db
            .query(&GameQuery {
                player: Some(name.clone()),
                limit: Some(500),
                ..Default::default()
            })?
            .games
        {
            games.insert(g.id, g);
        }
    }
    let mut out = Overview {
        collections: db.collections()?,
        conflicts: prepared
            .iter()
            .filter(|(_, v)| v.len() > 1)
            .map(|(fen, v)| (format!("{fen} 0 1"), v.clone()))
            .take(50)
            .collect(),
        ..Default::default()
    };
    let mut groups = BTreeMap::new();
    let mut gaps = BTreeMap::new();
    let mut accuracy = 0.;
    type Bucket = (usize, usize, usize, Vec<f64>);
    let mut segments: BTreeMap<String, Bucket> = BTreeMap::new();
    let queue = db.review_queue(names, "you")?;
    out.backlog = queue.puzzles + queue.studies + queue.cards + queue.mistakes;
    out.branches = db.weak_branches()?;
    let mut motifs = BTreeMap::<String, (i64, i64)>::new();
    for mistake in db.exercises(names)? {
        if let Some(e) = mistake.exercise {
            let row = motifs.entry(e.motif).or_default();
            row.0 += e.occurrences as i64;
            row.1 += i64::from(e.solved);
        }
    }
    out.motifs = motifs
        .into_iter()
        .map(|(k, (n, solved))| (k, n, solved))
        .collect();
    for g in games.values().rev() {
        let ours = |s: &str| names.iter().any(|n| n.eq_ignore_ascii_case(s));
        let white = ours(&g.white);
        if white == ours(&g.black) {
            continue;
        }
        let result = outcome(&g.result, white);
        if result == "unfinished" {
            continue;
        }
        let fens = positions(g, BOOK_PLIES);
        if fens.is_empty() {
            continue;
        }
        out.games += 1;
        match result {
            "won" => out.wins += 1,
            "drawn" => out.draws += 1,
            _ => out.losses += 1,
        }
        let review = review(db, g)?;
        let white_first = g.fen.split_whitespace().nth(1) != Some("b");
        let nodes = g
            .movetext
            .as_deref()
            .and_then(|json| serde_json::from_str::<Vec<serde_json::Value>>(json).ok())
            .unwrap_or_default();
        let mut labels = vec![if white {
            "White".into()
        } else {
            "Black".into()
        }];
        if let Some(tc) = g.time_control.as_ref() {
            labels.push(format!("⏱ {tc}"));
        }
        if let Some(date) = g.date.as_ref().and_then(|d| d.get(..7)) {
            labels.push(date.to_string());
        }
        if let (Some(w), Some(b)) = (g.white_elo, g.black_elo) {
            let diff = if white {
                w.saturating_sub(b)
            } else {
                b.saturating_sub(w)
            };
            labels.push(
                if diff > 100 {
                    "Elo +100"
                } else if diff < -100 {
                    "Elo −100"
                } else {
                    "Elo ±100"
                }
                .into(),
            );
        }
        for label in labels {
            let v = segments.entry(label).or_default();
            match result {
                "won" => v.0 += 1,
                "drawn" => v.1 += 1,
                _ => v.2 += 1,
            }
            if let Some(a) = review.as_ref().and_then(|r| {
                if white {
                    r.white_accuracy
                } else {
                    r.black_accuracy
                }
            }) {
                v.3.push(a);
            }
        }
        if let Some(r) = review {
            let mut adv = false;
            let mut def = false;
            for (i, m) in r
                .moves
                .iter()
                .enumerate()
                .filter(|(i, _)| (*i % 2 == 0) == (white == white_first))
            {
                if let Some(clock) = i
                    .checked_sub(2)
                    .and_then(|n| nodes.get(n))
                    .and_then(|node| node.get("post_comment").and_then(serde_json::Value::as_str))
                    .and_then(clock_seconds)
                {
                    let label = if clock < 30. {
                        "⏱ <30s"
                    } else {
                        "⏱ ≥30s"
                    };
                    segments.entry(label.into()).or_default().3.push(m.accuracy);
                }
                let phase = if m.ply < 20 {
                    "Opening"
                } else if m.ply < 60 {
                    "Middle"
                } else {
                    "Late"
                };
                segments.entry(phase.into()).or_default().3.push(m.accuracy);
                if i > 4 {
                    adv |= m.win_before >= 75.;
                    def |= m.win_before <= 25.;
                }
            }
            for (ok, label) in [(adv, "≥75%"), (def, "≤25%")] {
                if ok {
                    let v = segments.entry(label.into()).or_default();
                    match result {
                        "won" => v.0 += 1,
                        "drawn" => v.1 += 1,
                        _ => v.2 += 1,
                    }
                }
            }
            let (score, counts) = if white {
                (r.white_accuracy, r.white_counts)
            } else {
                (r.black_accuracy, r.black_counts)
            };
            if let Some(v) = score {
                accuracy += v;
                out.reviewed += 1;
            }
            out.blunders += counts.blunder;
        }
        let label = opening(&fens).unwrap_or_else(|| "—".into());
        let row = groups
            .entry((label.clone(), white))
            .or_insert_with(|| YourOpening {
                name: label.clone(),
                as_white: white,
                wins: 0,
                draws: 0,
                losses: 0,
            });
        match result {
            "won" => row.wins += 1,
            "drawn" => row.draws += 1,
            _ => row.losses += 1,
        }
        let mut covered = true;
        let mut unexpected = false;
        let mut encountered = false;
        for (ply, (fen, played)) in fens
            .iter()
            .take(16)
            .zip(g.moves.split_whitespace())
            .enumerate()
        {
            if (fen.split_whitespace().nth(1) == Some("w")) != white {
                let key = fen.rsplitn(3, ' ').last().unwrap_or(fen);
                unexpected = opponent
                    .get(&(white, key.into()))
                    .is_some_and(|moves| !moves.iter().any(|m| m == played));
                continue;
            }
            encountered = true;
            let key = fen.rsplitn(3, ' ').last().unwrap_or(fen);
            let choices = prepared.get(key).cloned().unwrap_or_default();
            if !choices.iter().any(|m| m == played) {
                covered = false;
                let gap = gaps
                    .entry((key.to_owned(), played.to_owned(), label.clone()))
                    .or_insert_with(|| Gap {
                        reference: vec![],
                        game: g.id,
                        ply,
                        reason: if unexpected {
                            "unexpected"
                        } else if choices.is_empty() {
                            "missing"
                        } else {
                            "deviation"
                        }
                        .into(),
                        prepared: choices,
                        opening: label.clone(),
                        fen: fen.clone(),
                        played: played.into(),
                        count: 0,
                        losses: 0,
                    });
                gap.count += 1;
                gap.losses += usize::from(result == "lost");
                break;
            }
        }
        if covered && encountered {
            out.coverage += 1;
        }
    }
    out.segments = segments
        .into_iter()
        .map(|(label, (w, d, l, values))| {
            let avg =
                (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64);
            (label, w, d, l, avg)
        })
        .collect();
    if out.reviewed > 0 {
        out.accuracy = Some(accuracy / out.reviewed as f64);
    }
    out.openings = groups.into_values().collect();
    out.openings
        .sort_by_key(|o| std::cmp::Reverse((o.losses, o.wins + o.draws + o.losses)));
    out.gaps = gaps.into_values().collect();
    out.gaps
        .sort_by_key(|g| std::cmp::Reverse((g.losses, g.count)));
    out.gaps.truncate(30);
    for gap in &mut out.gaps {
        gap.reference = db.reference_moves(&gap.fen, collection)?;
    }
    Ok(out)
}

#[test]
fn training_gaps_follow_the_prepared_position() {
    let db = Db::open_memory().unwrap();
    db.import_pgn(
        "[White \"You\"]\n[Black \"Rival\"]\n[Result \"0-1\"]\n\n1. e4 e5 2. Nf3 0-1",
        None,
    )
    .unwrap();
    let names = ["You".into()];
    let report = insights(&db, &names, None, None).unwrap();
    assert_eq!(report.games, 1);
    assert_eq!(report.gaps[0].played, "e4");
    let rep = db.create_repertoire("Open", "white").unwrap();
    db.import_repertoire_pgn(rep.id, "1. e4 *").unwrap();
    assert_eq!(
        insights(&db, &names, None, None).unwrap().gaps[0].played,
        "Nf3"
    );
}

/// Generate a legal, nonterminal standard position locally. No WDL promise.
pub async fn generate_endgame(Path(material): Path<String>) -> Result<Json<String>, ApiError> {
    use shakmaty::FromSetup;
    let (white, black) = material
        .split_once('v')
        .ok_or_else(|| ApiError::BadRequest("Expected KQvK material.".into()))?;
    if white.len() + black.len() > 7
        || ![white, black]
            .iter()
            .all(|side| side.starts_with('K') && side[1..].chars().all(|c| "QRBNP".contains(c)))
    {
        return Err(ApiError::BadRequest("Invalid endgame material.".into()));
    }
    for _ in 0..256 {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random)
            .map_err(|_| ApiError::Unavailable("Random source unavailable"))?;
        let mut board = shakmaty::Board::empty();
        let mut valid = true;
        for (ch, n) in white
            .chars()
            .chain(black.to_lowercase().chars())
            .zip(random)
        {
            let sq = shakmaty::Square::new(u32::from(n % 64));
            if board.piece_at(sq).is_some() {
                valid = false;
                break;
            }
            if let Some(piece) = shakmaty::Piece::from_char(ch) {
                board.set_piece_at(sq, piece);
            }
        }
        if !valid {
            continue;
        }
        let mut setup = shakmaty::Setup::empty();
        setup.board = board;
        if let Ok(pos) = Chess::from_setup(setup, CastlingMode::Standard)
            && !pos.is_game_over()
            && !pos.is_check()
        {
            return Ok(Json(
                Fen::from_position(&pos, EnPassantMode::Legal).to_string(),
            ));
        }
    }
    Err(ApiError::BadRequest(
        "No playable position found for that material.".into(),
    ))
}
