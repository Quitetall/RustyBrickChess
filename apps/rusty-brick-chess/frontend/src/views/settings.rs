use std::future::Future;

use crate::api;
use crate::board::Keybinds;
use crate::focus::focus_soon;
use crate::i18n;
use crate::latest::{Latest, Tasks, spawn_detached};
use crate::views::AppState;
use crate::views::SettingsState;
use crate::views::number_input::{on_number_commit, on_number_input};
use leptos::prelude::*;

pub(crate) mod profiles;
mod storage;

/// Where one rebindable key is kept.
type KeyField = fn(&mut Keybinds) -> &mut String;

/// The keys you can rebind, in the order Settings lists them.
const KEYBINDS: [(&str, KeyField); 5] = [
    ("settings.previous", |k| &mut k.previous),
    ("settings.next", |k| &mut k.next),
    ("settings.start", |k| &mut k.start),
    ("settings.end", |k| &mut k.end),
    ("settings.flip", |k| &mut k.flip),
];

pub fn settings(ctx: AppState) -> impl IntoView {
    let SettingsState {
        animate_last_move,
        custom_sets,
        keybinds,
        language,
        piece_animation_ms,
        piece_set_msg,
        piece_set_name,
        piece_upload_busy,
        puzzle_rating,
        settings_coords,
        settings_dark,
        settings_light,
        settings_pieces,
        settings_status,
        settings_theme,
        sound_enabled,
        sound_msg,
        sound_theme,
        sound_volume,
        ui_look,
        ..
    } = ctx.settings;
    let tasks = Tasks::new();
    let persist_settings = crate::handlers::persist_settings(ctx);
    let upload_piece_set = crate::handlers::upload_piece_set(ctx);
    let upload_sound = crate::handlers::upload_sound(ctx);
    let SettingsState {
        settings_model,
        vision,
        vision_busy,
        vision_msg,
        ..
    } = ctx.settings;
    let download_vision = crate::handlers::download_vision(ctx);
    // --- providers ------------------------------------------------------
    // A provider row names where an endpoint is and which secret it needs. The
    // secret is never typed here: `key_ref` is the *name* of an environment
    // variable or a keyring entry, and the page reports whether that name
    // resolves without ever showing its value.
    let providers = RwSignal::new(Vec::<api::Provider>::new());
    let provider_status = RwSignal::new(String::new());
    // Provider tests running; a second test must not clear the first's "testing…".
    let provider_busy = RwSignal::new(0_u32);
    let new_provider_label = RwSignal::new(String::new());
    let new_provider_url = RwSignal::new(String::new());
    let new_provider_key = RwSignal::new(String::new());
    let local_endpoints = RwSignal::new(Vec::<api::LocalEndpoint>::new());
    // The one row being edited, its fields, and the server's answer to a save.
    let editing = RwSignal::new(None::<String>);
    let edit_label = RwSignal::new(String::new());
    let edit_url = RwSignal::new(String::new());
    let edit_key = RwSignal::new(String::new());
    let edit_clear_key = RwSignal::new(false);
    let edit_status = RwSignal::new(String::new());

    // Asked again after every write, so two lists can be on their way at once.
    let providers_load = Latest::new();
    let load_providers = move || {
        let ticket = providers_load.ticket();
        tasks.spawn(async move {
            let result = api::list_providers().await;
            if !ticket.current() {
                return;
            }
            match result {
                Ok(list) => providers.set(list),
                Err(error) => provider_status.set(error),
            }
        });
    };
    load_providers();

    let scan_local = move || {
        provider_status.set(i18n::t(&language.get_untracked(), "settings.scanning").to_string());
        tasks.spawn(async move {
            match api::scan_local_providers().await {
                Ok(found) => {
                    let responding = found.iter().filter(|endpoint| endpoint.responding).count();
                    local_endpoints.set(found);
                    provider_status.set(i18n::tn(
                        &language.get_untracked(),
                        responding,
                        "settings.endpoints_answered_one",
                        "settings.endpoints_answered_many",
                        &[],
                    ));
                }
                Err(error) => provider_status.set(error),
            }
        });
    };

    let start_edit = move |provider: &api::Provider| {
        edit_label.set(provider.label.clone());
        edit_url.set(provider.base_url.clone());
        edit_key.set(provider.key_ref.clone().unwrap_or_default());
        edit_clear_key.set(false);
        edit_status.set(String::new());
        editing.set(Some(provider.id.clone()));
        let id = provider.id.clone();
        focus_soon(move || {
            document()
                .query_selector(&format!("[data-provider='{id}'] .provider-edit-label"))
                .ok()
                .flatten()
        });
    };
    let save_edit = move |id: String| {
        let edit = api::EditProvider {
            label: Some(edit_label.get_untracked()),
            base_url: Some(edit_url.get_untracked()),
            // An emptied field clears the reference, as the checkbox does.
            key_ref: Some(
                (!edit_clear_key.get_untracked())
                    .then(|| edit_key.get_untracked())
                    .filter(|key| !key.trim().is_empty()),
            ),
        };
        // Outlives the view: a write is finished even if the view closes.
        spawn_detached(async move {
            match api::edit_provider(&id, &edit).await {
                Ok(_) => {
                    editing.set(None);
                    provider_status.set(String::new());
                    load_providers();
                    focus_soon(move || {
                        document()
                            .query_selector(&format!("[data-provider='{id}'] .provider-edit"))
                            .ok()
                            .flatten()
                    });
                }
                Err(error) => edit_status.set(error),
            }
        });
    };

    super::layouts::settings(ctx,false,view! {
            <div class="panel-head">
                <h2>{move || i18n::t(&language.get(), "settings.title")}</h2>
                {profiles::save_bar(ctx)}
            </div>
            <div class="settings-form">
                <details open class="settings-card general">
                    <summary><h3>{move || i18n::t(&language.get(), "settings.group_general")}</h3></summary>
                    <label>
                        {move || i18n::t(&language.get(), "settings.language")}
                        <select
                            prop:value=move || language.get()
                            on:change=move |ev| {
                                language.set(event_target_value(&ev));
                                persist_settings();
                            }
                        >
                            {i18n::LANGS
                                .into_iter()
                                .map(|(code, name)| {
                                    view! { <option value=code>{name}</option> }
                                })
                                .collect_view()}
                        </select>
                    </label>
                    {super::layouts::preferences(ctx)}
                    <span class="muted">{move || i18n::tf(&language.get(), "settings.puzzle_rating", &[("rating", puzzle_rating.get().to_string())])}</span>
                    {profiles::reset(ctx.settings,"general")}
                    {profiles::panel(ctx.settings)}
                </details>
                <details open class="settings-card look">
                    <summary><h3>{move || i18n::t(&language.get(), "settings.group_look")}</h3></summary>
                    <div class="settings-row">
                        <label>
                            {move || i18n::t(&language.get(), "settings.look")}
                            <select
                                class="look-picker"
                                prop:value=move || ui_look.get()
                                on:change=move |ev| {
                                    crate::handlers::set_look(ctx, event_target_value(&ev), settings_status)
                                }
                            >
                                {crate::look::LOOKS
                                    .into_iter()
                                    .map(|(look, key)| view! {
                                        <option value=look>{move || i18n::t(&language.get(), key)}</option>
                                    })
                                    .collect_view()}
                            </select>
                        </label>
                    </div>
                    <div class="settings-row">
                        <label>
                            {move || i18n::t(&language.get(), "settings.board_theme")}
                            <select
                                prop:value=move || settings_theme.get()
                                on:change=move |ev| settings_theme.set(event_target_value(&ev))
                            >
                                {crate::look::BOARD_THEMES
                                    .into_iter()
                                    .map(|(theme, key)| view! {
                                        <option value=theme>{move || i18n::t(&language.get(), key)}</option>
                                    })
                                    .collect_view()}
                                <option value="custom">{move || i18n::t(&language.get(), "settings.custom")}</option>
                            </select>
                        </label>
                        <label>
                            {move || i18n::t(&language.get(), "settings.piece_set")}
                            <select
                                prop:value=move || settings_pieces.get()
                                on:change=move |ev| settings_pieces.set(event_target_value(&ev))
                            >
                                {brick_chess::pieces::PieceSet::ALL
                                    .into_iter()
                                    .map(|s| view! { <option value=s.slug()>{s.label()}</option> })
                                    .collect_view()}
                                {move || {
                                    custom_sets
                                        .get()
                                        .into_iter()
                                        .map(|set| {
                                            view! {
                                                <option value=format!("custom:{}", set.name)>
                                                    {format!("{} (custom)", set.name)}
                                                </option>
                                            }
                                        })
                                        .collect_view()
                                }}
                            </select>
                        </label>
                        <label>
                            {move || i18n::t(&language.get(), "settings.light")}
                            <input
                                type="color"
                                prop:value=move || settings_light.get()
                                on:input=move |ev| {
                                    settings_light.set(event_target_value(&ev));
                                    settings_theme.set("custom".into());
                                }
                            />
                        </label>
                        <label>
                            {move || i18n::t(&language.get(), "settings.dark")}
                            <input
                                type="color"
                                prop:value=move || settings_dark.get()
                                on:input=move |ev| {
                                    settings_dark.set(event_target_value(&ev));
                                    settings_theme.set("custom".into());
                                }
                            />
                        </label>
                        <label class="checkline">
                            <input
                                type="checkbox"
                                prop:checked=move || settings_coords.get()
                                on:change=move |ev| settings_coords.set(event_target_checked(&ev))
                            />
                            {move || i18n::t(&language.get(), "settings.coordinates")}
                        </label>
                    </div>
                    <div class="panel-sub">{move || i18n::t(&language.get(), "colors.title")}</div>
                    {board_colors(language)}
                    <div class="panel-sub">{move || i18n::t(&language.get(), "settings.custom_pieces")}</div>
                    <div class="piece-upload">
                        <input
                            type="text"
                            placeholder=move || i18n::t(&language.get(), "settings.piece_set_name")
                            prop:value=move || piece_set_name.get()
                            on:input=move |ev| piece_set_name.set(event_target_value(&ev))
                        />
                        <label class="file-button">
                            {move || i18n::t(&language.get(), "settings.upload_pieces")}
                            <input
                                type="file"
                                multiple
                                accept=".svg,image/svg+xml"
                                on:change=upload_piece_set
                            />
                        </label>
                        <span class="muted">{move || piece_set_msg.get()}</span>
                        <span class="status">
                            {move || if piece_upload_busy.get() { i18n::t(&language.get(), "settings.uploading") } else { "" }}
                        </span>
                    </div>
                    <div class="muted">
                        {move || i18n::t(&language.get(), "settings.piece_files_hint")}
                    </div>
                    {move || {
                        let sets = custom_sets.get();
                        (!sets.is_empty()).then(|| {
                            view! {
                                <div class="custom-sets">
                                    {sets
                                        .into_iter()
                                        .map(|set| {
                                            let name_for_delete = set.name.clone();
                                            view! {
                                                <div class="custom-set">
                                                    <span>{format!("{} · {} pieces", set.name, set.pieces)}</span>
                                                    <button
                                                        class="link"
                                                        on:click=move |_| {
                                                            let name = name_for_delete.clone();
                                                            // Outlives the view: a write is finished even if the view closes.
                                                            spawn_detached(async move {
                                                                match api::delete_piece_set(&name).await {
                                                                    Ok(list) => {
                                                                        custom_sets.set(list);
                                                                        if settings_pieces.get_untracked() == format!("custom:{name}") {
                                                                            settings_pieces.set("cburnett".into());
                                                                            persist_settings();
                                                                        }
                                                                        piece_set_msg.set(i18n::tf(&language.get(), "status.d39", &[("name", name.clone())]));
                                                                    }
                                                                    Err(error) => piece_set_msg.set(error),
                                                                }
                                                            });
                                                        }
                                                    >
                                                        {move || i18n::t(&language.get(), "common.delete")}
                                                    </button>
                                                </div>
                                            }
                                        })
                                        .collect_view()}
                                </div>
                            }
                        })
                    }}
                    {profiles::reset(ctx.settings,"look")}
                </details>
                <details open class="settings-card feel">
                    <summary><h3>{move || i18n::t(&language.get(), "settings.group_feel")}</h3></summary>
                    <label class="checkline">
                        <input
                            type="checkbox"
                            prop:checked=move || animate_last_move.get()
                            on:change=move |ev| animate_last_move.set(event_target_checked(&ev))
                        />
                        {move || i18n::t(&language.get(), "settings.animate_last")}
                    </label>
                    <div class="settings-row">
                        <label class="checkline">
                            <input
                                type="checkbox"
                                prop:checked=move || sound_enabled.get()
                                on:change=move |ev| sound_enabled.set(event_target_checked(&ev))
                            />
                            {move || i18n::t(&language.get(), "settings.sounds")}
                        </label>
                        <label>
                            {move || i18n::t(&language.get(), "settings.sound_theme")}
                            <select
                                prop:value=move || sound_theme.get()
                                on:change=move |ev| sound_theme.set(event_target_value(&ev))
                            >
                                <option value="sfx">"SFX"</option>
                                <option value="piano">"Piano"</option>
                                <option value="nes">"NES"</option>
                                <option value="futuristic">{move || i18n::t(&language.get(), "settings.sound_futuristic")}</option>
                                <option value="custom">{move || i18n::t(&language.get(), "settings.custom")}</option>
                            </select>
                        </label>
                        <label>
                            {move || i18n::t(&language.get(), "settings.volume")}
                            <input
                                type="range"
                                min="0"
                                max="100"
                                prop:value=move || sound_volume.get().to_string()
                                on:input=move |ev| sound_volume.set(event_target_value(&ev).parse().unwrap_or(70))
                            />
                        </label>
                        <label>
                            {move || i18n::t(&language.get(), "settings.animation")}
                            <select
                                class="animation-speed"
                                prop:value=move || crate::look::animation_preset(piece_animation_ms.get()).to_string()
                                on:change=move |ev| piece_animation_ms.set(event_target_value(&ev).parse().unwrap_or(0))
                            >
                                {crate::look::ANIMATION_SPEEDS.iter().map(|(ms, key)| view! {
                                    <option value=ms.to_string()>{move || i18n::t(&language.get(), key)}</option>
                                }).collect_view()}
                            </select>
                        </label>
                    </div>
                    <label class="checkline">
                        {move || i18n::t(&language.get(), "settings.custom_sound_hint")}
                        <input
                            type="file"
                            accept=".ogg,.mp3,.wav,audio/*"
                            on:change=upload_sound
                        />
                    </label>
                    <div class="muted">{move || sound_msg.get()}</div>
                    {profiles::reset(ctx.settings,"feel")}
                </details>
                <details open class="settings-card access">
                    <summary><h3>{move || i18n::t(&language.get(), "settings.group_access")}</h3></summary>
                    <label class="checkline text-mode-toggle">
                        <input
                            type="checkbox"
                            prop:checked=move || crate::views::text_mode::on().get()
                            on:change=move |ev| crate::views::text_mode::set(event_target_checked(&ev))
                        />
                        {move || i18n::t(&language.get(), "text.setting")}
                    </label>
                    <div class="panel-sub">{move || i18n::t(&language.get(), "settings.keybinds")}</div>
                    <div class="keybinds">
                        {KEYBINDS
                            .into_iter()
                            .map(|(label, field)| view! {
                                <label>
                                    {move || i18n::t(&language.get(), label)}
                                    <input
                                        type="text"
                                        prop:value=move || field(&mut keybinds.get()).clone()
                                        on:change=move |ev| {
                                            let v = event_target_value(&ev);
                                            keybinds.update(|k| *field(k) = v);
                                        }
                                    />
                                    <button class="reset-key" on:click=move |_|keybinds.update(|k|*field(k)=field(&mut Keybinds::default()).clone())>{move ||i18n::t(&language.get(),"prefs.reset")}</button>
                                </label>
                            })
                            .collect_view()}
                    </div>
                    <div class="muted">
                        {move || i18n::t(&language.get(), "settings.keybind_hint")}
                    </div>
                    <div class="row-btns">
                        <button on:click=move |_| persist_settings()>{move || i18n::t(&language.get(), "common.save")}</button>
                        <button on:click=move |_| {
                            keybinds.set(Keybinds::default());
                        }>{move || i18n::t(&language.get(), "settings.reset_keybinds")}</button>
                        <span class="status">{move || settings_status.get()}</span>
                    </div>
                </details>
                {storage::panel(ctx,tasks)}
                {engine_card(ctx)}
            </div>

                <details open class="settings-providers">
                    <summary><h3>{move || i18n::t(&language.get(), "settings.providers")}</h3></summary>
                    <div class="row-btns">
                        <label><input type="checkbox" class="coach-enabled" prop:checked=move ||ctx.show_coach()
                            on:change=move |ev|{
                                let enabled=event_target_checked(&ev);
                                ctx.assistant.visible.set(Some(enabled));
                                crate::store::set_json("rbc.coach.visible",&enabled);
                                if !enabled && ctx.assistant.drawer.get_untracked()=="chats"{ctx.assistant.drawer.set("");}
                            }/>{move ||i18n::t(&language.get(),"coach.visible")}</label>
                        {super::layouts::link(ctx,crate::model::Tab::Assistant,"nav.assistant")}
                    </div>
                    <div class="muted">
                        {move || i18n::t(&language.get(), "settings.providers_hint")}
                    </div>
                    <div class="muted">
                        {move || i18n::t(&language.get(), "settings.knightlm_hint")}
                    </div>
            <details class="optional-models">
                <summary>{move || i18n::t(&language.get(), "coach.models")}</summary>
            <label>
                {move || i18n::t(&language.get(), "settings.model_url")}
                <input
                    type="text"
                    placeholder="http://127.0.0.1:8000/v1/chat"
                    prop:value=move || settings_model.get()
                    on:input=move |ev| settings_model.set(event_target_value(&ev))
                />
            </label>
            <div class="panel-sub vision-settings">{move || i18n::t(&language.get(), "settings.vision_model")}</div>
            {move || {
                vision
                    .get()
                    .map(|v| {
                        let size = v.size as f64 / 1_048_576.0;
                        view! {
                            <div class="engine-body">
                                <div class="muted">
                                    {format!("{} · {} · {:.0} MB", v.name, v.license, size)}
                                </div>
                                <div class="muted">{v.sha256.clone()}</div>
                                <div class="row-btns">
                                    <button
                                        on:click=download_vision
                                        disabled=move || vision_busy.get()
                                    >
                                        {move || {
                                            if vision.get().map(|v| v.installed).unwrap_or(false) {
                                                i18n::t(&language.get(), "settings.redownload_model")
                                            } else {
                                                i18n::t(&language.get(), "settings.download_model")
                                            }
                                        }}
                                    </button>
                                    <span class="status">
                                        {move || {
                                            if vision.get().map(|v| v.installed).unwrap_or(false) {
                                                i18n::t(&language.get(), "settings.installed")
                                            } else {
                                                i18n::t(&language.get(), "settings.not_installed")
                                            }
                                        }}
                                    </span>
                                </div>
                                <div class="muted">{move || vision_msg.get()}</div>
                            </div>
                        }
                    })
            }}
            <button class="save-models" on:click=move |_|persist_settings()>{move ||i18n::t(&language.get(),"common.save")}</button>
            </details>
                    <ul class="provider-list">
                        {move || providers.get().into_iter().map(|provider| {
                            let language_now = language.get_untracked();
                            let id_remove = provider.id.clone();
                            let id_test = provider.id.clone();
                            let id_models = provider.id.clone();
                            let id_save = provider.id.clone();
                            let editing_this = editing.get().as_deref() == Some(provider.id.as_str());
                            let for_edit = provider.clone();
                            let key_state = key_state(&language_now, &provider);
                            let model_count = provider.models.len();
                            view! {
                                <li class="provider-row" data-provider=provider.id.clone()>
                                    <div class="provider-head">
                                        <strong>{provider.label.clone()}</strong>
                                        <span class="muted">{provider.base_url.clone()}</span>
                                    </div>
                                    <div class="provider-meta">
                                        <span class="provider-key muted">{key_state}</span>
                                        <span class="provider-models muted">{i18n::tn(&language_now, model_count, "settings.models_one", "settings.models_many", &[])}</span>
                                    </div>
                                    <div class="row-btns">
                                        <button class="provider-test" on:click=move |_| {
                                            let id = id_test.clone();
                                            provider_busy.update(|n| *n += 1);
                                            // Outlives the view: a write is finished even if the view closes.
                                            spawn_detached(async move {
                                                match api::test_provider(&id).await {
                                                    Ok(test) => provider_status.set(match test.error {
                                                        None => i18n::tf(&language.get_untracked(), "settings.provider_ok", &[
                                                            ("models", test.models.to_string()),
                                                            ("ms", test.latency_ms.to_string()),
                                                        ]),
                                                        // A typed error: a stable code and a sentence.
                                                        Some(error) => i18n::tf(&language.get_untracked(), "settings.provider_failed", &[
                                                            ("code", error.code),
                                                            ("message", error.message),
                                                        ]),
                                                    }),
                                                    Err(error) => provider_status.set(error),
                                                }
                                                provider_busy.update(|n| *n = n.saturating_sub(1));
                                            });
                                        }>{move || i18n::t(&language.get(), "settings.test")}</button>
                                        <button class="provider-refresh" on:click=move |_| {
                                            let id = id_models.clone();
                                            provider_write(async move { api::refresh_provider_models(&id).await }, provider_status, load_providers);
                                        }>{move || i18n::t(&language.get(), "settings.fetch_models")}</button>
                                        <button class="provider-delete" on:click=move |_| {
                                            let id = id_remove.clone();
                                            provider_write(async move { api::delete_provider(&id).await }, provider_status, load_providers);
                                        }>{move || i18n::t(&language.get(), "common.delete")}</button>
                                        <button class="provider-edit" aria-expanded=editing_this.to_string() on:click=move |_| {
                                            if editing.get_untracked().as_deref() == Some(for_edit.id.as_str()) {
                                                editing.set(None);
                                            } else {
                                                start_edit(&for_edit);
                                            }
                                        }>{move || i18n::t(&language.get(), "settings.edit_provider")}</button>
                                    </div>
                                    {editing_this.then(|| {
                                        let id_save = id_save.clone();
                                        view! {
                                            <div class="provider-edit-form">
                                                <label>
                                                    {move || i18n::t(&language.get(), "settings.provider_label")}
                                                    <input class="provider-edit-label" type="text"
                                                        prop:value=move || edit_label.get()
                                                        on:input=move |ev| edit_label.set(event_target_value(&ev)) />
                                                </label>
                                                <label>
                                                    {move || i18n::t(&language.get(), "settings.base_url")}
                                                    <input class="provider-edit-url" type="text"
                                                        prop:value=move || edit_url.get()
                                                        on:input=move |ev| edit_url.set(event_target_value(&ev)) />
                                                </label>
                                                <label>
                                                    {move || i18n::t(&language.get(), "settings.key_ref")}
                                                    <input class="provider-edit-key" type="text"
                                                        prop:value=move || edit_key.get()
                                                        prop:disabled=move || edit_clear_key.get()
                                                        on:input=move |ev| edit_key.set(event_target_value(&ev)) />
                                                </label>
                                                <label class="checkline">
                                                    <input class="provider-edit-clear" type="checkbox"
                                                        prop:checked=move || edit_clear_key.get()
                                                        on:change=move |ev| edit_clear_key.set(event_target_checked(&ev)) />
                                                    {move || i18n::t(&language.get(), "settings.clear_key")}
                                                </label>
                                                <div class="row-btns">
                                                    <button class="provider-edit-save" on:click=move |_| save_edit(id_save.clone())>
                                                        {move || i18n::t(&language.get(), "common.save")}
                                                    </button>
                                                    <button class="provider-edit-cancel" on:click=move |_| editing.set(None)>
                                                        {move || i18n::t(&language.get(), "common.cancel")}
                                                    </button>
                                                </div>
                                                {crate::views::feedback::status("status provider-edit-status",edit_status)}
                                            </div>
                                        }
                                    })}
                                    <div class="provider-model-list muted">
                                        {provider.models.iter().map(|model| {
                                            let caps = format!(
                                                "{}{}{}",
                                                model.knightlm_contract.map(|v| format!(" KnightLM v{v}")).unwrap_or_default(),
                                                if model.vision { " vision" } else { "" },
                                                model.context.map(|c| format!(" {c} ctx")).unwrap_or_default(),
                                            );
                                            view! { <span class="model-chip">{format!("{}{}", model.id, caps)}</span> }
                                        }).collect_view()}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <div class="provider-add">
                        <input
                            class="provider-label"
                            placeholder=move || i18n::t(&language.get(), "settings.provider_label")
                            prop:value=move || new_provider_label.get()
                            on:input=move |ev| new_provider_label.set(event_target_value(&ev))
                        />
                        <input
                            class="provider-url"
                            placeholder="http://127.0.0.1:11434/v1"
                            prop:value=move || new_provider_url.get()
                            on:input=move |ev| new_provider_url.set(event_target_value(&ev))
                        />
                        <input
                            class="provider-key-ref"
                            placeholder=move || i18n::t(&language.get(), "settings.key_ref")
                            prop:value=move || new_provider_key.get()
                            on:input=move |ev| new_provider_key.set(event_target_value(&ev))
                        />
                        <button class="provider-add-btn" on:click=move |_| {
                            let label = new_provider_label.get_untracked();
                            let url = new_provider_url.get_untracked();
                            let key = new_provider_key.get_untracked();
                            let key = if key.trim().is_empty() { None } else { Some(key) };
                            let add = async move {
                                api::add_provider(&label, &url, key.as_deref()).await?;
                                new_provider_label.set(String::new());
                                new_provider_url.set(String::new());
                                new_provider_key.set(String::new());
                                Ok(())
                            };
                            provider_write(add, provider_status, load_providers);
                        }>{move || i18n::t(&language.get(), "settings.add_provider")}</button>
                        <button class="provider-preset-lamu" on:click=move |_| {
                            provider_write(api::add_provider_preset("lamu"), provider_status, load_providers);
                        }>{move || i18n::t(&language.get(), "settings.add_lamu")}</button>
                        <button class="provider-preset-knightlm" on:click=move |_| {
                            provider_write(api::add_provider_preset("knightlm"), provider_status, load_providers);
                        }>{move || i18n::t(&language.get(), "settings.add_knightlm")}</button>
                        <button class="provider-scan" on:click=move |_| scan_local()>
                            {move || i18n::t(&language.get(), "settings.scan_local")}
                        </button>
                    </div>
                    <ul class="local-endpoints">
                        {move || local_endpoints.get().into_iter().map(|endpoint| {
                            let class = if endpoint.responding { "local-endpoint found" } else { "local-endpoint" };
                            let label = endpoint.label.clone();
                            let url = endpoint.base_url.clone();
                            let add_label = endpoint.label.clone();
                            let add_url = endpoint.base_url.clone();
                            view! {
                                <li class=class>
                                    <span>{format!("{label} · {url}")}</span>
                                    {endpoint.responding.then(|| view! {
                                        <button class="local-add" on:click=move |_| {
                                            let label = add_label.clone();
                                            let url = add_url.clone();
                                            provider_write(async move { api::add_provider(&label, &url, None).await }, provider_status, load_providers);
                                        }>{move || i18n::t(&language.get(), "settings.add_provider")}</button>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <div class="status">{move || provider_status.get()}</div>
                    <div class="status">{move || if provider_busy.get() > 0 { i18n::t(&language.get(), "settings.testing") } else { "" }}</div>
                </details>
                {super::home::profile_panel(ctx,tasks)}
                {mcp_settings(language, tasks)}
    })
    .into_any()
}

/// The scopes MCP may be allowed to take without asking, in the order Settings
/// lists them, with the label of each.
const MCP_SCOPES: [(&str, &str); 3] = [
    ("board-write", "settings.mcp_scope_board"),
    ("study-content", "settings.mcp_scope_study"),
    ("destructive", "settings.mcp_scope_destructive"),
];

/// What a provider row says about its key. The server names the key's source
/// in English words; they are translated here.
fn key_state(language: &str, provider: &api::Provider) -> String {
    if provider.key_ref.is_none() {
        return i18n::t(language, "settings.no_key").to_string();
    }
    if !provider.key_resolves {
        let key = match provider.key_source.as_str() {
            "unusable" => "settings.key_unusable",
            _ => "settings.key_unresolved",
        };
        return i18n::t(language, key).to_string();
    }
    let source = match provider.key_source.as_str() {
        "Env" => "settings.key_from_env",
        "Keyring" => "settings.key_from_keyring",
        _ => return i18n::t(language, "settings.key_ok_plain").to_string(),
    };
    i18n::tf(
        language,
        "settings.key_ok",
        &[("source", i18n::t(language, source).to_string())],
    )
}

/// How an agent connects over MCP, the token it needs, and what it may do
/// without asking. Takes the page's `tasks`: it is drawn inside the page.
mod mcp;
use mcp::mcp_settings;
pub(crate) fn open_providers(ctx: AppState) {
    open_section(ctx, ".settings-providers");
}

pub(crate) fn open_section(ctx: AppState, selector: &'static str) {
    if ctx.shell.tab.get_untracked() != crate::model::Tab::Settings {
        crate::handlers::switch_tab(ctx)(crate::model::Tab::Settings);
    }
    request_animation_frame(move || {
        if let Ok(Some(list)) = document().query_selector(&format!(".preferences {selector}")) {
            // Deep links can point at a control nested in multiple disclosures.
            let mut ancestor = Some(list.clone());
            while let Some(node) = ancestor {
                if node.tag_name() == "DETAILS" {
                    let _ = node.set_attribute("open", "");
                }
                ancestor = node.parent_element();
            }
            if let Ok(Some(summary)) = list.query_selector("summary") {
                use wasm_bindgen::JsCast;
                if let Some(el) = summary.dyn_ref::<web_sys::HtmlElement>() {
                    let _ = el.focus();
                }
            }
            if selector == ".vision-settings" {
                use wasm_bindgen::JsCast;
                let _ = list.set_attribute("tabindex", "-1");
                if let Some(el) = list.dyn_ref::<web_sys::HtmlElement>() {
                    let _ = el.focus();
                }
            }
            list.scroll_into_view();
        }
    });
}
mod engines;
pub(crate) use engines::engine_card;
/// The engine row the dialog shows after row `removed` goes: the same engine,
/// one row up if it was below, or none if it was the one removed.
fn dialog_after_removal(open: Option<usize>, removed: usize) -> Option<usize> {
    match open {
        Some(row) if row == removed => None,
        Some(row) if row > removed => Some(row - 1),
        other => other,
    }
}

/// A change to the provider list: afterwards the list is fetched again and the
/// status cleared, or the status says why it failed.
fn provider_write<T: 'static>(
    write: impl Future<Output = Result<T, String>> + 'static,
    provider_status: RwSignal<String>,
    load_providers: impl Fn() + 'static,
) {
    // Outlives the view: a write is finished even if the view closes.
    spawn_detached(async move {
        match write.await {
            Ok(_) => {
                provider_status.set(String::new());
                load_providers();
            }
            Err(error) => {
                load_providers();
                provider_status.set(error);
            }
        }
    });
}

/// Highlight and arrow colours, each over the look's own until you change it.
mod colors;
use colors::board_colors;
#[cfg(test)]
mod tests {
    use super::{dialog_after_removal, key_state};
    use crate::api::Provider;

    fn provider(key_ref: Option<&str>, key_resolves: bool, key_source: &str) -> Provider {
        Provider {
            id: "p".into(),
            label: "P".into(),
            kind: "openai".into(),
            base_url: "http://127.0.0.1:1".into(),
            key_ref: key_ref.map(str::to_owned),
            key_resolves,
            key_source: key_source.into(),
            models: Vec::new(),
            created: 0,
            updated: 0,
        }
    }

    #[test]
    fn a_key_state_is_told_in_the_chosen_language() {
        let cases = [
            (provider(None, false, "no reference"), "sin clave"),
            (
                provider(Some("K"), false, "unresolved"),
                "clave no encontrada",
            ),
            (
                provider(Some("K"), false, "unusable"),
                "referencia de clave no utilizable",
            ),
            (provider(Some("K"), true, "Env"), "clave correcta (entorno)"),
            (
                provider(Some("K"), true, "Keyring"),
                "clave correcta (llavero)",
            ),
        ];
        for (provider, spanish) in cases {
            assert_eq!(key_state("es", &provider), spanish);
        }
        assert_eq!(
            key_state("en", &provider(Some("K"), true, "Env")),
            "key ok (environment)"
        );
    }

    #[test]
    fn the_engine_dialog_stays_on_its_engine_when_a_row_goes() {
        assert_eq!(
            dialog_after_removal(Some(2), 0),
            Some(1),
            "a row above: follow it up"
        );
        assert_eq!(
            dialog_after_removal(Some(2), 3),
            Some(2),
            "a row below: unchanged"
        );
        assert_eq!(
            dialog_after_removal(Some(2), 2),
            None,
            "its own engine: closed"
        );
        assert_eq!(dialog_after_removal(None, 0), None);
    }
}
