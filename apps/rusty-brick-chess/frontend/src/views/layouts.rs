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
        (".storage-settings", "storage.title"),
        (".engine", "settings.engines"),
        (".settings-providers", "settings.providers"),
        (".home-profile", "home.profile_settings"),
        (".settings-mcp", "settings.mcp"),
    ];
    let language = ctx.settings.language;
    let term = RwSignal::new(String::new());
    let find = move || {
        let q = term.get().trim().to_lowercase();
        sections
            .into_iter()
            .filter(move |(selector, key)| {
                !q.is_empty()
                    && (i18n::t(&language.get(), key).to_lowercase().contains(&q)
                        || document()
                            .query_selector(&format!(".preferences {selector}"))
                            .ok()
                            .flatten()
                            .and_then(|el| el.text_content())
                            .is_some_and(|text| text.to_lowercase().contains(&q)))
            })
            .collect::<Vec<_>>()
    };
    let jump = move |target| {
        term.set(String::new());
        super::settings::open_section(ctx, target);
    };
    view! {
        <section class="panel preferences" data-layout="settings">
            <div class="section-links" role="group" aria-label=move || i18n::t(&language.get(),"nav.settings")>
                {(!engines).then(||view!{
                    <input class="settings-find" type="search" aria-label=move ||i18n::t(&language.get(),"settings.find")
                        placeholder=move ||i18n::t(&language.get(),"settings.find") prop:value=move ||term.get()
                        on:input=move |ev|term.set(event_target_value(&ev))
                        on:keydown=move |ev|if ev.key()=="Enter" && let Some((target,_))=find().first(){jump(*target)} />
                })}
                <select class="settings-jump" aria-label=move ||i18n::t(&language.get(),"settings.jump") on:change=move |ev|{
                    let field=event_target::<web_sys::HtmlSelectElement>(&ev);
                    if let Some((target,_))=sections.into_iter().find(|(id,_)|*id==field.value()){jump(target);}
                    field.set_value("");
                }>
                    <option value="">{move ||i18n::t(&language.get(),"settings.jump")}</option>
                    {sections.into_iter().map(|(target,label)|view!{<option value=target>{move ||i18n::t(&language.get(),label)}</option>}).collect_view()}
                </select>
                {engines.then(|| link(ctx,Tab::Settings,"nav.settings"))}
                {move || (!term.get().trim().is_empty()).then(||{
                    let matches=find();
                    view!{<div class="settings-hits" role="status">
                        {matches.is_empty().then(||i18n::t(&language.get(),"settings.none"))}
                        {matches.into_iter().map(|(target,key)|view!{<button type="button" on:click=move |_|jump(target)>{i18n::t(&language.get(),key)}</button>}).collect_view()}
                    </div>}
                })}
            </div>
            {(!engines).then(||view!{
                <div class="preferences-actions">
                    {[(true,"settings.expand"),(false,"settings.collapse")].into_iter().map(|(open,key)|view!{
                        <button type="button" class="link" on:click=move |_| {
                            for (selector,_) in sections {
                                if let Ok(Some(group))=document().query_selector(&format!(".preferences {selector}")) {
                                    if open {let _=group.set_attribute("open","");} else {let _=group.remove_attribute("open");}
                                }
                            }
                        }>{move ||i18n::t(&ctx.settings.language.get(),key)}</button>
                    }).collect_view()}
                </div>
            })}
            {body}
        </section>
    }
}

use crate::{model::tab_name, store};
use std::collections::BTreeMap;

const MODES: [&str; 4] = ["auto", "expanded", "compact", "hidden"];
const MODE: &str = "rbc.sidebar.mode";
const OVERRIDES: &str = "rbc.sidebar.screens";

