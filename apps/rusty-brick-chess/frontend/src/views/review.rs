//! Game Review: step through a game with the engine's verdict on every move,
//! laid out like Chess.com's review with Lichess's numbers. The coach's
//! summary and the moves that mattered are on top, then the move on the board,
//! the winning-chances graph, both sides' accuracy and the scoresheet. Moving a
//! piece tries your own line from there; stepping on returns to the game.
//!
//! What it shows is worked out in `crate::review`; this is the page.

mod guide;
use std::cell::RefCell;
use std::collections::HashMap;

use crate::latest::{Tasks, spawn_detached};
use leptos::prelude::*;

use crate::api::{self, EvalRow, GameReport, MoveLabel};
use crate::board::Board;
use crate::board::toolbar;
use crate::i18n;
use crate::model::{Tab, WorkspaceKind, eval_bar, white_to_move};
use crate::review::{self, Step};
use crate::views::AppState;
use crate::views::LibraryState;
use crate::views::SettingsState;
use crate::views::ShellState;

type Verdict = (GameReport, Vec<EvalRow>);

#[derive(PartialEq, Eq, Hash)]
struct ReportKey {
    database: Option<String>,
    id: i64,
    depth: u32,
    start: String,
    variant: String,
}

thread_local! {
    /// Reviews already done this session, by game and depth: coming back to a
    /// review tab does not run the engine over the game again while its moves
    /// are unchanged.
    static DONE: RefCell<HashMap<ReportKey, Verdict>> = RefCell::new(HashMap::new());
}

/// The game under review, replayed.
#[derive(Clone)]
struct Game {
    white: String,
    black: String,
    result: String,
    event: String,
    start_fen: String,
    variant: String,
    white_first: bool,
    steps: Vec<Step>,
}

impl Game {
    /// Moves in the game.
    fn plies(&self) -> usize {
        self.steps.len() - 1
    }

    /// The player of a colour, or the colour when the game does not say.
    fn name(&self, white: bool, lang: &str) -> String {
        let name = if white { &self.white } else { &self.black };
        if name.trim().is_empty() || name == "?" {
            i18n::side(lang, white).to_string()
        } else {
            name.clone()
        }
    }

    /// The SAN of the move at `ply` (0 = the first move); empty past the
    /// replayed moves.
    fn san(&self, ply: usize) -> String {
        self.steps
            .get(ply + 1)
            .and_then(|step| step.played.as_ref())
            .map_or_else(String::new, |played| played.san.clone())
    }

    /// The move at `ply` (0 = the first move) as "12…Qxb2".
    fn named(&self, ply: usize) -> String {
        format!(
            "{}{}",
            review::move_number(ply, &self.start_fen),
            self.san(ply)
        )
    }
}

/// Whether a verdict was made for these moves: Analysis edits a game in place
/// (Edit moves, promoting a variation) under the same id.
fn made_for(report: &GameReport, moves: &[String]) -> bool {
    report
        .moves
        .iter()
        .map(|m| m.san.as_str())
        .eq(moves.iter().map(String::as_str))
}

/// The Review page: the open review tab's game, or a choice of games.
pub fn review(ctx: AppState) -> impl IntoView {
    let ShellState {
        active_ws,
        workspaces,
        ..
    } = ctx.shell;
    let game = Memo::new(move |_| {
        let active = active_ws.get();
        workspaces.with(|list| {
            list.iter()
                .find(|w| w.key == active && w.kind == WorkspaceKind::Review)
                .and_then(|w| w.game_id())
        })
    });
    move || match game.get() {
        Some(id) => review_game(ctx, id, None).into_any(),
        None => choose(ctx).into_any(),
    }
}

