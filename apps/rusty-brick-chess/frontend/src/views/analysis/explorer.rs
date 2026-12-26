//! The Explorer pane: the moves played from the board's position in your
//! games, fetched while the pane is open.

use super::Pane;
use crate::api;
use crate::i18n;
use crate::latest::{Latest, Tasks};
use crate::views::AppState;
use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;

/// The answers for positions already explored, newest last.
#[derive(Default)]
struct Seen {
    order: std::collections::VecDeque<String>,
    answers: std::collections::HashMap<String, api::Explorer>,
}

impl Seen {
    const KEEP: usize = 256;

    fn get(&mut self, fen: &str) -> Option<api::Explorer> {
        let answer = self.answers.get(fen)?.clone();
        self.order.retain(|seen| seen != fen);
        self.order.push_back(fen.to_owned());
        Some(answer)
    }

    fn put(&mut self, fen: String, answer: api::Explorer) {
        self.order.retain(|seen| *seen != fen);
        self.order.push_back(fen.clone());
        self.answers.insert(fen, answer);
        if self.order.len() > Self::KEEP
            && let Some(oldest) = self.order.pop_front()
        {
            self.answers.remove(&oldest);
        }
    }
}

/// Whether what is shown can stay, dimmed, while the next position loads.
/// Only a table can: an empty answer or an error would read as the new
/// position's.
fn dims(shown: &Option<Result<api::Explorer, String>>) -> bool {
    matches!(shown, Some(Ok(answer)) if !answer.continuations.is_empty())
}

/// Both entry points own separate board cursors. They share the request,
/// cancellation, source selection, cache and continuation table.
#[derive(Clone, Copy)]
pub(crate) struct Explorer {
    ctx: AppState,
    tasks: Tasks,
    latest: Latest,
    seen: StoredValue<Seen>,
    result: RwSignal<Option<Result<api::Explorer, String>>>,
    pending: RwSignal<bool>,
    position: RwSignal<String>,
    source: RwSignal<String>,
}

impl Explorer {
    pub(crate) fn new(ctx: AppState, tasks: Tasks, source: RwSignal<String>) -> Self {
        let seen = StoredValue::new(Seen::default());
        Effect::new(move |_| {
            ctx.analysis.game_detail.track();
            ctx.library.games.track();
            seen.set_value(Seen::default());
        });
        Self {
            ctx,
            tasks,
            latest: Latest::new(),
            seen,
            result: RwSignal::new(None),
            pending: RwSignal::new(false),
            position: RwSignal::new(String::new()),
            source,
        }
    }

    pub(crate) fn request(self, fen: String, refresh: bool) {
        let ticket = self.latest.ticket();
        self.position.set(fen.clone());
        let source = self.source.get_untracked();
        let key = format!("{source} {fen}");
        if !refresh
            && let Some(answer) = self.seen.try_update_value(|seen| seen.get(&key)).flatten()
        {
            self.result.set(Some(Ok(answer)));
            self.pending.set(false);
            return;
        }
        if refresh || !self.result.with_untracked(dims) {
            self.result.set(None);
        }
        self.pending.set(!fen.is_empty());
        if fen.is_empty() {
            return;
        }
        self.tasks.spawn(async move {
            if !refresh {
                TimeoutFuture::new(150).await;
            }
            if !ticket.current() {
                return;
            }
            let result = api::explore(&fen, (source != "local").then_some(source.as_str())).await;
            if ticket.current() {
                if let Ok(answer) = &result {
                    self.seen.update_value(|seen| seen.put(key, answer.clone()));
                }
                self.result.set(Some(result));
                self.pending.set(false);
            }
        });
    }

