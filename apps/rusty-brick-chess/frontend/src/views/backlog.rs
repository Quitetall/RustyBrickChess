//! Shared between the engine manager and Advanced Analysis.
use crate::{
    api, i18n,
    latest::{Latest, Tasks},
    views::AppState,
};
use leptos::prelude::*;

pub(super) fn provenance(ctx: AppState, line: &api::EngineLine) -> impl IntoView + use<> {
    let lang = ctx.settings.language;
    line.source.clone().map(|s|{
 let label=if s.cached{"cache.hit"}else{"cache.live"};
 let engine=line.engine.clone();
 let version=line.version.clone();
 let stamp=js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(s.saved_at as f64*1000.)).to_iso_string().as_string().unwrap_or_default();
 view!{<details class="analysis-source"><summary>{move||i18n::t(&lang.get(),label)}</summary>
 <small>{engine}" "{version}" · "{stamp}</small><code>{s.binary}</code>
 {s.options.into_iter().map(|cmd|view!{<code>{cmd}</code>}).collect_view()}</details>}
 })
}

fn open_position(ctx: AppState, item: &api::QueueItem) {
    let request = &item.request;
    let doc = crate::handoff::Document {
        source: crate::handoff::Source::Analysis {
            workspace: 0,
            board: None,
            game: None,
            node: String::new(),
        },
        database: None,
        title: format!("{} · #{}", item.engine, item.id),
        start: request.fen.clone(),
        fen: request.fen.clone(),
        variant: request.variant.clone().unwrap_or_else(|| "standard".into()),
        moves: vec![],
        ply: 0,
        flipped: false,
        note: Default::default(),
    };
    doc.analyze(ctx, false);
}

pub(super) fn panel(ctx: AppState, tasks: Tasks, can_queue: bool) -> impl IntoView {
    let language = ctx.settings.language;
    let tr = move |key: &'static str| i18n::t(&language.get(), key);
    let open = RwSignal::new(false);
    let current = RwSignal::new(None::<api::QueueOverview>);
    let busy = RwSignal::new(false);
    let confirm = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let latest = Latest::new();
    let refresh = move || {
        if busy.get_untracked() {
            return;
        }
        let ticket = latest.ticket();
        tasks.spawn(async move {
            let result = api::queue_overview().await;
            if ticket.current() {
                match result {
                    Ok(value) => current.set(Some(value)),
                    Err(e) => error.set(e),
                }
            }
        });
    };
    let update = move |action: api::QueueAction| {
        latest.cancel();
        busy.set(true);
        error.set(String::new());
        confirm.set(false);
        tasks.spawn(async move {
            let result = api::change_queue(action).await;
            busy.set(false);
            match result {
                Ok(value) => current.set(Some(value)),
                Err(e) => error.set(e),
            }
        });
    };
    tasks.spawn(async move {
        loop {
            gloo_timers::future::TimeoutFuture::new(1700).await;
            if open.get_untracked() {
                refresh();
            }
        }
    });
    let add = move |_| {
        let position = ctx.analysis.analysis_position.get_untracked();
        let selected = ctx.settings.analysis_profile.get_untracked();
        let (engines, depth, lines) = super::profiles::search(ctx, &position.variant, &selected, 3);
        open.set(true);
        update(api::QueueAction::Add(api::AnalyzeBody {
            fen: position.fen,
            variant: Some(position.variant),
            depth: Some(depth),
            lines: Some(lines),
            engines,
        }));
    };
    let disabled = move || busy.get();
    view! {
    <section class="analysis-queue">
    <div class="queue-actions">
    <button class="queue-toggle" aria-expanded=move||open.get().to_string() on:click=move |_|{
    open.update(|v| *v = !*v);
    if open.get_untracked(){refresh();}
    }>{move||tr("cache.queue")}{move||if open.get(){" ▴"}else{" ▾"}}</button>
    {can_queue.then(||view!{<button class="queue-add" disabled=move||busy.get()||ctx.analysis.analysis_position.get().fen.is_empty() on:click=add>{move||tr("cache.add")}</button>
    <button class="queue-fresh" disabled=move||ctx.analysis.analyzing.get()||ctx.analysis.variant_only.get() on:click=crate::handlers::analyze_fresh(ctx)>{move||tr("cache.fresh")}</button>})}
    </div>
    <div hidden=move||!open.get() class="queue-body">
    {super::feedback::status("job-message",error)}
    <div class="queue-actions">
    <small>{move||current.with(|c|c.as_ref().map(|v|i18n::tf(&language.get(),"cache.count",&[("n",v.entries.to_string())])))}</small>
    <button disabled=disabled class="clear-cache" on:click=move |_|{
    if confirm.get_untracked(){update(api::QueueAction::Clear)}else{confirm.set(true)}
    }>{move||tr(if confirm.get(){"cache.confirm"}else{"cache.clear"})}</button>
    {move||confirm.get().then(||view!{<button on:click=move |_|confirm.set(false)>{tr("common.cancel")}</button>})}
    </div>
    <small class="muted">{move||tr("cache.help")}</small>
    {move||current.with(|c|c.as_ref().is_some_and(|v|v.items.is_empty())).then(||view!{<p>{tr("cache.empty")}</p>})}
    <For each=move||current.with(|c|c.as_ref().map(|v|v.items.clone()).unwrap_or_default()) key=|item|(item.id,item.status.clone()) children=move |item|{
    let id=item.id;
    let key=match item.status.as_str(){"pending"=>"cache.pending","done"=>"cache.done","interrupted"=>"cache.interrupted","cancelled"=>"cache.cancelled",_=>"cache.failed"};
    let request=item.request.clone();
    let open_item=item.clone();
    view!{<article class="queued-position" data-state=item.status.clone()>
    <div class="queue-actions"><strong>{item.engine}" · #"{id}</strong><span>{move||tr(key)}</span></div>
    <small>{move||i18n::tf(&language.get(),"cache.params",&[("d",item.request.depth.unwrap_or_default().to_string()),("n",item.request.lines.unwrap_or_default().to_string())])}</small>
    <code>{item.request.fen}</code>
    {item.error}
    {item.results.first().map(|line|provenance(ctx,line))}
    {item.results.into_iter().map(|line|view!{<div class="queued-line"><strong>{crate::model::score_text(line.score_cp,line.mate)}</strong><code>{line.pv.join(" ")}</code></div>}).collect_view()}
    <div class="queue-actions">
    <button class="queue-open" on:click=move |_|open_position(ctx,&open_item)>{move||tr("cache.open")}</button>
    {if item.status=="pending"{view!{<button class="queue-stop" disabled=disabled on:click=move |_|update(api::QueueAction::Stop(id))>{move||tr("play.stop")}</button>}.into_any()}else{view!{
    <button class="queue-retry" disabled=disabled on:click=move |_|update(api::QueueAction::Add(request.clone()))>{move||tr("cache.retry")}</button>
    <button class="queue-remove" disabled=disabled on:click=move |_|update(api::QueueAction::Remove(id))>{move||tr("cache.remove")}</button>
    }.into_any()}}
    </div></article>}
    }/>
    </div>
    </section>
    }
}
