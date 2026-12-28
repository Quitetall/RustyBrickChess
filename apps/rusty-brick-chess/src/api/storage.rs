//! Private SQLite snapshots. Recovery publishes a separate Library file and
//! never writes to the active database or switches an open workspace.
use super::*;
use anyhow::{Context, Result, ensure};
use rbc_wire::storage::{Command, Snapshot, Storage};
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path as FilePath, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn invalid(reason: &str) -> rbc_db::Refusal {
    rbc_db::Refusal::Invalid(reason.to_owned())
}

fn token() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)?;
    Ok(hex::encode(bytes))
}

fn valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn regular(path: &FilePath) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_file())
}
fn size(path: &FilePath) -> u64 {
    path.metadata().map_or(0, |m| m.len())
}

fn digest(path: &FilePath) -> Result<String> {
    let mut hash = Sha256::new();
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let mut buffer = vec![0u8; 65536];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hex::encode(hash.finalize()))
}

fn validate(path: &FilePath) -> Result<(i64, i64)> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.pragma_update(None, "trusted_schema", false)?;
    let result: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    ensure!(result == "ok", invalid("SQLite integrity check failed"));
    let version: i64 = conn.query_row(
        "SELECT CAST(value AS INTEGER) FROM schema_meta WHERE key='version'",
        [],
        |r| r.get(0),
    )?;
    ensure!(
        (1..=rbc_db::SCHEMA_VERSION).contains(&version),
        invalid("Unsupported database version")
    );
    let count =
        |table: &str| conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0));
    Ok((count("games")?, count("studies")?))
}

fn private(path: &FilePath) -> Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    Ok(options.open(path)?)
}

struct Staged(PathBuf);
impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn stage(dir: &FilePath) -> Result<Staged> {
    let path = dir.join(format!(".rbc-{}.tmp", token()?));
    private(&path)?;
    Ok(Staged(path))
}

fn backup(source: &FilePath, dir: &FilePath) -> Result<()> {
    ensure!(
        regular(source),
        invalid("Open a file-backed database first")
    );
    let conn = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let legacy: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM settings WHERE key IN ('lichess_token','mcp_token')
         AND trim(value)<>'')",
        [],
        |r| r.get(0),
    )?;
    ensure!(
        !legacy,
        invalid("Migrate legacy credentials before making a backup")
    );
    let temp = stage(dir)?;
    rbc_db::copy_database(source, &temp.0)?;
    let (games, studies) = validate(&temp.0)?;
    let snap = Snapshot {
        id: token()?,
        source: source
            .file_name()
            .context("missing filename")?
            .to_string_lossy()
            .into_owned(),
        created: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        bytes: size(&temp.0),
        games,
        studies,
        sha256: digest(&temp.0)?,
    };
    fs::OpenOptions::new()
        .write(true)
        .open(&temp.0)?
        .sync_all()?;
    let receipt = stage(dir)?;
    let mut file = fs::OpenOptions::new().write(true).open(&receipt.0)?;
    file.write_all(&serde_json::to_vec(&snap)?)?;
    file.sync_all()?;
    drop(file);
    let dest = dir.join(format!("{}.sqlite", snap.id));
    fs::hard_link(&temp.0, &dest)?;
    if let Err(error) = fs::hard_link(&receipt.0, dir.join(format!("{}.json", snap.id))) {
        let _ = fs::remove_file(dest);
        return Err(error.into());
    }
    Ok(())
}

fn snapshot(dir: &FilePath, id: &str) -> Result<(Snapshot, PathBuf)> {
    ensure!(valid(id), invalid("Invalid backup ID"));
    let path = dir.join(format!("{id}.sqlite"));
    let meta = dir.join(format!("{id}.json"));
    ensure!(
        regular(&path) && regular(&meta) && size(&meta) < 16384,
        invalid("Backup files missing or invalid")
    );
    let info: Snapshot = serde_json::from_slice(&fs::read(meta)?)?;
    ensure!(info.id == id, invalid("Backup identity mismatch"));
    Ok((info, path))
}

fn verify(info: &Snapshot, path: &FilePath) -> Result<()> {
    ensure!(
        size(path) == info.bytes && digest(path)? == info.sha256,
        invalid("Backup checksum mismatch")
    );
    ensure!(
        validate(path)? == (info.games, info.studies),
        invalid("Backup contents mismatch")
    );
    Ok(())
}

pub fn recover(dir: &FilePath, id: &str, db_dir: &FilePath, name: &str) -> Result<()> {
    ensure!(
        database_name_ok(name) && name.len() <= 96,
        invalid("Invalid database name")
    );
    ensure!(
        dir.symlink_metadata()?.is_dir(),
        invalid("Invalid backup directory")
    );
    let dest = db_dir.join(format!("{}.db", name.trim()));
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut file = dest.as_os_str().to_owned();
        file.push(suffix);
        ensure!(
            !FilePath::new(&file).try_exists()?,
            invalid("Choose an unused database name")
        );
    }
    let (info, source) = snapshot(dir, id)?;
    let staged = stage(db_dir)?;
    let mut out = fs::OpenOptions::new().write(true).open(&staged.0)?;
    std::io::copy(&mut fs::File::open(source)?, &mut out)?;
    out.sync_all()?;
    drop(out);
    verify(&info, &staged.0)?;
    // A concurrent create must fail rather than replace its destination.
    fs::hard_link(&staged.0, dest)?;
    Ok(())
}

