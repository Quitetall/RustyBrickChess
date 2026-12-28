//! The Analysis page: the board column, then a panel with a simple and a
//! detailed layout (tabs for the engine, the explorer, tools and notes), and
//! the dock.

mod board;
mod dock;
mod editor;
mod engine;
pub(crate) mod explorer;
mod notes;
mod preview;
mod tools;
mod tree;
mod workstation;

use crate::i18n;
use crate::latest::Tasks;
use crate::model::*;
use crate::views::{AnalysisState, AppState};
use leptos::prelude::*;
use preview::Preview;

/// The tabs of the detailed layout.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Engine,
    Explorer,
    Notes,
    Tools,
}

impl Pane {
    /// Its `data-pane` and `data-pane-tab`, which the browser suites read.
    fn key(self) -> &'static str {
        match self {
            Pane::Engine => "engine",
            Pane::Explorer => "explorer",
            Pane::Notes => "notes",
            Pane::Tools => "tools",
        }
    }
}

pub fn analysis(ctx: AppState) -> impl IntoView {
    // Erase the large pane tuples at their boundaries. Keeping every pane's
    // handlers inline in one return value can exhaust the WASM stack on mount.
    let tasks = Tasks::new();
    let language = ctx.settings.language;
    // Inline review leaves the recorded board, tree and notes mounted. The
    // existing Review workspace action stays available for a separate tab.
    let reviewing = RwSignal::new(None::<(u32, i64)>);
    let in_review = move || {
        reviewing.get().is_some_and(|(key, id)| {
            ctx.shell.active_ws.get() == key && ctx.analysis.selected_game_id.get() == Some(id)
        })
    };
    let select_mode = move |detailed| {
        reviewing.set(None);
        let active = ctx.shell.active_ws.get_untracked();
        ctx.analysis.detailed_workspaces.update(|set| {
            if detailed {
                set.insert(active);
            } else {
                set.remove(&active);
            }
        });
    };
    let origin = crate::handoff::origin(ctx);
    let simple_explorer = RwSignal::new(false);
    let coach_open = RwSignal::new(false);
    let mounted = RwSignal::new(false);
    Effect::new(move |_| {
        if ctx.shell.ask_on_open.get() {
            ctx.shell.ask_on_open.set(false);
            if ctx.show_coach() {
                mounted.set(true);
                coach_open.set(true);
            }
        }
    });
    let preview = Preview::new(ctx);
    let panel_score = RwSignal::new(None);
    let shown = RwSignal::new(if ctx.editor.editor_open.get_untracked() {
        Pane::Tools
    } else {
        Pane::Engine
    });
    Effect::new(move |previous: Option<(u32, bool)>| {
        let request = ctx.analysis.tool_request.get();
        if previous.is_some_and(|last| last != request) {
            shown.set(Pane::Tools);
            coach_open.set(false);
            request_animation_frame(move || {
                let selector = if request.1 {
                    ".analysis .repertoire-group"
                } else {
                    ".analysis .editor-launch"
                };
                if let Ok(Some(control)) = document().query_selector(selector) {
                    if request.1 {
                        let _ = control.set_attribute("open", "");
                    }
                    control.scroll_into_view();
                }
            });
        }
        request
    });
    view! {
        <section class="analysis" hidden=in_review data-layout=move || if is_detailed(ctx) { "advanced-board" } else { "board" } data-analysis-mode=move || if is_detailed(ctx) { "detailed" } else { "simple" }>
            {super::layouts::advanced(board::column(ctx,preview,panel_score).into_any(),view!{
                {mode_bar(ctx,move ||Some(is_detailed(ctx)),move |detailed|{
                    coach_open.set(false);
                    select_mode(detailed);
                },move ||ctx.analysis.selected_game_id.get(),move ||{
                    if let Some(id)=ctx.analysis.selected_game_id.get_untracked(){
                        reviewing.set(Some((ctx.shell.active_ws.get_untracked(),id)));
                    }
                })}
                <button class="coach-launch" hidden=move ||!ctx.show_coach() aria-pressed=move ||coach_open.get().to_string()
                    on:click=move |_|{ctx.dock.dock.set(None);if !mounted.get_untracked(){mounted.set(true);};coach_open.update(|v|*v = !*v)}>
                    {super::icons::icon("assistant")}{move ||i18n::t(&language.get(),"review.coach")}
                </button>
                {move ||{
                    if !mounted.get()||in_review(){return None}
                    let scope=ctx.analysis.selected_game_id.get().map_or_else(||format!("analysis:{}",ctx.shell.active_ws.get()),|id|format!("game:{id}"));
                    Some(super::assistant::panel(ctx,scope,Signal::derive(move ||ctx.analysis.fen.get()),Signal::derive(move ||ctx.analysis.selected_pgn.get())))
                }}
                <button class="coach-tools" hidden=move ||!coach_open.get() || !is_detailed(ctx) || !ctx.settings.chat_model_configured()
                    on:click=move |_|{coach_open.set(false);ctx.dock.dock.set(Some(crate::model::Dock::Chat));}>
                    {move ||i18n::t(&language.get(),"coach.quick")}
                </button>
                {move || origin.get().map(|doc|{
                    let lang=language.get();
                    let ply=i18n::tf(&lang,"handoff.ply",&[("n",doc.ply.to_string())]);
                    let other=doc.database.is_some() && doc.database!=ctx.library.db_list.with(|list|crate::model::open_database(list));
                    let expanded= !doc.note.text.is_empty();view!{<details class="document-source" open=expanded>
                        <summary>{i18n::t(&lang,"handoff.source")}" · "{doc.title}" · "{ply}</summary>
                        {other.then(||i18n::t(&lang,"handoff.other"))}
                        <p>{doc.note.glyph}" "{doc.note.text}</p>
                        <code>{doc.fen}</code>
                    </details>}
                })}
                {simple(ctx,preview).into_any()}
                <div class="simple-switch" hidden=move ||is_detailed(ctx)>
                    <button aria-pressed=move ||(!simple_explorer.get()).to_string() on:click=move |_|simple_explorer.set(false)>{move ||i18n::t(&language.get(),"board.moves")}</button>
                    <button aria-pressed=move ||simple_explorer.get().to_string() on:click=move |_|simple_explorer.set(true)>{move ||i18n::t(&language.get(),"openings.explorer")}</button>
                </div>
                <div class="detailed-analysis" hidden=move || !is_detailed(ctx) && !simple_explorer.get()>
                    {tabs(ctx, shown)}
                    {pane(shown, Pane::Engine, view!{
 {workstation::workspace(ctx,preview,tasks,shown,Signal::derive(in_review),panel_score).into_any()}
 {engine::engine(ctx,preview,tasks).into_any()}
 })}
                    <div class="an-pane" data-pane="explorer" hidden=move ||if is_detailed(ctx){shown.get()!=Pane::Explorer}else{!simple_explorer.get()}>
                        {explorer::explorer(ctx,tasks,shown,simple_explorer).into_any()}
                    </div>
                    {pane(shown, Pane::Tools, tools::tools(ctx).into_any())}
                    {pane(shown, Pane::Notes, notes::notes(ctx).into_any())}
                </div>
            },dock::dock(ctx).into_any())}
        </section>
        {move || {
            let (key,id)=reviewing.get()?;
            if !in_review() { return None; }
            let ply=ctx.analysis.tree_ply.get_untracked();
            let node=ctx.analysis.tree_current.get_untracked();
            let return_to_board=Callback::new(move |(detailed,at):(bool,Option<usize>)| {
                if ctx.shell.active_ws.get_untracked()!=key || ctx.analysis.selected_game_id.get_untracked()!=Some(id) {
                    return;
                }
                if let Some(at)=at {
                    // Explicit navigation in Review selects a recorded ply.
                    // A mode round trip alone leaves a variation untouched.
                    if let Some(game)=ctx.analysis.game_detail.get_untracked().filter(|g|g.id==id) {
                        ctx.analysis.selected_pgn.set(crate::model::game_pgn(&game));
                    }
                    let path=ctx.analysis.game_detail.with_untracked(|game| {
                        let nodes=game.as_ref()?.movetext.as_deref()?;
                        let items=tree_items(&crate::api::parse_movetext(nodes));
                        items.into_iter().find(|item|item.depth==0 && item.ply+1==at).map(|item|item.path)
                    });
                    ctx.analysis.tree_current.set(path.unwrap_or_default());
                    ctx.analysis.tree_ply.set(at);
                    ctx.analysis.ann_ply.set(at.saturating_sub(1) as i64);
                    ctx.analysis.goto_sig.set(Some(at));
                }
                select_mode(detailed);
            });
            Some(super::review::review_game(ctx,id,Some(super::review::InlineReview {ply,node,return_to_board})))
        }}
    }
    .into_any()
}

