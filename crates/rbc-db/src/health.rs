//! Inspect an existing library without running startup or migrations.
use anyhow::Result;
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};

pub fn health_report(path: &std::path::Path) -> Result<Value> {
    let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.execute_batch("PRAGMA query_only=ON;PRAGMA trusted_schema=OFF;")?;
    let tx = db.savepoint()?;
    let check: String = tx.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    let count = |sql: &str| tx.query_row(sql, [], |r| r.get::<_, i64>(0));
    let version = crate::stored_version(&tx)?;
    let mut report = json!({"schema":version,"supported":crate::SCHEMA_VERSION,"quick_check":check,"foreign_key_violations":count("SELECT count(*) FROM pragma_foreign_key_check")?});
    if version == crate::SCHEMA_VERSION {
        for (key, query) in [
            ("games", "SELECT count(*) FROM games"),
            (
                "orphan_exercises",
                "SELECT count(*) FROM review_exercises x LEFT JOIN games g ON g.id=x.game_id WHERE g.id IS NULL",
            ),
            (
                "orphan_cards",
                "SELECT count(*) FROM repertoire_cards c LEFT JOIN repertoires r ON r.id=c.repertoire_id WHERE r.id IS NULL",
            ),
            (
                "missing_puzzles",
                "SELECT count(*) FROM repetition r LEFT JOIN puzzles p ON r.item=p.id WHERE r.kind='puzzle' AND p.id IS NULL",
            ),
            (
                "inactive_study_reviews",
                "SELECT count(*) FROM repetition r LEFT JOIN boards b ON r.item=b.id AND r.answer=CAST(b.revision AS TEXT) WHERE r.kind='study' AND b.id IS NULL",
            ),
            (
                "inactive_mistake_reviews",
                "SELECT count(*) FROM repetition r WHERE r.kind='mistake' AND NOT EXISTS (SELECT 1 FROM review_exercises x JOIN games g ON g.id=x.game_id WHERE x.position=r.item AND x.best=r.answer AND r.owner=CASE WHEN x.white THEN g.white ELSE g.black END)",
            ),
        ] {
            report[key] = json!(count(query)?);
        }
    }
    Ok(report)
}