pub fn inventory(dir: &FilePath) -> Result<(Vec<Snapshot>, usize)> {
    if !dir.try_exists()? {
        return Ok((vec![], 0));
    }
    ensure!(
        dir.symlink_metadata()?.is_dir(),
        invalid("Invalid backup directory")
    );
    let mut backups = Vec::new();
    let mut skipped = 0;
    for entry in fs::read_dir(dir)? {
        let meta = entry?.path();
        if meta.extension().is_some_and(|v| v == "json") {
            let id = meta
                .file_stem()
                .and_then(|v| v.to_str())
                .unwrap_or_default();
            match snapshot(dir, id) {
                Ok((info, _)) => backups.push(info),
                Err(_) => skipped += 1,
            }
        }
    }
    backups.sort_by_key(|v| std::cmp::Reverse(v.created));
    Ok((backups, skipped))
}

pub async fn storage(
    State(state): State<AppState>,
    on: OnOpenDatabase,
    Json(command): Json<Command>,
) -> Result<Json<Storage>, ApiError> {
    let data = state.data_dir.clone();
    let db_dir = state.db_dir.clone();
    let offline = state.offline.clone();
    let slot = state.storage_actions.clone().lock_owned().await;
    let result = state
        .with_db(move |db| {
            let _slot = slot;
            let _guard = on.hold(db)?;
            let path = PathBuf::from(db.path());
            let dir = data.join("backups");
            fs::create_dir_all(&dir)?;
            ensure!(
                dir.symlink_metadata()?.is_dir(),
                invalid("Invalid backup directory")
            );
            let result = match command {
                Command::Inspect => "",
                Command::Check => {
                    validate(&path)?;
                    "storage.healthy"
                }
                Command::Backup => {
                    backup(&path, &dir)?;
                    "storage.created"
                }
                Command::Verify { id } => {
                    let (info, path) = snapshot(&dir, &id)?;
                    verify(&info, &path)?;
                    "storage.verified"
                }
                Command::Restore { id, name } => {
                    recover(&dir, &id, &db_dir, &name)?;
                    "storage.restored"
                }
                Command::ClearExplorer => {
                    db.clear_explorer()?;
                    "storage.cleared"
                }
                Command::Offline { enabled } => {
                    let marker = data.join("offline");
                    if enabled {
                        if !marker.try_exists()? {
                            private(&marker)?;
                        }
                    } else if marker.try_exists()? {
                        fs::remove_file(marker)?;
                    }
                    offline.store(enabled, std::sync::atomic::Ordering::Release);
                    "storage.network_saved"
                }
            };
            let (backups, skipped) = inventory(&dir)?;
            let mut wal = path.as_os_str().to_owned();
            wal.push("-wal");
            Ok(Storage {
                database: databases::canonical(&path),
                data: databases::canonical(&data),
                backup_dir: databases::canonical(&dir),
                schema: db.schema_version()?,
                database_bytes: size(&path),
                wal_bytes: size(FilePath::new(&wal)),
                analysis_bytes: size(&data.join("analysis-v1.sqlite")),
                explorer_entries: db.explorer_entries()?,
                offline: offline.load(std::sync::atomic::Ordering::Acquire),
                backups,
                skipped,
                result: result.to_owned(),
            })
        })
        .await?;
    Ok(Json(result))
}

