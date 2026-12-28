use super::*;
pub(super) fn panel(ctx: AppState, picked: RwSignal<Option<api::Game>>) -> impl IntoView {
    let language = ctx.settings.language;
    let browse = ctx.library.browse();
    let open_game = crate::handlers::open_game(ctx);
    picked.get().map(|g| {
            let lang = language.get();
            let variant = g.variant.clone().unwrap_or_else(|| "standard".into());
            let sans: Vec<String> = g.moves.split_whitespace().map(str::to_owned).collect();
            let last = crate::review::replay(&g.fen, &sans, &variant)
                .last()
                .map(|step| step.fen.clone())
                .unwrap_or_else(|| g.fen.clone());
            let moves = (g.ply_count + 1) / 2;
            let mut about = Vec::new();
            if let Some(event) = g.event.clone().filter(|e| !e.is_empty() && e != "?") {
                about.push(event);
            }
            if let Some(date) = g.date.clone().filter(|d| !d.is_empty() && !d.starts_with('?')) {
                about.push(date);
            }
            about.push(i18n::tf(&lang, "db.preview_result", &[("result", g.result.clone()), ("n", moves.to_string())]));
            let title = i18n::tf(&lang, "db.vs", &[("white", g.white.clone()), ("black", g.black.clone())]);
            let (id, white, black) = (g.id, g.white.clone(), g.black.clone());
            let open = g.clone();
            view! {
                <aside class="lib-preview" data-preview-id=g.id.to_string()>
                    <Board
                        pgn=Signal::derive(String::new)
                        board_only=true
                        read_only=true
                        load_fen=Signal::derive(move || Some((last.clone(), variant.clone())))
                    />
                    <h3>{title}</h3>
 {g.other.as_ref().and_then(|m|m.get("RBCTags")).map(|tags|view!{<div class="lib-tags">{tags.clone()}</div>})}
                    <p class="muted">{about.join(". ")}</p>
                    <div class="row-btns" hidden=move||browse.trash.get()>
                        <button class="primary" data-lib="review" on:click=move |_| {
                            let lang = language.get_untracked();
                            crate::handlers::open_review(ctx)((id, crate::views::review::review_title(&lang, &white, &black)));
                        }>{move || i18n::t(&language.get(), "review.open")}</button>
                        <button data-lib="analysis" on:click=move |_| open_game(open.clone())>
                            {move || i18n::t(&language.get(), "db.open_analysis")}
                        </button>
                    </div>
                </aside>
            }
        })
}
