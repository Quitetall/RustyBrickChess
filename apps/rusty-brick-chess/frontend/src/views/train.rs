//! Train owns suggestions and launch intents. Exercise state stays with the
//! corresponding board, and is invalidated when the open database changes.
use super::{AppState, icons::icon, mistakes, study, trainer::Exercise, you};
use crate::{
    api, handlers, i18n,
    latest::{Latest, Tasks},
    model::*,
};
use leptos::prelude::*;

#[derive(Clone, Copy)]
pub struct Training {
    recent: RwSignal<Vec<Exercise>>,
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

impl Training {
    pub(super) fn new() -> Self {
        Self {
            recent: RwSignal::new(Vec::new()),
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

#[derive(Clone)]
struct Reading {
    id: String,
    title: String,
    chapter: String,
    name: String,
    done: usize,
    total: usize,
    board: api::Board,
}

async fn reading(
    selected: Option<String>,
    run: Option<ChapterRun>,
) -> Result<Option<Reading>, String> {
    let studies = api::list_studies().await?;
    let Some(id) = selected.or_else(|| studies.first().map(|s| s.id.clone())) else {
        return Ok(None);
    };
    let Some(item) = studies.into_iter().find(|s| s.id == id) else {
        return Ok(None);
    };
    let list = api::list_chapters(&id).await?;
    let progress = api::study_progress(&id).await?;
    let last = api::last_chapter(&id);
    let pending = |c: &&api::Chapter| !study::chapter_done(&progress, &c.id);
    let Some(ch) = list
        .iter()
        .filter(pending)
        .find(|c| Some(&c.id) == last.as_ref())
        .or_else(|| list.iter().find(pending))
        .or_else(|| list.first())
    else {
        return Ok(None);
    };
    let board_id = run
        .filter(|r| ch.board_ids().contains(&r.board) || ch.primary_board_id == r.board)
        .map_or_else(|| study::first_board(ch), |r| r.board);
    if board_id.is_empty() {
        return Ok(None);
    }
    let board = api::get_board(&board_id).await?;
    Ok(Some(Reading {
        id,
        title: item.title,
        chapter: ch.id.clone(),
        name: ch.title.clone(),
        done: study::chapters_done(&list, &progress),
        total: list.len(),
        board,
    }))
}

#[derive(Clone, Copy)]
enum Action {
    Resume(Exercise),
    Due(i64),
    Puzzle,
    Import,
    Read,
    Explorer,
    Guess,
    Spar,
    Mistakes,
    ReviewStudy,
    ReviewPuzzle,
    ReviewMistake,
}

fn launch(ctx: AppState, action: Action, data: Option<&Data>) {
    let reading = data.and_then(|d| d.reading.as_ref());
    let t = ctx.training;
    let o = ctx.openings;
    let target = match action {
        Action::ReviewStudy => {
            let Some(item) = data.and_then(|d| d.queue.study.as_ref()) else {
                return;
            };
            ctx.shell.study_id.set(Some(item.study.clone()));
            api::remember_chapter(&item.study, &item.chapter);
            t.resume_board
                .set(Some((item.board.clone(), item.revision)));
            t.read_study.set(true);
            Tab::Study
        }
        Action::ReviewPuzzle => {
            let Some(item) = data.and_then(|d| d.queue.puzzle.clone()) else {
                return;
            };
            t.puzzle_source.set(Some("library"));
            t.start_puzzle.set(Some(item));
            Tab::Puzzles
        }
        Action::ReviewMistake => {
            let Some(item) = data.and_then(|d| d.queue.mistake) else {
                return;
            };
            t.mistake.set(Some(item));
            t.puzzle_source.set(Some("mine"));
            Tab::Puzzles
        }
        Action::Read | Action::Resume(Exercise::Chapter) => {
            if let Some(r) = reading {
                ctx.shell.study_id.set(Some(r.id.clone()));
                api::remember_chapter(&r.id, &r.chapter);
                if matches!(action, Action::Resume(_)) {
                    t.resume_board
                        .set(Some((r.board.id.clone(), r.board.revision)));
                }
                t.read_study.set(true);
            }
            Tab::Study
        }
        Action::Resume(Exercise::Recall) => Tab::Openings,
        Action::Due(id) => {
            o.opening_mode.set(OpeningMode::Repertoire);
            t.review.set(Some(id));
            Tab::Openings
        }
        Action::Explorer => {
            o.opening_mode.set(OpeningMode::Explorer);
            o.rep_card.set(None);
            Tab::Openings
        }
        Action::Spar | Action::Guess | Action::Resume(Exercise::Guess | Exercise::Spar) => {
            ctx.practice.practice_mode.set(
                if matches!(action, Action::Spar | Action::Resume(Exercise::Spar)) {
                    PracticeMode::Spar
                } else {
                    PracticeMode::Guess
                },
            );
            Tab::Practice
        }
        _ => {
            t.puzzle_source.set(Some(
                if matches!(action, Action::Mistakes | Action::Resume(Exercise::Mistake)) {
                    "mine"
                } else {
                    "library"
                },
            ));
            t.start_puzzle.set(
                data.filter(|_| matches!(action, Action::Puzzle))
                    .and_then(|d| d.puzzle.clone()),
            );
            t.import_csv.set(matches!(action, Action::Import));
            Tab::Puzzles
        }
    };
    handlers::switch_tab(ctx)(target);
}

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

fn suggestion(ctx: AppState, data: &Data, lang: &str) -> Suggestion {
    let tr = |key| i18n::t(lang, key).to_owned();
    let p = ctx.practice;
    let q = ctx.puzzles;
    let o = ctx.openings;
    let resume = |kind, title, detail, fen, black| Suggestion {
        label: "train.resume",
        title,
        detail,
        fen,
        black,
        action: Action::Resume(kind),
        button: "train.resume",
    };
    for kind in ctx.training.recent.get() {
        match kind {
            Exercise::Puzzle
                if q.puzzle.with(Option::is_some)
                    && matches!(
                        q.puzzle_state.get(),
                        PuzzleState::Waiting | PuzzleState::Correct
                    ) =>
            {
                return resume(
                    kind,
                    tr("nav.puzzles"),
                    tr("puzzles.library"),
                    last_fen(q.puzzle_pgn.get()),
                    q.puzzle_orientation.get() == "black",
                );
            }
            Exercise::Guess if p.practice_step.get() < p.practice_sans.with(Vec::len) => {
                if let Some(g) = p.practice_game.get() {
                    let sans = p.practice_sans.get();
                    return resume(
                        kind,
                        tr("practice.guess"),
                        i18n::tf(
                            lang,
                            "db.vs",
                            &[("white", g.white.clone()), ("black", g.black.clone())],
                        ),
                        last_fen(line_pgn(
                            &g.fen,
                            &sans[..p.practice_step.get()],
                            g.variant_name(),
                        )),
                        false,
                    );
                }
            }
            Exercise::Spar if !p.spar_pgn.with(String::is_empty) && !p.spar_finished.get() => {
                return resume(
                    kind,
                    tr("practice.spar"),
                    p.spar_status.get(),
                    last_fen(p.spar_pgn.get()),
                    p.spar_player.get() == "black",
                );
            }
            Exercise::Recall if o.rep_feedback.with(String::is_empty) => {
                if let Some(card) = o.rep_card.get() {
                    return resume(
                        kind,
                        tr("openings.rep_training"),
                        tr("nav.openings"),
                        card.fen.clone(),
                        !white_to_move(&card.fen),
                    );
                }
            }
            Exercise::Chapter => {
                if let Some(r) = &data.reading
                    && r.done < r.total
                {
                    let run = ctx
                        .training
                        .chapter
                        .get()
                        .filter(|s| s.board == r.board.id && s.revision == r.board.revision);
                    return Suggestion {
                        label: "nav.study",
                        title: r.title.clone(),
                        detail: r.name.clone(),
                        button: "train.chapter",
                        action: Action::Resume(kind),
                        black: run.as_ref().is_some_and(|s| !s.white),
                        fen: run.map_or_else(|| r.board.start_fen.clone(), |s| s.fen),
                    };
                }
            }
            _ => {}
        }
    }
    if let Some((rep, card)) = &data.due {
        return Suggestion {
            label: "train.due",
            title: rep.name.clone(),
            detail: due_count(lang, rep.due),
            button: "train.review",
            action: Action::Due(rep.id),
            fen: card.fen.clone(),
            black: rep.color == "black",
        };
    }
    if let Some(m) = &data.mistake
        && (data.queue.mistake.is_some() || data.queue.puzzle.is_none())
    {
        return Suggestion {
            label: "train.mine",
            title: tr("train.tactics"),
            detail: i18n::tf(lang, "you.puzzle_from", &[("name", m.opponent.clone())]),
            button: "train.try",
            action: if data.queue.mistake.is_some() {
                Action::ReviewMistake
            } else {
                Action::Mistakes
            },
            fen: m.fen.clone(),
            black: !m.as_white,
        };
    }
    if let Some(puzzle) = data.queue.puzzle.as_ref().or(data.puzzle.as_ref()) {
        let setup = puzzle.moves.split_whitespace().count() > 1;
        let san = puzzle
            .moves_san
            .split_whitespace()
            .take(usize::from(setup))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        return Suggestion {
            label: "nav.puzzles",
            title: tr("train.tactics"),
            detail: i18n::tf(
                lang,
                "puzzles.title",
                &[
                    ("id", puzzle.id.clone()),
                    ("rating", puzzle.rating.to_string()),
                ],
            ),
            button: "train.try",
            action: if data.queue.puzzle.is_some() {
                Action::ReviewPuzzle
            } else {
                Action::Puzzle
            },
            fen: last_fen(line_pgn(&puzzle.fen, &san, "standard")),
            black: white_to_move(&puzzle.fen) == setup,
        };
    }
    Suggestion {
        label: "train.new",
        title: tr("train.library"),
        detail: tr("train.puzzles"),
        button: "puzzles.import_csv",
        action: Action::Import,
        fen: START_FEN.to_owned(),
        black: false,
    }
}

pub(super) fn due_count(lang: &str, n: i64) -> String {
    i18n::tn(lang, n, "train.one", "train.count", &[])
}

async fn load(ctx: AppState) -> Data {
    let mut d = Data::default();
    let player = ctx.settings.profile_player.get_untracked();
    let id = ctx.shell.study_id.get_untracked();
    let theme = ctx.puzzles.puzzle_theme.get_untracked();
    let rating = ctx.settings.puzzle_rating.get_untracked();
    match api::review_queue(player.trim()).await {
        Ok(queue) => d.queue = queue,
        Err(_) => d.failed = true,
    }
    match api::repertoires().await {
        Ok(sets) => {
            d.sets_loaded = Some(sets.clone());
            d.sets = sets.len();
            d.count = sets.iter().map(|s| s.due).sum();
            if let Some(rep) = sets
                .into_iter()
                .filter(|r| r.due > 0)
                .min_by_key(|r| Some(r.id) != d.queue.repertoire)
            {
                match api::next_repertoire_card(rep.id).await {
                    Ok(Some(c)) => d.due = Some((rep, c)),
                    Ok(None) => {}
                    Err(_) => d.failed = true,
                }
            }
        }
        Err(_) => d.failed = true,
    }
    let personal = api::you(player.trim()).await;
    d.failed |= personal.is_err();
    d.mistake = mistakes::unsolved(&Some(personal), &mistakes::Solved::new())
        .into_iter()
        .min_by_key(|m| Some((m.game_id, m.ply)) != d.queue.mistake);
    match reading(id, ctx.training.chapter.get_untracked()).await {
        Ok(r) => d.reading = r,
        Err(_) => d.failed = true,
    }
    if d.due.is_none() && d.mistake.is_none() && d.queue.puzzle.is_none() {
        match api::next_puzzle(Some(rating), Some(&theme)).await {
            Ok(p) => d.puzzle = p,
            Err(_) => d.failed = true,
        }
    }
    d
}

fn due_panel(
    ctx: AppState,
    data: &Data,
    go: impl Fn(Action) + Copy + Send + Sync + 'static,
) -> Option<AnyView> {
    let queue = &data.queue;
    if queue.scheduled == 0 {
        return None;
    }
    let lang = ctx.settings.language.get();
    let t = |k| i18n::t(&lang, k);
    let total = queue.puzzles + queue.cards + queue.studies + queue.mistakes;
    let headline = if total == 0 {
        t("srs.clear").to_owned()
    } else {
        i18n::tn(&lang, total, "srs.one", "srs.many", &[])
    };
    let next = queue
        .next_at
        .as_ref()
        .map(|date| i18n::tf(&lang, "srs.next", &[("date", date.clone())]));
    let buttons = [
        (
            "recall",
            "openings.repertoires",
            queue.cards,
            queue.repertoire.map(Action::Due),
        ),
        (
            "mistake",
            "train.mine",
            queue.mistakes,
            Some(Action::ReviewMistake),
        ),
        (
            "puzzle",
            "nav.puzzles",
            queue.puzzles,
            Some(Action::ReviewPuzzle),
        ),
        (
            "chapter",
            "nav.study",
            queue.studies,
            Some(Action::ReviewStudy),
        ),
    ];
    Some(view!{
        <section class="review-schedule" data-due=total>
            <div class="srs-summary"><strong>{headline}</strong><span>{next}</span></div>
            <div class="srs-actions">
                {buttons.into_iter().filter_map(|(kind,key,n,action)|{
                    let action=action?;
                    (n>0).then(||view!{
                        <button data-review-kind=kind on:click=move |_|go(action)>{t(key)}<b>{n}</b>{icon("next")}</button>
                    })
                }).collect_view()}
            </div>
            <details><summary>{t("srs.how")}</summary><p>{t("srs.rule")}</p>
                <span>{i18n::tf(&lang,"srs.total",&[("n",queue.scheduled.to_string())])}</span>
            </details>
        </section>
    }.into_any())
}

pub fn hub(ctx: AppState, tabs: &'static [Tab]) -> impl IntoView {
    let tasks = Tasks::new();
    let language = ctx.settings.language;
    let data = RwSignal::new(None::<Data>);
    let latest = Latest::new();
    let refresh = RwSignal::new(0u32);
    Effect::new(move |_| {
        refresh.track();
        ctx.settings.database_epoch.track();
        ctx.settings.profile_player.track();
        ctx.settings.puzzle_rating.track();
        ctx.library.home_refresh.track();
        let ticket = latest.ticket();
        data.set(None);
        tasks.spawn(async move {
            let mut d = load(ctx).await;
            if ticket.current() {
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
            if tab==Tab::Study && data.with_untracked(|d|d.as_ref().is_some_and(|d|d.reading.is_some())){
                go(Action::Read);
                return;
            }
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
    super::layouts::hub(
        "panel destination-hub train-hub",
        view! {<h1>{t("nav.train")}</h1>},
        view! {
            <div class="train-feature">
                {move ||data.with(|d|{
                    let Some(d)=d else{return view!{<p role="status">{t("train.loading")}</p>}.into_any()};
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
    )
}