fn tabs(ctx: AppState, shown: RwSignal<Pane>) -> impl IntoView {
    let language = ctx.settings.language;
    let tab = move |which: Pane, key: &'static str| {
        view! {
            <button type="button" role="tab" class="an-tab" data-pane-tab=which.key()
                aria-selected=move || if shown.get() == which { "true" } else { "false" }
                on:click=move |_| shown.set(which)>
                {move || i18n::t(&language.get(), key)}
            </button>
        }
    };
    view! {
        <div class="an-tabs" role="tablist" on:keydown=crate::focus::choices aria-label=move || i18n::t(&language.get(), "analysis.panes")>
            {tab(Pane::Engine, "settings.engine")}
            {tab(Pane::Explorer, "openings.explorer")}
            {tab(Pane::Notes, "analysis.notes")}
            {tab(Pane::Tools, "analysis.tools")}
        </div>
    }
}

/// A tab's pane. Hidden panes stay in the page: each part is built once,
/// with the page, and the browser suites use controls without opening their
/// tab.
fn pane(shown: RwSignal<Pane>, which: Pane, body: impl IntoView + 'static) -> impl IntoView {
    view! {
        <div class="an-pane" data-pane=which.key() hidden=move || shown.get() != which>
            {body}
        </div>
    }
}

