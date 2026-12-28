use knightlm_core::state::START_FEN;
use rbc_db::Db;
use rbc_wire::plans::*;
fn start(mode: Mode) -> Action {
    Action::Start {
        options: Default::default(),
        mode,
        goal: 8,
        previous: None,
        index: 0,
    }
}
fn grade(s: &Session, grade: Grade) -> Action {
    let index = s.results.len();
    Action::Grade {
        seq: s.checkpoint.seq,
        seconds: s.checkpoint.seconds + 7,
        id: s.id,
        index,
        grade,
        answers: s.cards[index]
            .lesson
            .line
            .iter()
            .step_by(2)
            .cloned()
            .collect(),
    }
}
#[test]
fn daily_round_trip_and_stale_writes() {
    let db = Db::open_memory().unwrap();
    let names = ["You".into()];
    let run = |a| db.plan(&names, "You", a);
    let rep = db.create_repertoire("English", "white").unwrap();
    db.import_repertoire_pgn(rep.id, "1. c4 *").unwrap();
    let s = run(start(Mode::Mixed)).unwrap().session.unwrap();
    assert_eq!(s.cards.len(), 8);
    assert_eq!(s.cards[0].lesson.mode, Mode::Recall);
    assert_eq!(s.cards[1].lesson.mode, Mode::Puzzle);
    let action = grade(&s, Grade::Correct);
    let saved = run(action.clone()).unwrap();
    assert_eq!(saved.today, 1);
    assert!(run(action).is_err());
    assert!(run(start(Mode::Mixed)).is_err());
    assert_eq!(db.review_queue(&names, "you").unwrap().cards, 0);
    let s = run(Action::Read).unwrap().session.unwrap();
    assert_eq!(s.results.len(), 1);
    let mut wrong = grade(&s, Grade::Correct);
    if let Action::Grade { answers, .. } = &mut wrong {
        answers.clear();
    }
    assert!(run(wrong).is_err());
    let saved = run(grade(&s, Grade::Assisted)).unwrap();
    assert_eq!(saved.today, 2);
    assert_eq!(db.puzzle_attempts(10).unwrap().len(), 1);
    assert_eq!(
        run(grade(&saved.session.unwrap(), Grade::Skipped))
            .unwrap()
            .today,
        2
    );
    assert_eq!(db.plan(&names, "Other", Action::Read).unwrap().today, 0);
}
#[test]
fn local_drills_and_atomic_pack() {
    let db = Db::open_memory().unwrap();
    let item = Lesson {
        alternatives: vec![],
        course: String::new(),
        branches: vec![],
        prerequisite: String::new(),
        mode: Mode::Lesson,
        title: "Opening".into(),
        fen: START_FEN.into(),
        line: vec!["e4".into(), "e5".into(), "Nf3".into()],
        hint: "Centre".into(),
        explanation: "Develop".into(),
    };
    let run = |a| db.plan(&[], "You", a);
    let mut bad = item.clone();
    bad.title = "Bad".into();
    bad.line = vec!["e5".into()];
    let pack = |lessons| Action::Import {
        metadata: Default::default(),
        pack: Pack {
            version: 1,
            lessons,
        },
    };
    assert!(run(pack(vec![item.clone(), bad])).is_err());
    assert!(run(Action::Read).unwrap().lessons.is_empty());
    let saved = run(pack(vec![item.clone()])).unwrap().lessons.remove(0);
    assert_eq!(saved.line, ["e2e4", "e7e5", "g1f3"]);
    assert!(run(pack(vec![item])).is_err());
    let mut edited = saved.clone();
    edited.hint = "Hint".into();
    run(Action::Save {
        lesson: edited.clone(),
        previous: Some(Box::new(saved.clone())),
    })
    .unwrap();
    assert!(run(Action::Remove { lesson: saved }).is_err());
    for mode in [
        Mode::Endgame,
        Mode::Calculation,
        Mode::Vision,
        Mode::Tactics,
        Mode::Lesson,
    ] {
        let s = db
            .plan(&[], &format!("{mode:?}"), start(mode))
            .unwrap()
            .session
            .unwrap();
        assert!(s.cards.iter().all(|c| c.lesson.mode == mode));
    }
    assert!(
        run(Action::Remove { lesson: edited })
            .unwrap()
            .lessons
            .is_empty()
    );
}

