//! Strict allowlist for portable preferences. No paths, endpoints, accounts,
//! provider data, ratings or machine permissions in a profile.
use super::*;
use crate::model::{ReadAs, download, read_file_as};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const STORE: &str = "rbc.preferences.profiles.v1";
type Profiles = BTreeMap<String, Preferences>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Preferences {
    version: u8,
    language: String,
    pub(crate) look: String,
    theme: String,
    pieces: String,
    light: String,
    dark: String,
    coordinates: bool,
    highlight: bool,
    sound: bool,
    sound_theme: String,
    volume: u32,
    animation: u32,
    keys: Keybinds,
}

pub(crate) fn conflict(keys: &Keybinds) -> bool {
    let mut seen = std::collections::HashSet::new();
    KEYBINDS.into_iter().any(|(_, field)| {
        let key = field(&mut keys.clone()).to_lowercase();
        key.trim().is_empty() || key.len() > 32 || key.trim() != key || !seen.insert(key)
    })
}

impl Preferences {
    pub(crate) fn from_settings(s: &api::Settings) -> Self {
        Self {
            version: 1,
            language: s.language.clone(),
            look: s.ui_look.clone(),
            theme: s.theme.clone(),
            pieces: s.pieces.clone(),
            light: s.board_light.clone(),
            dark: s.board_dark.clone(),
            coordinates: s.show_coords,
            highlight: s.animate_last_move,
            sound: s.sound_enabled,
            sound_theme: s.sound_theme.clone(),
            volume: s.sound_volume,
            animation: s.piece_animation_ms,
            keys: serde_json::from_str(&s.keybinds).unwrap_or_default(),
        }
    }
    fn current(s: SettingsState) -> Self {
        Self {
            version: 1,
            language: s.language.get(),
            look: s.ui_look.get(),
            theme: s.settings_theme.get(),
            pieces: s.settings_pieces.get(),
            light: s.settings_light.get(),
            dark: s.settings_dark.get(),
            coordinates: s.settings_coords.get(),
            highlight: s.animate_last_move.get(),
            sound: s.sound_enabled.get(),
            sound_theme: s.sound_theme.get(),
            volume: s.sound_volume.get(),
            animation: s.piece_animation_ms.get(),
            keys: s.keybinds.get(),
        }
    }

    fn valid(&self) -> bool {
        let color = |s: &str| {
            s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|v| v.is_ascii_hexdigit())
        };
        self.version == 1
            && matches!(self.language.as_str(), "en" | "es")
            && crate::look::LOOKS.iter().any(|(k, _)| *k == self.look)
            && matches!(
                self.theme.as_str(),
                "look" | "green" | "brown" | "blue" | "custom"
            )
            && color(&self.light)
            && color(&self.dark)
            && (brick_chess::pieces::PieceSet::ALL
                .iter()
                .any(|p| p.slug() == self.pieces)
                || self.pieces.strip_prefix("custom:").is_some_and(|v| {
                    !v.is_empty()
                        && v.len() <= 32
                        && v.bytes().all(|c| {
                            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-')
                        })
                }))
            && matches!(
                self.sound_theme.as_str(),
                "sfx" | "nes" | "piano" | "futuristic" | "custom"
            )
            && self.volume <= 100
            && self.animation <= 1000
            && !conflict(&self.keys)
    }

    fn show(self, s: SettingsState) {
        s.language.set(self.language);
        s.ui_look.set(self.look);
        s.settings_theme.set(self.theme);
        s.settings_pieces.set(self.pieces);
        s.settings_light.set(self.light);
        s.settings_dark.set(self.dark);
        s.settings_coords.set(self.coordinates);
        s.animate_last_move.set(self.highlight);
        s.sound_enabled.set(self.sound);
        s.sound_theme.set(self.sound_theme);
        s.sound_volume.set(self.volume);
        s.piece_animation_ms.set(self.animation);
        s.keybinds.set(self.keys);
    }
}

