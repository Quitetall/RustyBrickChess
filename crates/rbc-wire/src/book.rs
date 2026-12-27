//! A path belongs to the viewer. The book stores each position just once.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Book {
    pub revision: u64,
    pub roots: Vec<String>,
    pub nodes: BTreeMap<String, Node>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Node {
    pub moves: Vec<Branch>,
    pub note: String,
    pub terminal: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Branch {
    pub uci: String,
    pub san: String,
    pub target: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Edit {
    pub revision: u64,
    pub position: String,
    pub action: Action,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Play(String),
    Promote(String),
    Remove(String),
    Note(String),
}

pub fn split(key: &str) -> (&str, &str) {
    key.split_once('|').unwrap_or(("standard", key))
}

pub fn ours(key: &str, color: &str) -> bool {
    split(key).1.split_whitespace().nth(1) == Some(if color == "black" { "b" } else { "w" })
}
