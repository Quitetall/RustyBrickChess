use super::*;
/// The coach: what happened, in a few sentences, and the moves to look at.
pub(super) fn coach(rv: Review) -> impl IntoView {
    let language = rv.ctx.settings.language;
    let tr = move |key: &'static str| move || i18n::t(&language.get(), key);
    view! {
           <details class="panel review-coach" open>
               <summary><h2>{tr("position.summary")}</h2></summary>
               {move || match rv.verdict.get() {
                   Err(error) => view! {
                       <div class="review-failed" role="alert">
                           <p>{tr("review.failed")}" "{error}</p>
                           <div class="row">
                               <button type="button" class="btn primary sm" on:click=move |_| rv.load()>{tr("review.retry")}</button>
                               <button type="button" class="btn sm" on:click=move |_| crate::handlers::switch_tab(rv.ctx)(Tab::Settings)>{tr("review.settings")}</button>
                           </div>
                       </div>
                   }.into_any(),
                   Ok(None) if rv.with_game(Game::plies) == Some(0) => {
                       view! { <p class="muted">{tr("review.empty")}</p> }.into_any()
                   }
                   Ok(None) => view! {
                       <p class="review-wait" role="status">
                           {move || i18n::tf(&language.get(), "review.loading", &[("depth", rv.ctx.settings.settings_depth.get().clamp(1, 20).to_string())])}
                       </p>
                       <div class="review-busy" aria-hidden="true"></div>
    <button class="btn sm stop-search" on:click=move |_|{rv.search.cancel();rv.verdict.set(Err(i18n::t(&language.get_untracked(),"jobs.cancelled").to_owned()));}>{tr("play.stop")}</button>
                   }.into_any(),
                   Ok(Some((report, _))) => {
                       let words = rv.with_game(|g| summary(&report, g, &rv.lang())).unwrap_or_default();
                       let moments = review::key_moments(&report, 6);
                       view! {
                           {words.into_iter().map(|s| view! { <p>{s}</p> }).collect_view()}
                           {(!moments.is_empty()).then(|| view! {
                               <h3>{tr("review.moments")}</h3>
                               <div class="review-moments">
                                   {moments.into_iter().map(|ply| {
                                       let label = report.moves[ply].lichess;
                                       let name = rv.with_game(|g| g.named(ply)).unwrap_or_default();
                                       view! {
                                           <button
                                               type="button"
                                               class=format!("btn sm review-moment {label}")
                                               data-moment=ply.to_string()
                                               on:click=move |_| rv.go(ply + 1)
                                           >
                                               {name}<span class="review-glyph">{review::glyph(label)}</span>
                                           </button>
                                       }
                                   }).collect_view()}
                               </div>
                           })}
                       }.into_any()
                   }
               }}
           </details>
       }
}

/// The prompt behind "Explain this move", from the engine's verdict on it.
fn explain_prompt(rv: Review, ply: usize) -> Option<(String, String, String)> {
    let lang = rv.lang();
    let report = rv.verdict.with(|v| {
        v.as_ref()
            .ok()
            .and_then(|v| v.as_ref().map(|(r, _)| r.clone()))
    })?;
    let mv = report.moves.get(ply)?.clone();
    rv.with_game(|g| {
        let before = g.steps.get(ply)?.fen.clone();
        let named = g.named(ply);
        let side = g.name(white_to_move(&before), &lang);
        let best = mv
            .best_move
            .as_deref()
            .filter(|best| *best != mv.uci)
            .and_then(|best| review::san_of(&before, best, &g.variant));
        let label = i18n::t(&lang, review::label_key(mv.lichess)).to_owned();
        let mut prompt = i18n::tf(
            &lang,
            "review.ai_explain_prompt",
            &[
                ("move", named.clone()),
                ("side", side),
                ("label", label),
                ("before", format!("{:.0}", mv.win_before)),
                ("after", format!("{:.0}", mv.win_after)),
            ],
        );
        if let Some(best) = best {
            prompt.push(' ');
            prompt.push_str(&i18n::tf(
                &lang,
                "review.ai_explain_best",
                &[("best", best)],
            ));
        }
        let shown = i18n::tf(&lang, "review.ai_explain_shown", &[("move", named)]);
        Some((prompt, shown, before))
    })
    .flatten()
}

