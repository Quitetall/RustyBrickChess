use super::*;
/// The winning-chances graph, both accuracies and the count of each label.
/// The win-chance graph under the board; a click jumps to that move.
pub(super) fn graph(rv: Review) -> impl IntoView {
    let language = rv.ctx.settings.language;
    let tr = move |key: &'static str| move || i18n::t(&language.get(), key);
    move || {
        let (report, _) = rv.verdict.get().ok().flatten()?;
        let white_first = rv.with_game(|g| g.white_first)?;
        let series = review::white_series(&report, white_first);
        let n = series.len().saturating_sub(1).max(1) as f64;
        let x = move |i: usize| i as f64 / n * 100.0;
        let points = series
            .iter()
            .enumerate()
            .map(|(i, w)| format!("{:.2},{:.2}", x(i), 100.0 - w))
            .collect::<Vec<_>>()
            .join(" ");
        let dots = report
            .moves
            .iter()
            .enumerate()
            .filter(|(_, m)| m.lichess.is_error())
            .map(|(ply, m)| {
                let w = series.get(ply + 1).copied().unwrap_or(50.0);
                let style = format!("left:{:.2}%;top:{:.2}%", x(ply + 1), 100.0 - w);
                view! { <span class=format!("review-dot {}", m.lichess) style=style aria-hidden="true"></span> }
            })
            .collect_view();
        let jump = move |ev: leptos::ev::MouseEvent| {
            use wasm_bindgen::JsCast;
            let Some(el) = ev
                .current_target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            else {
                return;
            };
            let r = el.get_bounding_client_rect();
            if r.width() > 0.0 {
                let at = ((f64::from(ev.client_x()) - r.left()) / r.width()).clamp(0.0, 1.0);
                rv.go((at * n).round() as usize);
            }
        };
        Some(view! {
            <div class="review-graph-wrap">
                <div class="review-graph" role="img" aria-label=tr("review.graph") title=tr("review.graph") on:click=jump>
                    <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                        <line class="review-mid" x1="0" x2="100" y1="50" y2="50" vector-effect="non-scaling-stroke"></line>
                        <polyline class="review-curve" points=points vector-effect="non-scaling-stroke"></polyline>
                    </svg>
                    {dots}
                    <span class="review-cursor" style=move || format!("left:{:.2}%", x(rv.pos.get())) aria-hidden="true"></span>
                </div>
            </div>
        })
    }
}