    pub(crate) fn panel(
        self,
        play: impl Fn(String) + Copy + Send + Sync + 'static,
    ) -> impl IntoView {
        let lang = self.ctx.settings.language;
        let t = move |key| move || i18n::t(&lang.get(), key);
        view! {
            <div class="explorer-panel">
                <div class="source-row">
                    <select class="game-source" aria-label=t("openings.source") prop:value=move ||self.source.get()
                        on:change=move |ev|{
                            self.source.set(event_target_value(&ev));
                            self.request(self.position.get_untracked(),true);
                        }>
                        <option value="local">{t("openings.local")}</option>
                        <option value="lichess">{t("openings.lichess")}</option>
                        <option value="masters">{t("openings.masters")}</option>
                    </select>
                    <button class="explorer-refresh" title=t("approvals.refresh") aria-label=t("approvals.refresh")
                        on:click=move |_|self.request(self.position.get_untracked(),true)>"↻"</button>
                </div>
                <div class="opening" aria-busy=move ||self.pending.get().to_string()>
                {move ||match self.result.get(){
                    None=>view!{<p class="muted">{t("analysis.explorer_loading")}</p>}.into_any(),
                    Some(Err(error))=>view!{<p role="alert" class="error">{error}</p>}.into_any(),
                    Some(Ok(answer))=>{
                        let title=format!("{} {}",answer.eco.unwrap_or_default(),answer.name.unwrap_or_default());
                        let empty=answer.continuations.is_empty();
                        view!{
                            <div class="opening-name explorer-name">{title.trim().to_owned()}</div>
                            {empty.then(||view!{
                                <p class="explorer-empty">{t("openings.empty")}</p>
                                {move ||(self.source.get()=="local").then(||view!{
                                    <p class="muted" title=t("analysis.explorer_empty")>{t("analysis.explorer_empty_hint")}</p>
                                })}
                            })}
                            <div class="table open explorer-table" hidden=empty>
                                <div class="row head">
                                    <span>{t("db.move")}</span><span>{t("db.games")}</span>
                                    <span>{move ||i18n::side(&lang.get(),true)}</span>
                                    <span>{t("db.draw")}</span>
                                    <span>{move ||i18n::side(&lang.get(),false)}</span>
                                </div>
                                {answer.continuations.into_iter().map(|c|{
                                    let total=(c.white+c.draw+c.black).max(1) as f64;
                                    let pct=|n:i64|n as f64*100./total;
                                    let (w,d,b)=(pct(c.white),pct(c.draw),pct(c.black));
                                    let uci=c.uci.clone();
                                    let style=format!("--w:{w:.2}%;--d:{d:.2}%");
                                    let label=format!("{}: {w:.0}% / {d:.0}% / {b:.0}%",c.san);
                                    view!{
                                        <div class="row" style=style data-explorer-move=c.uci.clone()>
                                            <span><button class="explorer-move" title=label.clone() aria-label=label disabled=move ||self.pending.get()
                                                on:click=move |_|play(uci.clone())>{c.san}</button>
                                                <span class="wdl" title=t("analysis.explorer_wdl") aria-hidden="true"><i class="w"></i><i class="d"></i><i class="b"></i></span>
                                            </span>
                                            <span>{c.games}</span><span>{c.white}</span><span>{c.draw}</span><span>{c.black}</span>
                                        </div>
                                    }
                                }).collect_view()}
                            </div>
                        }.into_any()
                    }
                }}
                </div>
            </div>
        }
    }
}
pub(super) fn explorer(
    ctx: AppState,
    tasks: Tasks,
    shown: RwSignal<Pane>,
    simple: RwSignal<bool>,
) -> impl IntoView {
    let query = Explorer::new(ctx, tasks, RwSignal::new("local".to_string()));
    Effect::new(move |_| {
        let active = if super::is_detailed(ctx) {
            shown.get() == Pane::Explorer
        } else {
            simple.get()
        };
        if active {
            ctx.library.games.track();
            query.request(ctx.analysis.fen.get(), false);
        } else {
            query.latest.cancel();
        }
    });
    query.panel(move |uci| ctx.analysis.play_uci.set(Some(uci)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(name: &str) -> api::Explorer {
        api::Explorer {
            eco: None,
            name: Some(name.into()),
            continuations: Vec::new(),
        }
    }

    #[test]
    fn the_least_recently_seen_position_is_dropped_first() {
        let mut seen = Seen::default();
        for n in 0..Seen::KEEP {
            seen.put(n.to_string(), answer(&n.to_string()));
        }
        // Seen again: no longer the oldest.
        assert_eq!(seen.get("0").and_then(|a| a.name), Some("0".into()));
        seen.put("new".into(), answer("new"));
        assert!(seen.get("1").is_none());
        assert!(seen.get("0").is_some() && seen.get("new").is_some());
        assert_eq!(seen.answers.len(), Seen::KEEP);
        assert_eq!(seen.order.len(), Seen::KEEP);
    }

    #[test]
    fn only_a_table_stays_on_screen_while_the_next_position_loads() {
        let mut table = answer("table");
        table.continuations.push(rbc_wire::Continuation {
            uci: "e2e4".into(),
            san: "e4".into(),
            games: 1,
            white: 1,
            draw: 0,
            black: 0,
        });
        assert!(dims(&Some(Ok(table))));
        assert!(!dims(&Some(Ok(answer("empty")))));
        assert!(!dims(&Some(Err("offline".into()))));
        assert!(!dims(&None));
    }
}
