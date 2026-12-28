//! Repertoire cards and spaced-repetition review.

use anyhow::{Context, Result};
use knightlm_core::state::START_FEN;
use rusqlite::{Connection, OptionalExtension, params};
use shakmaty::{CastlingMode, Position, san::SanPlus, uci::UciMove};

use crate::positions::normalize_variant;
use crate::tree::{check_variation_depth, variant_start};
use crate::{Db, Refusal};
use rbc_wire::book::{Action, Book, Branch, Edit, Node, ours, split};
use rbc_wire::{Repertoire, RepertoireCard};
use shakmaty::variant::VariantPosition;

const CARD_COLUMNS: &str =
    "id, repertoire_id, fen, uci, san, due_at, interval_days, ease, reviews, lapses";

impl Db {
    pub fn create_repertoire(&self, name: &str, color: &str) -> Result<Repertoire> {
        let color = if color.eq_ignore_ascii_case("black") {
            "black"
        } else {
            "white"
        };
        self.write(|tx| {
            tx.execute(
                "INSERT INTO repertoires (name, color) VALUES (?1, ?2)",
                params![name.trim(), color],
            )?;
            let id = tx.last_insert_rowid();
            read_repertoires(tx)?
                .into_iter()
                .find(|r| r.id == id)
                .context("created repertoire")
        })
    }

    pub fn repertoires(&self) -> Result<Vec<Repertoire>> {
        read_repertoires(&self.conn())
    }

    pub fn repertoire(&self, id: i64) -> Result<Option<Repertoire>> {
        Ok(self.repertoires()?.into_iter().find(|r| r.id == id))
    }

    pub fn delete_repertoire(&self, id: i64) -> Result<bool> {
        self.write(|tx| {
            tx.execute(
                "DELETE FROM repertoire_cards WHERE repertoire_id = ?1",
                params![id],
            )?;
            tx.execute("DELETE FROM repertoire_books WHERE repertoire_id=?1", [id])?;
            let removed = tx.execute("DELETE FROM repertoires WHERE id = ?1", params![id])?;
            Ok(removed > 0)
        })
    }

    /// Build cards from a PGN: one card per move played by the repertoire's
    /// colour, across the mainline and every variation.
    pub fn import_repertoire_pgn(&self, id: i64, pgn: &str) -> Result<usize> {
        self.write(|tx| {
            let mut book = read_book(tx, id)?;
            let color = rep_color(tx, id)?;
            let games = knightlm_notation::pgn::parse_all(pgn.as_bytes())
                .map_err(|e| Refusal::Invalid(e.to_string()))?;
            let mut builder = Builder {
                book: &mut book,
                cards: Vec::new(),
                color: &color,
            };
            for game in &games {
                let variant_name = normalize_variant(game.tags.get("Variant").map(String::as_str));
                let fen = game.tags.get("FEN").map_or(START_FEN, String::as_str);
                let (start, mode) = variant_start(fen, Some(&variant_name))
                    .map_err(|e| Refusal::Invalid(e.to_string()))?;
                check_variation_depth(&game.movetext)?;
                root(builder.book, &start, &variant_name);
                builder.walk(&game.movetext, &start, mode, &variant_name)?;
            }
            let added = store_cards(tx, id, builder.cards)?;
            save_book(tx, id, &mut book)?;
            Ok(added)
        })
    }