/// No game yet: recent games, or the Library.
fn choose(ctx: AppState) -> impl IntoView {
    let LibraryState { home_recent, .. } = ctx.library;
    let SettingsState { language, .. } = ctx.settings;
    let tr = move |key: &'static str| i18n::t(&language.get(), key);
    view! {
        <section class="newtab review-choose" aria-labelledby="review-choose-h">
            <h1 id="review-choose-h">{move || tr("review.pick")}</h1>
            <p class="newtab-lede">{move || tr("review.pick_sub")}</p>
            <ul class="newtab-recent">
                {move || {
                    home_recent
                        .get()
                        .into_iter()
                        .map(|g| {
                            let label = format!("{} – {}", g.white, g.black);
                            let title = review_title(&language.get_untracked(), &g.white, &g.black);
                            view! {
                                <li>
                                    <button
                                        class="newtab-game"
                                        data-review-game=g.id.to_string()
                                        on:click=move |_| crate::handlers::open_review(ctx)((g.id, title.clone()))
                                    >
                                        <span class="players">{label}</span>
                                        <span class="result">{g.result.clone()}</span>
                                        <span class="muted">{g.event.clone().unwrap_or_default()}</span>
                                    </button>
                                </li>
                            }
                        })
                        .collect_view()
                }}
            </ul>
            <button class="btn" on:click=move |_| crate::handlers::switch_tab(ctx)(Tab::Database)>
                {move || tr("review.library")}
            </button>
        </section>
    }
}

/// The name of a review tab.
pub fn review_title(lang: &str, white: &str, black: &str) -> String {
    i18n::tf(
        lang,
        "review.tab",
        &[("white", white.to_owned()), ("black", black.to_owned())],
    )
}

pub(super) struct InlineReview {
    pub ply: usize,
    pub node: String,
    pub return_to_board: Callback<(bool, Option<usize>)>,
}

/// What the review knows, and where you are in it.
#[derive(Clone, Copy)]
struct Review {
    ctx: AppState,
    tasks: Tasks,
    id: i64,
    navigated: RwSignal<bool>,
    source: StoredValue<Option<api::Game>>,
    inline: StoredValue<Option<InlineReview>>,
    game: RwSignal<Option<Result<Game, String>>>,
    /// `Ok(None)` while the engine works.
    search: crate::latest::Search,
    guide: guide::Guide,
    verdict: RwSignal<Result<Option<Verdict>, String>>,
    /// The position shown: 0 is the start, `n` follows the `n`th move.
    pos: RwSignal<usize>,
    /// Your own line from `pos`: the moves and the positions after them.
    line: RwSignal<Vec<(String, String)>>,
    line_eval: RwSignal<Option<(f64, String)>>,
    flipped: RwSignal<bool>,
    marks: RwSignal<Vec<brick_chess::Shape>>,
}

impl Review {
    fn lang(self) -> String {
        self.ctx.settings.language.get()
    }

    fn with_game<T>(self, f: impl FnOnce(&Game) -> T) -> Option<T> {
        self.game.with(|g| match g {
            Some(Ok(game)) => Some(f(game)),
            _ => None,
        })
    }

    fn with_report<T>(self, f: impl FnOnce(&Verdict) -> T) -> Option<T> {
        self.verdict.with(|v| match v {
            Ok(Some(verdict)) => Some(f(verdict)),
            _ => None,
        })
    }

    fn back_to_analysis(self, detailed: bool) {
        let at = self.pos.get_untracked();
        if let Some(done) = self
            .inline
            .with_value(|entry| entry.as_ref().map(|e| e.return_to_board))
        {
            done.run((detailed, self.navigated.get_untracked().then_some(at)));
            return;
        }
        if let Some(game) = self.source.get_value() {
            crate::handlers::open_game_at(self.ctx)((game, at));
            let key = self.ctx.shell.active_ws.get_untracked();
            self.ctx.analysis.detailed_workspaces.update(|set| {
                if detailed {
                    set.insert(key);
                } else {
                    set.remove(&key);
                }
            });
        }
    }

    /// Show a position of the game, leaving any line of your own.
    fn go(self, to: usize) {
        self.guide.reset();
        let last = self
            .game
            .with_untracked(|g| g.as_ref().and_then(|g| g.as_ref().ok()).map(Game::plies))
            .unwrap_or(0);
        self.line.set(Vec::new());
        self.line_eval.set(None);
        self.marks.set(Vec::new());
        self.navigated.set(true);
        self.pos.set(to.min(last));
    }

