//! Reproducible, uncached profile runs over local EPD or FEN suites.
use super::*;
use crate::{latest::Search, model};
use serde::Serialize;
use shakmaty::{CastlingMode, Chess, Position, fen::Fen, san::San, uci::UciMove};
#[derive(Clone, Serialize)]
struct Case {
    fen: String,
    best: Vec<String>,
    avoid: Vec<String>,
}
fn parse(text: &str) -> Option<Vec<Case>> {
    let mut out = Vec::new();
    for row in text
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        if row.len() > 4096 || out.len() >= 128 {
            return None;
        }
        let fields = row.split_whitespace().collect::<Vec<_>>();
        let mut len = 4;
        if fields.get(4).is_some_and(|x| x.parse::<u32>().is_ok()) {
            len = 6;
        }
        let mut fen = fields.get(..len)?.join(" ");
        if len == 4 {
            fen.push_str(" 0 1");
        }
        let pos: Chess = fen
            .parse::<Fen>()
            .ok()?
            .into_position(CastlingMode::Standard)
            .ok()?;
        if pos.is_game_over() {
            return None;
        }
        let mut item = Case {
            fen,
            best: vec![],
            avoid: vec![],
        };
        for op in fields[len..].join(" ").split(';') {
            let mut words = op.split_whitespace();
            let list = match words.next() {
                Some("bm") => &mut item.best,
                Some("am") => &mut item.avoid,
                Some("id" | "ce" | "acd" | "acn" | "pv" | "c0") | None => continue,
                _ => return None,
            };
            let before = list.len();
            for token in words {
                let mv = token
                    .parse::<UciMove>()
                    .ok()
                    .and_then(|m| m.to_move(&pos).ok())
                    .or_else(|| token.parse::<San>().ok().and_then(|m| m.to_move(&pos).ok()))?;
                list.push(UciMove::from_move(mv, CastlingMode::Standard).to_string());
            }
            if list.len() == before {
                return None;
            }
        }
        if item.best.iter().any(|m| item.avoid.contains(m)) {
            return None;
        }
        out.push(item)
    }
    (!out.is_empty()).then_some(out)
}
#[derive(Clone, Serialize)]
struct Trial {
    case: Case,
    profile: String,
    repeat: u32,
    elapsed_ms: u64,
    line: api::EngineLine,
    correct: Option<bool>,
}
fn summary(rows: &[Trial]) -> String {
    let mut ms = rows.iter().map(|r| r.elapsed_ms).collect::<Vec<_>>();
    ms.sort_unstable();
    let n = ms.len();
    if n == 0 {
        return String::new();
    }
    let scored = rows.iter().filter_map(|r| r.correct).collect::<Vec<_>>();
    let correct = scored.iter().filter(|v| **v).count();
    let nodes = rows
        .iter()
        .filter_map(|r| r.line.nodes)
        .map(u128::from)
        .sum::<u128>();
    let mut text = format!(
        "n={n} · p50 {} ms · p95 {} ms · Σ {nodes}",
        ms[(n - 1) / 2],
        ms[(95 * n).div_ceil(100) - 1]
    );
    if !scored.is_empty() {
        let total = scored.len() as f64;
        let p = correct as f64 / total;
        let z = 1.96_f64;
        let den = 1. + z * z / total;
        let center = (p + z * z / (2. * total)) / den;
        let margin = z * (p * (1. - p) / total + z * z / (4. * total * total)).sqrt() / den;
        text.push_str(&format!(
            " · {correct}/{} · 95% [{:.1}%, {:.1}%]",
            scored.len(),
            100. * (center - margin),
            100. * (center + margin)
        ));
    }
    text
}
pub(super) fn panel(page: Page) -> impl IntoView {
    let t = move |k| page.tr(k);
    let text = RwSignal::new("7k/8/5KQ1/8/8/8/8/8 w - - bm Qg7;".to_string());
    let selected = RwSignal::new(String::new());
    let times = RwSignal::new(1u32);
    let rows = RwSignal::new(Vec::<Trial>::new());
    let busy = RwSignal::new(false);
    let status = RwSignal::new(String::new());
    let run = Search::new();
    let epoch = page.ctx.settings.database_epoch;
    Effect::new(move |_| {
        epoch.get();
        run.cancel();
        busy.set(false);
        rows.set(vec![]);
        status.set(String::new());
    });
    let start = move |_| {
        let Some(set) = parse(&text.get_untracked()) else {
            status.set(t("plus.bad_epd")().into());
            return;
        };
        let profile = selected.get_untracked();
        let repeats = times.get_untracked();
        rows.set(vec![]);
        status.set(String::new());
        busy.set(true);
        page.tasks.spawn(run.until_cancelled(async move {
            for repeat in 1..=repeats {
                for case in &set {
                    let start = js_sys::Date::now();
                    let answer = crate::views::profiles::analyze(
                        false, true, page.ctx, &case.fen, "standard", &profile,
                    )
                    .await;
                    match answer {
                        Ok(line) => {
                            let correct =
                                (!case.best.is_empty() || !case.avoid.is_empty()).then(|| {
                                    (case.best.is_empty() || case.best.contains(&line.best_move))
                                        && !case.avoid.contains(&line.best_move)
                                });
                            rows.update(|r| {
                                r.push(Trial {
                                    case: case.clone(),
                                    profile: profile.clone(),
                                    repeat,
                                    elapsed_ms: (js_sys::Date::now() - start) as u64,
                                    line,
                                    correct,
                                })
                            });
                        }
                        Err(e) => {
                            status.set(e);
                            busy.set(false);
                            return;
                        }
                    }
                }
            }
            busy.set(false);
            status.set(t("plus.finished")().into());
        }));
    };
    view! {<section class="bench"><h3>{t("plus.bench")}</h3>
    <p>{t("plus.benchhelp")}</p>
    <fieldset disabled=move||busy.get()>
    {crate::views::profiles::picker(page.ctx,selected)}
    <label>{t("plus.repeat")}<input class="bench-repeat" type="number" min="1" max="10" prop:value=move||times.get().to_string() on:change=move|e|times.set(event_target_value(&e).parse::<u32>().unwrap_or(1).clamp(1,10))/></label>
    <button class="bench-current" on:click=move |_|{
        let fen=page.ctx.analysis.fen.get_untracked();
        if !fen.is_empty(){text.update(|s|{if !s.trim().is_empty(){s.push('\n');}s.push_str(&fen);});}
    }>{t("plus.usefen")}</button>
    <textarea aria-label="EPD" class="bench-input" rows="4" prop:value=move||text.get() on:input=move|e|text.set(event_target_value(&e))></textarea>
    <input class="bench-file" type="file" accept=".epd,.fen,.txt" on:change=move|ev|{
        let input=event_target::<web_sys::HtmlInputElement>(&ev);
        if let Some(file)=input.files().and_then(|f|f.get(0)){
            if file.size()>524288.{status.set(t("plus.bad_epd")().into());return}
            model::read_file_as(&file,model::ReadAs::Text,move|data|{if let Some(raw)=data{text.try_set(raw);}});
        }
    }/>
    <button class="bench-run" on:click=start>{t("plus.runbench")}</button>
    </fieldset>
    <button hidden=move||!busy.get() on:click=move |_|{run.cancel();busy.set(false);status.set(t("plus.stopped")().into());}>{t("plus.stopbench")}</button>
    <span role="status">{move||status.get()}</span>
    <p class="bench-summary">{move||rows.with(|v|summary(v))}</p>
    <button disabled=move||rows.with(Vec::is_empty) on:click=move |_|rows.with_untracked(|r|if let Ok(json)=serde_json::to_string_pretty(r){model::download("benchmark.json",&json)})>"JSON"</button>
    <div class="bench-results">{move||rows.with(|v|v.iter().rev().take(32).map(|r|{
        let fen=r.case.fen.clone();
        let title=format!("{} · {} · d{} · {} ms · {} N/s {}",r.line.engine,r.line.best_move,r.line.depth,r.elapsed_ms,r.line.nps.unwrap_or_default(),match r.correct{Some(true)=>"✓",Some(false)=>"×",_=>"—"});
        view!{<button on:click=move |_|{let mut doc=crate::handoff::Document::analysis(page.ctx);doc.start=fen.clone();doc.fen=fen.clone();doc.variant="standard".into();doc.moves.clear();doc.ply=0;doc.analyze(page.ctx,false);}>{title}</button>}
    }).collect_view())}</div>
    </section>}
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn epd_moves_must_be_legal() {
        let p = "7k/8/5KQ1/8/8/8/8/8 w - -";
        let cases = parse(&format!("{p} bm Qg7; am g6h7; id \"a\";")).expect("legal");
        assert_eq!(cases[0].best, ["g6g7"]);
        assert!(parse(&format!("{p} bm e4;")).is_none());
        assert!(parse(&format!("{p} bm Qg7; am g6g7;")).is_none());
    }
}
