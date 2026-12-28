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
