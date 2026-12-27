//! Local storage reports and commands. No client-supplied filesystem paths.
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: String,
    pub source: String,
    pub created: u64,
    pub bytes: u64,
    pub games: i64,
    pub studies: i64,
    pub sha256: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Storage {
    pub database: String,
    pub data: String,
    pub backup_dir: String,
    pub schema: i64,
    pub database_bytes: u64,
    pub wal_bytes: u64,
    pub analysis_bytes: u64,
    pub explorer_entries: i64,
    pub offline: bool,
    pub backups: Vec<Snapshot>,
    pub skipped: usize,
    pub result: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Inspect,
    Check,
    Backup,
    Verify { id: String },
    Restore { id: String, name: String },
    ClearExplorer,
    Offline { enabled: bool },
}
