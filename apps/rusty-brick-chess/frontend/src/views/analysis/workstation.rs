//! Each engine owns one cancellable search. A pinned panel never follows a
//! different board, and a result is actionable only at its original cursor.
use super::{Pane, Preview, is_detailed};
use crate::{
    api, handlers, i18n,
    latest::{Search, Tasks, spawn_detached},
    model::{self, AnalysisPosition},
    views::{AppState, profiles},
};
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Once,
    Follow,
    Paused,
}

#[derive(Clone, Copy)]
struct Panel {
    choice: RwSignal<String>,
    unit: RwSignal<String>,
    value: RwSignal<u32>,
    count: RwSignal<u32>,
    pinned: RwSignal<Option<AnalysisPosition>>,
    mode: RwSignal<Mode>,
    request: RwSignal<u32>,
    busy: RwSignal<bool>,
    result: RwSignal<Vec<api::EngineLine>>,
    error: RwSignal<String>,
}
impl Panel {
    fn new(depth: u32) -> Self {
        Self {
            choice: RwSignal::new(String::new()),
            unit: RwSignal::new("depth".to_owned()),
            value: RwSignal::new(depth),
            count: RwSignal::new(3),
            pinned: RwSignal::new(None),
            mode: RwSignal::new(Mode::Once),
            request: RwSignal::new(0),
            busy: RwSignal::new(false),
            result: RwSignal::new(vec![]),
            error: RwSignal::new(String::new()),
        }
    }
    fn bounds(self) -> (u32, u32, u32) {
        match self.unit.get().as_str() {
            "ms" => (50, 30000, 1000),
            "nodes" => (1, 100_000_000, 100000),
            _ => (1, 30, 15),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Query {
    position: AnalysisPosition,
    choice: String,
    unit: String,
    value: u32,
    count: u32,
}

fn drive(ctx: AppState, tasks: Tasks, panel: Panel, visible: Signal<bool>) -> Memo<Query> {
    let search = Search::new();
    let query = Memo::new(move |_| Query {
        position: panel
            .pinned
            .get()
            .unwrap_or_else(|| ctx.analysis.analysis_position.get()),
        choice: panel.choice.get(),
        unit: panel.unit.get(),
        value: panel.value.get(),
        count: panel.count.get(),
    });
    Effect::new(move |previous: Option<(Query, u32)>| {
        let q = query.get();
        let click = panel.request.get();
        let mode = panel.mode.get();
        let active = visible.get();
        let changed = previous.as_ref().is_none_or(|(last, _)| *last != q);
        let manual = previous.is_some_and(|(_, last)| click != last);
        search.cancel();
        panel.busy.set(false);
        if changed || manual {
            panel.result.set(vec![]);
            panel.error.set(String::new());
        }
        let next = (q.clone(), click);
        if !active || q.position.fen.is_empty() || (!manual && mode != Mode::Follow) {
            return next;
        }
        let standard = matches!(
            q.position.variant.as_str(),
            "standard" | "chess" | "chess960" | ""
        );
        if !standard && !q.choice.is_empty() {
            panel
                .error
                .set(i18n::t(&ctx.settings.language.get_untracked(), "lab.variant").into());
            return next;
        }
        panel.busy.set(true);
        tasks.spawn(search.until_cancelled(async move {
            if !manual {
                gloo_timers::future::TimeoutFuture::new(240).await;
            }
            let body = api::AnalyzeBody {
                fen: q.position.fen.clone(),
                variant: Some(q.position.variant.clone()),
                engines: if q.choice.is_empty() {
                    api::Engines::Default
                } else {
                    api::Engines::Named(q.choice.clone())
                },
                depth: (q.unit == "depth").then_some(q.value),
                lines: Some(q.count),
            };
            let budget = (q.unit != "depth").then(|| format!("{}={}", q.unit, q.value));
            let answer =
                api::limited_post::<api::AnalyzeReply>(&body, false, false, budget.as_deref())
                    .await
                    .and_then(api::AnalyzeReply::lines);
            if query.get_untracked() != q {
                return;
            }
            panel.busy.set(false);
            match answer {
                Ok(lines) => panel.result.set(lines),
                Err(e) => panel.error.set(e),
            }
        }));
        next
    });
    query
}

pub(super) fn workspace(
    ctx: AppState,
    preview: Preview,
    tasks: Tasks,
    shown: RwSignal<Pane>,
    reviewing: Signal<bool>,
    score: RwSignal<Option<(AnalysisPosition, api::EngineLine)>>,
) -> impl IntoView {
    let language = ctx.settings.language;
    let compare = RwSignal::new(false);
    let enabled = Signal::derive(move || {
        is_detailed(ctx)
            && shown.get() == Pane::Engine
            && !reviewing.get()
            && !ctx.analysis.vs_engine.get()
    });
    let depth = ctx.settings.settings_depth.get_untracked().clamp(1, 30);
    let first = Panel::new(depth);
    let second = Panel::new(depth);
    let a = drive(ctx, tasks, first, enabled);
    let b = drive(
        ctx,
        tasks,
        second,
        Signal::derive(move || enabled.get() && compare.get()),
    );
    Effect::new(move |_| {
        let current = a.get().position;
        let line = first.result.with(|lines| lines.first().cloned());
        score.set(line.map(|line| (current, line)));
    });
    let active = ctx.shell.active_ws;
    Effect::new(move |previous: Option<u32>| {
        let key = active.get();
        if previous.is_some_and(|old| old != key) {
            for panel in [first, second] {
                panel.mode.set(Mode::Once);
                panel.pinned.set(None);
                panel.result.set(vec![]);
                panel.error.set(String::new());
            }
            compare.set(false);
        }
        key
    });
    view! {
    <section class="engine-lab" hidden=move||ctx.analysis.vs_engine.get()>
    <div class="lab-heading"><strong>{move||i18n::t(&language.get(),"lab.title")}</strong>
    <button class="lab-compare" aria-pressed=move||compare.get().to_string() on:click=move |_|{
    if !compare.get_untracked()&&second.choice.with_untracked(String::is_empty){
    let choices=profiles::choices(&ctx.settings.engines.get_untracked());
    let current=first.choice.get_untracked();
    let path=if current.is_empty(){ctx.settings.settings_engine.get_untracked()}else{current};
    if let Some((key,_))=choices.into_iter().find(|(id,_)|*id!=path){second.choice.set(key);}
    }
    compare.update(|v| *v = !*v);
    }>{move||i18n::t(&language.get(),if compare.get(){"lab.single"}else{"lab.compare"})}</button></div>
    {controls(ctx,preview,first,a,"A")}
    <div hidden=move||!compare.get()>{controls(ctx,preview,second,b,"B")}</div>
    </section>
    }
}

fn controls(
    ctx: AppState,
    preview: Preview,
    p: Panel,
    query: Memo<Query>,
    label: &'static str,
) -> impl IntoView {
    let language = ctx.settings.language;
    let tr = move |key: &'static str| i18n::t(&language.get(), key);
    let current = move || query.get().position == ctx.analysis.analysis_position.get();
    let pin = move |_| {
        if p.pinned.get_untracked().is_some() {
            p.pinned.set(None)
        } else {
            p.pinned
                .set(Some(ctx.analysis.analysis_position.get_untracked()));
        }
    };
    view! {
    <section class="lab-panel" data-engine=label>
    <div class="lab-selector"><strong>{label}</strong>
    <select class="lab-engine" aria-label=move||tr("lab.engine") prop:value=move||p.choice.get() on:change=move |ev|p.choice.set(event_target_value(&ev))>
    <option value="">{move||tr("play.default_engine")}</option>
    {move||profiles::choices(&ctx.settings.engines.get()).into_iter().map(|(key,name)|view!{
    <option selected=key==p.choice.get() value=key.clone()>{name}</option>}).collect_view()}
    </select>
    <button class="lab-pin" aria-pressed=move||p.pinned.get().is_some().to_string() on:click=pin>{move||tr(if p.pinned.get().is_some(){"lab.unpin"}else{"lab.pin"})}</button>
    </div>
    {move||p.pinned.get().map(|pos|view!{<details class="lab-pin-info"><summary>{i18n::tf(&language.get(),"lab.pinned",&[("ply",pos.ply.to_string())])}</summary><code class="lab-fen">{pos.fen}</code></details>})}
    <div class="lab-limits">
    <label>{move||tr("lab.limit")}<select class="lab-unit" prop:value=move||p.unit.get() on:change=move|ev|{
    p.unit.set(event_target_value(&ev));p.value.set(p.bounds().2);
    }>
    <option value="depth">{move||tr("lab.depth")}</option>
    <option value="ms">{move||tr("lab.time")}</option>
    <option value="nodes">{move||tr("lab.nodes")}</option>
    </select></label>
    <label>{move||tr("lab.value")}<input type="number" class="lab-value" min=move||p.bounds().0 max=move||p.bounds().1 prop:value=move||p.value.get().to_string() on:change=move|ev|{
    let (min,max,default)=p.bounds();let n=event_target_value(&ev).parse::<u32>().unwrap_or(default).clamp(min,max);
    p.value.set(n);event_target::<web_sys::HtmlInputElement>(&ev).set_value(&n.to_string());
    }/></label>
    <label>{move||tr("analysis.lines")}<select class="lab-count" prop:value=move||p.count.get().to_string() on:change=move|ev|p.count.set(event_target_value(&ev).parse::<u32>().unwrap_or(1).clamp(1,8))>
    {(1..=8).map(|n|view!{<option value=n.to_string() selected=n==3>{n}</option>}).collect_view()}
    </select></label>
    </div>
    <div class="lab-actions">
    <button class="lab-run" hidden=move||p.mode.get()==Mode::Follow disabled=move||p.busy.get() on:click=move |_|{p.mode.set(Mode::Once);p.request.update(|n|*n=n.wrapping_add(1));}>{move||tr("lab.run")}</button>
    <button class="lab-follow" aria-pressed=move||(p.mode.get()==Mode::Follow).to_string() on:click=move |_|p.mode.update(|mode|*mode=if *mode==Mode::Follow{Mode::Paused}else{Mode::Follow})>
    {move||tr(match p.mode.get(){Mode::Once=>"lab.follow",Mode::Follow=>"lab.pause",Mode::Paused=>"lab.resume"})}</button>
    {move||p.busy.get().then(||view!{<button class="lab-stop" on:click=move |_|p.mode.set(Mode::Paused)>{tr("play.stop")}</button>})}
    </div>
    <div role="status" class="lab-status">{move||if p.busy.get(){tr("analysis.analyzing").to_owned()}else{p.error.get()}}</div>
    {move||{
    let lines=p.result.get();
    let position=query.get().position;
    let here=current();
    let saved=ctx.analysis.selected_game_id.get();
    let info=lines.first().map(|line|{
    let depth=line.depth.to_string();
    let nodes=line.nodes.unwrap_or_default().to_string();
    view!{<div class="lab-meta">{i18n::tf(&language.get(),"lab.stats",&[("depth",depth),("nodes",nodes)])}{crate::views::backlog::provenance(ctx,line)}</div>}
    });
    view!{ {info}
    {lines.into_iter().map(|line|{
    let pos=position.clone();let moves=line.pv;
    let legal=crate::review::play_line(&pos.fen,&moves,&pos.variant).is_some()&&!moves.is_empty()&&moves.len()<=128;
    let disabled = !here || !legal;let caption=crate::review::line_text(&pos.fen,&moves,&pos.variant).unwrap_or_else(||moves.join(" "));
    view!{<div class="lab-line">
    <strong>{model::score_text(line.score_cp,line.mate)}</strong>
    {if here{preview.button(moves.clone()).into_any()}else{view!{<span>{caption}</span>}.into_any()}}
    <button class="lab-insert" disabled=disabled title=move||tr(if !here{"lab.away"}else if saved.is_some(){"lab.insert"}else{"lab.copy"}) on:click=move |_|insert(ctx,&pos,&moves,saved)>
    {move||tr(if saved.is_some(){"lab.insert"}else{"lab.copy"})}</button>
    </div>}
    }).collect_view()}
    }
    }}
    </section>
    }
}

fn insert(ctx: AppState, pos: &AnalysisPosition, moves: &[String], game: Option<i64>) {
    if ctx.analysis.analysis_position.get_untracked() != *pos
        || ctx.analysis.selected_game_id.get_untracked() != game
    {
        return;
    }
    let Some(line) = crate::review::play_line(&pos.fen, moves, &pos.variant) else {
        return;
    };
    let Some((_, final_fen)) = line.last().cloned() else {
        return;
    };
    let sans: Vec<_> = line.into_iter().map(|(played, _)| played.san).collect();
    let Some(id) = game else {
        let mut doc = crate::handoff::Document::analysis(ctx);
        if doc.replay().is_none() {
            doc.start = pos.fen.clone();
            doc.moves.clear();
            doc.ply = 0;
        }
        doc.moves.truncate(doc.ply);
        doc.moves.extend(sans);
        doc.ply = doc.moves.len();
        doc.fen = final_fen;
        doc.note = Default::default();
        doc.analyze(ctx, true);
        return;
    };
    // Board arrows can move the cursor without selecting a tree button.
    // Match the displayed path, including the branch, before committing it.
    let doc = crate::handoff::Document::analysis(ctx);
    let parent = if pos.ply == 0 {
        String::new()
    } else {
        let Some(game) = ctx.analysis.game_detail.get_untracked() else {
            return;
        };
        let nodes = api::parse_movetext(game.movetext.as_deref().unwrap_or_default());
        let items = model::tree_items(&nodes);
        let Some(path) = items.iter().enumerate().find_map(|(index, item)| {
            (item.ply + 1 == pos.ply
                && Some(model::tree_line(&items, index).as_slice()) == doc.moves.get(..pos.ply))
            .then(|| item.path.clone())
        }) else {
            ctx.shell
                .status
                .set(i18n::t(&ctx.settings.language.get_untracked(), "handoff.stale").into());
            return;
        };
        path
    };
    let target = pos.clone();
    let body = rbc_wire::AddEngineLine {
        parent,
        fen: pos.fen.clone(),
        moves: sans,
    };
    spawn_detached(async move {
        match api::insert_engine_line(id, body).await {
            Ok(added)
                if ctx.analysis.analysis_position.get_untracked() == target
                    && ctx.analysis.selected_game_id.get_untracked() == Some(id) =>
            {
                let nodes = api::parse_movetext(added.game.movetext.as_deref().unwrap_or_default());
                let items = model::tree_items(&nodes);
                handlers::adopt_detail(ctx)(added.game);
                if let Some(i) = items.iter().position(|item| item.path == added.path) {
                    handlers::select_node(ctx)(&items, i);
                }
                handlers::reload(ctx)();
                ctx.shell.status.set(
                    i18n::t(&ctx.settings.language.get_untracked(), "lab.inserted").to_owned(),
                );
            }
            Ok(_) => {}
            Err(e) => ctx.shell.status.set(e),
        }
    });
}