#[test]
fn study_revisions_and_mistakes_grade_the_source_once() {
    let db = Db::open_memory().unwrap();
    let names = ["You".into()];
    let run = |a| db.plan(&names, "You", a);
    let study = db.create_study("Theory", "").unwrap();
    let (_, board) = db.add_chapter(&study.id, "One", START_FEN, "").unwrap();
    let board = db
        .update_board_content(&board.id, 1, r#"{"moves":["e4","e5","Nf3"]}"#, None)
        .unwrap();
    let s = run(start(Mode::Study)).unwrap().session.unwrap();
    assert_eq!(s.cards[0].lesson.line, ["e2e4", "e7e5", "g1f3"]);
    db.update_board_content(&board.id, board.revision, r#"{"moves":["d4"]}"#, None)
        .unwrap();
    assert!(run(grade(&s, Grade::Correct)).is_err());
    assert_eq!(run(Action::Read).unwrap().today, 0);
    let restart = |mode, previous, index| {
        run(Action::Start {
            options: Default::default(),
            mode,
            goal: 3,
            previous: Some(previous),
            index,
        })
        .unwrap()
        .session
        .unwrap()
    };
    let new = restart(Mode::Study, s.id, 0);
    run(grade(&new, Grade::Correct)).unwrap();
    assert_eq!(db.study_progress(&study.id, "you").unwrap()[0].attempts, 1);
    let game = db
        .import_pgn("[White \"You\"]\n[Black \"Rival\"]\n\n1. f3 *", None)
        .unwrap()[0];
    let report = serde_json::json!({"moves":[{"ply":0,"san":"f3","uci":"f2f3","lichess":"mistake","win_before":60.0,"win_after":35.0,"accuracy":10.0,"best_move":"e2e4"}],"lichess_counts":{},"expected_points_counts":{}});
    db.save_review(game, 12, &report.to_string()).unwrap();
    let mistake = restart(Mode::Mistake, new.id, 1);
    run(grade(&mistake, Grade::Correct)).unwrap();
    assert!(
        db.exercises(&names).unwrap()[0]
            .exercise
            .as_ref()
            .unwrap()
            .solved
    );
}

#[test]
fn migration_from_18_and_file_resume() {
    let path = std::env::temp_dir().join(format!("p2-plan-{}.db", std::process::id()));
    assert!(!path.exists());
    let open = || Db::open(path.to_str().unwrap()).unwrap();
    {
        let db = open();
        db.connection_for_test().execute_batch("DROP TABLE lesson_packs;DROP TABLE training_log;DROP TABLE daily_sessions;DROP TABLE local_lessons;UPDATE schema_meta SET value='18' WHERE key='version'").unwrap();
    }
    let session = open()
        .plan(&[], "You", start(Mode::Mixed))
        .unwrap()
        .session
        .unwrap();
    open()
        .plan(&[], "You", grade(&session, Grade::Correct))
        .unwrap();
    let resumed = open().plan(&[], "You", Action::Read).unwrap();
    assert_eq!(resumed.session.unwrap().results, [Grade::Correct]);
    assert_eq!(resumed.today, 1);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn timed_selection_prerequisites_and_gap_preparation() {
    let db = Db::open_memory().unwrap();
    let run = |a| db.plan(&[], "You", a);
    let rep = db.create_repertoire("French", "white").unwrap();
    run(Action::Prepare {
        fen: START_FEN.into(),
        uci: "e2e4".into(),
        repertoire: rep.id,
    })
    .unwrap();
    assert_eq!(
        db.next_repertoire_card(rep.id).unwrap().unwrap().uci,
        "e2e4"
    );
    let mut lesson = Lesson {
        mode: Mode::Lesson,
        title: "Basics".into(),
        fen: START_FEN.into(),
        line: vec!["e4".into()],
        alternatives: vec!["d4".into()],
        course: String::new(),
        branches: vec![],
        prerequisite: String::new(),
        hint: String::new(),
        explanation: String::new(),
    };
    let first = lesson.clone();
    lesson.title = "Second".into();
    lesson.prerequisite = "Basics".into();
    run(Action::Import {
        metadata: Default::default(),
        pack: Pack {
            version: 1,
            lessons: vec![lesson, first],
        },
    })
    .unwrap();
    let begin = |previous, index| {
        run(Action::Start {
            mode: Mode::Mixed,
            goal: 5,
            previous,
            index,
            options: Options {
                sources: vec![Mode::Lesson],
                minutes: 5,
                ..Default::default()
            },
        })
        .unwrap()
        .session
        .unwrap()
    };
    let s = begin(None, 0);
    assert_eq!(s.cards.len(), 1);
    let o = run(Action::Grade {
        seq: 0,
        id: s.id,
        index: 0,
        seconds: 24,
        grade: Grade::Correct,
        answers: vec!["d2d4".into()],
    })
    .unwrap();
    assert_eq!(o.session.unwrap().seconds, [24]);
    assert_eq!(begin(Some(s.id), 1).cards.len(), 2);
}

#[test]
fn removing_an_installed_pack_preserves_edited_lessons() {
    let db = Db::open_memory().unwrap();
    let run = |action| db.plan(&[], "You", action);
    let item = Lesson {
        mode: Mode::Lesson,
        title: "Line".into(),
        fen: START_FEN.into(),
        line: vec!["e4".into()],
        alternatives: vec![],
        course: String::new(),
        branches: vec![],
        prerequisite: String::new(),
        hint: String::new(),
        explanation: String::new(),
    };
    let mut other = item.clone();
    other.title = "Second".into();
    let info = run(Action::Import {
        metadata: [
            "Book".into(),
            "Author".into(),
            "Source".into(),
            "License".into(),
        ],
        pack: Pack {
            version: 1,
            lessons: vec![item, other],
        },
    })
    .unwrap();
    let pack = &info.installed[0];
    assert_eq!(pack.count, 2);
    let old = info.lessons[0].clone();
    let mut edited = old.clone();
    edited.hint = "a personal note".into();
    run(Action::Save {
        lesson: edited.clone(),
        previous: Some(Box::new(old)),
    })
    .unwrap();
    let after = run(Action::Uninstall { receipt: pack.id }).unwrap();
    assert_eq!(after.lessons, [edited]);
    assert!(after.installed.is_empty());
    assert!(run(Action::Uninstall { receipt: pack.id }).is_err());
}

#[test]
fn interrupted_card_is_versioned_and_cannot_lose_assistance() {
    let db = Db::open_memory().unwrap();
    let run = |a| db.plan(&[], "You", a);
    let mut s = run(start(Mode::Vision)).unwrap().session.unwrap();
    let state = Checkpoint {
        seq: 1,
        seconds: 17,
        helped: true,
        draft: "N".into(),
        ..Default::default()
    };
    let save = Action::Checkpoint {
        id: s.id,
        index: 0,
        state: state.clone(),
    };
    let stale_grade = grade(&s, Grade::Assisted);
    run(save.clone()).unwrap();
    assert!(run(stale_grade).is_err());
    assert!(run(save.clone()).is_err());
    s = run(Action::Read).unwrap().session.unwrap();
    assert_eq!(s.checkpoint, state);
    assert!(run(grade(&s, Grade::Correct)).is_err());
    let next = run(grade(&s, Grade::Assisted)).unwrap().session.unwrap();
    assert_eq!(next.checkpoint, Checkpoint::default());
    assert!(run(save).is_err());
}
#[test]
fn reference_moves_are_collection_scoped() {
    let db = Db::open_memory().unwrap();
    let ids = db
        .import_pgn(
            "[White \"A\"]\n[Black \"B\"]\n\n1. e4 *\n\n[White \"B\"]\n[Black \"C\"]\n\n1. d4 *",
            None,
        )
        .unwrap();
    let group = db.create_collection("Reference", None).unwrap();
    db.add_to_collection(group.id, ids[0]).unwrap();
    assert_eq!(
        db.reference_moves(START_FEN, Some(group.id)).unwrap(),
        vec![("e4".to_string(), 1)]
    );
    assert_eq!(db.reference_moves(START_FEN, None).unwrap().len(), 2);
}

#[test]
fn branch_replies_and_revision_recovery() {
    let db = Db::open_memory().unwrap();
    let run = |a| db.plan(&[], "You", a);
    let mut item:Lesson=serde_json::from_value(serde_json::json!({
        "mode":"lesson","title":"Open","fen":START_FEN,"line":["e4","e5","Nf3"],"branches":[["e4","c5","Nf3"]]
    })).unwrap();
    assert!(
        run(Action::Save {
            lesson: item.clone(),
            previous: None
        })
        .is_err()
    );
    item.branches = vec![vec!["d4".into(), "d5".into(), "c4".into()]];
    let old = run(Action::Save {
        lesson: item.clone(),
        previous: None,
    })
    .unwrap()
    .lessons
    .remove(0);
    item.course = "1".into();
    let updated = run(Action::Save {
        lesson: item,
        previous: Some(Box::new(old.clone())),
    })
    .unwrap();
    assert_eq!(updated.revisions[0].1, old);
    let s = run(start(Mode::Lesson)).unwrap().session.unwrap();
    let grade = |second: &str| Action::Grade {
        seq: 0,
        id: s.id,
        index: 0,
        seconds: 12,
        grade: Grade::Correct,
        answers: vec!["d2d4".into(), second.into()],
    };
    assert!(run(grade("g1f3")).is_err());
    let done = run(grade("c2c4")).unwrap();
    assert_eq!(done.stats[0].seconds, Some(12));
}

#[test]
fn bundled_courses_are_legal_and_can_coexist() {
    let db = Db::open_memory().unwrap();
    for raw in [
        include_str!("../../../docs/assets/board-essentials.rbc.json"),
        include_str!("../../../docs/assets/endgame-workshop.rbc.json"),
    ] {
        db.plan(
            &[],
            "You",
            Action::Import {
                pack: serde_json::from_str(raw).unwrap(),
                metadata: Default::default(),
            },
        )
        .unwrap();
    }
    assert_eq!(db.plan(&[], "You", Action::Read).unwrap().lessons.len(), 21);
}
