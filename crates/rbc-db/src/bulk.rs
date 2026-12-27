//! Library operations. Every selection is validated inside a single transaction.
//! Trash tables live in the same file and are never read by normal game queries.
use crate::{
    Db, Refusal,
    annotations::game_annotations,
    catalogs::{game_names, refresh_catalogs},
    explorer::adjust_opening_index,
    games::{GAME_COLUMNS, get_game},
    tree::render_pgn,
};
use anyhow::{Result, ensure};
use rbc_wire::bulk::{Action, MAX_SELECTION, Receipt, Request};
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn validate_tag(tag: &str) -> Result<()> {
    ensure!(
        !tag.is_empty()
            && tag.chars().count() <= 48
            && !tag.contains([',', '"', '\\'])
            && !tag.chars().any(char::is_control),
        Refusal::Invalid(
            "Use a tag of 1–48 characters without commas, quotes or backslashes".into()
        )
    );
    Ok(())
}

fn tag_game(tx: &Connection, id: i64, tag: &str, add: bool) -> Result<usize> {
    let raw: Option<String> =
        tx.query_row("SELECT other FROM games WHERE id=?", [id], |r| r.get(0))?;
    let mut other: BTreeMap<String, String> = raw
        .map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or_default();
    let mut tags: BTreeSet<_> = other
        .get("RBCTags")
        .into_iter()
        .flat_map(|s| s.split(','))
        .filter(|s| !s.is_empty())
        .collect();
    let changed = if add {
        tags.insert(tag)
    } else {
        tags.remove(tag)
    };
    if !changed {
        return Ok(0);
    }
    let joined = tags.into_iter().collect::<Vec<_>>().join(",");
    if joined.is_empty() {
        other.remove("RBCTags");
    } else {
        other.insert("RBCTags".into(), joined);
    }
    let data = if other.is_empty() {
        None
    } else {
        Some(serde_json::to_string(&other)?)
    };
    Ok(tx.execute("UPDATE games SET other=? WHERE id=?", params![data, id])?)
}

// Explicit column order also works for older files upgraded with ALTER TABLE.
const CHILDREN: [(&str, &str); 6] = [
    ("positions", "game_id,ply,key,uci"),
    ("annotations", "game_id,ply,path,comment,nag,shapes,id"),
    ("evals", "game_id,ply,depth,cp,mate"),
    ("game_reviews", "game_id,depth,report_json"),
    (
        "review_exercises",
        "game_id,ply,white,fen,variant,played,best,position,detail",
    ),
    ("collection_games", "game_id,collection_id"),
];

fn prepare_trash(tx: &Connection) -> Result<()> {
    tx.execute_batch(&format!("CREATE TABLE IF NOT EXISTS trash_games AS SELECT {GAME_COLUMNS},movetext FROM games WHERE 0;
 CREATE UNIQUE INDEX IF NOT EXISTS trash_id ON trash_games(id);"))?;
    for (name, columns) in CHILDREN {
        tx.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS trash_{name} AS SELECT {columns} FROM {name} WHERE 0;
 CREATE INDEX IF NOT EXISTS trash_{name}_id ON trash_{name}(game_id);"
        ))?;
    }
    Ok(())
}

pub(crate) fn archive(tx: &Connection, id: i64) -> Result<()> {
    prepare_trash(tx)?;
    archive_one(tx, id)
}
fn archive_one(tx: &Connection, id: i64) -> Result<()> {
    adjust_opening_index(tx, id, -1)?;
    tx.execute(
        &format!("INSERT INTO trash_games SELECT {GAME_COLUMNS},movetext FROM games WHERE id=?"),
        [id],
    )?;
    for (name, columns) in CHILDREN {
        tx.execute(
            &format!("INSERT INTO trash_{name} SELECT {columns} FROM {name} WHERE game_id=?"),
            [id],
        )?;
        tx.execute(&format!("DELETE FROM {name} WHERE game_id=?"), [id])?;
    }
    tx.execute("DELETE FROM games WHERE id=?", [id])?;
    Ok(())
}

