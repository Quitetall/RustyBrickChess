use super::*;
pub(super) fn show(s: Daily) -> impl IntoView {
    move || {
        s.report.with(|data|{
 let report=data.as_ref()?;
 let counts=s.data.with(|d|d.as_ref().map(|d|(d.days,d.stats.clone())).unwrap_or_default());
 Some(view!{<div class="daily-grid">
 <section class="daily-card"><h2>{s.tr("plan.month")}</h2>
 <p>{counts.0}" / 30 · "{s.tr("plan.days")}</p>
 {counts.1.is_empty().then(||view!{<p>{s.tr("plan.none")}</p>})}
 {counts.1.into_iter().map(|stat|{
 let label=serde_json::from_value::<Mode>(serde_json::Value::String(stat.mode)).map_or("—",|m|s.label(m));
 view!{<div class="stat-line"><strong>{label}</strong>
 <span>{stat.correct}" / "{stat.attempts}" · "{s.tr("plan.clean")}</span>
 <progress max=stat.attempts.max(1) value=stat.correct aria-label=label></progress>
 <small>{stat.assisted}" "{s.tr("plan.assisted")}" · "{stat.skipped}" "{s.tr("plan.skipped")}{stat.seconds.map(|n|format!(" · {}:{:02}",n/60,n%60))}</small></div>}
 }).collect_view()}
 <details><summary>{s.tr("plan.history")}</summary>
 {s.data.with(|o|o.as_ref().map(|d|d.daily.iter().map(|(date,n,ok)|view!{<p>{date.clone()}" · "{*ok}" / "{*n}</p>}).collect_view()))}
 </details>
 <details><summary>{s.tr("plus.retention")}</summary>
 {s.data.with(|o|o.as_ref().map(|d|d.retention.iter().map(|(m,n,k)|{
 let name=serde_json::from_value::<Mode>(serde_json::Value::String(m.clone())).map_or("—",|m|s.label(m));
 view!{<p>{name}" · "{*k}" / "{*n}" · "{interval(*k,*n)}</p>}
 }).collect_view()))}
 <small>{s.tr("plus.interval")}</small></details>
 <p>{s.tr("plan.prior")}" · "{s.data.with(|o|o.as_ref().map(|d|format!("{} / {}",d.prior.1,d.prior.0)))}</p>
 <p>{s.tr("plan.backlog")}" · "{report.backlog}</p>
 <h3>{s.tr("plan.record")}</h3><strong>{report.wins}" / "{report.draws}" / "{report.losses}</strong>
 {report.accuracy.map(|score|view!{<p>{s.tr("plan.accuracy")}" · "{format!("{score:.1}%")}" · "{report.reviewed}" "{s.tr("plan.reviewed")}" · "{report.blunders}" "{s.tr("plan.blunders")}</p>})}
 <details><summary>{s.tr("plan.split")}</summary><p>{s.tr("plan.small")}</p>
 {report.segments.iter().map(|(label,w,d,l,acc)|view!{<div class="stat-line"><strong>{label.clone()}</strong><span>{format!("{w} / {d} / {l}")}" · "{acc.map(|a|format!("{a:.1}%"))}</span></div>}).collect_view()}</details>
 <details><summary>{s.tr("plan.motifs")}</summary>
 {report.motifs.iter().map(|(m,n,ok)|view!{<p>{m.clone()}" · "{*n}" · "{*ok}" "{s.tr("plan.solved")}</p>}).collect_view()}
 <button on:click=move |_|{s.mode.set(Mode::Mistake);s.go(Page::Plan)}>{s.tr("train.mine")}</button></details>
 <h3>{s.tr("plan.weak")}</h3><p>{report.games}" · "{s.tr("plan.sample")}</p>
 {report.openings.iter().take(12).map(|o|view!{<div class="stat-line"><strong>{o.name.clone()}</strong>
 <small>{i18n::side(&s.ctx.settings.language.get_untracked(),o.as_white)}" · "{o.wins}" / "{o.draws}" / "{o.losses}</small></div>}).collect_view()}
 </section><section class="daily-card"><h2>{s.tr("plan.gaps")}</h2><p>{s.tr("plan.gap_help")}</p>
 <label>{s.tr("plan.recall")}<select class="report-repertoire" disabled=move||s.busy.get() on:change=move |ev|{
 s.repertoire.set(event_target_value(&ev).parse().ok());s.send(Action::Read,Page::Report);
 }><option value="">{s.tr("plus.all")}</option>
 {s.ctx.openings.reps.get().into_iter().map(|r|view!{<option value=r.id selected=s.repertoire.get()==Some(r.id)>{r.name}</option>}).collect_view()}</select></label>
 <label>{s.tr("plus.reference")}<select class="report-collection" disabled=move||s.busy.get() on:change=move|ev|{
 s.collection.set(event_target_value(&ev).parse().ok());s.send(Action::Read,Page::Report);
 }><option value="">{s.tr("plus.all")}</option>
 {report.collections.iter().map(|c|view!{<option value=c.id selected=s.collection.get()==Some(c.id)>{c.name.clone()}</option>}).collect_view()}</select></label>
 <details><summary>{s.tr("plus.conflicts")}" · "{report.conflicts.len()}</summary>
 {report.conflicts.iter().map(|(fen,choices)|{let f=fen.clone();let label=choices.join(" / ");view!{<button on:click=move |_|s.analyze(f.clone(),s.tr("plan.recall").into())>{label}</button>}}).collect_view()}</details>
 <p>{s.tr("plan.covered")}" · "{report.coverage}" / "{report.games}</p>
 <details><summary>{s.tr("plan.branches")}</summary>
 {report.branches.iter().map(|(name,key,san,n,misses)|{
 let f=format!("{key} 0 1");let title=name.clone();
 view!{<button on:click=move |_|s.analyze(f.clone(),title.clone())>{format!("{name} · {san} · {misses}/{n}")}</button>}
 }).collect_view()}</details>
 {report.gaps.is_empty().then(||view!{<p>{s.tr("plan.no_gaps")}</p>})}
 {report.gaps.iter().cloned().map(|g|gap(s,g)).collect_view()}
 </section></div>})
 })
    }
}

