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
    ctx: super::AppState,
    kind: impl Fn() -> Option<Exercise> + Copy + Send + 'static,
    panel: &'static str,
    stage: impl IntoView,
    feedback: impl IntoView,
) -> impl IntoView {
    super::layouts::board(
        "board-pane",
        panel,
        view! {<div class="exercise-stage" data-exercise=move || kind().map(Exercise::key)>{stage}</div>},
        view! {
            <div class="trainer-header" hidden=move ||kind().is_none()>
                <button type="button" class="trainer-back" on:click=move |_|crate::handlers::switch_tab(ctx)(crate::model::Tab::Train)>
                    {super::icons::icon("prev")}{move ||crate::i18n::t(&ctx.settings.language.get(),"nav.train")}
                </button>
                <span>{move ||{
                    let key=match kind(){
                        Some(Exercise::Puzzle)=>"nav.puzzles",
                        Some(Exercise::Mistake)=>"train.mine",
                        Some(Exercise::Recall)=>"train.due",
                        Some(Exercise::Guess)=>"practice.guess",
                        Some(Exercise::Spar)=>"practice.spar",
                        Some(Exercise::Chapter)=>"nav.study",
                        None=>return "",
                    };
                    crate::i18n::t(&ctx.settings.language.get(),key)
                }}</span>
            </div>
            {feedback}
        },
    )
}

pub fn practice_board(
    ctx: super::AppState,
    mode: RwSignal<PracticeMode>,
    stage: impl IntoView,
    feedback: impl IntoView,
) -> impl IntoView {
    // The engine experiment shares the sizing rules, but has no player objective.
    session(
        ctx,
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
