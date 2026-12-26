//! Reusable UCI results and the position queue. No game or database IDs.
use crate::{AnalyzeBody, EngineLine};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    pub cached: bool,
    pub binary: String,
    pub options: Vec<String>,
    pub saved_at: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub id: i64,
    pub request: AnalyzeBody,
    pub engine: String,
    pub status: String,
    pub error: Option<String>,
    pub results: Vec<EngineLine>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Overview {
    pub entries: u32,
    pub items: Vec<Item>,
}