fn gap(s: Daily, g: Gap) -> impl IntoView {
    let fen = g.fen.clone();
    let title = g.opening.clone();
    let game = g.game;
    let ply = g.ply;
    let key = RwSignal::new(0i64);
    let reply = RwSignal::new(String::new());
    let choices = s.ctx.openings.reps.with_untracked(|list| {
        list.iter()
            .filter(|r| (r.color == "white") == model::white_to_move(&g.fen))
            .cloned()
            .collect::<Vec<_>>()
    });
    let game_link = move |_| {
        let epoch = s.ctx.settings.database_epoch.get_untracked();
        s.tasks.spawn(async move {
            let data = api::get_game(game).await;
            if s.ctx.settings.database_epoch.get_untracked() == epoch {
                match data {
                    Ok(game) => crate::handlers::open_game_at(s.ctx)((game, ply)),
                    Err(e) => s.error.set(e),
                }
            }
        });
    };
    let prepare = move |_| {
        s.send(
            Action::Prepare {
                fen: g.fen.clone(),
                uci: reply.get_untracked(),
                repertoire: key.get_untracked(),
            },
            Page::Plan,
        )
    };
    view! {<div class="stat-line">
    <button class="daily-gap" on:click=move |_|s.analyze(fen.clone(),title.clone())>
    <strong>{g.opening}" · "{g.played}</strong><small>{g.losses}" / "{g.count}" "{s.tr("plan.losses")}" · "{s.tr("nav.analysis")}</small>
    </button>
    <small>{s.tr(if g.reason=="unexpected"{"plan.unexpected"}else if g.prepared.is_empty(){"plan.missing"}else{"plan.departed"})}" "{g.prepared.join(", ")}</small>
    <small>{s.tr("plus.reference")}" · "{g.reference.iter().map(|(san,n)|format!("{san} ({n})")).collect::<Vec<_>>().join(" · ")}</small>
    <details><summary>{s.tr("plan.prepare")}</summary>
    <button on:click=game_link>{s.tr("plan.source")}</button>
    <label>{s.tr("plan.recall")}<select on:change=move|e|key.set(event_target_value(&e).parse().unwrap_or_default())><option value="0">"—"</option>
    {choices.into_iter().map(|r|view!{<option value=r.id>{r.name}</option>}).collect_view()}</select></label>
    <label>{s.tr("plan.response")}<input on:input=move|e|reply.set(event_target_value(&e))/></label>
    <button disabled=move||key.get()==0||reply.with(String::is_empty)||s.busy.get() on:click=prepare>{s.tr("common.save")}</button>
    </details></div>}
}

// Wilson interval keeps the bounds within the unit interval for small samples.
fn interval(k: i64, n: i64) -> String {
    if n == 0 {
        return "—".into();
    }
    let n = n as f64;
    let p = k as f64 / n;
    let z = 1.96;
    let v = z * z / n;
    let center = (p + v / 2.) / (1. + v);
    let half = z * ((p * (1. - p) + v / 4.) / n).sqrt() / (1. + v);
    format!(
        "{:.0}–{:.0}%",
        100. * (center - half),
        100. * (center + half)
    )
}
