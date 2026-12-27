//! Exercises share the same board/feedback frame. Validation, clocks and
//! scheduling belong to their respective chess rules and data sources.
use crate::model::PracticeMode;
use leptos::prelude::*;

const LAYOUTS: &str = "rbc.trainer.layouts";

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
    index: impl IntoView,
    stage: impl IntoView,
    feedback: impl IntoView,
) -> impl IntoView {
    let language = ctx.settings.language;
    let t = move |key| move || crate::i18n::t(&language.get(), key);
    let prefs = RwSignal::new(
        crate::store::get_json::<std::collections::BTreeMap<String, String>>(LAYOUTS)
            .unwrap_or_default(),
    );
    let layout = move || {
        kind().map(|exercise| {
            prefs
                .with(|m| m.get(exercise.key()).cloned())
                .filter(|v| matches!(v.as_str(), "standard" | "workspace" | "focus"))
                .unwrap_or_else(|| {
                    if matches!(
                        exercise,
                        Exercise::Chapter | Exercise::Recall | Exercise::Guess
                    ) {
                        "workspace"
                    } else {
                        "standard"
                    }
                    .to_owned()
                })
        })
    };
    let split = super::layouts::Split::new("rbc.trainer.split");
    let tools = RwSignal::new(false);
    let set_layout = move |value: String| {
        if let Some(exercise) = kind() {
            prefs.update(|m| {
                m.insert(exercise.key().to_owned(), value);
                crate::store::set_json(LAYOUTS, m);
            });
        }
    };
    let chapter = panel == "practice-side";
    let controls = view! {
        <div class="exercise-controls" hidden=move ||kind().is_none() role="group" aria-label=t("trainer.layout")>
            <select class="trainer-layout" aria-label=t("trainer.layout") on:change=move |ev|set_layout(event_target_value(&ev))>
            { [("standard","trainer.standard"),("workspace","trainer.workspace"),("focus","trainer.focus")].into_iter().map(|(value,key)|view!{
                <option value=value prop:selected=move ||layout().as_deref()==Some(value)>{t(key)}</option>
            }).collect_view()}
            </select>
            {(!chapter).then(||view!{
                <button class="exercise-tools" aria-label=t("trainer.tools") title=t("trainer.tools") aria-pressed=move ||tools.get().to_string() on:click=move |_|tools.update(|v|*v = !*v)>{super::icons::icon("settings")}</button>
            })}
        </div>
    };
    view! {
        <div class="trainer-frame" data-trainer=layout style=move ||split.style() class:tools-open=move ||tools.get()>
        {(!chapter).then(||view!{
            <aside class="exercise-index" aria-label=t("trainer.source")>{index}</aside>
            {split.grip(0,t("trainer.source"))}
            {split.grip(1,t("trainer.layout"))}
        })}
        {super::layouts::board(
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
            {controls}
            {feedback}
        },
    )}
    </div>}
}

pub fn practice_board(
    ctx: super::AppState,
    mode: RwSignal<PracticeMode>,
    index: impl IntoView,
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
        index,
        stage,
        feedback,
    )
}
