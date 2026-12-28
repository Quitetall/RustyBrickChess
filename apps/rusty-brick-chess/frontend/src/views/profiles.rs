//! One selector vocabulary for UCI engines, independent of model providers.
use super::AppState;
use crate::{api, handlers, i18n};
use leptos::prelude::*;
use rbc_wire::{EngineEntry, EngineProfile};
use std::collections::BTreeMap;

pub fn choices(entries: &[EngineEntry]) -> Vec<(String, String)> {
    // Keep legacy indices stable for old engine-match selections.
    entries
        .iter()
        .map(|e| {
            (
                e.path.clone(),
                e.active()
                    .map_or_else(|| e.name.clone(), |p| format!("{} · {}", e.name, p.name)),
            )
        })
        .chain(profiles(entries))
        .collect()
}

pub fn profiles(entries: &[EngineEntry]) -> Vec<(String, String)> {
    entries
        .iter()
        .flat_map(|e| {
            e.profiles
                .iter()
                .map(|p| (p.key(), format!("{} · {}", e.name, p.name)))
        })
        .collect()
}

pub fn picker(ctx: AppState, selected: RwSignal<String>) -> impl IntoView {
    profile_field(ctx, selected, "uci.profile")
}

/// Persist only explicit choices from the manager. Workspace overrides stay temporary.
pub(super) fn defaults(ctx: AppState) -> impl IntoView {
    let settings = ctx.settings;
    view! {<div class="engine-defaults">
    {[(settings.play_profile,"nav.play","rbc.engine.play"),(settings.analysis_profile,"nav.analysis","rbc.engine.analysis"),(settings.spar_profile,"nav.train","rbc.engine.train")].into_iter().map(|(signal,label,key)|view!{
    <div on:change=move |_|crate::store::set(key,&signal.get_untracked())>{profile_field(ctx,signal,label)}</div>
    }).collect_view()}
    </div>}
}
fn profile_field(ctx: AppState, selected: RwSignal<String>, label: &'static str) -> impl IntoView {
    let language = ctx.settings.language;
    let entries = ctx.settings.engines;
    view! {
        <label class="profile-picker" hidden=move ||entries.with(|v|v.iter().all(|e|e.profiles.is_empty()))>
            {move ||i18n::t(&language.get(),label)}
            <select disabled=move ||ctx.shell.tab.get()==crate::model::Tab::Analysis && ctx.analysis.thinking.get() prop:value=move ||selected.get() on:change=move |ev|selected.set(event_target_value(&ev))>
                <option value="">{move ||i18n::t(&language.get(),"play.default_engine")}</option>
                {move ||profiles(&entries.get()).into_iter().map(|(key,name)|view!{
                    <option value=key.clone() selected=selected.get()==key>{name}</option>
                }).collect_view()}
            </select>
        </label>
    }
}

pub fn search(ctx: AppState, variant: &str, choice: &str, lines: u32) -> (api::Engines, u32, u32) {
    let depth = ctx.settings.settings_depth.get_untracked();
    let default = (api::Engines::Default, depth, lines);
    if !matches!(variant, "" | "standard" | "chess" | "chess960") {
        return default;
    }
    let path = ctx.settings.settings_engine.get_untracked();
    ctx.settings.engines.with_untracked(|entries| {
        let profile = if choice.is_empty() {
            entries
                .iter()
                .find(|e| e.path == path)
                .and_then(EngineEntry::active)
        } else {
            entries
                .iter()
                .flat_map(|e| &e.profiles)
                .find(|p| p.key() == choice)
        };
        let request = if choice.is_empty() {
            api::Engines::Default
        } else {
            api::Engines::Named(choice.into())
        };
        match profile {
            Some(p) => (
                request,
                p.depth,
                if lines == 1 {
                    1
                } else {
                    p.options
                        .get("MultiPV")
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(lines)
                },
            ),
            None => (request, depth, lines),
        }
    })
}