fn restore(tx: &Connection, id: i64) -> Result<()> {
    let n=tx.execute(&format!("INSERT INTO games({GAME_COLUMNS},movetext) SELECT {GAME_COLUMNS},movetext FROM trash_games WHERE id=?"),[id])?;
    ensure!(n == 1, Refusal::NotFound("Game no longer in Trash".into()));
    for (name, columns) in CHILDREN {
        let keep = if name == "collection_games" {
            " AND collection_id IN (SELECT id FROM collections)"
        } else {
            ""
        };
        tx.execute(&format!("INSERT INTO {name}({columns}) SELECT {columns} FROM trash_{name} WHERE game_id=?{keep}"),[id])?;
        tx.execute(&format!("DELETE FROM trash_{name} WHERE game_id=?"), [id])?;
    }
    // A game trashed before schema 17 has a review but no generated rows.
    if let Some(game) = get_game(tx, id)? {
        use rusqlite::OptionalExtension;
        let report = tx
            .query_row(
                "SELECT depth,report_json FROM game_reviews WHERE game_id=?",
                [id],
                |r| Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        if let Some((depth, json)) = report {
            crate::exercises::extract(tx, &game, depth, &json)?;
        }
    }
    tx.execute("DELETE FROM trash_games WHERE id=?", [id])?;
    adjust_opening_index(tx, id, 1)?;
    Ok(())
}

/// Require identical game content and annotations, excluding generated IDs.
/// Even review and analysis records on removed copies remain available in Trash.
fn identity(tx: &Connection, id: i64) -> Result<String> {
    let mut game = get_game(tx, id)?.ok_or_else(|| Refusal::NotFound("Game not found".into()))?;
    ensure!(
        game.ply_count > 0,
        Refusal::Invalid("Cannot merge empty games".into())
    );
    game.id = 0;
    game.added_at.clear();
    let mut notes = game_annotations(tx, id)?;
    for note in &mut notes {
        note.id = 0;
        note.game_id = 0;
    }
    Ok(serde_json::to_string(&(game, notes))?)
}

fn validate_ids(ids: &[i64]) -> Result<()> {
    ensure!(
        !ids.is_empty() && ids.len() <= MAX_SELECTION,
        Refusal::Invalid("Select 1–1000 games".into())
    );
    let unique: BTreeSet<i64> = ids.iter().copied().collect();
    ensure!(
        unique.len() == ids.len() && unique.first().is_some_and(|v| *v > 0),
        Refusal::Invalid("Invalid game selection".into())
    );
    Ok(())
}
impl Db {
    /// Read the entire selection from one consistent snapshot without acquiring the writer.
    pub fn export_selection(&self, ids: &[i64]) -> Result<Receipt> {
        validate_ids(ids)?;
        let mut reader = self.read();
        let tx = reader.savepoint()?;
        let mut pgn = String::new();
        for &id in ids {
            let game = get_game(&tx, id)?
                .ok_or_else(|| Refusal::NotFound("Game no longer available".into()))?;
            let text = render_pgn(&game, game_annotations(&tx, id)?);
            ensure!(
                pgn.len() + text.len() + 2 <= 32 * 1024 * 1024,
                Refusal::Invalid("Export exceeds 32 MB. Select fewer games.".into())
            );
            pgn.push_str(text.trim_end());
            pgn.push_str("\n\n");
        }
        Ok(Receipt {
            changed: ids.len(),
            pgn: Some(pgn),
            ..Receipt::default()
        })
    }

    pub fn bulk_games(&self, request: Request) -> Result<Receipt> {
        let Request { ids, action } = request;
        validate_ids(&ids)?;
        ensure!(
            !matches!(action, Action::Export),
            Refusal::Invalid("Use export_selection for PGN".into())
        );
        self.write(|tx| apply_selection(tx, ids, action))
    }
}

fn apply_selection(tx: &Connection, ids: Vec<i64>, action: Action) -> Result<Receipt> {
    let mut receipt = Receipt::default();
    let mut names = Vec::new();
    let mut keep = None;
    match &action {
        Action::Add { collection } | Action::Remove { collection } => {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM collections WHERE id=?)",
                [collection],
                |r| r.get(0),
            )?;
            ensure!(exists, Refusal::NotFound("Collection not found".into()));
        }
        Action::Tag { tag } | Action::Untag { tag } => validate_tag(tag.trim())?,
        Action::Merge => {
            ensure!(
                ids.len() >= 2,
                Refusal::Invalid("Select at least two copies".into())
            );
            let first = *ids.iter().min().unwrap();
            let reference = identity(tx, first)?;
            for &id in &ids {
                ensure!(
                    id == first || identity(tx, id)? == reference,
                    Refusal::Invalid(
                        "Moves, headers or annotations differ. Review the copies separately."
                            .into()
                    )
                );
            }
            keep = Some(first);
            prepare_trash(tx)?;
        }
        Action::Trash | Action::Restore => prepare_trash(tx)?,
        Action::Export => unreachable!(),
    }
    for id in ids {
        if matches!(action, Action::Restore) {
            restore(tx, id)?;
            names.extend(game_names(tx, id)?);
            receipt.changed += 1;
            continue;
        }
        let game = game_names(tx, id)?
            .ok_or_else(|| Refusal::NotFound("Game no longer available".into()))?;
        receipt.changed += match &action {
            Action::Add { collection } => tx.execute(
                "INSERT OR IGNORE INTO collection_games(collection_id,game_id) VALUES(?,?)",
                params![collection, id],
            )?,
            Action::Remove { collection } => tx.execute(
                "DELETE FROM collection_games WHERE collection_id=? AND game_id=?",
                params![collection, id],
            )?,
            Action::Tag { tag } | Action::Untag { tag } => {
                tag_game(tx, id, tag.trim(), matches!(action, Action::Tag { .. }))?
            }
            Action::Merge | Action::Trash => {
                if let Some(first) = keep {
                    if first == id {
                        continue;
                    }
                    tx.execute(
                        "INSERT OR IGNORE INTO collection_games(collection_id,game_id)
                         SELECT collection_id,? FROM collection_games WHERE game_id=?",
                        params![first, id],
                    )?;
                }
                archive_one(tx, id)?;
                names.push(game);
                receipt.removed.push(id);
                1
            }
            Action::Export | Action::Restore => unreachable!(),
        };
    }
    if !names.is_empty() {
        refresh_catalogs(tx, names)?;
    }
    Ok(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AnnotationInput, GameQuery};

    const GAME: &str =
        "[White \"Player\"]\n[Black \"Other\"]\n[Result \"*\"]\n\n1. e4 e5 (1... c5) *";
    fn request(ids: &[i64], action: Action) -> Request {
        Request {
            ids: ids.to_vec(),
            action,
        }
    }

    #[test]
    fn one_missing_row_rolls_back_the_whole_selection() {
        let db = Db::open_memory().unwrap();
        let id = db.import_pgn(GAME, None).unwrap()[0];
        let failed = db.bulk_games(request(&[id, id + 1], Action::Trash));
        assert!(failed.is_err());
        assert_eq!(db.count().unwrap(), 1);
        assert_eq!(
            db.query(&GameQuery {
                trash: Some(true),
                ..Default::default()
            })
            .unwrap()
            .total,
            0
        );
        let failed = db.bulk_games(request(&[id, id + 1], Action::Tag { tag: "Prep".into() }));
        assert!(failed.is_err());
        assert_eq!(
            db.query(&GameQuery {
                tag: Some("Prep".into()),
                ..Default::default()
            })
            .unwrap()
            .total,
            0
        );
    }

    #[test]
    fn merges_only_exact_copies_and_restores_their_positions_and_membership() {
        let db = Db::open_memory().unwrap();
        let ids = db
            .import_pgn(&[GAME, GAME, GAME].join("\n\n"), None)
            .unwrap();
        let group = db.create_collection("Prep", None).unwrap();
        db.add_to_collection(group.id, ids[1]).unwrap();
        let original = db.export_pgn(ids[1]).unwrap();
        db.add_annotation(&AnnotationInput {
            game_id: ids[2],
            ply: 0,
            path: None,
            comment: Some("Keep".into()),
            nag: None,
            shapes: None,
        })
        .unwrap();
        assert!(db.bulk_games(request(&ids, Action::Merge)).is_err());
        assert_eq!(db.count().unwrap(), 3);
        let merged = db
            .bulk_games(request(&[ids[1], ids[0]], Action::Merge))
            .unwrap();
        assert_eq!(merged.removed, [ids[1]]);
        let active = GameQuery {
            collection_id: Some(group.id),
            ..Default::default()
        };
        assert_eq!(db.query(&active).unwrap().games[0].id, ids[0]);
        db.bulk_games(request(&ids[1..2], Action::Restore)).unwrap();
        assert_eq!(db.export_pgn(ids[1]).unwrap(), original);
        assert_eq!(db.query(&active).unwrap().total, 2);
        assert_eq!(
            db.search_position(knightlm_core::state::START_FEN)
                .unwrap()
                .len(),
            3
        );
    }
}
