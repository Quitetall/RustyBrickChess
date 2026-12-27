//! Your own chess, for Home.

use super::*;

use rbc_wire::YouQuery;
pub use rbc_wire::{You, YourGame, YourMistake};

pub async fn you(player: &str) -> Result<You, String> {
    let query = YouQuery {
        player: Some(player.to_owned()).filter(|player| !player.is_empty()),
    };
    get_with("/api/you", &query).json().await
}

pub async fn record_exercise(attempt: &rbc_wire::ExerciseAttempt) -> Result<(), String> {
    post("/api/exercises/attempt", attempt)
        .on_game()
        .await
        .map(|_| ())
}
