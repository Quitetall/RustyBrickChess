//! Exercises share the same board/feedback frame. Validation, clocks and
//! scheduling belong to their respective chess rules and data sources.
use crate::model::PracticeMode;
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Exercise {
    Puzzle,
    Mistake,
    Recall,
    Guess,
    Spar,
    Chapter,
}

impl Exercise {
    pub fn key(self) -> &'static str {
        match self {
            Self::Puzzle => "puzzle",
            Self::Mistake => "mistake",
            Self::Recall => "recall",
            Self::Guess => "guess",
            Self::Spar => "spar",
            Self::Chapter => "chapter",
        }
    }
}

pub fn session(
    kind: impl Fn() -> Option<Exercise> + Send + 'static,
    panel: &'static str,
    stage: impl IntoView,
    feedback: impl IntoView,
) -> impl IntoView {
    super::layouts::board(
        "board-pane",
        panel,
        view! {<div class="exercise-stage" data-exercise=move || kind().map(Exercise::key)>{stage}</div>},
        feedback,
    )
}

pub fn practice_board(
    mode: RwSignal<PracticeMode>,
    stage: impl IntoView,
    feedback: impl IntoView,
) -> impl IntoView {
    // The engine experiment shares the sizing rules, but has no player objective.
    session(
        move || match mode.get() {
            PracticeMode::Guess => Some(Exercise::Guess),
            PracticeMode::Spar => Some(Exercise::Spar),
            PracticeMode::Engine => None,
        },
        "engine-pane",
        stage,
        feedback,
    )
}