    /// Load the game, then have the engine go over it (or reuse an earlier review).
    fn load(self) {
        let depth = self
            .ctx
            .settings
            .settings_depth
            .get_untracked()
            .clamp(1, 20);
        self.guide.reset();
        self.guide.depth.set(depth);
        self.verdict.set(Ok(None));
        self.tasks.spawn(self.search.until_cancelled(async move {
            let (game, sans) = match api::get_game(self.id).await {
                Ok(d) => {
                    let sans = d.sans();
                    self.source.set_value(Some(d.clone()));
                    let game = Game {
                        white: d.white.clone(),
                        black: d.black.clone(),
                        result: d.result.clone(),
                        event: d.event.clone().unwrap_or_default(),
                        white_first: white_to_move(&d.fen),
                        steps: review::replay(&d.fen, &sans, d.variant_name()),
                        start_fen: d.fen.clone(),
                        variant: d.variant_name().to_owned(),
                    };
                    (game, sans)
                }
                Err(error) => {
                    self.game.set(Some(Err(error)));
                    return;
                }
            };
            let plies = game.plies();
            if self.inline.with_value(Option::is_none) {
                let active = self.ctx.shell.active_ws.get_untracked();
                if let Some(at) = self.ctx.shell.workspaces.with_untracked(|list| {
                    list.iter()
                        .find(|w| {
                            w.key == active
                                && w.kind == WorkspaceKind::Review
                                && w.game_id() == Some(self.id)
                        })
                        .map(|w| w.ply)
                }) {
                    self.pos.set(at.min(plies));
                }
            }
            self.inline.with_value(|entry| {
                if let Some(entry) = entry {
                    self.pos.set(entry.ply.min(plies));
                    // A variation is an exploratory line, never an engine
                    // verdict for a different move at the same ply.
                    self.source.with_value(|source| {
                        let Some(nodes) = source.as_ref().and_then(|g| g.movetext.as_deref())
                        else {
                            return;
                        };
                        let items = crate::model::tree_items(&api::parse_movetext(nodes));
                        let Some(index) = items
                            .iter()
                            .position(|i| i.depth > 0 && i.path == entry.node)
                        else {
                            return;
                        };
                        let line = crate::model::tree_line(&items, index);
                        let common = sans.iter().zip(&line).take_while(|(a, b)| a == b).count();
                        let steps = review::replay(&game.start_fen, &line, &game.variant);
                        if steps.len() == line.len() + 1 {
                            self.pos.set(common);
                            self.line.set(
                                line.into_iter()
                                    .zip(steps.into_iter().skip(1).map(|s| s.fen))
                                    .skip(common)
                                    .collect(),
                            );
                        }
                    });
                }
            });
            let key = ReportKey {
                database: self
                    .ctx
                    .library
                    .db_list
                    .with_untracked(|list| crate::model::open_database(list)),
                id: self.id,
                depth,
                start: game.start_fen.clone(),
                variant: game.variant.clone(),
            };
            self.game.set(Some(Ok(game)));
            if plies == 0 {
                return;
            }

            let done = DONE.with(|d| d.borrow().get(&key).cloned());
            if let Some(done) = done.filter(|(report, _)| made_for(report, &sans[..plies])) {
                self.verdict.set(Ok(Some(done)));
                return;
            }
            let verdict = match api::game_report(self.id, depth).await {
                Ok(mut report) => {
                    self.ctx
                        .library
                        .home_refresh
                        .update(|v| *v = v.wrapping_add(1));
                    // The server replays the moves with its own parser: keep the
                    // moves this board could replay, so each one has a position.
                    report.moves.truncate(plies);
                    match api::evals(self.id, Some(depth)).await {
                        Ok(evals) => {
                            let verdict = (report, evals);
                            DONE.with(|d| d.borrow_mut().insert(key, verdict.clone()));
                            Ok(Some(verdict))
                        }
                        // Shown without the eval bar but not kept, so the next
                        // open tries again instead of keeping an empty bar.
                        Err(_) => Ok(Some((report, Vec::new()))),
                    }
                }
                Err(error) => Err(error),
            };
            self.verdict.set(verdict);
        }));
    }

