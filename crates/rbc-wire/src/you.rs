//! Your own chess, for Home: `GET /api/you`.

use serde::{Deserialize, Serialize};

use crate::LabelCounts;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct YouQuery {
    /// The player chosen in the profile, before it is saved.
    #[serde(default)]
    pub player: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct You {
    pub wins: usize,
    pub draws: usize,
    pub losses: usize,
    /// Newest first.
    pub recent: Vec<YourGame>,
    pub openings: Vec<YourOpening>,
    /// Newest game first.
    pub mistakes: Vec<YourMistake>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct YourGame {
    pub id: i64,
    pub white: String,
    pub black: String,
    /// Whether you had White.
    pub as_white: bool,
    pub date: Option<String>,
    /// `won`, `drawn`, `lost` or `unfinished`.
    pub outcome: String,
    pub opening: Option<String>,
    /// `None` until the game is reviewed.
    pub accuracy: Option<f64>,
    pub their_accuracy: Option<f64>,
    /// The position the game ended in, for a picture of it (standard chess only).
    pub fen: Option<String>,
    /// The review's labels for your moves, `None` until the game is reviewed.
    pub counts: Option<LabelCounts>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct YourOpening {
    pub name: String,
    pub as_white: bool,
    pub wins: usize,
    pub draws: usize,
    pub losses: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct YourMistake {
    #[serde(default)]
    pub exercise: Option<Exercise>,
    pub game_id: i64,
    pub ply: usize,
    /// The position you had to move in.
    pub fen: String,
    pub as_white: bool,
    pub opponent: String,
    pub played: String,
    /// The engine's move, in UCI.
    pub best: String,
}

/// Provenance and practice state for an automatically generated position.
/// A one-off drill handed over by Review may not belong to a personal deck.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Exercise {
    pub variant: String,
    pub phase: String,
    pub motif: String,
    pub opening: Option<String>,
    pub blunder: bool,
    pub before: f64,
    pub after: f64,
    pub depth: u32,
    pub occurrences: usize,
    pub attempts: i64,
    pub solved: bool,
    #[serde(default)]
    pub due_at: Option<String>,
    #[serde(default)]
    pub due: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExerciseAttempt {
    pub game_id: i64,
    pub ply: usize,
    pub fen: String,
    pub best: String,
    pub variant: String,
    pub played: String,
    pub result: ExerciseResult,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExerciseResult {
    Wrong,
    Revealed,
    Solved,
    Close,
}
