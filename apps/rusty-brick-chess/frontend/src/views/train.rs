//! Train owns suggestions and launch intents. Exercise state stays with the
//! corresponding board, and is invalidated when the open database changes.
use super::{AppState, icons::icon, trainer::Exercise, you};
use crate::{
    api, handlers, i18n,
    latest::{Latest, Tasks},
    model::*,
};
use leptos::prelude::*;

#[derive(Clone, Copy)]
pub struct Training {
    lesson_draft: RwSignal<Option<LessonDraft>>,
    recent: RwSignal<Vec<Exercise>>,
    pub open_daily: RwSignal<Option<bool>>,
    pub endgames: RwSignal<bool>,
    pub lesson: RwSignal<Option<rbc_wire::plans::Lesson>>,
    pub puzzle_source: RwSignal<Option<&'static str>>,
    pub review_drill: RwSignal<Option<(api::YourMistake, String)>>,
    pub mistake: RwSignal<Option<(i64, usize)>>,
    pub start_puzzle: RwSignal<Option<api::Puzzle>>,
    pub import_csv: RwSignal<bool>,
    pub review: RwSignal<Option<i64>>,
    pub read_study: RwSignal<bool>,
    pub chapter: RwSignal<Option<ChapterRun>>,
    pub resume_board: RwSignal<Option<(String, i64)>>,
}

#[derive(Clone)]
pub struct ChapterRun {
    pub board: String,
    pub revision: i64,
    pub white: bool,
    pub at: usize,
    pub tries: (usize, usize),
    pub missed: bool,
    pub hints: u32,
    pub fen: String,
}

#[derive(Clone)]
struct LessonDraft {
    value: rbc_wire::plans::Lesson,
    original: Option<rbc_wire::plans::Lesson>,
    line: String,
    branches: String,
}
impl Training {
    pub(super) fn new() -> Self {
        Self {
            recent: RwSignal::new(Vec::new()),
            open_daily: RwSignal::new(None),
            endgames: RwSignal::new(false),
            lesson: RwSignal::new(None),
            lesson_draft: RwSignal::new(None),
            puzzle_source: RwSignal::new(None),
            review_drill: RwSignal::new(None),
            mistake: RwSignal::new(None),
            start_puzzle: RwSignal::new(None),
            import_csv: RwSignal::new(false),
            review: RwSignal::new(None),
            read_study: RwSignal::new(false),
            chapter: RwSignal::new(None),
            resume_board: RwSignal::new(None),
        }
    }
    pub fn touch(self, exercise: Exercise) {
        self.recent.update(|list| {
            list.retain(|e| *e != exercise);
            list.insert(0, exercise);
        });
    }
    pub fn clear(self, ctx: AppState) {
        self.lesson_draft.set(None);
        self.open_daily.set(None);
        self.endgames.set(false);
        self.lesson.set(None);
        self.puzzle_source.set(None);
        self.review_drill.set(None);
        self.mistake.set(None);
        self.start_puzzle.set(None);
        self.import_csv.set(false);
        self.read_study.set(false);
        self.recent.set(vec![]);
        self.chapter.set(None);
        self.resume_board.set(None);
        self.review.set(None);
        ctx.shell.study_id.set(None);
        ctx.openings.rep_card.set(None);
        ctx.openings.rep_feedback.set(String::new());
        ctx.openings.rep_selected.set(0);
        ctx.openings.rep_id.set(0);
        ctx.puzzles.puzzle.set(None);
        ctx.puzzles.puzzle_pgn.set(String::new());
        ctx.puzzles.puzzle_solution.set(vec![]);
        ctx.puzzles.puzzle_san.set(vec![]);
        ctx.puzzles.puzzle_step.set(0);
        ctx.puzzles.puzzle_state.set(PuzzleState::Waiting);
        ctx.practice.practice_load.cancel();
        ctx.practice.practice_game.set(None);
        ctx.practice.practice_sans.set(vec![]);
        ctx.practice.practice_pgn.set(String::new());
        ctx.practice.practice_goto.set(None);
        ctx.practice.practice_step.set(0);
        ctx.practice.practice_feedback.set(String::new());
        ctx.practice.practice_hits.set(0);
        ctx.practice.practice_misses.set(0);
        ctx.practice.spar_search.cancel();
        ctx.practice.spar_epoch.update(|e| *e += 1);
        ctx.practice.spar_pgn.set(String::new());
        ctx.practice.spar_play.set(None);
        ctx.practice.spar_status.set(String::new());
        ctx.practice.spar_thinking.set(false);
    }
}