pub(super) fn save_bar(ctx: AppState) -> impl IntoView {
    let s = ctx.settings;
    let t = move |k| i18n::t(&s.language.get(), k);
    let dirty = Memo::new(move |_| {
        s.saved_preferences.with(|saved| {
            saved
                .as_ref()
                .is_some_and(|p| *p != Preferences::current(s))
        })
    });
    let persist = crate::handlers::persist_settings(ctx);
    view!{
        <div class="preference-save">
            <span role="status" class="preference-state">{move ||if s.saving_settings.get(){t("prefs.saving")}else if conflict(&s.keybinds.get()){t("prefs.conflict")}else if dirty.get(){t("prefs.unsaved")}else{""}}</span>
            <button class="revert-settings" hidden=move ||!dirty.get() disabled=move ||s.saving_settings.get()
                on:click=move |_|if let Some(saved)=s.saved_preferences.get_untracked(){saved.show(s)}>{move ||t("prefs.revert")}</button>
            <button class="commit-settings" disabled=move ||!s.settings_loaded.get()||conflict(&s.keybinds.get()) on:click=move |_|persist()>{move ||t("common.save")}</button>
        </div>
    }.into_any()
}

pub(super) fn panel(s: SettingsState) -> impl IntoView {
    let profiles = RwSignal::new(crate::store::get_json::<Profiles>(STORE).unwrap_or_default());
    let name = RwSignal::new(String::new());
    let message = RwSignal::new("");
    let preview = RwSignal::new(None::<Preferences>);
    let t = move |k| i18n::t(&s.language.get(), k);
    let change = move |remove: bool| {
        let mut map = profiles.get_untracked();
        let key = name.get_untracked().trim().to_owned();
        if key.is_empty() || key.len() > 96 {
            return;
        }
        if remove {
            map.remove(&key);
        } else {
            let prefs = untrack(|| Preferences::current(s));
            if !prefs.valid() {
                message.set("prefs.invalid");
                return;
            }
            map.insert(key, prefs);
        }
        crate::store::set_json(STORE, &map);
        if crate::store::get_json::<Profiles>(STORE).as_ref() == Some(&map) {
            profiles.set(map);
            message.set("prefs.updated");
        } else {
            message.set("prefs.failed");
        }
    };
    let import = move |event| {
        let field = event_target::<web_sys::HtmlInputElement>(&event);
        let Some(file) = field.files().and_then(|f| f.item(0)) else {
            return;
        };
        field.set_value("");
        preview.set(None);
        message.set("");
        if file.size() > 65536.0 {
            message.set("prefs.invalid");
            return;
        }
        read_file_as(&file, ReadAs::Text, move |text| {
            if let Some(prefs) = text
                .and_then(|s| serde_json::from_str::<Preferences>(&s).ok())
                .filter(Preferences::valid)
            {
                let _ = preview.try_set(Some(prefs));
            } else {
                let _ = message.try_set("prefs.invalid");
            }
        });
    };
    view!{
        <details class="preference-profiles">
            <summary>{move ||t("prefs.profiles")}</summary>
            <p class="muted">{move ||t("prefs.scope")}</p>
            <div class="row-btns">
                <input class="profile-label" maxlength="48" placeholder=move ||t("prefs.name") aria-label=move ||t("prefs.name") prop:value=move ||name.get()
                    on:input=move |e|name.set(event_target_value(&e))/>
                <button class="profile-create" disabled=move ||name.get().trim().is_empty() || profiles.with(|m|m.contains_key(name.get().trim())) || !s.settings_loaded.get()
                    on:click=move |_|change(false)>{move ||t("prefs.create")}</button>
            </div>
            {move ||profiles.get().into_iter().map(|(key,prefs)|{
                let del=key.clone();
                view!{<div class="row-btns profile-item">
                    <strong>{key}</strong>
                    <button class="profile-apply" disabled=move ||!s.settings_loaded.get() on:click=move |_|{
                        if prefs.valid(){prefs.clone().show(s);message.set("prefs.staged");}else{message.set("prefs.invalid");}
                    }>{move ||t("prefs.apply")}</button>
                    <button on:click=move |_|if confirm(t("prefs.remove")){name.set(del.clone());change(true);name.set(String::new());}>{move ||t("common.delete")}</button>
                </div>}
            }).collect_view()}
            <div class="row-btns">
                <button class="profile-download" disabled=move ||!s.settings_loaded.get() on:click=move |_|{
                    let p=untrack(||Preferences::current(s));
                    if p.valid() && let Ok(text)=serde_json::to_string_pretty(&p){download("rbc-settings.json",&text);}else{message.set("prefs.invalid");}
                }>{move ||t("prefs.export")}</button>
                <label>{move ||t("prefs.import")}<input type="file" class="profile-import" accept="application/json,.json" on:change=import/></label>
            </div>
            {move ||preview.get().map(|p|{
                let summary=format!("{} · {} · {} · {}%",p.language,p.look,p.pieces,p.volume);
                view!{<div class="row-btns">{summary}
                    <button class="profile-confirm" disabled=move ||!s.settings_loaded.get() on:click=move |_|{p.clone().show(s);preview.set(None);message.set("prefs.staged");}>{t("prefs.apply")}</button>
                    <button on:click=move |_|preview.set(None)>{t("common.cancel")}</button>
                </div>}
            })}
            <span class="profile-message" role="status">{move ||t(message.get())}</span>
        </details>
    }.into_any()
}

