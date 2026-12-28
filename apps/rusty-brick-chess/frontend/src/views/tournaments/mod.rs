//! The Tournaments page: model tournaments the server plays, their rounds and
//! standings, and the leaderboard across every rated game.

mod bench;
mod broadcast;
mod detail;
mod entry;
mod leaderboard;

use crate::latest::{Latest, Tasks};
use leptos::prelude::*;
use rbc_wire::{Provider, SeatRef, TournamentDetail, TournamentRow};

use crate::i18n;
use crate::views::AppState;
use crate::{ai_api, api};

/// The page's state, shared by its parts.
#[derive(Clone, Copy)]
struct Page {
    ctx: AppState,
    tasks: Tasks,
    language: RwSignal<String>,
    message: RwSignal<String>,
    /// None until the list has loaded once, so a failed load is not shown as
    /// "none yet".
    list: RwSignal<Option<Vec<TournamentRow>>>,
    selected: RwSignal<Option<String>>,
    detail: RwSignal<Option<TournamentDetail>>,
    /// The newest reader of the selected tournament: one that follows a run
    /// stops when another starts.
    following: Latest,
    list_load: Latest,
    log: RwSignal<Vec<String>>,
    busy: RwSignal<bool>,
    /// Registered providers, which name their seats.
    providers: RwSignal<Vec<Provider>>,
}

impl Page {
    fn tr(self, key: &'static str) -> impl Fn() -> &'static str + Copy {
        let language = self.language;
        move || i18n::t(&language.get(), key)
    }

    /// Read the registered providers again: a seat names its provider by
    /// label, and one registered since the page opened would otherwise show
    /// without it.
    fn reload_providers(self) {
        self.tasks.spawn(async move {
            match api::list_providers().await {
                Ok(providers) => self.providers.set(providers),
                Err(error) => self.message.set(error),
            }
        });
    }

    fn reload_list(self) {
        let ticket = self.list_load.ticket();
        self.tasks.spawn(async move {
            let list = ai_api::list_tournaments().await;
            if !ticket.current() {
                return;
            }
            match list {
                Ok(list) => {
                    if self.selected.with_untracked(|s| {
                        s.as_ref()
                            .is_some_and(|id| !list.iter().any(|r| r.id == *id))
                    }) {
                        self.selected.set(None);
                        self.following.cancel();
                        self.detail.set(None);
                    }
                    self.list.set(Some(list))
                }
                Err(error) => self.message.set(error),
            }
        });
    }

    /// Read tournament `id`, and keep reading it every two seconds while the
    /// server plays it.
    fn follow(self, id: String) {
        let ticket = self.following.ticket();
        self.tasks.spawn(async move {
            loop {
                let detail = ai_api::tournament_detail(&id).await;
                if !ticket.current() {
                    return;
                }
                let running = match detail {
                    Ok(detail) => {
                        let running = detail.tournament.status == "Running";
                        self.detail.set(Some(detail));
                        running
                    }
                    Err(error) => {
                        self.message.set(error);
                        false
                    }
                };
                if !running {
                    break;
                }
                gloo_timers::future::TimeoutFuture::new(2000).await;
                if !ticket.current() {
                    return;
                }
            }
            self.reload_list();
        });
    }
}

/// A status as the server spells it, in words.
fn status_key(status: &str) -> &'static str {
    match status {
        "Running" | "running" => "tour.status_running",
        "Finished" | "finished" => "tour.status_finished",
        _ => "tour.status_paused",
    }
}

/// The seat a competitor id names (`llm:<provider>:<model>`), where the
/// provider is one word or a `local:` or `provider:` reference.
fn seat_of(competitor: &str) -> Option<SeatRef> {
    let rest = competitor.strip_prefix("llm:")?;
    let (kind, rest) = rest.split_once(':')?;
    let (provider, model) = match rest.split_once(':') {
        Some((name, model)) if kind == "local" || kind == "provider" => {
            (format!("{kind}:{name}"), model)
        }
        _ => (kind.to_owned(), rest),
    };
    (!model.is_empty()).then(|| SeatRef {
        provider,
        model: model.to_owned(),
    })
}

/// A seat as a person knows it: the model, and where it runs.
fn seat_name(seat: &SeatRef, providers: &[Provider]) -> String {
    let place = match seat.provider.split_once(':') {
        Some(("provider", id)) => providers
            .iter()
            .find(|provider| provider.id == id)
            .map(|provider| provider.label.clone()),
        Some(("local", label)) => Some(label.to_owned()),
        _ if seat.provider == "local" => None,
        _ => Some(seat.provider.clone()),
    };
    match place {
        Some(place) if place != seat.model => format!("{} ({place})", seat.model),
        _ => seat.model.clone(),
    }
}

/// A competitor id as a person knows it.
fn competitor_name(competitor: &str, providers: &[Provider]) -> String {
    seat_of(competitor).map_or_else(|| competitor.to_owned(), |seat| seat_name(&seat, providers))
}