    /// A move made on the board: the game's own next move steps on, anything
    /// else starts or extends your line.
    fn played(self, uci: &str, san: String, fen: String) {
        self.marks.set(Vec::new());
        if self.guide.try_move(self, uci, &san, &fen) {
            return;
        }
        self.guide.reset();
        let pos = self.pos.get_untracked();
        let next = self
            .with_game(|g| g.steps.get(pos + 1).and_then(|s| s.played.clone()))
            .flatten();
        if self.line.with_untracked(Vec::is_empty) && next.is_some_and(|p| p.uci == uci) {
            self.go(pos + 1);
            return;
        }
        self.line.update(|line| line.push((san, fen.clone())));
        self.line_eval.set(None);
        let Some(variant) = self.with_game(|g| g.variant.clone()) else {
            return;
        };
        let moves = self.line.with_untracked(Vec::len);
        self.tasks
            .spawn(self.guide.search.until_cancelled(async move {
                if let Ok(a) = api::analyze(&fen, 14, &variant).await
                    && self.line.with_untracked(Vec::len) == moves
                {
                    self.line_eval
                        .set(eval_bar(a.score_cp, a.mate, white_to_move(&fen)));
                }
            }));
    }
}

pub(super) fn review_game(ctx: AppState, id: i64, inline: Option<InlineReview>) -> impl IntoView {
    let tasks = Tasks::new();
    let rv = Review {
        ctx,
        tasks,
        id,
        inline: StoredValue::new(inline),
        navigated: RwSignal::new(false),
        source: StoredValue::new(None),
        game: RwSignal::new(None),
        search: crate::latest::Search::new(),
        guide: guide::Guide::new(),
        verdict: RwSignal::new(Ok(None)),
        pos: RwSignal::new(0),
        line: RwSignal::new(Vec::new()),
        line_eval: RwSignal::new(None),
        flipped: RwSignal::new(false),
        marks: RwSignal::new(Vec::new()),
    };
    if rv.inline.with_value(Option::is_none) {
        let key = ctx.shell.active_ws.get_untracked();
        Effect::new(move |_| {
            let ply = rv.pos.get();
            if !rv.game.with(|g| matches!(g, Some(Ok(_)))) {
                return;
            }
            ctx.shell.workspaces.maybe_update(|list| {
                let Some(w) = list.iter_mut().find(|w| {
                    w.key == key && w.kind == WorkspaceKind::Review && w.game_id() == Some(id)
                }) else {
                    return false;
                };
                if w.ply == ply {
                    return false;
                }
                w.ply = ply;
                true
            });
        });
    }
    rv.load();
    keys(rv);
    let language = ctx.settings.language;
    view! {
        <section class="review" data-layout="board" data-analysis-mode="review">
            {move || match rv.game.get() {
                None => view! { {super::feedback::loading(language,"review.opening","muted review-wait")} }.into_any(),
                Some(Err(error)) => view! { <p class="review-wait" role="alert">{error}</p> }.into_any(),
                Some(Ok(_)) => super::layouts::board("review-stage","review-side",
                    view!{{stage(rv)}{graph(rv)}},side(rv)).into_any(),
            }}
        </section>
    }
}