/// Ask the model about this game: "Explain this move" and questions of your
/// own, through the assistant's provider, in one assistant session per review.
/// Shown only when a model is set up in Settings.
pub(super) fn ai(rv: Review) -> impl IntoView {
    let language = rv.ctx.settings.language;
    let tr = move |key: &'static str| move || i18n::t(&language.get(), key);
    let session = StoredValue::new(None::<String>);
    let turns = RwSignal::new(Vec::<(bool, String)>::new());
    let busy = RwSignal::new(false);
    let question = RwSignal::new(String::new());
    let ask = move |prompt: String, shown: String, fen: String| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        turns.update(|t| t.push((true, shown)));
        // Outlives the view: a write is finished even if the view closes.
        spawn_detached(async move {
            let id = match session.get_value() {
                Some(id) => Ok(id),
                None => {
                    let lang = language.get_untracked();
                    let title = rv
                        .with_game(|g| {
                            i18n::tf(
                                &lang,
                                "review.session_title",
                                &[
                                    ("white", g.name(true, &lang)),
                                    ("black", g.name(false, &lang)),
                                ],
                            )
                        })
                        .unwrap_or_else(|| i18n::t(&lang, "review.session").into());
                    crate::ai_api::create_ai_session(&title, rbc_wire::SessionMode::Chat)
                        .await
                        .map(|s| {
                            session.set_value(Some(s.id.clone()));
                            s.id
                        })
                }
            };
            let answer = match id {
                Ok(id) => {
                    match crate::ai_api::send_ai_message(&id, &prompt, Some(&fen), None, None).await
                    {
                        // The server answers once the turn is stored, so an empty
                        // reply without an error is the model's whole answer.
                        Ok(reply) => {
                            match (reply.reply, reply.error) {
                                (Some(text), _) if !text.trim().is_empty() => Ok(text),
                                (_, Some(error)) => Err(error),
                                _ => Err(i18n::t(&language.get_untracked(), "review.ai_empty")
                                    .to_owned()),
                            }
                        }
                        Err(error) => Err(error),
                    }
                }
                Err(error) => Err(error),
            };
            let text = match answer {
                Ok(text) => text,
                Err(error) => i18n::tf(
                    &language.get_untracked(),
                    "review.ai_failed",
                    &[("error", error)],
                ),
            };
            turns.update(|t| t.push((false, text)));
            busy.set(false);
        });
    };
    let can_explain = move || {
        rv.pos.get() > 0 && rv.line.with(Vec::is_empty) && matches!(rv.verdict.get(), Ok(Some(_)))
    };
    view! {
        <section class="review-ai">
            <ol class="review-ai-turns" aria-live="polite">
                {move || turns.get().into_iter().map(|(you, text)| view! {
                    <li class=if you { "review-ai-you" } else { "review-ai-coach" } inner_html=crate::markdown::render(&text)></li>
                }).collect_view()}
                {move || busy.get().then(|| view! { <li class="review-ai-coach review-ai-busy" role="status">{tr("review.ai_thinking")}</li> })}
            </ol>
            <form
                class="review-ai-ask"
                on:submit=move |ev| {
                    ev.prevent_default();
                    let text = question.get_untracked();
                    if text.trim().is_empty() {
                        return;
                    }
                    question.set(String::new());
                    let fen = rv.with_game(|g| g.steps.get(rv.pos.get_untracked().min(g.plies())).map(|s| s.fen.clone())).flatten().unwrap_or_default();
                    let lang = language.get_untracked();
                    let context = rv.with_game(|g| {
                        let pos = rv.pos.get_untracked().min(g.plies());
                        let moves: Vec<String> = g.steps[1..=pos].iter().filter_map(|s| s.played.as_ref().map(|p| p.san.clone())).collect();
                        i18n::tf(&lang, "review.ai_context", &[
                            ("white", g.name(true, &lang)),
                            ("black", g.name(false, &lang)),
                            ("moves", moves.join(" ")),
                        ])
                    }).unwrap_or_default();
                    ask(format!("{context}\n\n{}", text.trim()), text.trim().to_owned(), fen);
                }
            >
                <button
                    type="button"
                    class="btn primary sm"
                    data-review-ai="explain"
                    disabled=move || !can_explain() || busy.get()
                    on:click=move |_| {
                        if let Some((prompt, shown, fen)) = explain_prompt(rv, rv.pos.get_untracked() - 1) {
                            ask(prompt, shown, fen);
                        }
                    }
                >
                    {move || match rv.with_game(|g| rv.pos.get().checked_sub(1).map(|p| g.named(p.min(g.plies().saturating_sub(1))))).flatten() {
                        Some(name) if can_explain() => i18n::tf(&language.get(), "review.ai_explain", &[("move", name)]),
                        _ => i18n::t(&language.get(), "review.ai_explain_pick").to_owned(),
                    }}
                </button>
                <label class="sr-only" for="review-ai-question">{tr("review.ai_ask_label")}</label>
                <input
                    id="review-ai-question"
                    type="text"
                    placeholder=tr("review.ai_ask_placeholder")
                    prop:value=move || question.get()
                    on:input=move |ev| question.set(event_target_value(&ev))
                />
                <button type="submit" class="btn sm" disabled=move || busy.get()>{tr("review.ai_ask")}</button>
            </form>
        </section>
    }
}
