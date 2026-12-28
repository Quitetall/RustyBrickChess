use super::*;
/// The coach's sentences about the whole game.
pub(super) fn summary(report: &GameReport, game: &Game, lang: &str) -> Vec<String> {
    let mut out = Vec::new();
    match review::turning_point(report) {
        Some(ply) => {
            let m = &report.moves[ply];
            let side = game.name(review::is_white(ply, game.white_first), lang);
            out.push(i18n::tf(
                lang,
                "review.turned",
                &[
                    ("move", game.named(ply)),
                    ("side", side),
                    ("from", review::pct(m.win_before)),
                    ("to", review::pct(m.win_after)),
                ],
            ));
        }
        None => out.push(i18n::t(lang, "review.no_errors").to_string()),
    }
    if let (Some(w), Some(b)) = (report.white_accuracy, report.black_accuracy) {
        let (first, second, key) = if (w - b).abs() < 3.0 {
            (w, b, "review.even")
        } else if w > b {
            (w, b, "review.more_accurate")
        } else {
            (b, w, "review.more_accurate")
        };
        out.push(i18n::tf(
            lang,
            key,
            &[
                ("side", game.name(w > b, lang)),
                ("a", review::pct(first)),
                ("b", review::pct(second)),
            ],
        ));
    }
    out
}

/// The move on the board: its badge, the engine's verdict and your own line.
pub(super) fn now(rv: Review) -> impl IntoView {
    let language = rv.ctx.settings.language;
    view! {
        <section class="panel review-now" aria-live="polite">
            {guide::feedback(rv)}
            {move||rv.guide.cursor.get().map(|_|view!{
              <strong>{i18n::t(&rv.lang(),"guide.preview")}</strong>
              <p class="guide-sequence">{rv.line.with(|l|l.iter().map(|(san,_)|san.as_str()).collect::<Vec<_>>().join(" "))}</p>
            })}
            <div hidden=move||rv.guide.active.get().is_some()||rv.guide.cursor.get().is_some()>
            {move || {
                let lang = rv.lang();
                let pos = rv.pos.get();
                if pos == 0 {
                    return view! { <p class="review-move"><b>{i18n::t(&lang, "review.start")}</b></p> }.into_any();
                }
                let ply = pos - 1;
                let Some((name, side, fen)) = rv.with_game(|g| {
                    let ply = ply.min(g.plies().saturating_sub(1));
                    (g.named(ply), g.name(review::is_white(ply, g.white_first), &lang), g.steps[ply].fen.clone())
                }) else {
                    return ().into_any();
                };
                let verdict = rv.with_report(|(r, _)| r.moves.get(ply).cloned()).flatten();
                let Some(m) = verdict else {
                    return view! { <p class="review-move"><b>{name}</b></p> }.into_any();
                };
                let better = m.best_move.as_deref()
                    .filter(|_| m.lichess != MoveLabel::Best)
                    .and_then(|uci| rv.with_game(|g| review::san_of(&fen, uci, &g.variant)).flatten());
                let words = match m.lichess {
                    MoveLabel::Best => i18n::t(&lang, "review.engine_choice").to_string(),
                    label if label.is_error() => i18n::tf(&lang, "review.fell", &[
                        ("side", side),
                        ("from", review::pct(m.win_before)),
                        ("to", review::pct(m.win_after)),
                    ]),
                    _ => i18n::tf(&lang, "review.kept", &[("side", side), ("to", review::pct(m.win_after))]),
                };
                let label = m.lichess;
                view! {
                    <p class="review-move">
                        <b>{name}</b>
                        <span class=format!("review-badge {label}")>
                            {review::glyph(label)}" "{i18n::t(&lang, review::label_key(label))}
                        </span>
                    </p>
                    <p>
                        {words}
                        {guide::consequence(rv,ply,&lang)}
                        {better.map(|san| format!(" {}", i18n::tf(&lang, "review.best_was", &[("san", san)])))}
                    </p>
                }.into_any()
            }}
            {move || {
                let line = rv.line.get();
                if line.is_empty() {
                    return view! { <p hidden=move||rv.pos.get()!=0 class="muted review-try">{move || i18n::t(&language.get(), "review.try")}</p> }.into_any();
                }
                let moves = line.iter().map(|(san, _)| san.clone()).collect::<Vec<_>>().join(" ");
                view! {
                    <div class="review-line">
                        <span>{move || i18n::tf(&language.get(), "review.your_line", &[("moves", moves.clone())])}</span>
                        <button type="button" class="btn sm" data-review-go="back" on:click=move |_| rv.go(rv.pos.get_untracked())>
                            {move || i18n::t(&language.get(), "review.back")}
                        </button>
                    </div>
                }.into_any()
            }}
        </div></section>
    }
}