/// The side pane: the move on the board stays on top; below it, tabs keep the
/// pane no taller than the board. Hidden panes stay mounted, so a question
/// to the coach survives a look at the moves.
fn side(rv: Review) -> impl IntoView {
    let language = rv.ctx.settings.language;
    let pane = RwSignal::new("overview");
    let mounted = RwSignal::new(false);
    let (coach_id, coach_by) = ("review-pane-chat", "review-tab-chat");
    let has_ai = move || rv.ctx.settings.chat_model_configured();
    let tab = move |id: &'static str, key: &'static str| {
        view! {
            <button
                type="button"
                role="tab"
                class="review-tab"
                id=format!("review-tab-{id}")
                data-review-tab=id hidden=move ||id=="chat" && !rv.ctx.show_coach()
                aria-controls=format!("review-pane-{id}")
                aria-selected=move || (pane.get() == id).to_string()
                on:click=move |_| {if id=="chat" && !mounted.get_untracked(){mounted.set(true);}pane.set(id)}
            >
                {move || i18n::t(&language.get(), key)}
            </button>
        }
    };
    let panel = move |id: &'static str| {
        (
            format!("review-pane-{id}"),
            format!("review-tab-{id}"),
            move || pane.get() != id,
        )
    };
    let (overview_id, overview_by, overview_hidden) = panel("overview");
    let (moves_id, moves_by, moves_hidden) = panel("moves");
    let quick = RwSignal::new(false);
    // Leaving Ask when the model is switched off.
    Effect::new(move |_| {
        if !has_ai() {
            quick.set(false);
        }
    });
    view! {
            {super::analysis::mode_bar(rv.ctx,||None,move |detailed|rv.back_to_analysis(detailed),move ||Some(rv.id),||{})}
            {now(rv)}
            {guide::controls(rv,pane)}
            <div class="review-tabs" role="tablist" on:keydown=crate::focus::choices aria-label=move || i18n::t(&language.get(), "review.side")>
                {tab("overview", "review.tab_overview")}
                {tab("moves", "review.moves")}
                {tab("chat","review.coach")}

            </div>
            <div class="review-pane review-conversation" role="tabpanel" id=coach_id aria-labelledby=coach_by hidden=move ||pane.get()!="chat">
                {move ||has_ai().then(||view!{
                    <button class="quick-switch" aria-pressed=move ||quick.get().to_string() on:click=move |_|quick.update(|v|*v= !*v)>
                        {move ||i18n::t(&language.get(),if quick.get(){"review.coach"}else{"coach.quick"})}
                    </button>
                })}
                <div class="review-thread" hidden=move ||quick.get()>
                {move ||mounted.get().then(||super::assistant::panel(rv.ctx,format!("game:{}",rv.id),
                    Signal::derive(move ||rv.line.with(|l|l.last().map(|(_,f)|f.clone())).or_else(||rv.with_game(|g|g.steps[rv.pos.get().min(g.plies())].fen.clone())).unwrap_or_default()),
                    Signal::derive(move ||rv.source.with_value(|g|g.as_ref().map(crate::model::game_pgn).unwrap_or_default()))))}
                </div>
                {move || has_ai().then(||view!{
                    <div class="review-ask panel" hidden=move ||!quick.get()>
                        <h2>{move ||i18n::t(&language.get(),"review.ai_title")}</h2>
                        {ai(rv)}
                    </div>
                })}
            </div>
            <div class="review-pane" role="tabpanel" id=overview_id aria-labelledby=overview_by hidden=overview_hidden>
                {guide::lesson(rv)}
                {guide::alternatives(rv)}
                <div class="guide-summary" hidden=move||rv.guide.active.get().is_some()||rv.guide.cursor.get().is_some()>
                {coach(rv)}
                {numbers(rv)}
                </div>
            </div>
            <div class="review-pane" role="tabpanel" id=moves_id aria-labelledby=moves_by hidden=moves_hidden>
                {sheet(rv)}
            </div>
    }
}

/// ← → Home End step through the game (your keybinds), Esc leaves your own
/// line, the flip key turns the board. Keys typed into a field are text.
fn keys(rv: Review) {
    let keybinds = rv.ctx.settings.keybinds;
    let handle = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.default_prevented() || ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        if crate::focus::typing(&ev) {
            return;
        }
        let key = ev.key();
        let bound = keybinds.get_untracked();
        let pos = rv.pos.get_untracked();
        let in_line = !rv.line.with_untracked(Vec::is_empty);
        if key == "Escape" && rv.guide.cursor.get_untracked().is_some() {
            rv.go(pos + 1);
        } else if key == "Escape" && rv.guide.active.get_untracked().is_some() {
            rv.guide.back(rv);
        } else if key == "Escape" && in_line {
            rv.go(pos);
        } else if key == bound.previous {
            // Out of your own line first, then back through the game.
            rv.go(if in_line { pos } else { pos.saturating_sub(1) });
        } else if key == bound.next {
            rv.go(pos + 1);
        } else if key == bound.start {
            rv.go(0);
        } else if key == bound.end {
            rv.go(usize::MAX);
        } else if key == bound.flip {
            rv.flipped.update(|f| *f = !*f);
        } else {
            return;
        }
        ev.prevent_default();
    });
    on_cleanup(move || handle.remove());
}