/// Apply the preference to new online work, leaving local analysis, cached
/// Explorer rows, database imports and the local UCI routes available.
pub async fn network_policy(
    State(offline): State<Arc<std::sync::atomic::AtomicBool>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let route = request
        .extensions()
        .get::<axum::extract::MatchedPath>()
        .map_or("", |m| m.as_str());
    if offline.load(std::sync::atomic::Ordering::Acquire)
        && matches!(
            route,
            "/api/training/daily-puzzle"
                | "/api/accounts/link"
                | "/api/accounts/import"
                | "/api/import/chesscom"
                | "/api/import/lichess"
                | "/api/cloud-eval"
                | "/api/vision/download"
                | "/api/knightlm/runtime/install"
                | "/api/knightlm/runtime/start"
                | "/api/providers/scan"
                | "/api/providers/{id}/test"
                | "/api/providers/{id}/models"
                | "/api/providers/lamu/{action}"
                | "/api/chat"
                | "/api/ai/sessions/{id}/send"
                | "/api/ai/sessions/{id}/replay/{seq}"
                | "/api/ai/matches/{id}/chat"
        )
    {
        return ApiError::Unavailable("Offline mode is on. Change it in Settings.").into_response();
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_recovers_wal_games_without_overwriting_or_switching() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let from = dir.join("games.db");
        let db = Db::open(from.to_str().unwrap()).unwrap();
        db.set_setting("theme", "brown").unwrap();
        let game = db
            .import_pgn("[White \"You\"]\n[Black \"Rival\"]\n\n1. f3 *", None)
            .unwrap()[0];
        let report = serde_json::json!({"moves":[{"ply":0,"san":"f3","uci":"f2f3","lichess":"mistake","win_before":60.0,"win_after":35.0,"accuracy":10.0,"best_move":"e2e4"}],"lichess_counts":{},"expected_points_counts":{}});
        db.save_review(game, 12, &report.to_string()).unwrap();

        backup(&from, dir).unwrap();
        let id = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|s| s == "json"))
            .unwrap()
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        db.set_setting("theme", "green").unwrap();
        for name in ["games", "../oops", ""] {
            assert!(recover(dir, &id, dir, name).is_err());
        }
        recover(dir, &id, dir, "Restored").unwrap();
        let restored = Db::open(dir.join("Restored.db").to_str().unwrap()).unwrap();
        let deck = restored.exercises(&["You".to_string()]).unwrap();
        assert_eq!(deck.len(), 1);
        assert_eq!((deck[0].game_id, deck[0].ply), (game, 0));
        assert_eq!(restored.setting("theme").unwrap().as_deref(), Some("brown"));
        assert_eq!(db.setting("theme").unwrap().as_deref(), Some("green"));
        assert!(snapshot(dir, "../games").is_err());
        let (_, file) = snapshot(dir, &id).unwrap();
        fs::write(file, b"broken").unwrap();
        assert!(recover(dir, &id, dir, "Damaged").is_err());
        assert!(!dir.join("Damaged.db").exists());
        db.set_setting("lichess_token", "legacy fixture").unwrap();
        assert!(backup(&from, dir).is_err());
    }
}

#[test]
#[ignore = "opt-in synthetic library benchmark"]
fn library_baseline() {
    use std::time::Instant;
    for n in [0, 1000, 100000, 1000000] {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let from = dir.join("games.db");
        let path = from.to_str().unwrap();
        let db = Db::open(path).unwrap();
        if n > 0 {
            // Index one position per game, with a longer annotated record every tenth game.
            db.connection_for_test().execute("WITH RECURSIVE ids(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM ids WHERE i<?1)
 INSERT INTO games(white,black,result,fen,moves,movetext,ply_count)
 SELECT 'White'||i%250,'Black'||i%300,'*','rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1',
 CASE WHEN i%10=0 THEN 'e4 e5 Nf3 Nc6 Bb5 a6 Ba4 Nf6 O-O Be7' ELSE 'e4 e5' END,
 CASE WHEN i%10=0 THEN '1. e4 e5 2. Nf3 Nc6 3. Bb5 {Pressure on c6} (3. Bc4 Bc5) a6 4. Ba4 Nf6 5. O-O Be7 *' END,
 CASE WHEN i%10=0 THEN 10 ELSE 2 END FROM ids",[n]).unwrap();
            db.connection_for_test().execute_batch("INSERT INTO positions(game_id,ply,key,uci) SELECT id,0,'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -','e2e4' FROM games;").unwrap();
        }
        db.connection_for_test()
            .execute_batch(
                "DROP TABLE repetition; UPDATE schema_meta SET value='17' WHERE key='version'",
            )
            .unwrap();
        drop(db);
        let started = Instant::now();
        drop(Db::open(path).unwrap());
        let migrate = started.elapsed();
        let started = Instant::now();
        let db = Db::open(path).unwrap();
        let open = started.elapsed();
        let started = Instant::now();
        let page = db
            .query(&rbc_db::GameQuery {
                limit: Some(100),
                offset: Some(n as u32 / 2),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page.total, n);
        let page_time = started.elapsed();
        let started = Instant::now();
        let hits = db.search_position(knightlm_core::state::START_FEN).unwrap();
        assert_eq!(hits.is_empty(), n == 0);
        let lookup = started.elapsed();
        let started = Instant::now();
        db.review_queue(&[], "you").unwrap();
        let queue = started.elapsed();
        let started = Instant::now();
        backup(&from, dir).unwrap();
        let copy = started.elapsed();
        let snap = inventory(dir).unwrap().0.remove(0);
        assert_eq!(snap.games, n);
        let started = Instant::now();
        recover(dir, &snap.id, dir, "Recovered").unwrap();
        let restore = started.elapsed();
        assert_eq!(
            rbc_db::health_report(&dir.join("Recovered.db")).unwrap()["games"],
            n
        );
        println!(
            "games={n} bytes={} migrate={migrate:?} reopen={open:?} page={page_time:?} lookup={lookup:?} empty_queue={queue:?} backup={copy:?} restore={restore:?}",
            snap.bytes
        );
    }
}
