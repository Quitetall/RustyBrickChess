use super::*;

/// Share defaults between Settings and the dedicated UCI engine manager.
pub(crate) fn engine_card(ctx: AppState) -> impl IntoView {
    let manager = ctx.shell.tab.get_untracked() == crate::model::Tab::Engines;
    let SettingsState {
        engine_dialog,
        engine_test,
        engine_test_busy,
        engine_test_load,
        engines,
        language,
        new_engine_name,
        new_engine_path,
        settings_depth,
        settings_engine,
        settings_hash,
        settings_status,
        settings_syzygy,
        settings_threads,
        settings_variant_engine,
        ..
    } = ctx.settings;
    let engine_dialog_ref = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        if manager && engine_dialog.get().is_some() {
            focus_soon(move || {
                engine_dialog_ref
                    .try_get_untracked()
                    .flatten()?
                    .query_selector("input")
                    .ok()
                    .flatten()
            });
        }
    });
    // The dialog closed, moved to another engine or changed its path: a test in
    // flight answers for nothing now, and must not keep the next test waiting
    // behind a busy button.
    let end_engine_test = move || {
        engine_test_load.cancel();
        engine_test.set(None);
        engine_test_busy.set(false);
    };
    let close_engine_dialog = move || {
        let index = engine_dialog.get_untracked();
        engine_dialog.set(None);
        end_engine_test();
        if let Some(index) = index {
            focus_soon(move || {
                document()
                    .query_selector(&format!("[data-engine-index='{index}'] button"))
                    .ok()
                    .flatten()
            });
        }
    };
    let add_engine = crate::handlers::add_engine(ctx);

    let persist_settings = crate::handlers::persist_settings(ctx);
    let run_engine_test = crate::handlers::run_engine_test(ctx);
    let set_engine_option = crate::handlers::set_engine_option(ctx);

    view! {
        <details open class="settings-card engine" class:manager=manager>
            <summary><h3>{move || i18n::t(&language.get(), "settings.engines")}</h3></summary>
            {if manager {view!{<div class="engine-registry">
            {crate::views::scheduler::panel(ctx)}{crate::views::profiles::defaults(ctx)}<div class="registry-heading"><strong>{move ||i18n::t(&language.get(),"uci.installed")}</strong>
                <span class="muted">{move ||engines.with(Vec::len)}</span>
            </div>
            <div class="engine-list">
                {move || {
                    engines
                        .get()
                        .into_iter()
                        .enumerate()
                        .map(|(i, e)| {
                            let active = settings_engine.get() == e.path;
                            let profile=e.active().map(|p|p.name.clone());
                            let ids=e.profiles.iter().map(|p|p.key()).collect::<Vec<_>>();
                            let path = e.path.clone();
                            view! {
                                <div class="engine-row" data-engine-index=i>
                                    <span class=if active { "engine-name active" } else { "engine-name" }>
                                        <strong>{e.name}</strong>
                                        {profile.map(|name|view!{<span class="active-profile">{name}</span>})}
                                        <small>{e.path}</small>
                                    </span>
                                    <button
                                        on:click=move |_| {
                                            end_engine_test();
                                            if let Some(entry)=engines.with_untracked(|v|v.get(i).cloned()){
                                                ctx.settings.profile_draft.set(crate::views::profiles::draft(&entry,settings_depth.get_untracked()));
                                            }
                                            engine_dialog.set(Some(i));
                                        }
                                    >
                                        {move || i18n::t(&language.get(), "settings.configure")}
                                    </button>
                                    <button
                                        on:click=move |_| {
                                            ctx.settings.analysis_profile.set(String::new());
                                            settings_engine.set(path.clone());
                                            persist_settings();
                                        }
                                    >
                                        {if active {
                                            i18n::t(&language.get(), "common.active")
                                        } else {
                                            i18n::t(&language.get(), "common.use")
                                        }}
                                    </button>
                                    <button disabled=move ||ctx.practice.match_running.get()
                                        on:click=move |_| {
                                            let old_path=engines.with_untracked(|es|es.get(i).map(|e|e.path.clone()));
                                            let removed = engines
                                                .try_update(|v| (i < v.len()).then(|| v.remove(i)).is_some())
                                                .unwrap_or(false);
                                            // The dialog is keyed by row: follow its engine, or
                                            // close it with the engine it was open on.
                                            if removed {
                                                for id in &ids{crate::views::profiles::clear_selection(ctx,id);}
                                                if let Some(path)=old_path{
                                                    crate::views::profiles::clear_selection(ctx,&path);
                                                    if settings_engine.get_untracked()==path{
                                                        settings_engine.set(engines.with_untracked(|es|es.first().map(|e|e.path.clone()).unwrap_or_default()));
                                                    }
                                                }

                                                let open = engine_dialog.get_untracked();
                                                let after = dialog_after_removal(open, i);
                                                if after != open {
                                                    engine_dialog.set(after);
                                                }
                                                if after.is_none() {
                                                    end_engine_test();
                                                }
                                            }
                                            persist_settings();
                                        }
                                    >
                                        {move || i18n::t(&language.get(), "settings.remove")}
                                    </button>
                                </div>
                            }
                        })
                        .collect_view()
                }}
            </div>
            <div class="row-btns engine-add">
                <input
                    type="text"
                    placeholder={move || i18n::t(&language.get(), "settings.engine_name")}
                    style="max-width:9rem"
                    prop:value=move || new_engine_name.get()
                    on:input=move |ev| new_engine_name.set(event_target_value(&ev))
                />
                <input
                    type="text"
                    placeholder="/path/to/engine"
                    prop:value=move || new_engine_path.get()
                    on:input=move |ev| new_engine_path.set(event_target_value(&ev))
                />
                <button on:click=add_engine>{move || i18n::t(&language.get(), "settings.add_engine")}</button>
            </div>
            <div class="row-btns engine-manager-links">
                <button class="engine-analyze" on:click=move |_|crate::handlers::switch_tab(ctx)(crate::model::Tab::Analysis)>{move ||i18n::t(&language.get(),"nav.analysis")}</button>
                <button class="engine-watch" on:click=move |_| {
                    ctx.shell.custom_setup.set(true);
                    crate::handlers::switch_tab(ctx)(crate::model::Tab::Play);
                }>{move || i18n::t(&language.get(), "settings.custom_game")}</button>
                <button class="engine-match" on:click=move |_| {
                    ctx.practice.practice_mode.set(crate::model::PracticeMode::Engine);
                    crate::handlers::switch_tab(ctx)(crate::model::Tab::Practice);
                }>{move || i18n::t(&language.get(), "practice.match")}</button>
                <button class="manage-models" on:click=move |_| open_providers(ctx)>{move || i18n::t(&language.get(), "settings.manage_models")}</button>
            </div>
            </div>}.into_any()}else{view!{
                <button class="manage-engines" on:click=move |_|crate::handlers::switch_tab(ctx)(crate::model::Tab::Engines)>{move ||i18n::t(&language.get(),"settings.manage")}</button>
            }.into_any()}}
            <div class="panel-sub registry-defaults">{move || i18n::t(&language.get(), "settings.defaults")}</div>
            <label>
                {move || i18n::t(&language.get(), "settings.engine_binary")}
                <input
                    type="text"
                    placeholder="/path/to/stockfish"
                    prop:value=move || settings_engine.get()
                    on:input=move |ev| settings_engine.set(event_target_value(&ev))
                />
            </label>
            {move || settings_engine.get().trim().is_empty().then(|| view! {
                <p class="muted engine-missing" role="status">
                    {i18n::t(&language.get(), "settings.no_engine")}
                </p>
            })}
            <label>
                {move || i18n::t(&language.get(), "settings.depth")}
                <input
                    type="number"
                    min="1"
                    max="30"
                    prop:value=move || settings_depth.get().to_string()
                    on:input=on_number_input(settings_depth)
                    on:change=on_number_commit(settings_depth, 1, 30)
                />
            </label>
            <div class="settings-row">
                <label>
                    {move || i18n::t(&language.get(), "settings.threads")}
                    <input
                        type="number"
                        min="0"
                        max="256"
                        prop:value=move || settings_threads.get().to_string()
                        on:input=on_number_input(settings_threads)
                        on:change=on_number_commit(settings_threads, 0, 256)
                    />
                </label>
                <label>
                    {move || i18n::t(&language.get(), "settings.hash")}
                    <input
                        type="number"
                        min="0"
                        max="65536"
                        prop:value=move || settings_hash.get().to_string()
                        on:input=on_number_input(settings_hash)
                        on:change=on_number_commit(settings_hash, 0, 65536)
                    />
                </label>
            </div>
            <label>
                {move || i18n::t(&language.get(), "settings.syzygy")}
                <input
                    type="text"
                    placeholder="/path/to/syzygy"
                    prop:value=move || settings_syzygy.get()
                    on:input=move |ev| settings_syzygy.set(event_target_value(&ev))
                />
            </label>
            {move || {
                if !manager{return None;}
                let index = engine_dialog.get()?;
                let entry = engines.get().get(index).cloned()?;
                let option = |key: &'static str, label: &'static str, numeric: bool| {
                    let stored = entry.options.get(key).cloned().unwrap_or_default();
                    let value = if stored.is_empty() {
                        match key {
                            "MultiPV" => "1".to_owned(),
                            "Hash" | "Threads" => "0".to_owned(),
                            _ => String::new(),
                        }
                    } else {
                        stored
                    };
                    view! {
                        <label>
                            {label}
                            <input
                                type=if numeric { "number" } else { "text" }
                                prop:value=value
                                on:change=move |ev| {
                                    set_engine_option(index, key, event_target_value(&ev))
                                }
                            />
                        </label>
                    }
                };
                let test = engine_test.get();
                Some(view! {
                    <div class="engine-dialog" role="dialog" aria-label=i18n::tf(&language.get_untracked(), "settings.engine_named", &[("name", entry.name.clone())])
                        node_ref=engine_dialog_ref
                        on:keydown=move |event| {
                            if event.key() == "Escape" {
                                event.prevent_default();
                                event.stop_propagation();
                                close_engine_dialog();
                            }
                        }>
                        <div class="panel-head">
                            <h2>{i18n::tf(&language.get_untracked(), "settings.engine_named", &[("name", entry.name.clone())])}</h2>
                            <button on:click=move |_| close_engine_dialog()>{move || i18n::t(&language.get(), "common.close")}</button>
                        </div>
                        <div class="engine-fields">
                            <label>
                                {move || i18n::t(&language.get(), "settings.name")}
                                <input
                                    type="text"
                                    prop:value=entry.name.clone()
                                    on:change=move |ev| {
                                        let value = event_target_value(&ev);
                                        engines.update(|list| {
                                            if let Some(item) = list.get_mut(index) {
                                                item.name = value;
                                            }
                                        });
                                    }
                                />
                            </label>
                            <label>
                                {move || i18n::t(&language.get(), "settings.path")}
                                <input
                                    type="text"
                                    prop:value=entry.path.clone()
                                    on:change=move |ev| {
                                        let value = event_target_value(&ev);
                                        if value.trim().is_empty() || engines.with_untracked(|es|es.iter().enumerate().any(|(i,e)|i!=index && e.path==value.trim())){
                                            event_target::<web_sys::HtmlInputElement>(&ev).set_value(&engines.with_untracked(|es|es[index].path.clone()));
                                            settings_status.set(i18n::t(&language.get_untracked(),"uci.path_error").into());
                                            return;
                                        }
                                        engines.update(|list| {
                                            if let Some(item) = list.get_mut(index) {
                                                if settings_engine.get_untracked()==item.path {settings_engine.set(value.trim().to_owned());}
                                                item.path = value.trim().to_owned();
                                            }
                                        });
                                        // A test of the old path says nothing about the new one.
                                        end_engine_test();
                                    }
                                />
                            </label>
                        </div>
                        <div class="engine-fields">
                            {option("Hash", i18n::t(&language.get(), "settings.hash_mb"), true)}
                            {option("Threads", i18n::t(&language.get(), "settings.threads_label"), true)}
                            {option("MultiPV", i18n::t(&language.get(), "settings.multipv"), true)}
                            {option("Skill Level", i18n::t(&language.get(), "settings.skill_level"), true)}
                            {option("UCI_Elo", "UCI Elo", true)}
                            {option("SyzygyPath", i18n::t(&language.get(), "settings.syzygy_path"), false)}
                        </div>
                        <div class="muted">
                            {move || i18n::t(&language.get(), "settings.engine_options_hint")}
                        </div>
                        <div class="row-btns">
                            <button on:click=run_engine_test disabled=move || engine_test_busy.get()>
                                {move || if engine_test_busy.get() {
                                i18n::t(&language.get(), "settings.testing")
                            } else {
                                i18n::t(&language.get(), "settings.test_engine")
                            }}
                            </button>
                            <button on:click=move |_| persist_settings()>{move || i18n::t(&language.get(), "common.save")}</button>
                            <span class="status">{move || settings_status.get()}</span>
                        </div>

                        {test.map(|info| view! {
                            <div class="engine-test">
                                <div class=if info.ok { "best" } else { "error" }>
                                    {if info.ok {
                                        format!("{} — {}", info.name, info.author)
                                    } else {
                                        i18n::tf(&language.get_untracked(), "settings.engine_failed", &[("error", info.error.unwrap_or_default())])
                                    }}
                                </div>
                                <div class="muted">
                                    <details class="uci-capabilities">
                                    <summary>{i18n::tn(&language.get_untracked(), info.options.len(), "settings.uci_options_one", "settings.uci_options_many", &[])}</summary>
                                    {info.options.into_iter().map(|opt|view!{
                                        <div><strong>{opt.name}</strong>" · "{opt.kind}" "{opt.default}
                                            {opt.min.zip(opt.max).map(|(min,max)|format!(" ({min}–{max})"))}
                                        </div>
                                    }).collect_view()}
                                </details>
                                </div>
                            </div>
                        })}
                        {crate::views::profiles::editor(ctx,index,&entry)}
                    </div>
                })
            }}
            <label>
                {move || i18n::t(&language.get(), "settings.variant_engine")}
                <input
                    type="text"
                    placeholder="/path/to/fairy-stockfish"
                    prop:value=move || settings_variant_engine.get()
                    on:input=move |ev| settings_variant_engine.set(event_target_value(&ev))
                />
            </label>

            <div class="row-btns">
                <button on:click=move |_| persist_settings()>{move || i18n::t(&language.get(), "common.save")}</button>
                <span class="status">{move || settings_status.get()}</span>
            </div>
        </details>
    }
}
