//! Offline training documents. Sessions are versioned per library and player.
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Lesson {
    pub title: String,
    pub fen: String,
    pub line: Vec<String>,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub alternatives: Vec<String>,
    #[serde(default)]
    pub prerequisite: String,
    #[serde(default)]
    pub explanation: String,
    pub mode: Mode,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pack {
    pub version: u32,
    pub lessons: Vec<Lesson>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Mixed,
    Puzzle,
    Mistake,
    Recall,
    Study,
    Endgame,
    Calculation,
    Vision,
    Tactics,
    Lesson,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Source {
    Puzzle(String),
    Mistake {
        game: i64,
        ply: usize,
        played: String,
    },
    Recall(i64),
    Study {
        study: String,
        chapter: String,
        board: String,
        revision: i64,
    },
    Local,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Card {
    pub lesson: Lesson,
    pub source: Source,
    pub alternatives: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Options {
    pub minutes: u32,
    pub rating: Option<i32>,
    pub theme: String,
    pub new_percent: u32,
    pub auto: bool,
    pub deferred: bool,
    pub sources: Vec<Mode>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            minutes: 15,
            rating: None,
            theme: String::new(),
            new_percent: 50,
            auto: false,
            deferred: false,
            sources: vec![],
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Session {
    #[serde(default)]
    pub options: Options,
    #[serde(default)]
    pub seconds: Vec<u32>,
    pub id: i64,
    pub day: String,
    pub mode: Mode,
    pub cards: Vec<Card>,
    pub results: Vec<Grade>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    Correct,
    Assisted,
    Revealed,
    Skipped,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Stat {
    pub mode: String,
    pub attempts: i64,
    pub correct: i64,
    pub assisted: i64,
    pub skipped: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Gap {
    pub opening: String,
    pub fen: String,
    pub played: String,
    pub count: usize,
    pub losses: usize,
    pub game: i64,
    pub ply: usize,
    pub prepared: Vec<String>,
    pub reason: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Overview {
    pub session: Option<Session>,
    pub today: i64,
    pub goal: usize,
    pub days: i64,
    pub stats: Vec<Stat>,
    pub lessons: Vec<Lesson>,
    pub installed: Vec<Installed>,
    pub gaps: Vec<Gap>,
    pub openings: Vec<crate::YourOpening>,
    pub games: usize,
    pub segments: Vec<SegmentStat>,
    pub motifs: Vec<(String, i64, i64)>,
    pub coverage: usize,
    pub branches: Vec<BranchStat>,
    pub prior: (i64, i64),
    pub backlog: i64,
    pub wins: usize,
    pub draws: usize,
    pub losses: usize,
    pub reviewed: usize,
    pub accuracy: Option<f64>,
    pub blunders: usize,
    pub daily: Vec<(String, i64, i64)>,
    pub rating: Option<i32>,
    pub day: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Request {
    pub player: Option<String>,
    pub action: Action,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Read,
    Prepare {
        fen: String,
        uci: String,
        repertoire: i64,
    },
    Start {
        #[serde(default)]
        options: Options,
        mode: Mode,
        goal: usize,
        previous: Option<i64>,
        index: usize,
    },
    Grade {
        #[serde(default)]
        seconds: u32,
        id: i64,
        index: usize,
        grade: Grade,
        answers: Vec<String>,
    },
    Uninstall {
        receipt: i64,
    },
    Import {
        #[serde(default)]
        metadata: [String; 4],
        pack: Pack,
    },
    Save {
        lesson: Lesson,
        previous: Option<Lesson>,
    },
    Remove {
        lesson: Lesson,
    },
}

pub type BranchStat = (String, String, String, i64, i64);

pub type SegmentStat = (String, usize, usize, usize, Option<f64>);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Installed {
    pub id: i64,
    pub metadata: [String; 4],
    pub count: usize,
    pub bytes: usize,
    pub version: u32,
}