pub async fn analyze(
    play: bool,
    refresh: bool,
    ctx: AppState,
    fen: &str,
    variant: &str,
    choice: &str,
) -> Result<api::EngineLine, String> {
    let (engines, depth, lines) = search(ctx, variant, choice, 1);
    api::engine_post::<api::AnalyzeReply>(
        &api::AnalyzeBody {
            fen: fen.into(),
            variant: Some(variant.into()),
            depth: Some(depth),
            lines: Some(lines),
            engines,
        },
        play,
        refresh,
    )
    .await?
    .lines()?
    .into_iter()
    .next()
    .ok_or_else(|| i18n::t(&ctx.settings.language.get_untracked(), "api.no_line").into())
}

pub(super) fn draft(entry: &EngineEntry, depth: u32) -> EngineProfile {
    let mut options: BTreeMap<_, _> = entry
        .options
        .iter()
        .filter(|(k, v)| {
            matches!(
                k.as_str(),
                "Hash"
                    | "Threads"
                    | "MultiPV"
                    | "Skill Level"
                    | "SyzygyPath"
                    | "UCI_Elo"
                    | "UCI_LimitStrength"
            ) && !v.is_empty()
                && !(matches!(k.as_str(), "Hash" | "Threads") && v.as_str() == "0")
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    options
        .entry("MultiPV".into())
        .or_insert_with(|| "1".into());
    EngineProfile {
        id: String::new(),
        name: String::new(),
        depth,
        options,
    }
}

pub fn editor(ctx: AppState, index: usize, entry: &EngineEntry) -> impl IntoView + use<> {
    let settings = ctx.settings;
    let entries = settings.engines;
    let persist = handlers::persist_settings(ctx);
    let t = move |key| move || i18n::t(&settings.language.get(), key);
    let data = settings.profile_draft;

    let error = RwSignal::new("");
    let rows = entry.profiles.clone();
    let active = entry.active_profile.clone();
    let activate = move |id: Option<String>| {
        settings.analysis_profile.set(String::new());
        entries.update(|list| {
            if let Some(e) = list.get_mut(index) {
                e.active_profile = id;
                settings.settings_engine.set(e.path.clone());
            }
        });
        persist();
    };
    let save = move |_| {
        let mut profile = data.get_untracked();
        profile.name = profile.name.trim().to_owned();
        if profile.id.is_empty() {
            profile.id = format!(
                "p{}-{}",
                js_sys::Date::now() as u64,
                (js_sys::Math::random() * u32::MAX as f64) as u32
            );
        }
        if !profile.valid() {
            error.set("uci.invalid");
            return;
        }
        let mut updated = entries.get_untracked();
        let Some(e) = updated.get_mut(index) else {
            return;
        };
        if e.profiles
            .iter()
            .any(|p| p.id != profile.id && p.name.to_lowercase() == profile.name.to_lowercase())
        {
            error.set("uci.duplicate");
            return;
        }
        if let Some(old) = e.profiles.iter_mut().find(|p| p.id == profile.id) {
            *old = profile;
        } else {
            e.profiles.push(profile);
        }
        if !rbc_wire::valid_registry(&updated) {
            error.set("uci.invalid");
            return;
        }
        data.set(draft(
            &updated[index],
            settings.settings_depth.get_untracked(),
        ));
        error.set("");
        entries.set(updated);
        persist();
    };
    let option = move |key: &'static str, label: &'static str, min: i32, max: i32| {
        let input = move |ev| {
            let v = event_target_value(&ev);
            data.update(|d| {
                if v.trim().is_empty() {
                    d.options.remove(key);
                } else {
                    d.options.insert(key.into(), v.trim().into());
                }
            });
        };
        view! {<label>{t(label)}
            <input data-profile-option=key type=if max==0{"text"}else{"number"} min=min max=max
                prop:value=move ||data.with(|d|d.options.get(key).cloned().unwrap_or_default()) on:input=input/>
        </label>}
    };
    let selected = entry.active_profile.is_none();
    view! {
        <section class="uci-profiles">
            <div class="panel-head"><h3>{t("uci.profiles")}</h3>
                <button class="use-base" disabled=selected on:click=move |_|activate(None)>{t("uci.base")}</button>
            </div>
            {rows.into_iter().map(|p|{
                let id=p.id.clone();let key=p.key();let attr=key.clone();let analysis_key=key.clone();let enabled=active.as_ref()==Some(&id);
                let edit=p.clone();let copy=p.clone();
                let name=p.name.clone();
                view!{<div class="profile-row" data-profile=attr>
                    <span><strong>{name}</strong><small>{move ||i18n::tf(&settings.language.get(),"analysis.depth",&[("n",p.depth.to_string())])}
                    " · "{"MultiPV"}" "{p.options.get("MultiPV").cloned().unwrap_or_else(||"1".into())}</small></span>
                    <button class="profile-use" aria-pressed=enabled.to_string() on:click=move |_|activate(Some(id.clone()))>{t(if enabled{"common.active"}else{"common.use"})}</button>
                    <button class="profile-analyze" on:click=move |_|{
                        settings.analysis_profile.set(analysis_key.clone());
                        settings.engine_dialog.set(None);
                        handlers::switch_tab(ctx)(crate::model::Tab::Analysis);
                        ctx.analysis.detailed_workspaces.update(|set|{set.insert(ctx.shell.active_ws.get_untracked());});
                    }>{t("analysis.analyze")}</button>
                    <button class="profile-edit" on:click=move |_|{data.set(edit.clone());error.set("");}>{t("uci.edit")}</button>
                    <button class="profile-copy" on:click=move |_|{let mut d=copy.clone();d.id.clear();d.name.clear();data.set(d);error.set("");}>{t("uci.copy")}</button>
                    <button class="profile-delete" disabled=move ||ctx.practice.match_running.get() on:click=move |_|{
                        entries.update(|v|if let Some(e)=v.get_mut(index){
                            e.profiles.retain(|p|p.key()!=key);
                            if enabled{e.active_profile=None;}
                        });
                        if data.with_untracked(|d|d.key()==key) && let Some(e)=entries.with_untracked(|v|v.get(index).cloned()){
                            data.set(draft(&e,settings.settings_depth.get_untracked()));
                        }
                        clear_selection(ctx,&key);
                        persist();
                    }>{t("common.delete")}</button>
                </div>}
            }).collect_view()}
            <p class="muted">{t("uci.hint")}</p>
            <div class="profile-form">
                <label>{t("uci.name")}<input class="profile-name" maxlength="120" prop:value=move ||data.with(|d|d.name.clone()) on:input=move |ev|data.update(|d|d.name=event_target_value(&ev))/></label>
                <label>{t("settings.depth")}<input class="profile-depth" type="number" min="1" max="30" prop:value=move ||data.with(|d|if d.depth==0{String::new()}else{d.depth.to_string()}) on:change=move |ev|data.update(|d|d.depth=event_target_value(&ev).parse().unwrap_or(0))/></label>
                {option("Threads","settings.threads_label",1,256)}
                {option("Hash","settings.hash_mb",1,65536)}
                {option("MultiPV","settings.multipv",1,8)}
                {option("Skill Level","settings.skill_level",0,20)}
                {option("UCI_Elo","uci.elo",1,10000)}
                {option("SyzygyPath","settings.syzygy_path",0,0)}
            </div>
            <label class="checkline"><input type="checkbox" class="profile-limit" prop:checked=move ||data.with(|d|d.options.get("UCI_LimitStrength").is_some_and(|s|s=="true"))
                on:change=move |ev|data.update(|d|{d.options.insert("UCI_LimitStrength".into(),event_target_checked(&ev).to_string());})/>{t("uci.limit")}</label>
            <div class="row-btns"><button class="primary profile-save" on:click=save>{move ||t(if data.with(|d|d.id.is_empty()){"uci.add"}else{"uci.save"})()}</button>
            <button class="profile-reset" on:click=move |_|{
                if let Some(e)=entries.with_untracked(|es|es.get(index).cloned()){data.set(draft(&e,settings.settings_depth.get_untracked()));error.set("");}
            }>{t("uci.reset")}</button></div>
            <span role="status" class="profile-error">{move ||(!error.get().is_empty()).then(||t(error.get())())}</span>
        </section>
    }
}

pub fn clear_selection(ctx: AppState, key: &str) {
    for selected in [
        ctx.settings.analysis_profile,
        ctx.settings.spar_profile,
        ctx.settings.play_profile,
        ctx.dock.console_path,
        ctx.practice.match_white,
        ctx.practice.match_black,
    ] {
        if selected.get_untracked() == key {
            selected.set(String::new());
        }
    }
}