/// Whether the board in front shows the detailed layout.
fn is_detailed(ctx: AppState) -> bool {
    ctx.analysis
        .detailed_workspaces
        .with(|set| set.contains(&ctx.shell.active_ws.get()))
}

/// The simple layout: the score, the best move, and the buttons to analyse
/// and to review the game.
fn simple(ctx: AppState, preview: Preview) -> impl IntoView {
    let AnalysisState {
        analysis,
        analyzing,
        variant_only,
        ..
    } = ctx.analysis;
    let language = ctx.settings.language;
    let run_analysis = crate::handlers::run_analysis(ctx);
    let score = move || {
        analysis
            .get()
            .map(|a| score_text(a.score_cp, a.mate))
            .unwrap_or_else(|| "—".to_owned())
    };
    view! {
           <div class="simple-analysis" hidden=move || is_detailed(ctx)>
               <div class="eval-score">{score}</div>
               {move || analysis.get().map(|result| view! {
                   {super::backlog::provenance(ctx,&result)}<p>{i18n::tf(&language.get(), "analysis.best_suggestion", &[("move", result.best_move)])}</p>
                   {(!result.pv.is_empty()).then(||preview.button(result.pv))}
               })}
               <button on:click=run_analysis disabled=move || analyzing.get() || variant_only.get()>
                   {move || i18n::t(&language.get(), if analyzing.get() { "analysis.analyzing" } else { "analysis.analyze" })}
               </button>{move ||analyzing.get().then(||view!{
    <button type="button" class="stop-search" on:click=move |_|crate::handlers::stop_analysis(ctx)>{i18n::t(&language.get(),"play.stop")}</button>})}
           </div>
       }
}

/// Whether White makes the game's first move; a line with no game starts
/// from the standard position.
fn white_first(ctx: AppState) -> bool {
    ctx.analysis
        .game_detail
        .with(|d| d.as_ref().is_none_or(|d| white_to_move(&d.fen)))
}

/// None indicates Review. Keep both entry points in sync without rebuilding
/// the analysis tree when the inspector changes.
pub(super) fn mode_bar(
    ctx: AppState,
    mode: impl Fn() -> Option<bool> + Copy + Send + Sync + 'static,
    select: impl Fn(bool) + Copy + 'static,
    game: impl Fn() -> Option<i64> + Copy + Send + Sync + 'static,
    review: impl Fn() + 'static,
) -> impl IntoView {
    let language = ctx.settings.language;
    // Reading the mode here must not subscribe the screen renderer and remount the board.
    let analysis = untrack(mode).is_some();
    view! {
        <div class="analysis-mode" role="group" aria-label=move || i18n::t(&language.get(),"analysis.mode")>
            {[(false,"simple","analysis.simple"),(true,"detailed","analysis.detailed")].into_iter().map(|(detailed,name,label)|view!{
                <button type="button" data-analysis-view=name aria-pressed=move ||(mode()==Some(detailed)).to_string()
                    on:click=move |_|select(detailed)>{move ||i18n::t(&language.get(),label)}</button>
            }).collect_view()}
            <button type="button" data-analysis-view="review" aria-pressed=move ||mode().is_none().to_string()
                hidden=move ||game().is_none() disabled=!analysis on:click=move |_|review()>
                {move ||i18n::t(&language.get(),"screen.review")}
            </button>
            {analysis.then(||review_button(ctx))}
        </div>
    }
}

/// Opens an independent review without leaving the current analysis behind.
fn review_button(ctx: AppState) -> impl IntoView {
    let AnalysisState {
        selected_game_id,
        selected_title,
        ..
    } = ctx.analysis;
    let language = ctx.settings.language;
    view! {
        <button
            class="review-open"
            title=move ||i18n::t(&language.get(),"screen.review_tab")
            aria-label=move ||i18n::t(&language.get(),"screen.review_tab")
            hidden=move || selected_game_id.get().is_none()
            on:click=move |_| {
                if let Some(id) = selected_game_id.get_untracked() {
                    let title = i18n::tf(
                        &language.get_untracked(), "review.tab_named",
                        &[("title", selected_title.get_untracked())],
                    );
                    crate::handlers::open_review(ctx)((id, title));
                }
            }
        >
            {super::icons::icon("external")}
        </button>
    }
}