    pub fn next_repertoire_card(&self, id: i64) -> Result<Option<RepertoireCard>> {
        let conn = self.conn();
        let mut next = conn
            .query_row(
                &format!(
                    "SELECT {CARD_COLUMNS} FROM repertoire_cards
                     WHERE repertoire_id = ?1 AND due_at <= datetime('now')
                     ORDER BY due_at, id LIMIT 1"
                ),
                params![id],
                card_row,
            )
            .optional()?;
        if let Some(card) = &mut next {
            let key = if card.variant == "standard" {
                card.fen.clone()
            } else {
                format!("{}|{}", card.variant, card.fen)
            };
            let mut stmt=conn.prepare("SELECT uci FROM repertoire_cards WHERE repertoire_id=?1 AND fen=?2 AND id<>?3 ORDER BY id")?;
            card.alternatives = stmt
                .query_map(params![id, key, card.id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
        }
        Ok(next)
    }

    /// SM-2 style scheduling. A correct answer grows the interval, a wrong one
    /// resets it and slightly lowers the ease factor.
    pub fn review_repertoire_card(&self, card_id: i64, correct: bool) -> Result<RepertoireCard> {
        self.grade_card(card_id, correct, false)
    }

    /// A second window may already have submitted the same due review.
    pub fn review_due_card(&self, card_id: i64, correct: bool) -> Result<RepertoireCard> {
        self.grade_card(card_id, correct, true)
    }

    fn grade_card(&self, card_id: i64, correct: bool, only_due: bool) -> Result<RepertoireCard> {
        self.write(|tx| {
            crate::repetition::record(
                tx,
                crate::repetition::ExerciseRef::Repertoire { card_id, only_due },
                correct.into(),
            )?;
            read_card(tx, card_id)
        })
    }
}

fn read_repertoires(conn: &Connection) -> Result<Vec<Repertoire>> {
    let mut stmt = conn.prepare(
        "SELECT r.id, r.name, r.color, r.created_at,
                COUNT(c.id),
                SUM(CASE WHEN c.due_at <= datetime('now') THEN 1 ELSE 0 END)
         FROM repertoires r LEFT JOIN repertoire_cards c ON c.repertoire_id = r.id
         GROUP BY r.id ORDER BY r.name",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Repertoire {
            id: row.get(0)?,
            name: row.get(1)?,
            color: row.get(2)?,
            created_at: row.get(3)?,
            cards: row.get(4)?,
            due: row.get::<_, Option<i64>>(5)?.unwrap_or(0),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn read_card(conn: &Connection, id: i64) -> Result<RepertoireCard> {
    conn.query_row(
        &format!("SELECT {CARD_COLUMNS} FROM repertoire_cards WHERE id = ?1"),
        params![id],
        card_row,
    )
    .optional()?
    .ok_or_else(|| Refusal::NotFound(format!("repertoire card {id} not found")).into())
}

fn card_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RepertoireCard> {
    let key: String = row.get(2)?;
    let (variant, fen) = split(&key);
    Ok(RepertoireCard {
        alternatives: Vec::new(),
        variant: variant.to_owned(),
        id: row.get(0)?,
        repertoire_id: row.get(1)?,
        fen: fen.to_owned(),
        uci: row.get(3)?,
        san: row.get(4)?,
        due_at: row.get(5)?,
        interval_days: row.get(6)?,
        ease: row.get(7)?,
        reviews: row.get(8)?,
        lapses: row.get(9)?,
    })
}

fn rep_color(conn: &Connection, id: i64) -> Result<String> {
    conn.query_row("SELECT color FROM repertoires WHERE id=?1", [id], |r| {
        r.get(0)
    })
    .optional()?
    .ok_or_else(|| Refusal::NotFound(format!("repertoire {id} not found")).into())
}

// Keep variant-specific FEN fields (e.g. remaining checks), never move counters.
fn key(pos: &VariantPosition, variant: &str) -> String {
    let fen = shakmaty::fen::Fen::from_position(pos, shakmaty::EnPassantMode::Legal).to_string();
    let fields = fen.rsplitn(3, ' ').last().unwrap_or(&fen);
    if variant == "standard" {
        fields.into()
    } else {
        format!("{variant}|{fields}")
    }
}

fn node(pos: &VariantPosition) -> Node {
    Node {
        terminal: pos.is_game_over(),
        ..Default::default()
    }
}

fn root(book: &mut Book, pos: &VariantPosition, variant: &str) {
    let k = key(pos, variant);
    if !book.roots.contains(&k) {
        book.roots.push(k.clone());
    }
    book.nodes.entry(k).or_insert_with(|| node(pos));
}

fn decode(position: &str) -> Result<(VariantPosition, CastlingMode)> {
    let (variant, fen) = split(position);
    variant_start(&format!("{fen} 0 1"), Some(variant))
}

fn legal(pos: &VariantPosition, uci: &str) -> Result<shakmaty::Move> {
    UciMove::from_ascii(uci.as_bytes())
        .ok()
        .and_then(|u| u.to_move(pos).ok())
        .ok_or_else(|| Refusal::Invalid(format!("illegal move: {uci}")).into())
}

fn read_book(conn: &Connection, id: i64) -> Result<Book> {
    rep_color(conn, id)?;
    let stored: Option<String> = conn
        .query_row(
            "SELECT graph FROM repertoire_books WHERE repertoire_id=?1",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(json) = stored {
        return Ok(serde_json::from_str(&json)?);
    }
    let mut book = Book::default();
    root(&mut book, &variant_start(START_FEN, None)?.0, "standard");
    // Old databases retained no opponent replies. Preserve each source as
    // an independent root instead of guessing a line or dropping its reviews.
    let mut stmt =
        conn.prepare("SELECT fen,uci FROM repertoire_cards WHERE repertoire_id=?1 ORDER BY id")?;
    let mut rows = stmt.query([id])?;
    while let Some(row) = rows.next()? {
        let fen: String = row.get(0)?;
        let (pos, mode) = decode(&fen)?;
        let mv = legal(&pos, &row.get::<_, String>(1)?)?;
        root(&mut book, &pos, "standard");
        Builder {
            book: &mut book,
            cards: Vec::new(),
            color: "",
        }
        .link(&pos, mv, mode, "standard")?;
    }
    Ok(book)
}

fn store_cards(conn: &Connection, id: i64, cards: Vec<(String, String, String)>) -> Result<usize> {
    let mut stmt = conn.prepare(
        "INSERT OR IGNORE INTO repertoire_cards
        (repertoire_id,fen,uci,san) VALUES (?1,?2,?3,?4)",
    )?;
    let mut added = 0;
    for (fen, uci, san) in cards {
        added += stmt.execute(params![id, fen, uci, san])?;
    }
    Ok(added)
}

fn save_book(conn: &Connection, id: i64, book: &mut Book) -> Result<()> {
    book.revision += 1;
    conn.execute(
        "INSERT INTO repertoire_books(repertoire_id,graph) VALUES (?1,?2)
    ON CONFLICT(repertoire_id) DO UPDATE SET graph=excluded.graph",
        params![id, serde_json::to_string(book)?],
    )?;
    Ok(())
}

struct Builder<'a> {
    book: &'a mut Book,
    cards: Vec<(String, String, String)>,
    color: &'a str,
}

impl Builder<'_> {
    fn link(
        &mut self,
        pos: &VariantPosition,
        mv: shakmaty::Move,
        mode: CastlingMode,
        variant: &str,
    ) -> Result<VariantPosition> {
        let from = key(pos, variant);
        let next = pos.clone().play(mv)?;
        let target = key(&next, variant);
        let uci = UciMove::from_move(mv, mode).to_string();
        let source = self.book.nodes.get_mut(&from).context("missing source")?;
        if !source.moves.iter().any(|m| m.uci == uci) {
            let san = SanPlus::from_move(pos.clone(), mv).to_string();
            if !self.color.is_empty() && ours(&from, self.color) {
                self.cards.push((from, uci.clone(), san.clone()));
            }
            source.moves.push(Branch {
                uci,
                san,
                target: target.clone(),
            });
            self.book.nodes.entry(target).or_insert_with(|| node(&next));
        }
        Ok(next)
    }

    fn walk(
        &mut self,
        nodes: &[knightlm_notation::pgn::PgnNode],
        start: &VariantPosition,
        mode: CastlingMode,
        variant: &str,
    ) -> Result<()> {
        let mut current = start.clone();
        for n in nodes {
            let mv = SanPlus::from_ascii(n.san.as_bytes())
                .ok()
                .and_then(|s| s.san.to_move(&current).ok())
                .ok_or_else(|| Refusal::Invalid(format!("illegal move: {}", n.san)))?;
            let next = self.link(&current, mv, mode, variant)?;
            for line in &n.variations {
                self.walk(line, &current, mode, variant)?;
            }
            current = next;
        }
        Ok(())
    }
}

// A removed edge may disconnect a cycle, or leave its entire subtree
// reachable through a different move order. Mark from all roots first.
fn prune_book(conn: &Connection, id: i64, book: &mut Book) -> Result<()> {
    let mut pending = book.roots.clone();
    let mut keep = std::collections::HashSet::new();
    while let Some(k) = pending.pop() {
        if keep.insert(k.clone()) {
            pending.extend(book.nodes[&k].moves.iter().map(|m| m.target.clone()));
        }
    }
    let mut del = conn.prepare("DELETE FROM repertoire_cards WHERE repertoire_id=?1 AND fen=?2")?;
    for k in book.nodes.keys().filter(|k| !keep.contains(*k)) {
        del.execute(params![id, k])?;
    }
    book.nodes.retain(|k, _| keep.contains(k));
    Ok(())
}

impl Db {
    pub fn repertoire_book(&self, id: i64) -> Result<Book> {
        read_book(&self.conn(), id)
    }

    pub fn edit_repertoire(&self, id: i64, edit: Edit) -> Result<Book> {
        self.write(|tx| apply_edit(tx, id, edit))
    }
}

fn apply_edit(tx: &Connection, id: i64, edit: Edit) -> Result<Book> {
    let mut book = read_book(tx, id)?;
    anyhow::ensure!(
        book.revision == edit.revision,
        Refusal::Invalid("Repertoire changed. Reopen the tree before editing.".into())
    );
    let k = edit.position;
    let source = book
        .nodes
        .get_mut(&k)
        .ok_or_else(|| Refusal::Invalid("unknown position".into()))?;
    match edit.action {
        Action::Note(note) => {
            anyhow::ensure!(
                note.len() <= 16384,
                Refusal::Invalid("note too long".into())
            );
            source.note = note;
        }
        Action::Play(uci) => {
            let (pos, mode) = decode(&k)?;
            let mv = legal(&pos, &uci)?;
            let color = rep_color(tx, id)?;
            let mut builder = Builder {
                book: &mut book,
                cards: vec![],
                color: &color,
            };
            builder.link(&pos, mv, mode, split(&k).0)?;
            store_cards(tx, id, builder.cards)?;
        }
        action => {
            let remove = matches!(action, Action::Remove(_));
            let (Action::Promote(uci) | Action::Remove(uci)) = action else {
                unreachable!()
            };
            let index = source
                .moves
                .iter()
                .position(|m| m.uci == uci)
                .ok_or_else(|| Refusal::Invalid("unknown move".into()))?;
            let branch = source.moves.remove(index);
            if remove {
                tx.execute(
                    "DELETE FROM repertoire_cards WHERE repertoire_id=?1 AND fen=?2 AND uci=?3",
                    params![id, k, uci],
                )?;
                prune_book(tx, id, &mut book)?;
            } else {
                source.moves.insert(0, branch);
            }
        }
    }
    save_book(tx, id, &mut book)?;
    Ok(book)
}

pub(crate) fn schedule_card(
    tx: &Connection,
    card_id: i64,
    only_due: bool,
    outcome: crate::repetition::AttemptOutcome,
    now: &str,
) -> Result<()> {
    let card = read_card(tx, card_id)?;
    if only_due
        && tx.query_row(
            "SELECT due_at>datetime(?2) FROM repertoire_cards WHERE id=?1",
            params![card_id, now],
            |r| r.get::<_, bool>(0),
        )?
    {
        return Err(Refusal::Invalid("Already reviewed. Load the next card.".into()).into());
    }
    let state = crate::repetition::State {
        interval: card.interval_days,
        ease: card.ease,
        reviews: card.reviews,
        lapses: card.lapses,
    }
    .grade(outcome);
    tx.execute(
        "UPDATE repertoire_cards
             SET interval_days = ?2, ease = ?3, reviews = ?4, lapses = ?5,
                 due_at = datetime(?7, ?6)
             WHERE id = ?1",
        params![
            card_id,
            state.interval,
            state.ease,
            state.reviews,
            state.lapses,
            state.delay(),
            now
        ],
    )?;
    Ok(())
}
