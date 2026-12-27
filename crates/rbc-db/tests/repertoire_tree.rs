use rbc_db::Db;
use rbc_wire::book::{Action, Book, Edit};

fn follow(book: &Book, moves: &str) -> String {
    moves
        .split_whitespace()
        .fold(book.roots[0].clone(), |k, san| {
            book.nodes[&k]
                .moves
                .iter()
                .find(|m| m.san == san)
                .unwrap()
                .target
                .clone()
        })
}

#[test]
fn repertoire_shares_transpositions_and_preserves_reachable_cards() {
    let db = Db::open_memory().unwrap();
    let id = db.create_repertoire("Reti", "white").unwrap().id;
    let pgn = "1. Nf3 (1. g3 d5 2. Nf3 Nf6 3. Bg2) d5 2. g3 Nf6 3. Bg2 *";
    assert_eq!(db.import_repertoire_pgn(id, pgn).unwrap(), 5);
    let b = db.repertoire_book(id).unwrap();
    let shared = follow(&b, "Nf3 d5 g3");
    assert_eq!(shared, follow(&b, "g3 d5 Nf3"));
    let card = db.next_repertoire_card(id).unwrap().unwrap();
    assert_eq!(card.alternatives.len(), 1);
    let reviewed = db.review_repertoire_card(card.id, true).unwrap();
    assert_eq!(db.import_repertoire_pgn(id, pgn).unwrap(), 0);
    let note = |revision| Edit {
        revision,
        position: shared.clone(),
        action: Action::Note("tempo".into()),
    };
    assert!(db.edit_repertoire(id, note(b.revision)).is_err());
    let b = db.edit_repertoire(id, note(b.revision + 1)).unwrap();
    let b = db
        .edit_repertoire(
            id,
            Edit {
                revision: b.revision,
                position: b.roots[0].clone(),
                action: Action::Remove("g2g3".into()),
            },
        )
        .unwrap();
    assert_eq!(b.nodes[&shared].note, "tempo");
    assert_eq!(db.repertoire(id).unwrap().unwrap().cards, 3);
    assert_eq!(db.repertoire(id).unwrap().unwrap().due, 2);
    assert_eq!(
        db.connection_for_test()
            .query_row(
                "SELECT due_at FROM repertoire_cards WHERE id=?1",
                [card.id],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        reviewed.due_at
    );
}

#[test]
fn repertoire_cycles_and_illegal_edits_are_bounded() {
    let db = Db::open_memory().unwrap();
    let id = db.create_repertoire("repeat", "black").unwrap().id;
    db.import_repertoire_pgn(id, "1. Nf3 Nf6 2. Ng1 Ng8 *")
        .unwrap();
    let b = db.repertoire_book(id).unwrap();
    assert_eq!(follow(&b, "Nf3 Nf6 Ng1 Ng8"), b.roots[0]);
    let edit = |action| Edit {
        position: b.roots[0].clone(),
        revision: b.revision,
        action,
    };
    assert!(
        db.edit_repertoire(id, edit(Action::Play("e2e5".into())))
            .is_err()
    );
    assert!(db.import_repertoire_pgn(id, "1. e4 e5 2. Ke7 *").is_err());
    let pruned = db
        .edit_repertoire(id, edit(Action::Remove("g1f3".into())))
        .unwrap();
    assert_eq!(pruned.nodes.len(), 1);
    assert_eq!(db.repertoire(id).unwrap().unwrap().cards, 0);
}

#[test]
fn repertoire_legacy_positions_survive_without_inventing_replies() {
    let db = Db::open_memory().unwrap();
    let id = db.create_repertoire("legacy", "black").unwrap().id;
    db.import_repertoire_pgn(id, "1. e4 c5 *").unwrap();
    db.connection_for_test()
        .execute("DELETE FROM repertoire_books", [])
        .unwrap();
    let b = db.repertoire_book(id).unwrap();
    assert_eq!(b.roots.len(), 2);
    assert!(b.nodes[&b.roots[0]].moves.is_empty());
    assert_eq!(b.nodes[&b.roots[1]].moves[0].san, "c5");
}
