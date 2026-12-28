//! Shared native controls. Keep value and action ownership in each screen.
use leptos::prelude::*;

pub(super) fn search(
    class: &'static str,
    label: impl Fn() -> &'static str + Copy + Send + Sync + 'static,
    value: RwSignal<String>,
    changed: impl Fn() + 'static,
    submit: impl Fn() + 'static,
) -> impl IntoView {
    view! {
        <input class=class type="search" aria-label=label placeholder=label
            prop:value=move ||value.get()
            on:input=move |ev| {value.set(event_target_value(&ev));changed();}
            on:keydown=move |ev| if ev.key()=="Enter" && !ev.is_composing(){submit();}/>
    }
}

pub(super) fn progress(
    language: RwSignal<String>,
    total: impl Fn() -> usize + Send + Sync + 'static,
    step: RwSignal<usize>,
) -> impl IntoView {
    view! {<progress class="exercise-progress" aria-label=move ||crate::i18n::t(&language.get(),"trainer.progress")
    max=move ||total().max(1) value=move ||step.get()></progress>}
}

pub(crate) fn focus_toggle(
    class: &'static str,
    label: impl Fn() -> &'static str + Copy + Send + Sync + 'static,
    focus: RwSignal<bool>,
) -> impl IntoView {
    view! {<button type="button" class=class title=label aria-label=label aria-pressed=move ||focus.get().to_string()
    on:click=move |_|focus.update(|on|*on= !*on)>{super::icons::icon("focus")}</button>}
}
