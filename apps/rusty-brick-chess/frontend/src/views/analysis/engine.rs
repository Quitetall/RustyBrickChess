//! The Engine pane: a game against the engine, the evaluation and lines of
//! the board's position from your engines and the cloud, and the endgame
//! tablebase.

use super::preview::Preview;
use crate::i18n;
use crate::model::*;
use crate::views::{AnalysisState, AppState};
use leptos::prelude::*;

pub(super) fn engine(
    ctx: AppState,
    preview: Preview,
    tasks: crate::latest::Tasks,
) -> impl IntoView {
    let AnalysisState {
        analysis,
        analyzing,
        cloud,
        engine_results,
        lines,
        play_as,
        tb_result,
        tb_status,
        thinking,
        variant_only,
        vs_engine,
        ..
    } = ctx.analysis;
    let language = ctx.settings.language;
    let choose_side = crate::handlers::choose_side(ctx);
    let fetch_cloud = crate::handlers::fetch_cloud(ctx);
    let fetch_engine_lines = crate::handlers::fetch_engine_lines(ctx);
    let fetch_lines = crate::handlers::fetch_lines(ctx);
    let probe_tablebase = crate::handlers::probe_tablebase(ctx);
    let run_analysis = crate::handlers::run_analysis(ctx);
    let toggle_vs_engine = crate::handlers::toggle_vs_engine(ctx);
    view! {
           <div hidden=move || !matches!(ctx.analysis.board_variant.get().as_str(),"standard"|"chess"|"chess960"|"")>{crate::views::profiles::picker(ctx,ctx.settings.analysis_profile)}</div>
           <details class="engine-play-options" open=move ||vs_engine.get()><summary>{move ||i18n::t(&language.get(),"analysis.play_engine")}</summary>
           <div class="row-btns">
               <label class="checkline">
                   <input
                       type="checkbox"
                       prop:checked=move || vs_engine.get()
                       disabled=move || variant_only.get()
                       on:change=toggle_vs_engine
                   />
                   {move || i18n::t(&language.get(), "analysis.play_engine")}
               </label>
               <select
                   prop:value=move || play_as.get()
                   on:change=choose_side
               >
                   <option value="white">
                       {move || i18n::t(&language.get(), "analysis.you_white")}
                   </option>
                   <option value="black">
                       {move || i18n::t(&language.get(), "analysis.you_black")}
                   </option>
               </select>
               {crate::views::layouts::link(ctx,Tab::Engines,"settings.engines")}
               {move || thinking.get().then(|| view! {
                   <span class="muted">
                       {i18n::t(&language.get(), "analysis.engine_thinking")}
                   </span>
               })}
           </div>
           </details>
           <div class="eval-card">
               {move || {
                   analysis
                       .get()
                       .map(|a| {
                           view! {
                               {crate::views::backlog::provenance(ctx,&a)}<div class="eval-score">{score_text(a.score_cp, a.mate)}</div>
                               <div class="muted">{i18n::tf(&language.get(), "analysis.depth", &[("n", a.depth.to_string())])}</div>
                           }
                           .into_any()
                       })
                       .unwrap_or_else(|| {
                           view! { <div class="muted">{i18n::t(&language.get(), "analysis.no_analysis")}</div> }.into_any()
                       })
               }}
           </div>
           {move || {
               cloud
                   .get()
                   .map(|c| {
                       if !c.available {
                           return view! {
                               <div class="muted">
                                   {i18n::t(&language.get(), "analysis.cloud_missing")}
                               </div>
                           }
                               .into_any();
                       }
                       let score = score_text(c.cp, c.mate);
                       view! {
                           <div class="engine-body">
                               <div class="best">{i18n::tf(&language.get(), "analysis.cloud", &[("score", score)])}</div>
                               <div class="muted">
                                   {i18n::tf(&language.get(), "analysis.cloud_depth", &[
                                       ("depth", c.depth.unwrap_or(0).to_string()),
                                       ("knodes", c.knodes.unwrap_or(0).to_string()),
                                   ])}
                               </div>
                               {preview.button(c.pv)}
                           </div>
                       }
                           .into_any()
                   })
           }}
           <div class="row-btns">
               <button on:click=run_analysis disabled=move || analyzing.get() || variant_only.get()>
                   {move || {
                       if analyzing.get() {
                           i18n::t(&language.get(), "analysis.analyzing")
                       } else {
                           i18n::t(&language.get(), "analysis.analyze")
                       }
                   }}
               </button>{move ||analyzing.get().then(||view!{
    <button type="button" class="stop-search" on:click=move |_|crate::handlers::stop_analysis(ctx)>{i18n::t(&language.get(),"play.stop")}</button>})}
               <button disabled=move ||!matches!(ctx.analysis.board_variant.get().as_str(),"standard"|"chess"|"") on:click=move |_|crate::handoff::Document::analysis(ctx).transfer(ctx,crate::handoff::Target::Spar)>{move || i18n::t(&language.get(), "practice.spar_from_here")}</button>
               <button on:click=fetch_lines disabled=move || variant_only.get()>
                   {move || i18n::t(&language.get(), "analysis.lines")}
               </button>
               <button on:click=fetch_engine_lines disabled=move || variant_only.get()>
                   {move || i18n::t(&language.get(), "analysis.all_engines")}
               </button>
               <button on:click=fetch_cloud>
                   {move || i18n::t(&language.get(), "analysis.cloud_eval")}
               </button>
               <button disabled=move ||!matches!(ctx.analysis.board_variant.get().as_str(),"standard"|"chess"|"") on:click=move |_|crate::handoff::Document::analysis(ctx).transfer(ctx,crate::handoff::Target::Explorer)>{move || i18n::t(&language.get(), "analysis.open_openings")}</button>
           </div>
           {crate::views::backlog::panel(ctx,tasks,true)}{move || {
               let list = engine_results.get();
               if list.is_empty() {
                   return None;
               }
               Some(view! {
                   <div class="lines">
                       {list
                           .into_iter()
                           .map(|engine| {
                               view! {
                                   <div class="engine-group">
                                       <div class="panel-sub">{engine.name.clone()}</div>
                                       {engine.lines.first().map(|line|crate::views::backlog::provenance(ctx,line))}{match engine.error {
                                           Some(error) => view! {
                                               <div class="muted">{error}</div>
                                           }.into_any(),
                                           None => view! {
                                               {engine
                                                   .lines
                                                   .into_iter()
                                                   .map(|l| {
                                                       let score = score_text(l.score_cp, l.mate);
                                                       view! {
                                                           <div class="line">
                                                               <span class="line-score">{score}</span>
                                                               {preview.button(l.pv)}
                                                           </div>
                                                       }
                                                   })
                                                   .collect_view()}
                                           }.into_any(),
                                       }}
                                   </div>
                               }
                           })
                           .collect_view()}
                   </div>
               })
           }}
           {move || {
               let ls = lines.get();
               if ls.is_empty() {
                   return None;
               }
               Some(view! {
                   <div class="lines">
                       {ls.first().map(|line|crate::views::backlog::provenance(ctx,line))}{ls
                           .into_iter()
                           .map(|l| {
                               let score = score_text(l.score_cp, l.mate);
                               view! {
                                   <div class="line">
                                       <span class="line-score">{score}</span>
                                       {preview.button(l.pv)}
                                   </div>
                               }
                           })
                           .collect_view()}
                   </div>
               })
           }}
           {move || {
               analysis
                   .get()
                   .map(|a| {
                       view! {
                           <div class="engine-body">
                               <div class="best">{i18n::tf(&language.get(), "analysis.best", &[("move", a.best_move.clone())])}</div>
                               {preview.button(a.pv)}
                               <div class="muted">
                                   {a.nodes.map(|n| i18n::tf(&language.get(), "analysis.nodes", &[("n", n.to_string())])).unwrap_or_default()}
                               </div>
                           </div>
                       }
                   })
           }}
           <div class="panel-sub">{move || i18n::t(&language.get(), "analysis.tablebase")}</div>
           <div class="row-btns">
               <button on:click=probe_tablebase>{move || i18n::t(&language.get(), "tb.probe")}</button>
               <span class="muted">{move || tb_status.get()}</span>
           </div>
           {move || {
               tb_result
                   .get()
                   .map(|t| {
                       let wdl = match t.wdl.as_str() {
                           "win" => i18n::t(&language.get(), "tb.win"),
                           "cursed-win" => i18n::t(&language.get(), "tb.cursed"),
                           "draw" => i18n::t(&language.get(), "db.draw"),
                           "blessed-loss" => i18n::t(&language.get(), "tb.blessed"),
                           "loss" => i18n::t(&language.get(), "tb.loss"),
                           other => other,
                       };
                       view! {
                           <div class="engine-body">
                               <div class="best">{i18n::tf(&language.get(), "tb.pieces", &[("wdl", wdl.to_owned()), ("n", t.pieces.to_string())])}</div>
                               <div class="muted">
                                   {t.best_move.clone().map(|m| i18n::tf(&language.get(), "tb.best", &[("move", m)])).unwrap_or_default()}
                               </div>
                               <div class="muted">{i18n::tf(&language.get(), "tb.tables", &[("path", t.path.clone())])}</div>
                           </div>
                       }
                   })
           }}
       }
}
