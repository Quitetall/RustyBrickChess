//! Research shares the statistics workspace and its task lifetime.
use super::AppState;
use crate::{
    api, i18n,
    latest::{Latest, Tasks},
    model,
};
use leptos::prelude::*;
use rbc_wire::research::{Query, Report, Scope, Score};
const SCOPES: [(Scope, &str); 6] = [
    (Scope::Opponent, "plus.prep"),
    (Scope::Exact, "plus.exact"),
    (Scope::Pawns, "plus.pawns"),
    (Scope::Material, "plus.material"),
    (Scope::Contains, "plus.pattern"),
    (Scope::Novelty, "plus.novel"),
];
fn score(s: &Score) -> String {
    format!(
        "{} / {} / {} · {} * · {}",
        s.wins,
        s.draws,
        s.losses,
        s.unfinished,
        s.percent()
            .map_or_else(|| "—".into(), |n| format!("{n:.1}%"))
    )
}
pub(super) fn csv_cell(text: &str) -> String {
    let guard = if text.trim_start().starts_with(['=', '+', '-', '@']) {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}
fn export(q: &Query, r: &Report, format: &str) {
    let mut text = String::new();
    match format {
        "json" => text = serde_json::to_string_pretty(&(q, r)).unwrap_or_default(),
        "csv" => {
            text.push_str("id,ply,players,date,result,line,fen,references\n");
            for e in &r.examples {
                let replies = e
                    .replies
                    .iter()
                    .map(|(m, n)| format!("{m} ({n})"))
                    .collect::<Vec<_>>()
                    .join(" ");
                text.push_str(&format!(
                    "{},{},{},{},{},{},{},{}\n",
                    e.game,
                    e.ply,
                    csv_cell(&e.players),
                    csv_cell(&e.date),
                    csv_cell(&e.result),
                    csv_cell(&e.line),
                    csv_cell(&e.fen),
                    csv_cell(&replies)
                ));
            }
        }
        _ => {
            for e in &r.examples {
                text.push_str(&format!(
                    "{} id \"{}-{}\";\n",
                    e.fen
                        .split_whitespace()
                        .take(4)
                        .collect::<Vec<_>>()
                        .join(" "),
                    e.game,
                    e.ply
                ));
            }
        }
    }
    model::download(&format!("research.{format}"), &text);
}
pub(super) fn panel(ctx: AppState, tasks: Tasks) -> impl IntoView {
    let tr = move |k| i18n::t(&ctx.settings.language.get(), k);
    let initial = move || Query {
        fen: ctx.analysis.fen.get_untracked(),
        game: ctx.analysis.selected_game_id.get_untracked(),
        ..Default::default()
    };
    let saved = ctx.library.research.get_untracked();
    let resume = saved.as_ref().map(|q| q.offset);
    let query = RwSignal::new(saved.unwrap_or_else(initial));
    let report = RwSignal::new(None::<(Query, Report)>);
    let busy = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let latest = Latest::new();
    let epoch = ctx.settings.database_epoch;
    Effect::new(move |_| {
        epoch.get();
        latest.cancel();
        report.set(None);
        message.set(String::new());
        busy.set(false);
    });
    let run = move |offset: u32| {
        let ticket = latest.ticket();
        let mut q = query.get_untracked();
        q.offset = offset;
        if matches!(q.scope, Scope::Opponent | Scope::Novelty) {
            q.min_ply = 0;
            q.max_ply = 0;
        }
        if q.scope == Scope::Novelty {
            q.player.clear();
            q.white = None;
            q.since = None;
        }
        let version = epoch.get_untracked();
        busy.set(true);
        report.set(None);
        message.set(String::new());
        tasks.spawn(async move {
            let result = api::research(&q).await;
            if !ticket.current() || epoch.get_untracked() != version {
                return;
            }
            busy.set(false);
            match result {
                Ok(data) => {
                    let mut saved = query.get_untracked();
                    saved.offset = offset;
                    ctx.library.research.set(Some(saved));
                    report.set(Some((q, data)));
                }
                Err(e) => message.set(e),
            }
        });
    };
    let open = move |game: i64, ply: usize| {
        let version = epoch.get_untracked();
        let ticket = latest.ticket();
        tasks.spawn(async move {
            let answer = api::get_game(game).await;
            if ticket.current() && epoch.get_untracked() == version {
                match answer {
                    Ok(value) => crate::handlers::open_game_at(ctx)((value, ply)),
                    Err(e) => message.set(e),
                }
            }
        });
    };
    Effect::new(move |_| {
        query.track();
        latest.cancel();
        report.set(None);
        busy.set(false);
        message.set(String::new());
    });
    if let Some(offset) = resume {
        Effect::new(move |_| run(offset));
    }
    Effect::new(move |_| {
        if ctx.library.prepare_focus.get() {
            ctx.library.prepare_focus.set(false);
            query.set(initial());
        }
    });
    let scope = move || query.with(|q| q.scope);
    view! {<section class="research"><div class="research-heading"><h3>{tr("plus.research")}</h3>
    <button class="research-clear" on:click=move |_|{ctx.library.research.set(None);query.set(initial());}>{tr("plus.resetfilters")}</button></div>
    <div class="research-form">
    <label>{tr("plus.method")}<select class="research-mode" on:change=move|e|{let i=event_target_value(&e).parse::<usize>().unwrap_or(0);query.update(|q|q.scope=SCOPES.get(i).unwrap_or(&SCOPES[0]).0);report.set(None);}>
    {SCOPES.into_iter().enumerate().map(|(i,(_,k))|view!{<option value=i.to_string() selected=move||scope()==SCOPES[i].0>{tr(k)}</option>}).collect_view()}</select></label>
    <label hidden=move||scope()==Scope::Novelty>{tr("plus.opname")}<input class="research-player" prop:value=move||query.with(|q|q.player.clone()) list="research-names" on:input=move|e|query.update(|q|q.player=event_target_value(&e))/></label>
    <datalist id="research-names">{ctx.library.stats.get_untracked().top_players.into_iter().map(|p|view!{<option value=p.name></option>}).collect_view()}</datalist>
    <label hidden=move||scope()==Scope::Novelty>{tr("plus.colour")}<select class="research-side" prop:value=move||query.with(|q|q.white.map(|c|c.to_string()).unwrap_or_default()) on:change=move|e|query.update(|q|q.white=event_target_value(&e).parse().ok())>
    <option value="">{tr("plus.all")}</option><option value="true">{i18n::side(&ctx.settings.language.get(),true)}</option><option value="false">{i18n::side(&ctx.settings.language.get(),false)}</option></select></label>
    <label hidden=move||scope()==Scope::Novelty>{tr("plus.year")}<input type="number" min="1" max="9999" prop:value=move||query.with(|q|q.since.map(|n|n.to_string()).unwrap_or_default()) on:input=move|e|query.update(|q|q.since=event_target_value(&e).parse().ok())/></label>
    <label>{tr("plus.reference")}<select on:change=move|e|query.update(|q|q.collection=event_target_value(&e).parse().ok())>
    <option value="">{tr("plus.all")}</option>{move||ctx.library.collections.get().into_iter().map(|c|view!{<option value=c.id selected=move||query.with(|q|q.collection==Some(c.id))>{c.name}</option>}).collect_view()}</select></label>
    <label hidden=move||scope()!=Scope::Novelty>{tr("plus.gameid")}<input class="research-game" type="number" min="1" prop:value=move||query.with(|q|q.game.map(|id|id.to_string()).unwrap_or_default()) on:input=move|e|query.update(|q|q.game=event_target_value(&e).parse().ok())/></label>
    </div>
    <div class="research-form" hidden=move||matches!(scope(),Scope::Opponent|Scope::Novelty)>
    <label class="research-position">"FEN"<input class="research-fen" prop:value=move||query.with(|q|q.fen.clone()) on:input=move|e|query.update(|q|q.fen=event_target_value(&e))/></label>
    <button on:click=move |_|query.update(|q|q.fen=ctx.analysis.fen.get_untracked())>{tr("nav.analysis")}</button>
    <label>{tr("plus.fromply")}<input type="number" min="0" max="512" prop:value=move||query.with(|q|q.min_ply.to_string()) on:input=move|e|query.update(|q|q.min_ply=event_target_value(&e).parse().unwrap_or(0))/></label>
    <label>{tr("plus.toply")}<input type="number" min="1" max="512" placeholder="256" prop:value=move||query.with(|q|if q.max_ply==0{String::new()}else{q.max_ply.to_string()}) on:input=move|e|query.update(|q|q.max_ply=event_target_value(&e).parse().unwrap_or(0))/></label>
    </div>
    <button class="research-current" hidden=move||scope()!=Scope::Novelty disabled=move||ctx.analysis.selected_game_id.get().is_none() on:click=move |_|query.update(|q|q.game=ctx.analysis.selected_game_id.get_untracked())>{tr("plus.activegame")}</button>
    <small>{move||tr(if scope()==Scope::Novelty{"plus.novelhelp"}else{"plus.scopehelp"})}</small>
    <button class="primary research-run" disabled=move||busy.get() on:click=move |_|run(0)>{move||tr(if busy.get(){"train.loading"}else{"plus.run"})}</button>
    <span role="alert">{move||message.get()}</span>
    {move||report.with(|data|{
        let (q,r)=data.as_ref()?;
        let pages=RwSignal::new(20usize);
        let games=StoredValue::new(r.examples.clone());
        Some(view!{<div class="research-results">
        {r.examples.is_empty().then(||view!{<p class="research-empty">{tr(if q.scope==Scope::Novelty{"plus.nodeviation"}else{"plus.emptysearch"})}</p>})}
        <strong class="research-total">{r.total.games()}" / "{r.sampled}" · "{score(&r.total)}</strong>
        {let offset=q.offset;let limited=r.limited;
        (offset>0||limited).then(||view!{<div>
        <button disabled=offset==0 on:click=move |_|run(offset.saturating_sub(500))>{tr("plus.earlier")}</button>
        <span>{offset+1}" – "{offset+r.sampled as u32}</span>
        <button disabled=!limited on:click=move |_|run(offset.saturating_add(500))>{tr("plus.older")}</button>
        </div>})}
        {r.limited.then(||tr("plus.limit"))}
        <div><button disabled=r.examples.is_empty() on:click=move |_|{
            let Some(file)=ctx.library.db_list.with_untracked(|v|model::open_database(v)) else{return};
            let ids=report.with_untracked(|r|r.as_ref().map(|(_,r)|r.examples.iter().map(|e|e.game).collect::<Vec<_>>()).unwrap_or_default());
            let version=epoch.get_untracked();
            tasks.spawn(async move{
                let answer=api::bulk(ids,rbc_wire::bulk::Action::Export,&api::encode(&file)).await;
                if epoch.try_get_untracked()==Some(version){match answer{Ok(r)=>if let Some(pgn)=r.pgn{model::download("research.pgn",&pgn)},Err(e)=>message.set(e)}}
            });
        }>"PGN"</button>{["csv","json","epd"].into_iter().map(|ext|view!{<button disabled=r.examples.is_empty() on:click=move |_|report.with_untracked(|data|if let Some((q,r))=data{export(q,r,ext)})>{ext.to_uppercase()}</button>}).collect_view()}</div>
        <h4>{tr(if q.scope==Scope::Opponent{"plus.lines"}else{"plus.replies"})}</h4>
        {r.groups.iter().take(20).map(|g|{let (id,ply)=(g.game,g.ply);view!{<button class="research-group" on:click=move |_|open(id,ply)><span>{g.label.clone()}</span><small>{g.score.games()}" · "{score(&g.score)}</small></button>}}).collect_view()}
        <h4>{tr("plus.games")}</h4>
        {move||games.with_value(|rows|rows.iter().take(pages.get()).map(|e|{
            let (id,ply)=(e.game,e.ply);let replies=e.replies.iter().take(12).map(|(m,n)|format!("{m} × {n}")).collect::<Vec<_>>().join(" · ");
            let fen=e.fen.clone();
            view!{<div class="research-hit"><button class="research-example" on:click=move |_|open(id,ply)><strong>{format!("#{id} · {} · {} · {}",e.players,e.date,e.result)}</strong>
            <span>{format!("({ply}) {}",e.line)}</span><small>{replies}</small></button>
            <button class="research-spar" on:click=move |_|{
                let mut doc=crate::handoff::Document::analysis(ctx);
                doc.start=fen.clone();doc.fen=fen.clone();doc.variant="standard".into();doc.moves.clear();doc.ply=0;doc.flipped= !model::white_to_move(&fen);
                doc.transfer(ctx,crate::handoff::Target::Spar);
            }>{tr("plan.spar")}</button></div>}
        }).collect_view())}
        <button hidden=move||pages.get().ge(&games.with_value(Vec::len)) on:click=move |_|pages.update(|n|*n+=20)>{tr("plus.more")}</button>
        </div>})
    })}
    </section>}
}
