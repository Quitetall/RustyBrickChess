use super::{AppState, Latest, Tasks, api, i18n};
use crate::{board::Board, model, review};
use leptos::prelude::*;
use rbc_wire::plans::Action;
use rbc_wire::plans::*;
mod editor;
mod lab;
mod report;
mod session;

const MODES: [(Mode, &str); 10] = [
    (Mode::Mixed, "plan.mixed"),
    (Mode::Puzzle, "nav.puzzles"),
    (Mode::Mistake, "train.mine"),
    (Mode::Recall, "plan.recall"),
    (Mode::Study, "nav.study"),
    (Mode::Endgame, "plan.endgame"),
    (Mode::Calculation, "plan.calc"),
    (Mode::Vision, "plan.vision"),
    (Mode::Tactics, "plan.tactics"),
    (Mode::Lesson, "plan.lesson"),
];
const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Plan,
    Run,
    Report,
    Editor,
    Probe,
    Lab,
}
#[derive(Clone, Copy)]
pub(super) struct Daily {
    ctx: AppState,
    tasks: Tasks,
    page: RwSignal<Page>,
    pub(super) open: RwSignal<bool>,
    data: RwSignal<Option<Overview>>,
    report: RwSignal<Option<Overview>>,
    repertoire: RwSignal<Option<i64>>,
    collection: RwSignal<Option<i64>>,
    goal: RwSignal<usize>,
    options: RwSignal<Options>,
    mode: RwSignal<Mode>,
    busy: RwSignal<bool>,
    error: RwSignal<String>,
    refresh: RwSignal<u32>,
    latest: Latest,
    confirm: RwSignal<bool>,
    receipt: RwSignal<String>,
    metadata: RwSignal<[String; 4]>,
}
impl Daily {
    pub(super) fn new(ctx: AppState, tasks: Tasks, refresh: RwSignal<u32>) -> Self {
        let s = Self {
            ctx,
            tasks,
            refresh,
            page: RwSignal::new(Page::Plan),
            open: RwSignal::new(false),
            data: RwSignal::new(None),
            report: RwSignal::new(None),
            repertoire: RwSignal::new(None),
            collection: RwSignal::new(None),
            goal: RwSignal::new(10),
            options: RwSignal::new(Options::default()),
            mode: RwSignal::new(Mode::Mixed),
            busy: RwSignal::new(false),
            error: RwSignal::new(String::new()),
            latest: Latest::new(),
            confirm: RwSignal::new(false),
            receipt: RwSignal::new(String::new()),
            metadata: RwSignal::new(Default::default()),
        };
        Effect::new(move |_| {
            ctx.settings.database_epoch.track();
            ctx.settings.profile_player.track();
            s.latest.ticket();
            s.busy.set(false);
            s.data.set(None);
            s.report.set(None);
            s.repertoire.set(None);
            s.collection.set(None);
            s.receipt.set(String::new());
            s.metadata.set(Default::default());
            s.confirm.set(false);
            s.page.set(Page::Plan);
            s.open.set(false);
            if ctx.training.lesson.get_untracked().is_some() {
                s.open.set(true);
                s.send(Action::Read, Page::Editor);
            } else if ctx.training.endgames.get_untracked() {
                ctx.training.endgames.set(false);
                s.open.set(true);
                s.mode.set(Mode::Endgame);
                s.send(Action::Read, Page::Probe);
            }
        });
        Effect::new(move |_| {
            if let Some(editor) = ctx.training.open_daily.get()
                && !s.busy.get()
            {
                ctx.training.open_daily.set(None);
                s.open.set(true);
                s.send(Action::Read, if editor { Page::Editor } else { Page::Plan });
            }
        });
        s
    }
    fn tr(self, key: &'static str) -> &'static str {
        i18n::t(&self.ctx.settings.language.get(), key)
    }
    fn label(self, m: Mode) -> &'static str {
        self.tr(MODES
            .iter()
            .find(|(v, _)| *v == m)
            .map_or("plan.mixed", |row| row.1))
    }
    fn go(self, page: Page) {
        self.confirm.set(false);
        self.error.set(String::new());
        self.page.set(page);
    }
    fn player(self) -> Option<String> {
        let s = self.ctx.settings.profile_player.get_untracked();
        (!s.trim().is_empty()).then(|| s.trim().to_owned())
    }
    fn send(self, action: Action, page: Page) {
        if self.busy.get_untracked() {
            return;
        }
        let ticket = self.latest.ticket();
        let player = self.player();
        let epoch = self.ctx.settings.database_epoch.get_untracked();
        self.busy.set(true);
        self.error.set(String::new());
        self.tasks.spawn(async move {
            let initial = matches!(action, Action::Read);
            let saved_lesson = matches!(action, Action::Save { .. } | Action::Remove { .. });
            let discard = match &action {
                Action::Grade { id, index, .. } | Action::Checkpoint { id, index, .. } => {
                    Some((*id, *index))
                }
                Action::Start {
                    previous: Some(id),
                    index,
                    ..
                } => Some((*id, *index)),
                _ => None,
            };
            let answer = if page == Page::Report {
                api::insights(
                    player.clone(),
                    self.repertoire.get_untracked(),
                    self.collection.get_untracked(),
                )
                .await
            } else {
                api::daily(player.clone(), action).await
            };
            if !ticket.current()
                || epoch != self.ctx.settings.database_epoch.get_untracked()
                || player != self.player()
            {
                return;
            }
            self.busy.set(false);
            match answer {
                Ok(data) => {
                    if saved_lesson {
                        self.ctx.training.lesson_draft.set(None);
                    }
                    if let Some((id, index)) = discard
                        && let Some(key) = self.data.with_untracked(|o| {
                            let session = o
                                .as_ref()?
                                .session
                                .as_ref()
                                .filter(|session| session.id == id)?;
                            session::cache_key(self, session, index)
                        })
                    {
                        crate::store::remove(&key);
                    }
                    if page == Page::Report {
                        self.report.set(Some(data))
                    } else {
                        if initial {
                            self.goal.set(data.goal);
                            self.options.set(
                                data.session
                                    .as_ref()
                                    .map(|s| s.options.clone())
                                    .unwrap_or_default(),
                            );
                        }
                        if let Some(r) = data.rating {
                            self.ctx.settings.puzzle_rating.set(r);
                        }
                        self.data.set(Some(data));
                        if !initial {
                            self.refresh.update(|n| *n = n.wrapping_add(1));
                        }
                    }
                    self.go(page);
                }
                Err(e) => self.error.set(e),
            }
        });
    }
    fn start(self) {
        let (previous, index, incomplete) = self.data.with_untracked(|d| {
            d.as_ref()
                .and_then(|o| o.session.as_ref())
                .map(|s| {
                    (
                        Some(s.id),
                        s.results.len(),
                        s.results.len() < s.cards.len()
                            && (s.options.minutes == 0
                                || s.seconds.iter().sum::<u32>() < s.options.minutes * 60),
                    )
                })
                .unwrap_or_default()
        });
        if incomplete && !self.confirm.get_untracked() {
            self.confirm.set(true);
            return;
        }
        self.send(
            Action::Start {
                options: self.options.get_untracked(),
                mode: self.mode.get_untracked(),
                goal: self.goal.get_untracked(),
                previous,
                index,
            },
            Page::Run,
        );
    }
    fn analyze(self, fen: String, title: String) {
        crate::handlers::create_analysis_workspace(self.ctx)(
            title,
            model::line_pgn(&fen, &[], "standard"),
            vec![],
            "standard".into(),
            0,
        );
    }
    pub(super) fn button(self) -> impl IntoView {
        view! {<div class="train-shortcuts">
        <button class="lesson-direct" on:click=move |_|{self.open.set(true);self.send(Action::Read,Page::Editor)}>{move||self.tr(if self.ctx.training.lesson_draft.with(Option::is_some){"plus.resumeedit"}else{"plan.lessons"})}</button>
        <button class="daily-open" on:click=move |_|{self.open.set(true);self.send(Action::Read,Page::Plan)}>{crate::views::icons::icon("train")}{move||self.tr("plan.today")}</button></div>}
    }
    pub(super) fn panel(self) -> impl IntoView {
        let tabs = [
            (Page::Plan, "plan.today"),
            (Page::Report, "plan.report"),
            (Page::Editor, "plan.lessons"),
            (Page::Probe, "plan.probe"),
            (Page::Lab, "plus.lab"),
        ];
        view! {<section class="daily" aria-busy=move||self.busy.get().to_string()>
        <header><button class="daily-back" disabled=move||self.busy.get() on:click=move |_|{if self.page.get_untracked()==Page::Run{self.go(Page::Plan)}else{self.open.set(false);}}>{crate::views::icons::icon("prev")}{move||self.tr("nav.train")}</button>
        <nav>{tabs.into_iter().map(|(p,k)|view!{<button disabled=move||self.busy.get() aria-pressed=move||(self.page.get()==p).to_string() on:click=move |_|{if p==Page::Report{self.send(Action::Read,p)}else{self.go(p)}}>{move||self.tr(k)}</button>}).collect_view()}</nav></header>
        {move||self.busy.get().then(||view!{<span role="status">{self.tr("train.loading")}</span>})}
        {move||(!self.error.get().is_empty()).then(||view!{<div class="daily-error" role="alert">{self.error.get()} <button on:click=move |_|self.send(Action::Read,Page::Plan)>{self.tr("puzzles.retry")}</button></div>})}
        {move||match self.page.get(){
        Page::Plan=>self.plan().into_any(),Page::Run=>session::run(self).into_any(),Page::Report=>report::show(self).into_any(),Page::Editor=>editor::lessons(self).into_any(),Page::Lab=>lab::lab(self).into_any(),Page::Probe=>session::probe(self).into_any()
        }}
        </section>}
    }
    fn customize(self) -> impl IntoView {
        let config = self.options;
        view! {<details class="daily-options">
        <summary>{self.tr("plan.custom")}</summary>
        <label>{self.tr("plan.time")}<input type="number" min="0" max="180" list="plan-times" prop:value=move||config.with(|c|c.minutes.to_string()) on:change=move|ev|config.update(|c|c.minutes=event_target_value(&ev).parse().unwrap_or(15)) /></label>
        <datalist id="plan-times">{[5,10,15,30,60].into_iter().map(|n|view!{<option value=n.to_string()></option>}).collect_view()}</datalist>
        <label>{self.tr("plan.rating")}<input type="number" min="100" max="3500" prop:value=move||config.with(|c|c.rating.map(|v|v.to_string()).unwrap_or_default()) on:change=move|ev|config.update(|c|c.rating=event_target_value(&ev).parse().ok())/></label>
        <label>{self.tr("plan.theme")}<input prop:value=move||config.with(|c|c.theme.clone()) on:input=move|ev|config.update(|c|c.theme=event_target_value(&ev))/></label>
        <label>{self.tr("plan.fresh")}" · "{move||config.with(|c|c.new_percent)}"%"<input type="range" min="0" max="100" step="10" prop:value=move||config.with(|c|c.new_percent.to_string()) on:input=move|ev|config.update(|c|c.new_percent=event_target_value(&ev).parse().unwrap_or(50))/></label>
        <label><input class="plan-auto" type="checkbox" prop:checked=move||config.with(|c|c.auto) on:change=move|ev|config.update(|c|c.auto=event_target_checked(&ev)) />{self.tr("plan.auto")}</label>
        <label><input class="plan-defer" type="checkbox" prop:checked=move||config.with(|c|c.deferred) on:change=move|ev|config.update(|c|c.deferred=event_target_checked(&ev)) />{self.tr("plan.defer")}</label>
        <fieldset hidden=move||self.mode.get()!=Mode::Mixed><legend>{self.tr("plan.sources")}</legend>
        {MODES.into_iter().skip(1).map(|(m,k)|view!{<label><input type="checkbox" prop:checked=move||config.with(|c|c.sources.contains(&m)) on:change=move|ev|config.update(|c|{c.sources.retain(|x|*x!=m);if event_target_checked(&ev){c.sources.push(m);}})/>{self.tr(k)}</label>}).collect_view()}</fieldset>
        </details>}
    }
    fn plan(self) -> impl IntoView {
        move || {
            self.data.with(|data|{
 let d=data.as_ref()?;
 let goal=self.goal.get();
 let today=d.today;
 let active=d.session.as_ref().filter(|s|s.results.len()<s.cards.len()&&(s.options.minutes==0||s.seconds.iter().sum::<u32>()<s.options.minutes*60)).map(|s|(s.results.len(),s.cards.len(),s.day.clone()));
 let done=d.session.as_ref().filter(|s|s.results.len()==s.cards.len()||(s.options.minutes>0&&s.seconds.iter().sum::<u32>()>=s.options.minutes*60)).map(|s|s.results.iter().filter(|g|**g==Grade::Correct).count());
 Some(view!{<div class="daily-grid">
 <section class="daily-card"><small>{d.day.clone()}</small><h2>{self.tr("plan.today")}</h2>
 <strong class="daily-total">{today}" / "{goal}</strong>
 <progress max=goal value=today aria-label=self.tr("plan.today")></progress>
 <div class="daily-week">{d.daily.iter().take(7).map(|(date,n,correct)| view!{<small>{date.clone()}" · "{*correct}"/"{*n}</small>}).collect_view()}</div>
 <p>{self.tr(if today>=goal as i64{"plan.goal_done"}else{"plan.rotate"})}</p>
 {d.stats.iter().filter(|a|a.attempts>=3).min_by_key(|a|a.correct*10000/a.attempts).and_then(|stat|{
 let mode=serde_json::from_value::<Mode>(stat.mode.clone().into()).ok()?;
 Some(view!{<button class="daily-recommend" on:click=move |_|self.mode.set(mode)>{self.tr("plus.suggest")}" · "{self.label(mode)}" · "{stat.correct}" / "{stat.attempts}</button>})
 })}
 {active.map(|(at,n,day)|view!{<button class="primary daily-resume" on:click=move |_|self.go(Page::Run)>{self.tr("plan.resume")}" · "{at}"/"{n}" · "{day}</button>})}
 {done.map(|n|view!{<p>{self.tr("plan.done")}" · "{n}" "{self.tr("plan.clean")}</p>})}
 </section>
 <section class="daily-card"><h2>{self.tr("plan.new")}</h2>
 <label>{self.tr("plan.goal")}<select class="daily-goal" on:change=move|ev|self.goal.set(event_target_value(&ev).parse().unwrap_or(10))>
 {[3,5,10,15,20,30,50].into_iter().map(|n|view!{<option value=n.to_string() selected=n==goal>{n}</option>}).collect_view()}</select></label>
 {self.customize()}
 <div class="daily-modes">{MODES.into_iter().enumerate().map(|(i,(mode,k))|view!{
 <button data-mode-id=i aria-pressed=move||(self.mode.get()==mode).to_string() on:click=move |_|{self.mode.set(mode);self.confirm.set(false)}>{self.tr(k)}</button>
 }).collect_view()}</div>
 {move||self.confirm.get().then(||view!{<p>{self.tr("plan.replace")} <button on:click=move |_|self.confirm.set(false)>{self.tr("common.cancel")}</button></p>})}
 <button class="primary daily-start" disabled=move||self.busy.get() on:click=move |_|self.start()>{move||self.tr(if self.confirm.get(){"plan.confirm"}else{"plan.start"})}</button>
 </section></div>})
 })
        }
    }
}
