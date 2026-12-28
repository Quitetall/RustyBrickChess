use super::*;
pub(super) fn mcp_settings(language: RwSignal<String>, tasks: Tasks) -> impl IntoView {
    let config = RwSignal::new(None::<api::McpConfig>);
    let status = RwSignal::new(String::new());
    let show_token = RwSignal::new(false);
    // A scope write in flight, and a change it has not sent yet.
    let saving = StoredValue::new(false);
    let pending = StoredValue::new(false);
    let tr = move |key: &'static str| i18n::t(&language.get(), key);
    let load = move || {
        tasks.spawn(async move {
            match api::mcp_config().await {
                // A reply older than a scope write would undo the boxes; the
                // write reloads when it is done.
                Ok(_) if saving.get_value() => {}
                Ok(loaded) => config.set(Some(loaded)),
                Err(error) => status.set(error),
            }
        });
    };
    load();
    let rotate = move |_| {
        // Outlives the view: a write is finished even if the view closes.
        spawn_detached(async move {
            match api::rotate_mcp_token().await {
                Ok(token) => {
                    config.update(|config| {
                        if let Some(config) = config {
                            config.token = token;
                        }
                    });
                    status.set(
                        i18n::t(&language.get_untracked(), "settings.mcp_rotated").to_string(),
                    );
                }
                Err(error) => status.set(error),
            }
        });
    };
    // The boxes change at once and one write is in flight at a time, always
    // sending the boxes as they stand: a second tick before the first write
    // returns must not undo the first, and replies cannot land out of order.
    let set_scope = move |scope: &'static str, on: bool| {
        let Some(scope) = api::PermissionScope::parse(scope) else {
            return;
        };
        let mut loaded = false;
        config.update(|config| {
            if let Some(config) = config {
                config.auto_approve.retain(|granted| *granted != scope);
                if on {
                    config.auto_approve.push(scope);
                }
                loaded = true;
            }
        });
        // Not loaded yet: there is no stored list to change.
        if !loaded {
            return;
        }
        pending.set_value(true);
        if saving.get_value() {
            return;
        }
        saving.set_value(true);
        spawn_detached(async move {
            while pending.get_value() {
                pending.set_value(false);
                let scopes = config.with_untracked(|config| {
                    config.as_ref().map_or_else(Vec::new, |config| {
                        config
                            .auto_approve
                            .iter()
                            .map(|s| s.as_str().to_owned())
                            .collect()
                    })
                });
                match api::set_mcp_scopes(scopes).await {
                    Ok(_) => status
                        .set(i18n::t(&language.get_untracked(), "settings.mcp_saved").to_string()),
                    // The server names what it refused; the reload shows what is stored.
                    Err(error) => status.set(error),
                }
            }
            saving.set_value(false);
            load();
        });
    };
    let granted = move |scope: &str| {
        config.with(|config| {
            config
                .as_ref()
                .is_some_and(|config| config.auto_approve.iter().any(|s| s.as_str() == scope))
        })
    };
    view! {
        <details open class="settings-mcp">
            <summary><h3>{move || tr("settings.mcp")}</h3></summary>
            <div class="muted">{move || tr("settings.mcp_hint")}</div>
            <label>
                {move || tr("settings.mcp_http")}
                <input class="mcp-http" type="text" readonly
                    prop:value=move || config.with(|c| c.as_ref().map(|c| c.http.clone()).unwrap_or_default()) />
            </label>
            {move || match config.with(|c| c.as_ref().map(|c| c.stdio.clone())) {
                None => ().into_any(),
                Some(Some(command)) => view! {
                    <label>
                        {move || tr("settings.mcp_stdio")}
                        <input class="mcp-stdio" type="text" readonly prop:value=command />
                    </label>
                }.into_any(),
                Some(None) => view! {
                    <div class="muted mcp-desktop">{move || tr("settings.mcp_desktop")}</div>
                }.into_any(),
            }}
            <label>
                {move || tr("settings.mcp_token")}
                <span class="row-btns">
                    <input class="mcp-token" readonly
                        type=move || if show_token.get() { "text" } else { "password" }
                        prop:value=move || config.with(|c| c.as_ref().map(|c| c.token.clone()).unwrap_or_default()) />
                    <button class="mcp-token-show" aria-pressed=move || show_token.get().to_string()
                        on:click=move |_| show_token.update(|shown| *shown = !*shown)>
                        {move || if show_token.get() { tr("settings.mcp_hide") } else { tr("settings.mcp_show") }}
                    </button>
                    <button class="mcp-rotate" on:click=rotate>{move || tr("settings.mcp_rotate")}</button>
                </span>
            </label>
            <fieldset class="mcp-scopes">
                <legend>{move || tr("settings.mcp_scopes")}</legend>
                {MCP_SCOPES
                    .into_iter()
                    .map(|(scope, label)| view! {
                        <label class="checkline">
                            <input class="mcp-scope" type="checkbox" data-scope=scope
                                prop:checked=move || granted(scope)
                                on:change=move |ev| set_scope(scope, event_target_checked(&ev)) />
                            {move || tr(label)}
                        </label>
                    })
                    .collect_view()}
            </fieldset>
            {crate::views::feedback::status("status mcp-status",status)}
        </details>
    }
}
