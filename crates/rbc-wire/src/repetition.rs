//! Shared review counts and the oldest eligible exercise of each kind.
use crate::Puzzle;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DueStudy {
    pub study: String,
    pub chapter: String,
    pub board: String,
    pub revision: i64,
    pub title: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Queue {
    pub puzzles: i64,
    pub mistakes: i64,
    pub cards: i64,
    pub studies: i64,
    pub scheduled: i64,
    pub next_at: Option<String>,
    pub puzzle: Option<Puzzle>,
    pub repertoire: Option<i64>,
    pub mistake: Option<(i64, usize)>,
    pub study: Option<DueStudy>,
}