pub(super) fn numbers(rv: Review) -> impl IntoView {
    let language = rv.ctx.settings.language;
    let tr = move |key: &'static str| move || i18n::t(&language.get(), key);
    move || {
        let (report, _) = rv.verdict.get().ok().flatten()?;
        let (white, black) =
            rv.with_game(|g| (g.name(true, &rv.lang()), g.name(false, &rv.lang())))?;
        let (white_name, black_name) = (white.clone(), black.clone());
        let w_counts = review::tally(&report.white_counts);
        let b_counts = review::tally(&report.black_counts);
        let acc = |a: Option<f64>| a.map_or("–".to_string(), review::pct);
        Some(view! {
            <section class="panel review-numbers">
                // Each side's accuracy, large, as on Home.
                <dl class="home-acc review-acc">
                    <div>
                        <dt>{move || i18n::tf(&language.get(), "review.accuracy_of", &[("name", white_name.clone())])}</dt>
                        <dd data-accuracy="white">{acc(report.white_accuracy)}</dd>
                    </div>
                    <div>
                        <dt>{move || i18n::tf(&language.get(), "review.accuracy_of", &[("name", black_name.clone())])}</dt>
                        <dd data-accuracy="black">{acc(report.black_accuracy)}</dd>
                    </div>
                </dl>
                <table class="review-table">
                    <thead>
                        <tr><td></td><th scope="col">{white}</th><th scope="col">{black}</th></tr>
                    </thead>
                    <tbody>
                        {review::LABELS.into_iter().enumerate().map(|(i, label)| view! {
                            <tr data-label=label.to_string()>
                                <th scope="row">
                                    <span class=format!("review-badge {label}")>{review::glyph(label)}</span>
                                    {tr(review::label_key(label))}
                                </th>
                                <td>{w_counts[i]}</td>
                                <td>{b_counts[i]}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
                <p class="review-rule">{tr("review.rule")}</p>
            </section>
        })
    }
}

/// The scoresheet: every move with its glyph; the one on the board is marked.
pub(super) fn sheet(rv: Review) -> impl IntoView {
    let list = NodeRef::<leptos::html::Ol>::new();
    // Keep the current move in view inside the sheet, without moving the page.
    Effect::new(move |_| {
        rv.pos.track();
        rv.verdict.track();
        let Some(ol) = list.get() else {
            return;
        };
        request_animation_frame(move || {
            use wasm_bindgen::JsCast;
            let Some(el) = ol
                .query_selector("[aria-current]")
                .ok()
                .flatten()
                .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
            else {
                ol.set_scroll_top(0);
                return;
            };
            let (top, height, view) = (
                el.offset_top() - ol.offset_top(),
                el.offset_height(),
                ol.client_height(),
            );
            if top < ol.scroll_top() || top + height > ol.scroll_top() + view {
                ol.set_scroll_top(top - view / 2);
            }
        });
    });
    view! {
        <section class="panel review-sheet">
            <h2 class="sr-only">{move || i18n::t(&rv.lang(), "review.moves")}</h2>
            <ol node_ref=list>
                {move || {
                    let rows = rv.with_game(|g| {
                        // Cells are plies; a game that Black starts leaves White's first cell empty.
                        let mut cells: Vec<Option<usize>> = Vec::new();
                        if !g.white_first {
                            cells.push(None);
                        }
                        cells.extend((0..g.plies()).map(Some));
                        cells
                            .chunks(2)
                            .map(|pair| {
                                let first = pair.iter().flatten().next().copied().unwrap_or(0);
                                let number = review::move_number(first, &g.start_fen)
                                    .trim_end_matches(['.', '…'])
                                    .to_string();
                                let names: Vec<Option<(usize, String)>> = pair
                                    .iter()
                                    .map(|ply| {
                                        ply.map(|ply| (ply, g.san(ply)))
                                    })
                                    .collect();
                                (number, names)
                            })
                            .collect::<Vec<_>>()
                    }).unwrap_or_default();
                    rows.into_iter().map(|(number, names)| view! {
                        <li>
                            <span class="review-no">{number}"."</span>
                            {names.into_iter().map(|cell| match cell {
                                None => view! { <span class="review-gap">"…"</span> }.into_any(),
                                Some((ply, san)) => {
                                    let label = Memo::new(move |_| {
                                        rv.with_report(|(r, _)| r.moves.get(ply).map(|m| m.lichess))
                                            .flatten()
                                            .unwrap_or_default()
                                    });
                                    view! {
                                        <button
                                            type="button"
                                            class=move || format!("review-san {}", label.get())
                                            data-ply=(ply + 1).to_string()
                                            aria-current=move || (rv.pos.get() == ply + 1).then_some("true")
                                            on:click=move |_| rv.go(ply + 1)
                                        >
                                            {san}
                                            <span class="review-glyph">{move || {
                                                // "Best" is most moves; the sheet marks only the errors.
                                                let label = label.get();
                                                if label.is_error() { review::glyph(label) } else { "" }
                                            }}</span>
                                        </button>
                                    }.into_any()
                                }
                            }).collect_view()}
                        </li>
                    }).collect_view()
                }}
            </ol>
            {move || rv.with_game(|g| {
                let line = [g.result.clone(), g.event.clone()]
                    .into_iter()
                    .filter(|s| !s.trim().is_empty() && s != "?" && s != "*")
                    .collect::<Vec<_>>()
                    .join(", ");
                (!line.is_empty()).then(|| view! { <p class="muted review-result">{line}</p> })
            })}
        </section>
    }
}
