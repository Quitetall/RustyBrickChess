//! Reusable screen frames. Content is built by the caller, under its own
//! reactive owner. This keeps board lifetimes independent of inspector updates.
use super::AppState;
use crate::{handlers, i18n, model::Tab};
use leptos::prelude::*;

pub fn hub(class: &'static str, heading: impl IntoView, body: impl IntoView) -> impl IntoView {
    view! { <section class=class data-layout="hub">{heading}{body}</section> }
}

/// Size and scroll behavior are shared. Only the slots and their content vary.
pub fn board(
    stage_class: &'static str,
    panel_class: &'static str,
    stage: impl IntoView,
    panel: impl IntoView,
) -> impl IntoView {
    let board_label =
        (panel_class == "engine-pane assistant-chat").then_some("assistant-board-heading");
    let panel_label = match panel_class {
        "play-panel" => Some("play-heading"),
        "engine-pane assistant-chat" => Some("assistant-chat-heading"),
        _ => None,
    };
    view! {
        <div class=stage_class data-slot="board" role=board_label.map(|_| "region") aria-labelledby=board_label>{stage}</div>
        <aside class=panel_class data-slot="inspector" aria-labelledby=panel_label>{panel}</aside>
    }
}

pub fn advanced(stage: impl IntoView, panel: impl IntoView, dock: impl IntoView) -> impl IntoView {
    view! { {board("board-pane","engine-pane",stage,panel)}{dock} }
}

pub fn browser(class: &'static str, body: impl IntoView) -> impl IntoView {
    view! { <section class=class data-layout="browser">{body}</section> }
}

pub fn link(ctx: AppState, tab: Tab, label: &'static str) -> impl IntoView {
    view! {
        <button type="button" class="screen-link" data-screen-link=crate::model::tab_name(tab)
            on:click=move |_| handlers::switch_tab(ctx)(tab)>
            {move || i18n::t(&ctx.settings.language.get(),label)}
        </button>
    }
}

pub fn settings(ctx: AppState, engines: bool, body: impl IntoView) -> impl IntoView {
    let sections = [
        (".settings-card.general", "settings.group_general"),
        (".look", "settings.group_look"),
        (".feel", "settings.group_feel"),
        (".access", "settings.group_access"),
        (".engine", "settings.engines"),
        (".settings-providers", "settings.providers"),
        (".home-profile", "home.profile_settings"),
        (".settings-mcp", "settings.mcp"),
    ];
    view! {
        <section class="panel preferences" data-layout="settings">
            <div class="section-links" role="group" aria-label=move || i18n::t(&ctx.settings.language.get(),"nav.settings")>
                {sections.into_iter().map(|(target,label)| view!{
                    <button type="button" data-preference=target
                        on:click=move |_| super::settings::open_section(ctx,target)>
                        {move || i18n::t(&ctx.settings.language.get(),label)}
                    </button>
                }).collect_view()}
                {engines.then(|| link(ctx,Tab::Settings,"nav.settings"))}
            </div>
            {body}
        </section>
    }
}
