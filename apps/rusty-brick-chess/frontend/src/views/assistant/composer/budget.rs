use super::*;
/// What the conversation has spent, and the ceiling a person can set on it.
pub(super) fn budget(chat: Chat) -> impl IntoView {
    let Chat {
        language, error, ..
    } = chat;
    let ceiling_text = RwSignal::new(String::new());
    // The field follows the conversation on screen and its stored ceiling, not
    // every refresh of what it spent, which would wipe a ceiling being typed.
    let stored = Memo::new(move |_| {
        (
            chat.selected.get(),
            chat.open_session().and_then(|session| session.token_budget),
        )
    });
    Effect::new(move |_| {
        let (_, ceiling) = stored.get();
        ceiling_text.set(ceiling.map(|tokens| tokens.to_string()).unwrap_or_default());
    });
    let save = move |tokens: Option<i64>| {
        let Some(id) = chat.selected.get_untracked() else {
            return;
        };
        // Outlives the view: a write is finished even if the view closes.
        spawn_detached(async move {
            match ai_api::set_ai_budget(&id, tokens).await {
                Ok(session) => {
                    let _ = error.try_set(String::new());
                    chat.update_session(session);
                }
                Err(failure) => {
                    let _ = error.try_set(failure);
                }
            }
        });
    };
    let set_ceiling = move || match ceiling_text.get_untracked().trim().parse::<i64>() {
        Ok(tokens) if tokens > 0 => save(Some(tokens)),
        _ => error.set(i18n::t(&language.get_untracked(), "assistant.ceiling_invalid").to_owned()),
    };
    view! {
        {move || chat.open_session().map(|session| {
            let used = session.tokens_used.to_string();
            let shown = match session.token_budget {
                Some(ceiling) => i18n::tf(
                    &language.get(),
                    "assistant.tokens_of",
                    &[("used", used), ("ceiling", ceiling.to_string())],
                ),
                None => i18n::tf(&language.get(), "assistant.tokens_used", &[("used", used)]),
            };
            let capped = session.token_budget.is_some();
            view! {
                <div class="composer-budget" style="display:flex;gap:.4rem;align-items:center;flex-wrap:wrap;">
                    <span class="muted token-used">{shown}</span>
                    <label class="token-ceiling">
                        {move || i18n::t(&language.get(), "assistant.ceiling")}
                        <input
                            class="ceiling-input"
                            type="number"
                            min="1"
                            step="1"
                            prop:value=move || ceiling_text.get()
                            on:input=move |ev| ceiling_text.set(event_target_value(&ev))
                        />
                    </label>
                    <button
                        class="ceiling-set"
                        on:click=move |_| set_ceiling()
                    >
                        {move || i18n::t(&language.get(), "assistant.ceiling_set")}
                    </button>
                    <button class="ceiling-clear" disabled=!capped on:click=move |_| save(None)>
                        {move || i18n::t(&language.get(), "assistant.ceiling_clear")}
                    </button>
                </div>
            }
        })}
    }
}