#[derive(Clone, Copy)]
pub struct Navigation {
    mode: RwSignal<String>,
    overrides: RwSignal<BTreeMap<String, String>>,
    pub focus: RwSignal<bool>,
    shortcut: RwSignal<String>,
}
impl Navigation {
    pub(super) fn new() -> Self {
        Self {
            mode: RwSignal::new(
                store::get(MODE)
                    .filter(|s| MODES.contains(&s.as_str()))
                    .unwrap_or_else(|| "auto".into()),
            ),
            overrides: RwSignal::new(store::get_json(OVERRIDES).unwrap_or_default()),
            focus: RwSignal::new(false),
            shortcut: RwSignal::new(
                store::get("rbc.sidebar.key").unwrap_or_else(|| "b".to_owned()),
            ),
        }
    }
    fn scope(ctx: AppState) -> &'static str {
        match ctx.shell.tab.get() {
            Tab::Play if ctx.shell.play_match_id.with(Option::is_some) => "match",
            Tab::Practice
                if ctx.practice.practice_mode.get() == crate::model::PracticeMode::Engine =>
            {
                "competition"
            }
            Tab::Openings if ctx.openings.rep_card.with(Option::is_some) => "recall",
            Tab::Analysis
                if ctx
                    .analysis
                    .detailed_workspaces
                    .with(|set| set.contains(&ctx.shell.active_ws.get())) =>
            {
                "detailed"
            }
            tab => tab_name(tab),
        }
    }
    pub fn state(self, ctx: AppState) -> String {
        if self.focus.get() {
            return "hidden".into();
        }
        let mode = self.mode.get();
        if mode != "auto" {
            return mode;
        }
        let scope = Self::scope(ctx);
        self.overrides
            .with(|map| {
                map.get(scope)
                    .filter(|s| MODES[1..].contains(&s.as_str()))
                    .cloned()
            })
            .unwrap_or_else(|| {
                match scope {
                    "match" | "analysis" | "detailed" | "review" | "practice" | "study"
                    | "openings" | "puzzles" | "assistant" | "compare" | "recall" => "compact",
                    _ => "expanded",
                }
                .to_owned()
            })
    }
    fn set(self, mode: String) {
        store::set(MODE, &mode);
        self.mode.set(mode);
        self.focus.set(false);
    }
    pub fn toggle(self, ctx: AppState) {
        let next = if self.state(ctx) == "expanded" {
            "compact"
        } else {
            "expanded"
        };
        self.focus.set(false);
        if self.mode.get_untracked() == "auto" {
            self.overrides.update(|map| {
                map.insert(Self::scope(ctx).into(), next.into());
                store::set_json(OVERRIDES, map);
            });
        } else {
            self.set(next.into())
        }
    }
    pub fn shortcut(self, key: &str) -> bool {
        self.shortcut
            .with_untracked(|s| key.eq_ignore_ascii_case(s))
    }
}
pub fn preferences(ctx: AppState) -> impl IntoView {
    let nav = ctx.nav;
    let t = move |key: &'static str| move || i18n::t(&ctx.settings.language.get(), key);
    view! {
        <label>{t("rail.label")}
            <select class="rail-mode" prop:value=move ||nav.mode.get() on:change=move |ev|{
                nav.overrides.set(BTreeMap::new());
                store::remove(OVERRIDES);
                nav.set(event_target_value(&ev));
            }>
                {MODES.into_iter().zip(["rail.auto","rail.expanded","rail.compact","rail.hidden"]).map(|(mode,key)|view!{
                    <option value=mode>{t(key)}</option>
                }).collect_view()}
            </select>
        </label>
        <label>{t("rail.shortcut")}
            <select class="rail-key" prop:value=move ||nav.shortcut.get() on:change=move |ev|{
                let key=event_target_value(&ev);
                store::set("rbc.sidebar.key",&key);
                nav.shortcut.set(key);
            }>
                {["b","j","y"].into_iter().map(|key|view!{<option value=key>{format!("Ctrl + {}",key.to_uppercase())}</option>}).collect_view()}
                <option value="off">{t("rail.off")}</option>
            </select>
        </label>
        <button class="rail-reset" on:click=move |_|{nav.overrides.set(BTreeMap::new());store::remove(OVERRIDES);nav.set("auto".into());nav.shortcut.set("b".into());store::remove("rbc.sidebar.key")}>{t("rail.reset")}</button>
    }
}

/// Both separators share the same bounds for pointer and keyboard input.
/// Only save the completed gesture, never every intermediate pointer event.
#[derive(Clone, Copy)]
pub struct Split {
    pub left: RwSignal<bool>,
    pub right: RwSignal<bool>,
    widths: RwSignal<[i32; 2]>,
    key: &'static str,
}
impl Split {
    pub fn new(key: &'static str) -> Self {
        let [left, right] = store::get_json(key).unwrap_or([258i32, 360i32]);
        Self {
            left: RwSignal::new(true),
            right: RwSignal::new(true),
            widths: RwSignal::new([left.clamp(210, 420), right.clamp(270, 540)]),
            key,
        }
    }
    pub fn style(self) -> String {
        let [a, b] = self.widths.get();
        format!("--left-size:{a}px;--right-size:{b}px")
    }
    pub fn grip(
        self,
        index: usize,
        label: impl Fn() -> &'static str + Copy + Send + 'static,
    ) -> impl IntoView {
        let start = StoredValue::new(None::<(i32, i32)>);
        let (lo, hi, sign) = if index == 0 {
            (210, 420, 1)
        } else {
            (270, 540, -1)
        };
        let resize = move |v: i32| self.widths.update(|w| w[index] = v.clamp(lo, hi));
        let save = move || store::set_json(self.key, &self.widths.get_untracked());
        view! {
            <div class="split-grip" data-grip=index role="separator" tabindex="0" aria-orientation="vertical"
                aria-label=label title=label aria-valuemin=lo aria-valuemax=hi aria-valuenow=move ||self.widths.get()[index]
                on:pointerdown=move |e|{
                    use wasm_bindgen::JsCast;
                    if let Some(el)=e.current_target().and_then(|v|v.dyn_into::<web_sys::Element>().ok()){
                        let _=el.set_pointer_capture(e.pointer_id());
                        start.set_value(Some((e.client_x(),self.widths.get_untracked()[index])));
                    }
                }
                on:pointermove=move |e|if let Some((x,w))=start.get_value(){resize(w+sign*(e.client_x()-x))}
                on:lostpointercapture=move |_|{start.set_value(None);save()}
                on:keydown=move |e|{
                    let delta=match e.key().as_str(){"ArrowLeft"=>-12,"ArrowRight"=>12,_=>return};
                    e.prevent_default();
                    resize(self.widths.get_untracked()[index]+sign*delta);
                    save();
                }
                on:dblclick=move |_|{resize([258,360][index]);save()}
            ></div>
        }
    }
}