use rbc_wire::repetition::Reading;
mod daily;
mod dashboard;
use dashboard::load;
mod launch;
use launch::{Action, launch};
struct Suggestion {
    label: &'static str,
    title: String,
    detail: String,
    button: &'static str,
    action: Action,
    fen: String,
    black: bool,
}

fn last_fen(pgn: String) -> String {
    let mut w = brick_chess::Widget::new();
    w.apply(brick_chess::Command::LoadPgn { pgn });
    w.apply(brick_chess::Command::Goto {
        index: w.history_len().saturating_sub(1),
    });
    w.fen()
}

#[derive(Clone, Default)]
struct Data {
    epoch: u64,
    reading: Option<Reading>,
    due: Option<(api::Repertoire, api::RepertoireCard)>,
    puzzle: Option<api::Puzzle>,
    mistake: Option<api::YourMistake>,
    queue: rbc_wire::repetition::Queue,
    sets: usize,
    count: i64,
    sets_loaded: Option<Vec<api::Repertoire>>,
    failed: bool,
}

mod suggestions;
use suggestions::suggestion;
pub(super) fn due_count(lang: &str, n: i64) -> String {
    i18n::tn(lang, n, "train.one", "train.count", &[])
}

mod schedule;
use schedule::due_panel;
pub fn hub(ctx: AppState, tabs: &'static [Tab]) -> impl IntoView {
    let tasks = Tasks::new();
    let language = ctx.settings.language;
    let data = RwSignal::new(None::<Data>);
    let latest = Latest::new();
    let refresh = RwSignal::new(0u32);
    let daily = daily::Daily::new(ctx, tasks, refresh);
    let focus = window_event_listener(leptos::ev::focus, move |_| {
        refresh.update(|n| *n = n.wrapping_add(1))
    });
    on_cleanup(move || focus.remove());
    if let Ok(timer) = set_interval_with_handle(
        move || {
            let expired = data.with_untracked(|d| {
                d.as_ref()
                    .and_then(|d| d.queue.next_at.as_deref())
                    .is_some_and(|at| schedule::instant(at).get_time() <= js_sys::Date::now())
            });
            if expired {
                refresh.update(|n| *n = n.wrapping_add(1));
            }
        },
        std::time::Duration::from_secs(30),
    ) {
        on_cleanup(move || timer.clear());
    }
    Effect::new(move |_| {
        refresh.track();
        ctx.settings.database_epoch.track();
        ctx.settings.profile_player.track();
        ctx.settings.puzzle_rating.track();
        ctx.library.home_refresh.track();
        let ticket = latest.ticket();
        let epoch = ctx.settings.database_epoch.get_untracked();
        data.update(|d| {
            if d.as_ref().is_some_and(|d| d.epoch != epoch) {
                *d = None
            }
        });
        tasks.spawn(async move {
            let mut d = load(ctx).await;
            if ticket.current() && ctx.settings.database_epoch.get_untracked() == epoch {
                d.epoch = epoch;
                if let Some(sets) = d.sets_loaded.take() {
                    ctx.openings.reps.set(sets);
                }
                data.set(Some(d));
            }
        });
    });
    let t = move |key: &'static str| move || i18n::t(&language.get(), key);
    let go = move |a| data.with_untracked(|d| launch(ctx, a, d.as_ref()));
    let cards = tabs.iter().map(|&tab| {
        let (ico,sub,shortcut,action)=match tab{
            Tab::Puzzles=>("puzzles","train.puzzles","train.mine",Action::Mistakes),
            Tab::Openings=>("openings","train.openings","openings.explorer",Action::Explorer),
            Tab::Study=>("book","hub.study_practice","train.read",Action::Read),
            _=>("play","hub.practice_sub","practice.spar",Action::Spar),
        };
        let status=move ||{
            let lang=language.get();
            let tr=|key|i18n::t(&lang,key).to_owned();
            data.with(|d|{
                let Some(d)=d else{return tr("train.loading")};
                match tab{
                    Tab::Puzzles=>format!("{} · {}",tr("puzzles.your_rating"),ctx.settings.puzzle_rating.get()),
                    Tab::Openings if d.count>0=>due_count(&lang,d.count),
                    Tab::Openings if d.failed=>tr("openings.repertoires"),
                    Tab::Openings if d.sets==0=>tr("train.rep"),
                    Tab::Openings=>tr("train.caught"),
                    Tab::Study=>d.reading.as_ref().map_or_else(||tr("train.create"),|r|i18n::tf(&lang,"train.chapters",&[("n",r.done.to_string()),("total",r.total.to_string())])),
                    _=>tr("train.games")
                }
            })
        };
        let open=move |_|{
            if tab==Tab::Practice {go(Action::Guess);return}
            if tab==Tab::Openings && let Some(id)=data.with_untracked(|d|d.as_ref()?.due.as_ref().map(|(rep,_)|rep.id)){
                go(Action::Due(id));
                return;
            }
            // The tile always restores the workspace cursor. Only the
            // explicit reading shortcut may advance to an unfinished lesson.
            handlers::switch_tab(ctx)(tab)
        };
        view!{
            <article class="train-tile">
                <button class="newtab-card" data-open-view=tab_name(tab) on:click=open>
                    {icon(ico)}<span><span class="newtab-title">{t(tab.label())}</span>
                    <span class="newtab-sub">{t(sub)}</span></span>{icon("next")}
                </button>
                <footer><span>{status}</span>
                <button data-train-link=tab_name(tab) on:click=move |_|go(action)>
                    {move || if tab==Tab::Study && data.with(|d|d.as_ref().is_none_or(|d|d.reading.is_none())) {i18n::t(&language.get(),"nav.study")}else{i18n::t(&language.get(),shortcut)}}
                    {icon("next")}
                </button></footer>
            </article>
        }
    }).collect_view();
    view! {<div class="daily-host" hidden=move||!daily.open.get()>{move||daily.open.get().then(||daily.panel())}</div>
    <div class="train-host" hidden=move||daily.open.get()>{super::layouts::hub(
            "panel destination-hub train-hub",
            view! {<header class="train-top"><h1>{t("nav.train")}</h1>{daily.button()}</header>},
            view! {
                <div class="train-feature">
                    {move ||data.with(|d|{
                        let Some(d)=d else{return view!{{super::feedback::loading(language,"train.loading","muted")}}.into_any()};
                        let s=suggestion(ctx,d,&language.get());
                        let action=s.action;
                        view!{
                            <div class="train-copy">
                                <span>{icon("train")}{t(s.label)}</span><h2>{s.title}</h2><p>{s.detail}</p>
                                <button class="primary train-start" on:click=move |_|go(action)>{t(s.button)}{icon("next")}</button>
                            </div>
                            {you::still_board(s.fen,you::side(!s.black))}
                        }.into_any()
                    })}
                </div>
                {move ||data.with(|d|d.as_ref().is_some_and(|d|d.failed)).then(||view!{
                    <div role="status">{t("train.error")} <button on:click=move |_|refresh.update(|n|*n+=1)>{t("puzzles.retry")}</button></div>
                })}
                {move ||data.with(|d|d.as_ref().and_then(|d|due_panel(ctx,d,go)))}
                <h2 class="train-choose">{t("train.choose")}</h2>
                <div class="hub-cards train-cards">{cards}</div>
            },
        )}</div>}
}