/// The board with its players, eval bar and the buttons that step through.
fn stage(rv: Review) -> impl IntoView {
    let language = rv.ctx.settings.language;
    let shown = Memo::new(move |_| {
        rv.line
            .with(|l| l.last().map(|(_, fen)| fen.clone()))
            .or_else(|| rv.with_game(|g| g.steps[rv.pos.get().min(g.plies())].fen.clone()))
    });
    let eval = Signal::derive(move || {
        if rv.guide.active.get().is_some() || rv.guide.cursor.get().is_some() {
            return None;
        }
        if !rv.line.with(Vec::is_empty) {
            return rv.line_eval.get();
        }
        let pos = rv.pos.get();
        let white = rv.with_game(|g| white_to_move(&g.steps[pos.min(g.plies())].fen))?;
        rv.with_report(|(_, evals)| {
            let row = evals.iter().find(|row| row.ply as usize == pos)?;
            eval_bar(row.cp, row.mate, white)
        })
        .flatten()
    });
    let shapes = Signal::derive(move || {
        let pos = rv.pos.get();
        let mut shapes = Vec::new();
        if rv.guide.cursor.get().is_some() {
            return vec![];
        }
        if let Some(attempt) = rv.guide.active.get() {
            return attempt.shapes();
        }
        let in_line = !rv.line.with(Vec::is_empty);
        let played = rv
            .with_game(|g| g.steps[pos.min(g.plies())].played.clone())
            .flatten();
        if let (false, Some(played)) = (in_line, played) {
            let squares = |uci: &str| {
                crate::board::uci_squares(uci).map(|(from, to)| (from.to_owned(), to.to_owned()))
            };
            if let Some((from, to)) = squares(&played.uci) {
                shapes.push(brick_chess::Shape::Highlight {
                    squares: vec![from, to],
                    color: "last".into(),
                });
            }
            // What the engine would have played instead.
            let better = rv
                .with_report(|(r, _)| {
                    r.moves
                        .get(pos - 1)
                        .filter(|m| m.lichess != MoveLabel::Best)
                        .and_then(|m| m.best_move.clone())
                })
                .flatten();
            if let Some((from, to)) = better.as_deref().and_then(squares) {
                shapes.push(brick_chess::Shape::Arrow {
                    from,
                    to,
                    color: "green".into(),
                });
            }
        }
        shapes.extend(rv.marks.get());
        shapes
    });
    let player = move |white: bool| {
        view! {
            <div class="review-player">
                <span class=if white { "review-seat white" } else { "review-seat black" } aria-hidden="true"></span>
                <b>{move || rv.with_game(|g| g.name(white, &rv.lang()))}</b>
            </div>
        }
    };
    view! {
        {move || player(rv.flipped.get())}
        <Board
            pgn=Signal::derive(String::new)
            load_fen=Signal::derive(move || {
                shown.get().map(|fen| {
                    (fen, rv.with_game(|g| g.variant.clone()).unwrap_or_default())
                })
            })
            orientation=Signal::derive(move || {
                if rv.flipped.get() { "black".to_string() } else { "white".to_string() }
            })
            board_only=true
            resize_key="review"
            interaction_disabled=Signal::derive(move||rv.guide.active.with(|a|a.as_ref().is_some_and(|a|!a.waiting())))
            eval=eval
            shapes=shapes
            on_shape=Callback::new(move |shape: brick_chess::Shape| {
                rv.marks.update(|marks| match marks.iter().position(|m| *m == shape) {
                    Some(at) => {
                        marks.remove(at);
                    }
                    None => marks.push(shape),
                });
            })
            on_move=Callback::new(move |(uci, san, fen): (String, String, String)| {
                rv.played(&uci, san, fen);
            })
        />
        {move || player(!rv.flipped.get())}
        <div class="review-steps board-transport">
            {toolbar::transport(toolbar::Surface::Review,move ||language.get(),move |action|{
                let at=rv.pos.get_untracked();
                match action{
                    "first"=>rv.go(0),"prev"=>rv.go(at.saturating_sub(1)),"next"=>rv.go(at+1),"last"=>rv.go(usize::MAX),
                    _=>rv.flipped.update(|v|*v= !*v),
                }
            },move |_|false)}
            {toolbar::replay_menu(rv.ctx,move ||(shown.get().unwrap_or_default(),rv.with_game(|g|g.variant.clone()).unwrap_or_default()),move ||{
                let at=rv.pos.get_untracked();
                let mut moves=rv.with_game(|g|(0..g.plies()).map(|p|g.san(p)).collect::<Vec<_>>()).unwrap_or_default();
                let extra=rv.line.get_untracked();
                if !extra.is_empty(){moves.truncate(at);moves.extend(extra.iter().map(|(san,_)|san.clone()));}
                crate::handoff::Document{
                    source:crate::handoff::Source::Review{game:rv.id,branch_at:at},
                    title:rv.with_game(|g|format!("{} – {}",g.white,g.black)).unwrap_or_default(),
                    database:rv.ctx.library.db_list.with_untracked(|l|crate::model::open_database(l)),
                    fen:shown.get_untracked().unwrap_or_default(),variant:rv.with_game(|g|g.variant.clone()).unwrap_or_default(),
                    start:rv.with_game(|g|g.start_fen.clone()).unwrap_or_default(),moves,ply:at+extra.len(),flipped:rv.flipped.get_untracked(),
                    note:crate::handoff::Note{marks:rv.marks.get_untracked(),..Default::default()}
                }
            })}
        </div>
    }
}

