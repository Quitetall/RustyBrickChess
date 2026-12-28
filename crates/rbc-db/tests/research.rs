use rbc_db::Db;
use rbc_wire::research::{Query, Scope};
#[test]
fn preparation_structures_and_first_divergence() {
    let db = Db::open_memory().unwrap();
    let ids=db.import_pgn("[White \"Alice\"]\n[Black \"Bob\"]\n[Result \"1-0\"]\n\n1. e4 e5 2. Nf3 1-0\n\n[White \"Bob\"]\n[Black \"Alice\"]\n[Result \"0-1\"]\n\n1. e4 c5 0-1",None).unwrap();
    let mut q = Query {
        player: "alice".into(),
        ..Default::default()
    };
    assert_eq!(db.research(&q).unwrap().total.wins, 2);
    q.white = Some(false);
    assert_eq!(db.research(&q).unwrap().total.wins, 1);
    q = Query {
        scope: Scope::Novelty,
        game: Some(ids[0]),
        ..Default::default()
    };
    let r = db.research(&q).unwrap();
    assert_eq!(r.examples[0].ply, 2);
    assert_eq!(r.examples[0].replies[0].0, "c7c5");
    q.fen = r.examples[0].fen.clone();
    for (scope, n) in [(Scope::Exact, 1), (Scope::Pawns, 1), (Scope::Material, 2)] {
        q.scope = scope;
        assert_eq!(db.research(&q).unwrap().total.games(), n);
    }
    q.scope = Scope::Contains;
    q.fen = "8/8/8/2p5/8/8/8/8".into();
    assert_eq!(db.research(&q).unwrap().total.games(), 1);
    q.fen = "8/8/8".into();
    assert!(db.research(&q).is_err());
}

#[test]
fn repetition_counts_once_and_filters_do_not_leak() {
    let db = Db::open_memory().unwrap();
    db.import_pgn("[White \"A\"]\n[Black \"B\"]\n[Date \"2004.10.02\"]\n[Result \"*\"]\n\n1. Nf3 Nf6 2. Ng1 Ng8 *",None).unwrap();
    let mut q = Query {
        scope: Scope::Exact,
        fen: knightlm_core::state::START_FEN.into(),
        ..Default::default()
    };
    let r = db.research(&q).unwrap();
    assert_eq!(r.total.games(), 1);
    assert_eq!(r.total.percent(), None);
    q.min_ply = 1;
    assert_eq!(db.research(&q).unwrap().examples[0].ply, 4);
    q.since = Some(2005);
    assert_eq!(db.research(&q).unwrap().total.games(), 0);
    q.since = None;
    q.collection = Some(998);
    assert_eq!(db.research(&q).unwrap().total.games(), 0);
    q.collection = None;
    q.offset = 1;
    assert_eq!(db.research(&q).unwrap().total.games(), 0);
}
