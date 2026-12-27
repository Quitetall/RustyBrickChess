//! Explicit IDs only. A filter is never authority to edit an unseen game.
use serde::{Deserialize, Serialize};
pub const MAX_SELECTION: usize = 1000;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Request {
    pub ids: Vec<i64>,
    pub action: Action,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    Add { collection: i64 },
    Remove { collection: i64 },
    Tag { tag: String },
    Untag { tag: String },
    Export,
    Trash,
    Restore,
    Merge,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Receipt {
    pub changed: usize,
    pub removed: Vec<i64>,
    pub pgn: Option<String>,
}
