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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DashboardQuery {
    pub player: Option<String>,
    pub study: Option<String>,
    pub chapter: Option<String>,
    pub board: Option<String>,
    pub rating: i32,
    pub theme: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Reading {
    pub id: String,
    pub title: String,
    pub chapter: String,
    pub name: String,
    pub done: usize,
    pub total: usize,
    pub board: BoardPreview,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct BoardPreview {
    pub id: String,
    pub revision: i64,
    pub start_fen: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Dashboard {
    pub queue: Queue,
    pub reading: Option<Reading>,
    pub sets: Option<Vec<crate::Repertoire>>,
    pub due: Option<(crate::Repertoire, crate::RepertoireCard)>,
    pub mistake: Option<crate::YourMistake>,
    pub puzzle: Option<Puzzle>,
    pub failed: bool,
}
impl crate::YourMistake {
    pub fn eligible(&self) -> bool {
        !self.exercise.as_ref().is_some_and(|e| e.solved && !e.due)
    }
}