pub fn tournaments(ctx: AppState) -> impl IntoView {
    let tasks = Tasks::new();
    let page = Page {
        ctx,
        tasks,
        language: ctx.settings.language,
        message: ctx.shell.status,
        list: RwSignal::new(None),
        selected: ctx.library.event,
        detail: RwSignal::new(None),
        following: Latest::new(),
        list_load: Latest::new(),
        log: RwSignal::new(Vec::new()),
        busy: RwSignal::new(false),
        providers: RwSignal::new(Vec::new()),
    };
    let board = leaderboard::Board::new(page);
    let leaderboard_open = RwSignal::new(false);
    let benchmarks = RwSignal::new(false);
    Effect::new(move |_| {
        if ctx.library.benchmarks.get() {
            ctx.library.benchmarks.set(false);
            leaderboard_open.set(false);
            benchmarks.set(true);
        }
    });
    Effect::new(move |_| page.reload_list());
    // A finished game can close a rating period: read the leaderboard again.
    Effect::new(move |decided: Option<Option<usize>>| {
        let now = page.detail.with(|detail| {
            detail.as_ref().map(|d| {
                d.tournament
                    .schedule
                    .rounds
                    .iter()
                    .flat_map(|round| &round.games)
                    .filter(|game| game.outcome.is_some())
                    .count()
            })
        });
        if let (Some(Some(before)), Some(now)) = (decided, now)
            && before != now
        {
            board.reload();
        }
        now
    });
    Effect::new(move |_| {
        if let Some(id) = page.selected.get() {
            page.detail.set(None);
            page.follow(id);
        }
    });

    crate::views::layouts::browser(
        "panel competition-view",
        view! {
                <div class="panel-head">
                    <h2>{page.tr("screen.competition")}</h2>
                    <div class="section-links">
                        <button type="button" data-competition="tournaments" aria-pressed=move || (!leaderboard_open.get()&&!benchmarks.get()).to_string()
                            on:click=move |_|{benchmarks.set(false);leaderboard_open.set(false)}>{page.tr("play.tournaments")}</button>
                        <button type="button" data-competition="leaderboard" aria-pressed=move || leaderboard_open.get().to_string()
                            on:click=move |_|{benchmarks.set(false);leaderboard_open.set(true)}>{page.tr("play.leaderboard")}</button>
                        <button type="button" data-competition="benchmarks" aria-pressed=move||benchmarks.get().to_string() on:click=move |_|{leaderboard_open.set(false);benchmarks.set(true)}>{page.tr("plus.bench")}</button>
                        <button type="button" data-competition="matches" on:click=move |_| {
                            ctx.practice.practice_mode.set(crate::model::PracticeMode::Engine);
                            crate::handlers::switch_tab(ctx)(crate::model::Tab::Practice);
                        }>{page.tr("practice.match")}</button>
                        {super::layouts::link(ctx,crate::model::Tab::Engines,"settings.engines")}
                    </div>
                    <button class="tournament-refresh" on:click=move |_| {
                        board.reload();
                        page.reload_list();
                        if let Some(id) = page.selected.get_untracked() {
                            page.follow(id);
                        }
                    }>{page.tr("approvals.refresh")}</button>
                </div>
                <div class="match-panel">
                    <div class="bench-page" hidden=move||!benchmarks.get()>{bench::panel(page)}</div>
                    <div hidden=move || !leaderboard_open.get()>{leaderboard::leaderboard(page, board)}</div>
                    <section class="tournaments" hidden=move || leaderboard_open.get()||benchmarks.get()>
                        <section class="competition-setup">
                            <h3>{page.tr("tour.create")}</h3>
                            {entry::form(page)}

                        </section>
                        <section class="competition-event">
                        <h3>{page.tr("play.tournaments")}</h3>
                        {detail::list(page)}
                        {detail::controls(page)}
                        {broadcast::panel(page)}
                        {detail::rounds(page)}
                        {detail::log(page)}
                        {detail::standings(page)}
                        </section>
                    </section>
                </div>
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(id: &str, label: &str) -> Provider {
        serde_json::from_value(serde_json::json!({
            "id": id, "label": label, "kind": "openai_compatible", "base_url": "http://x",
            "key_ref": null, "key_resolves": false, "key_source": "", "models": [],
            "created": 0, "updated": 0,
        }))
        .unwrap()
    }

    #[test]
    fn a_competitor_reads_as_its_model_and_where_it_runs() {
        let providers = [provider("3f2a", "OpenRouter")];
        for (id, name) in [
            ("llm:provider:3f2a:qwen3:8b", "qwen3:8b (OpenRouter)"),
            ("llm:provider:gone:m", "m"),
            ("llm:local:Ollama:llama3:8b", "llama3:8b (Ollama)"),
            ("llm:local:rbc-test-bot:rbc-test-bot", "rbc-test-bot"),
            ("llm:local:assistant", "assistant"),
            ("llm:fixture:Quartz", "Quartz (fixture)"),
            ("engine:stockfish", "engine:stockfish"),
            ("llm:local:", "llm:local:"),
        ] {
            assert_eq!(competitor_name(id, &providers), name, "{id}");
        }
    }
}