pub(super) fn confirm(text: &str) -> bool {
    web_sys::window()
        .and_then(|w| w.confirm_with_message(text).ok())
        .unwrap_or(false)
}

pub(super) fn reset(s: SettingsState, group: &'static str) -> impl IntoView {
    let t = move |k| i18n::t(&s.language.get(), k);
    type Reset = (&'static str, fn(SettingsState));
    let fields: &'static [Reset] = match group {
        "look" => &[
            ("settings.look", |s| s.ui_look.set("deep".into())),
            ("settings.board_theme", |s| {
                s.settings_theme.set("look".into())
            }),
            ("settings.piece_set", |s| {
                s.settings_pieces.set("cburnett".into())
            }),
            ("settings.light", |s| s.settings_light.set("#eeeed2".into())),
            ("settings.dark", |s| s.settings_dark.set("#769656".into())),
            ("settings.coordinates", |s| s.settings_coords.set(true)),
        ],
        "feel" => &[
            ("settings.animate_last", |s| s.animate_last_move.set(false)),
            ("settings.sounds", |s| s.sound_enabled.set(true)),
            ("settings.sound_theme", |s| s.sound_theme.set("sfx".into())),
            ("settings.volume", |s| s.sound_volume.set(70)),
            ("settings.animation", |s| s.piece_animation_ms.set(0)),
        ],
        _ => &[("settings.language", |s| s.language.set("en".into()))],
    };
    let selected = RwSignal::new(String::new());
    view!{
        <div class="row-btns preference-reset">
            <select aria-label=move ||t("prefs.reset") on:change=move |ev|selected.set(event_target_value(&ev))>
                <option value="">{move ||t(if group=="general"{"settings.language"}else{"prefs.group"})}</option>
                {fields.iter().filter(|_|group!="general").map(|&(key,_)|view!{<option value=key>{move ||t(key)}</option>}).collect_view()}
            </select>
            <button on:click=move |_|{
                let key=selected.get_untracked();
                for &(k,apply) in fields{if key.is_empty()||key==k{apply(s);}}
            }>{move ||t("prefs.reset")}</button>
        </div>
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_cannot_shadow_flip_or_be_blank() {
        let mut keys = Keybinds::default();
        assert!(!conflict(&keys));
        keys.previous = "F".into();
        assert!(conflict(&keys));
        keys.previous = " ".into();
        assert!(conflict(&keys));
    }
}
