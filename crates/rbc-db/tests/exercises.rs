use rbc_db::Db;
use rbc_wire::{
    ExerciseAttempt, ExerciseResult,
    bulk::{Action, Request},
};
use serde_json::json;

fn review(line: &[(&str, &str)], target: usize, best: &str) -> String {
    let moves = line
        .iter()
        .enumerate()
        .map(|(i, (san, uci))| {
            json!({
                "ply":i,"san":san,"uci":uci,"lichess":if i==target{"blunder"}else{"good"},
                "win_before":80.0,"win_after":25.0,"accuracy":13.0,"best_move":best
            })
        })
        .collect::<Vec<_>>();
    json!({"moves":moves,"lichess_counts":{},"expected_points_counts":{}}).to_string()
}

fn add(db: &Db, line: &[(&str, &str)], target: usize, best: &str) -> i64 {
    let mut moves = String::new();
    for (i, (san, _)) in line.iter().enumerate() {
        if i % 2 == 0 {
            moves.push_str(&format!("{}. ", 1 + i / 2));
        }
        moves.push_str(san);
        moves.push(' ');
    }
    let id = db
        .import_pgn(
            &format!("[White \"You\"]\n[Black \"Sam\"]\n\n{moves}*"),
            None,
        )
        .unwrap()[0];
    db.save_review(id, 12, &review(line, target, best)).unwrap();
    id
}

#[test]
fn transpositions_share_progress_only_for_the_same_player_and_answer() {
    let db = Db::open_memory().unwrap();
    let names = ["you".to_owned()];
    let mut line = [
        ("Nf3", "g1f3"),
        ("d5", "d7d5"),
        ("g3", "g2g3"),
        ("Nf6", "g8f6"),
        ("d3", "d2d3"),
    ];
    let first = add(&db, &line, 4, "f1g2");
    line.swap(0, 2);
    let second = add(&db, &line, 4, "f1g2");
    let deck = db.exercises(&names).unwrap();
    assert_eq!(deck.len(), 1);
    let m = &deck[0];
    assert_eq!(m.exercise.as_ref().unwrap().occurrences, 2);
    assert_eq!(m.game_id, second);
    let next = db.suggested_exercise(&names, None).unwrap().unwrap();
    assert_eq!(next.game_id, second);
    assert_eq!(next.exercise.unwrap().occurrences, 2);
    assert!(
        db.suggested_exercise(&["Sam".into(), "You".into()], None)
            .unwrap()
            .is_none()
    );
    assert!(db.exercises(&["Sam".into()]).unwrap().is_empty());
    assert!(
        db.exercises(&["Sam".into(), "You".into()])
            .unwrap()
            .is_empty()
    );
    let mut attempt = ExerciseAttempt {
        game_id: second,
        ply: 4,
        played: "d3".into(),
        best: m.best.clone(),
        fen: m.fen.clone(),
        variant: "standard".into(),
        result: ExerciseResult::Revealed,
    };
    db.record_exercise(&attempt).unwrap();
    assert!(
        !db.exercises(&names).unwrap()[0]
            .exercise
            .as_ref()
            .unwrap()
            .solved
    );
    attempt.result = ExerciseResult::Solved;
    db.record_exercise(&attempt).unwrap();
    db.save_review(second, 16, &review(&line, 4, "f1g2"))
        .unwrap();
    db.delete_game(second).unwrap();
    assert!(db.record_exercise(&attempt).is_err());
    let remaining = db.exercises(&names).unwrap();
    assert_eq!(remaining[0].game_id, first);
    let info = remaining[0].exercise.as_ref().unwrap();
    assert_eq!((info.occurrences, info.attempts, info.solved), (1, 2, true));
    db.bulk_games(Request {
        ids: vec![second],
        action: Action::Restore,
    })
    .unwrap();
    assert_eq!(
        db.exercises(&names).unwrap()[0]
            .exercise
            .as_ref()
            .unwrap()
            .occurrences,
        2
    );
    db.save_review(second, 16, &review(&line, 4, "d2d4"))
        .unwrap();
    assert!(db.record_exercise(&attempt).is_err());
    let deck = db.exercises(&names).unwrap();
    assert_eq!(deck.len(), 2);
    assert!(!deck[0].exercise.as_ref().unwrap().solved);
    db.truncate_mainline(second, 2).unwrap();
    assert_eq!(db.exercises(&names).unwrap().len(), 1);
}

#[test]
fn black_mate_and_stale_or_illegal_solutions() {
    let db = Db::open_memory().unwrap();
    let line = [
        ("f3", "f2f3"),
        ("e5", "e7e5"),
        ("g4", "g2g4"),
        ("Nc6", "b8c6"),
    ];
    let id = add(&db, &line, 3, "d8h4");
    let names = ["Sam".to_owned()];
    let deck = db.exercises(&names).unwrap();
    assert_eq!(deck.len(), 1);
    assert!(!deck[0].as_white);
    assert_eq!(deck[0].exercise.as_ref().unwrap().motif, "mate");
    for broken in [
        review(&line, 3, "a1a1"),
        review(&line, 3, "b8c6"),
        review(&line[..3], 2, "e2e4"),
        review(&line, 1, "d7d5").replace("g2g4", "g2g3"),
    ] {
        db.save_review(id, 8, &broken).unwrap();
        assert!(db.exercises(&names).unwrap().is_empty());
    }
}

#[test]
fn migration_recovers_existing_reviews_without_an_engine() {
    let path = std::env::temp_dir().join(format!("rbc-{}.db", uuid::Uuid::new_v4()));
    let file = path.to_str().unwrap();
    {
        let db = Db::open(file).unwrap();
        add(&db, &[("f3", "f2f3")], 0, "e2e4");
        db.connection_for_test()
            .execute_batch(
                "DROP TABLE review_exercises; DROP TABLE exercise_progress;
            UPDATE schema_meta SET value='16' WHERE key='version'",
            )
            .unwrap();
    }
    for _ in 0..2 {
        let db = Db::open(file).unwrap();
        let deck = db.exercises(&["You".into()]).unwrap();
        assert_eq!(deck.len(), 1);
        assert_eq!(deck[0].exercise.as_ref().unwrap().occurrences, 1);
    }
    std::fs::remove_file(path).unwrap();
}