mod coach;
use coach::{ai, coach};
mod summary;
use summary::{now, summary};
mod report;
use report::{graph, numbers, sheet};
#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{AnalyzedMove, LabelCounts};
    use crate::model::START_FEN;

    fn moves(sans: &[&str]) -> Vec<String> {
        sans.iter().map(|san| san.to_string()).collect()
    }

    fn report(sans: &[&str]) -> GameReport {
        GameReport {
            moves: sans
                .iter()
                .enumerate()
                .map(|(ply, san)| AnalyzedMove {
                    ply,
                    san: san.to_string(),
                    uci: String::new(),
                    lichess: MoveLabel::Best,
                    win_before: 50.0,
                    win_after: 50.0,
                    accuracy: 100.0,
                    best_move: None,
                })
                .collect(),
            white_accuracy: None,
            black_accuracy: None,
            lichess_counts: LabelCounts::default(),
            expected_points_counts: LabelCounts::default(),
            white_counts: LabelCounts::default(),
            black_counts: LabelCounts::default(),
        }
    }

    #[test]
    fn a_verdict_is_kept_only_for_the_moves_it_was_made_for() {
        let done = report(&["f3", "e5", "g4", "Qh4#"]);
        assert!(made_for(&done, &moves(&["f3", "e5", "g4", "Qh4#"])));
        // Edited in Analysis to another game of the same length.
        assert!(!made_for(&done, &moves(&["f4", "e5", "g4", "Qh4#"])));
        assert!(!made_for(&done, &moves(&["f3", "e5", "g4"])));
    }

    #[test]
    fn a_move_past_the_replayed_game_names_no_move() {
        let sans = moves(&["e4", "e5"]);
        let game = Game {
            white: String::new(),
            black: String::new(),
            result: String::new(),
            event: String::new(),
            start_fen: START_FEN.into(),
            variant: "standard".into(),
            white_first: true,
            steps: review::replay(START_FEN, &sans, "standard"),
        };
        assert_eq!(game.named(1), "1…e5");
        assert_eq!(game.named(2), "2.");
        assert_eq!(game.san(7), "");
    }
}
