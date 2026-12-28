//! Keep an empty live region mounted before publishing updates.
use leptos::prelude::*;
pub(super) fn status(class: &'static str, message: RwSignal<String>) -> impl IntoView {
    view! {<div class=class role="status" aria-atomic="true">{move ||message.get()}</div>}
}
pub(super) fn loading(
    language: RwSignal<String>,
    key: &'static str,
    class: &'static str,
) -> impl IntoView {
    view! {<p role="status" class=class>{move ||crate::i18n::t(&language.get(),key)}</p>}
}
