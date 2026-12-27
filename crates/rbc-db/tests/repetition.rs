use knightlm_core::state::START_FEN;
use rbc_db::Db;
use rbc_wire::{ExerciseAttempt, ExerciseResult, PracticeRun};
use serde_json::json;

fn due(db: &Db) {
    db.connection_for_test()
        .execute_batch(
            "UPDATE repetition SET due_at=datetime('now','-1 day');
      UPDATE repertoire_cards SET due_at=datetime('now','-1 day')",
        )
        .unwrap();
}

fn result(db: &Db, kind: &str) -> (f64, i64, i64) {
    db.connection_for_test()
        .query_row(
            "SELECT interval_days,reviews,lapses FROM repetition WHERE kind=?",
            [kind],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap()
}

fn mistake(db: &Db) -> ExerciseAttempt {
    let game = db
        .import_pgn("[White \"You\"]\n[Black \"Rival\"]\n\n1. f3 *", None)
        .unwrap()[0];
    let report = json!({"moves":[{"ply":0,"san":"f3","uci":"f2f3","lichess":"mistake","win_before":60.0,"win_after":35.0,"accuracy":10.0,"best_move":"e2e4"}],"lichess_counts":{},"expected_points_counts":{}});
    db.save_review(game, 12, &report.to_string()).unwrap();
    ExerciseAttempt {
        game_id: game,
        ply: 0,
        fen: START_FEN.to_owned(),
        best: "e2e4".into(),
        variant: "standard".into(),
        played: "f3".into(),
        result: ExerciseResult::Solved,
    }
}

#[test]
fn all_four_sources_share_due_boundaries_and_retries_do_not_inflate_intervals() {
    let db = Db::open_memory().unwrap();
    let names = ["you".to_string()];
    let queue = || db.review_queue(&names, "you").unwrap();
    assert_eq!(queue().scheduled, 0);
    let p = db.next_puzzle(Some(1500), None).unwrap().unwrap();
    let rep = db.create_repertoire("Ruy", "white").unwrap();
    db.import_repertoire_pgn(rep.id, "1. e4 *").unwrap();
    let card = db.next_repertoire_card(rep.id).unwrap().unwrap();
    assert_eq!(queue().repertoire, Some(rep.id));
    let study = db.create_study("Theory", "").unwrap();
    let (ch, board) = db.add_chapter(&study.id, "One", START_FEN, "").unwrap();
    let board = db
        .update_board_content(&board.id, 1, r#"{"moves":["e4"]}"#, None)
        .unwrap();
    let line = PracticeRun {
        user: "you".into(),
        chapter_id: ch.id,
        board_id: board.id.clone(),
        moves: 1,
        missed: 0,
        hints: 0,
    };
    assert!(
        db.record_practice_at(&study.id, &line, Some(board.revision - 1))
            .is_err()
    );
    assert!(db.study_progress(&study.id, "you").unwrap().is_empty());
    let a = mistake(&db);
    let b = mistake(&db);
    let submit = || {
        db.record_puzzle_attempt(&p.id, true).unwrap();
        db.record_practice(&study.id, &line).unwrap();
        db.record_exercise(&a).unwrap();
        db.review_due_card(card.id, true).unwrap()
    };
    assert_eq!(submit().interval_days, 1.);
    let q = queue();
    assert_eq!(
        (q.scheduled, q.cards, q.puzzles, q.studies, q.mistakes),
        (4, 0, 0, 0, 0)
    );
    assert!(q.next_at.is_some());
    db.record_exercise(&b).unwrap();
    db.record_puzzle_attempt(&p.id, false).unwrap();
    db.record_practice(&study.id, &line).unwrap();
    assert!(db.review_due_card(card.id, false).is_err());
    for kind in ["study", "mistake", "puzzle"] {
        assert_eq!(result(&db, kind), (1., 1, 0));
    }
    due(&db);
    let q = queue();
    assert_eq!((q.cards, q.puzzles, q.studies, q.mistakes), (1, 1, 1, 1));
    assert_eq!(q.mistake, Some((b.game_id, 0)));
    assert_eq!(q.puzzle.unwrap().id, p.id);
    assert_eq!(q.study.unwrap().board, board.id);
    assert!(
        db.exercises(&names).unwrap()[0]
            .exercise
            .as_ref()
            .unwrap()
            .due
    );
    let other = db.review_queue(&["Rival".into()], "other").unwrap();
    assert_eq!((other.studies, other.mistakes), (0, 0));
    assert_eq!(submit().interval_days, 3.);
    for kind in ["study", "mistake", "puzzle"] {
        assert_eq!(result(&db, kind), (3., 2, 0));
    }
    due(&db);
    db.record_exercise(&ExerciseAttempt {
        result: ExerciseResult::Revealed,
        ..a
    })
    .unwrap();
    db.record_puzzle_attempt(&p.id, false).unwrap();
    db.record_practice(&study.id, &PracticeRun { hints: 1, ..line })
        .unwrap();
    assert_eq!(
        db.review_due_card(card.id, false).unwrap().interval_days,
        1.
    );
    for kind in ["study", "mistake", "puzzle"] {
        assert_eq!(result(&db, kind), (1., 3, 1));
    }
    db.update_board_content(&board.id, board.revision, r#"{"moves":["d4"]}"#, None)
        .unwrap();
    assert_eq!(queue().scheduled, 3);
    db.delete_repertoire(rep.id).unwrap();
    assert_eq!(queue().scheduled, 2);
}

#[test]
fn upgrading_preserves_cards_and_rating_and_seeds_only_attempted_puzzles() {
    let path = std::env::temp_dir().join(format!("srs-{}.db", uuid::Uuid::new_v4()));
    let file = path.to_str().unwrap();
    let (rating, date) = {
        let db = Db::open(file).unwrap();
        let p = db.next_puzzle(None, None).unwrap().unwrap();
        let rating = db.record_puzzle_attempt(&p.id, false).unwrap().1;
        let rep = db.create_repertoire("English", "white").unwrap();
        db.import_repertoire_pgn(rep.id, "1. c4 *").unwrap();
        let card = db.next_repertoire_card(rep.id).unwrap().unwrap();
        let date = db.review_due_card(card.id, true).unwrap().due_at;
        db.record_exercise(&mistake(&db)).unwrap();
        db.connection_for_test().execute_batch("DROP TABLE repetition;UPDATE puzzle_attempts SET at=datetime('now','-2 days');UPDATE schema_meta SET value='17' WHERE key='version'").unwrap();
        (rating, date)
    };
    for _ in 0..2 {
        let db = Db::open(file).unwrap();
        let q = db.review_queue(&["You".into()], "you").unwrap();
        assert_eq!((q.scheduled, q.puzzles, q.cards, q.mistakes), (3, 1, 0, 0));
        assert_eq!(
            db.setting("puzzle_rating").unwrap(),
            Some(rating.to_string())
        );
        assert_eq!(
            db.connection_for_test()
                .query_row("SELECT due_at FROM repertoire_cards", [], |r| r
                    .get::<_, String>(0))
                .unwrap(),
            date
        );
    }
    std::fs::remove_file(path).unwrap();
}
