//! Puzzles and attempts.

use super::*;

use rbc_wire::{AttemptsQuery, Imported, PuzzleCsv, PuzzleQuery, PuzzleRated, PuzzleTry};
pub use rbc_wire::{Puzzle, PuzzleAttempt, ThemeCount};

pub async fn next_puzzle(
    rating: Option<i32>,
    theme: Option<&str>,
) -> Result<Option<Puzzle>, String> {
    let query = PuzzleQuery {
        rating,
        theme: theme.filter(|t| !t.is_empty()).map(str::to_owned),
    };
    get_with("/api/puzzles/next", &query).json().await
}

pub async fn puzzle_themes() -> Result<Vec<ThemeCount>, String> {
    get("/api/puzzles/themes").json().await
}

pub async fn puzzle_attempt(puzzle_id: &str, solved: bool) -> Result<(i32, i32), String> {
    let body = PuzzleTry {
        puzzle_id: puzzle_id.into(),
        solved,
    };
    let rated: PuzzleRated = post("/api/puzzles/attempt", &body)
        .on_game()
        .await?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    Ok((rated.rating_before, rated.rating_after))
}

pub async fn import_puzzles(csv: &str) -> Result<usize, String> {
    let done: Imported = post("/api/puzzles/import", &PuzzleCsv { csv: csv.into() })
        .json()
        .await?;
    Ok(done.imported)
}

pub async fn puzzle_attempts(limit: u32) -> Result<Vec<PuzzleAttempt>, String> {
    let query = AttemptsQuery { limit: Some(limit) };
    get_with("/api/puzzles/attempts", &query).json().await
}

pub async fn training_dashboard(
    query: &rbc_wire::repetition::DashboardQuery,
) -> Result<rbc_wire::repetition::Dashboard, String> {
    get_with("/api/training/dashboard", query)
        .on_game()
        .await?
        .json()
        .await
        .map_err(|e| e.to_string())
}

pub async fn daily(
    player: Option<String>,
    action: rbc_wire::plans::Action,
) -> Result<rbc_wire::plans::Overview, String> {
    post(
        "/api/training/plan",
        &rbc_wire::plans::Request { player, action },
    )
    .on_game()
    .await?
    .json()
    .await
    .map_err(|e| e.to_string())
}
pub async fn insights(
    player: Option<String>,
    repertoire: Option<i64>,
    collection: Option<i64>,
) -> Result<rbc_wire::plans::Overview, String> {
    get_with(
        "/api/training/insights",
        &rbc_wire::plans::Filters {
            player,
            repertoire,
            collection,
        },
    )
    .on_game()
    .await?
    .json()
    .await
    .map_err(|e| e.to_string())
}

pub async fn table_files() -> Result<Vec<String>, String> {
    get("/api/tablebase/files").json().await
}
pub async fn endgame(material: &str) -> Result<String, String> {
    get(&format!("/api/training/endgame/{material}"))
        .json()
        .await
}

pub async fn research(q: &rbc_wire::research::Query) -> Result<rbc_wire::research::Report, String> {
    post("/api/research", q)
        .on_game()
        .await?
        .json()
        .await
        .map_err(|e| e.to_string())
}

pub async fn daily_puzzle() -> Result<rbc_wire::plans::Pack, String> {
    post_empty("/api/training/daily-puzzle").json().await
}
