//! Local research, with all examples tied to a game and a ply.
use serde::{Deserialize, Serialize};
#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    #[default]
    Opponent,
    Exact,
    Pawns,
    Material,
    Contains,
    Novelty,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Query {
    pub scope: Scope,
    pub player: String,
    pub white: Option<bool>,
    pub since: Option<i32>,
    pub collection: Option<i64>,
    pub fen: String,
    pub game: Option<i64>,
    pub min_ply: usize,
    pub max_ply: usize,
    pub offset: u32,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub sampled: usize,
    pub limited: bool,
    pub total: Score,
    pub groups: Vec<Group>,
    pub examples: Vec<Example>,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Score {
    pub wins: usize,
    pub draws: usize,
    pub losses: usize,
    pub unfinished: usize,
}
impl Score {
    pub fn games(&self) -> usize {
        self.wins + self.draws + self.losses + self.unfinished
    }
    pub fn percent(&self) -> Option<f64> {
        let n = self.games() - self.unfinished;
        if n == 0 {
            return None;
        }
        Some((self.wins as f64 + 0.5 * self.draws as f64) * 100. / n as f64)
    }
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Group {
    pub label: String,
    pub score: Score,
    pub game: i64,
    pub ply: usize,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Example {
    pub game: i64,
    pub ply: usize,
    pub fen: String,
    pub players: String,
    pub date: String,
    pub result: String,
    pub line: String,
    pub replies: Vec<(String, i64)>,
}
