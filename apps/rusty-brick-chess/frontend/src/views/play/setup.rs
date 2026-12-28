//! Setting up a game: the choices (remembered between visits), the panel that
//! makes them, and the recent games to go back to.

use leptos::prelude::*;
use rbc_wire::{Player, Side, WatchSettings};
use serde_json::{Value, json};

use super::controller::Play;
use super::models::{ai_fields, watch_fields};
use super::seats::*;
use crate::i18n;

const SETUP_KEY: &str = "rbc.play.setup";

/// The choices on the setup panel. They are remembered between visits.
#[derive(Clone, Copy)]
pub(super) struct Setup {
    pub(super) opponent: RwSignal<Opponent>,
    pub(super) elo: RwSignal<u32>,
    pub(super) time: RwSignal<&'static str>,
    /// "white", "random" or "black".
    color: RwSignal<&'static str>,
    /// In a game between two people, turn the board to face the side to move.
    pub(super) turn_board: RwSignal<bool>,
    /// The AI model, as a key from `Models::ai_options`.
    pub(super) ai: RwSignal<String>,
    /// The AI model was chosen by the person (not defaulted).
    pub(super) ai_chosen: RwSignal<bool>,
    /// A model was picked on this visit, so the stored seats, arriving after
    /// it, do not replace it.
    pub(super) picked: RwSignal<bool>,
    /// A game against a model: "casual" or "competitive".
    pub(super) mode: RwSignal<&'static str>,
    /// A game against the engine or a person: "standard" or "chess960".
    start: RwSignal<&'static str>,
    /// Custom seats can override the saved model without changing the AI preset.
    pub(super) custom_white: RwSignal<Option<String>>,
    pub(super) custom_black: RwSignal<Option<String>>,
    pub(super) watch_white: RwSignal<String>,
    /// Keep each side's reasoning when two models play.
    pub(super) white_reasoning: RwSignal<bool>,
    pub(super) black_reasoning: RwSignal<bool>,
}

impl Setup {
    pub(super) fn position_side(self, flipped: bool) {
        self.color.set(if flipped { "black" } else { "white" });
        self.start.set("standard");
    }
    pub(super) fn load() -> Self {
        let stored = crate::store::get_json::<Value>(SETUP_KEY).unwrap_or(Value::Null);
        let time = stored["time"].as_str().unwrap_or("5+3");
        let time = TIME_CONTROLS
            .iter()
            .find(|(label, _)| *label == time)
            .map_or("5+3", |(label, _)| *label);
        let color = match stored["color"].as_str() {
            Some("black") => "black",
            Some("random") => "random",
            _ => "white",
        };
        Self {
            opponent: RwSignal::new(
                stored["opponent"]
                    .as_str()
                    .and_then(Opponent::from_key)
                    .unwrap_or(Opponent::Engine),
            ),
            elo: RwSignal::new(
                stored["elo"]
                    .as_u64()
                    .map_or(ELO_DEFAULT, |elo| elo as u32)
                    .clamp(ENGINE_ELO_MIN, ENGINE_ELO_MAX),
            ),
            time: RwSignal::new(time),
            color: RwSignal::new(color),
            turn_board: RwSignal::new(stored["turn_board"].as_bool().unwrap_or(false)),
            ai: RwSignal::new(stored["ai"].as_str().unwrap_or("bot").to_string()),
            ai_chosen: RwSignal::new(stored["ai"].is_string()),
            picked: RwSignal::new(false),
            mode: RwSignal::new(match stored["mode"].as_str() {
                Some("competitive") => "competitive",
                _ => "casual",
            }),
            start: RwSignal::new(match stored["start"].as_str() {
                Some("chess960") => "chess960",
                _ => "standard",
            }),
            custom_white: RwSignal::new(stored["custom_white"].as_str().map(str::to_owned)),
            custom_black: RwSignal::new(stored["custom_black"].as_str().map(str::to_owned)),
            watch_white: RwSignal::new(
                stored["watch_white"]
                    .as_str()
                    .or(stored["ai"].as_str())
                    .unwrap_or("bot")
                    .to_string(),
            ),
            white_reasoning: RwSignal::new(stored["white_reasoning"].as_bool().unwrap_or(true)),
            black_reasoning: RwSignal::new(stored["black_reasoning"].as_bool().unwrap_or(true)),
        }
    }

    pub(super) fn save(self) {
        let value = json!({
            "opponent": self.opponent.get_untracked().key(),
            "elo": self.elo.get_untracked(),
            "time": self.time.get_untracked(),
            "color": self.color.get_untracked(),
            "turn_board": self.turn_board.get_untracked(),
            "ai": self.ai_chosen.get_untracked().then(|| self.ai.get_untracked()),
            "mode": self.mode.get_untracked(),
            "start": self.start.get_untracked(),
            "custom_white": self.custom_white.get_untracked(),
            "custom_black": self.custom_black.get_untracked(),
            "watch_white": self.watch_white.get_untracked(),
            "white_reasoning": self.white_reasoning.get_untracked(),
            "black_reasoning": self.black_reasoning.get_untracked(),
        });
        crate::store::set(SETUP_KEY, &value.to_string());
    }

    /// Your side for the next game; "random" is decided here.
    pub(super) fn your_side(self) -> Side {
        match self.color.get_untracked() {
            "random" if js_sys::Math::random() < 0.5 => Side::Black,
            "black" => Side::Black,
            _ => Side::White,
        }
    }

    /// The Chess960 position for the next game against the engine or a
    /// person, picked at random; None for standard chess.
    pub(super) fn chess960(self) -> Option<u32> {
        (self.start.get_untracked() == "chess960"
            && matches!(
                self.opponent.get_untracked(),
                Opponent::Person | Opponent::Engine
            ))
        .then(|| (js_sys::Math::random() * 960.0) as u32)
    }

    /// A game against a model is played as a competition.
    pub(super) fn competitive(self) -> bool {
        self.mode.get_untracked() == "competitive"
    }

    pub(super) fn custom_key(self, side: Side) -> String {
        match side {
            Side::White => self
                .custom_white
                .get()
                .unwrap_or_else(|| self.watch_white.get()),
            Side::Black => self.custom_black.get().unwrap_or_else(|| self.ai.get()),
        }
    }

    pub(super) fn custom_human(self) -> bool {
        [Side::White, Side::Black]
            .into_iter()
            .any(|side| self.custom_key(side) == "human")
    }

    /// Which sides keep their reasoning when two models play.
    pub(super) fn watch_settings(self) -> WatchSettings {
        WatchSettings {
            white_reasoning: self.white_reasoning.get_untracked(),
            black_reasoning: self.black_reasoning.get_untracked(),
        }
    }

    /// The side the board faces before a game: yours, or White while it is
    /// random or two models play.
    pub(super) fn facing(self) -> Side {
        if self.opponent.get() == Opponent::Watch {
            return if self.custom_key(Side::Black) == "human"
                && self.custom_key(Side::White) != "human"
            {
                Side::Black
            } else {
                Side::White
            };
        }
        if self.color.get() == "black" {
            Side::Black
        } else {
            Side::White
        }
    }
}

/// A row of choices where one is on.
pub(super) fn chips(
    class: &'static str,
    choices: Vec<(&'static str, String)>,
    current: RwSignal<&'static str>,
    on_pick: impl Fn() + Copy + 'static,
) -> impl IntoView {
    view! {
        <div class=format!("chips {class}") role="group">
            {choices.into_iter().map(|(value, label)| view! {
                <button type="button"
                    class=move || if current.get() == value { "play-chip on" } else { "play-chip" }
                    aria-pressed=move || (current.get() == value).to_string()
                    data-choice=value
                    on:click=move |_| { current.set(value); on_pick(); }>
                    {label}
                </button>
            }).collect_view()}
        </div>
    }
}

pub(super) fn setup_panel(play: Play) -> impl IntoView {
    let language = play.language;
    let t = move |key: &'static str| move || i18n::t(&language.get(), key);
    let setup = play.setup;
    let models = play.models;
    let save = move || setup.save();
    let opponents = [
        (
            Opponent::Person,
            "wK",
            "play.opp_person",
            "play.opp_person_note",
        ),
        (
            Opponent::Engine,
            "wR",
            "play.opp_engine",
            "play.opp_engine_note",
        ),
        (Opponent::Ai, "wN", "play.opp_ai", "play.opp_ai_note"),
        (
            Opponent::Watch,
            "bN",
            "play.opp_watch",
            "play.opp_watch_note",
        ),
    ];
    let lang = language.get_untracked();
    let time_choices = TIME_CONTROLS
        .iter()
        .map(|(label, _)| {
            let text = if *label == "none" {
                i18n::t(&lang, "play.no_clock").to_string()
            } else {
                label.to_string()
            };
            (*label, text)
        })
        .collect();
    let color_choices = [
        ("white", "common.white"),
        ("random", "play.random"),
        ("black", "common.black"),
    ]
    .into_iter()
    .map(|(value, key)| (value, i18n::t(&lang, key).to_string()))
    .collect();
    let start_choices = [
        ("standard", "play.start_standard"),
        ("chess960", "play.start_chess960"),
    ]
    .into_iter()
    .map(|(value, key)| (value, i18n::t(&lang, key).to_string()))
    .collect();
    let waits_for_knightlm = move || match setup.opponent.get() {
        Opponent::Ai => setup.ai.get() == "knightlm",
        Opponent::Watch => [Side::White, Side::Black]
            .into_iter()
            .any(|side| setup.custom_key(side) == "knightlm"),
        Opponent::Person | Opponent::Engine => false,
    };
    let start_blocked =
        move || play.busy.get() || (waits_for_knightlm() && models.runtime.not_ready());
    let start_label = move || match (play.busy.get(), setup.opponent.get()) {
        (true, _) => "play.starting",
        (false, Opponent::Watch) if !setup.custom_human() => "play.watch_start",
        (false, _) => "play.play",
    };
    view! {
        <div class="play-setup">
            <h2>{t("play.new_game")}</h2>
            <div class="opponents" role="radiogroup" on:keydown=crate::focus::choices aria-label=t("play.who")>
                {opponents.into_iter().map(|(opponent, piece, title, note)| view! {
                    <button type="button" role="radio"
                        class=move || if setup.opponent.get() == opponent { "opponent on" } else { "opponent" }
                        title=t(note) aria-checked=move || (setup.opponent.get() == opponent).to_string()
                        data-opponent=opponent.key()
                        on:click=move |_| { setup.opponent.set(opponent); save(); }>
                        <span class="opponent-icon" inner_html=crate::board::piece_icon(piece)></span>
                        <span><b>{t(title)}</b><small class="sr-only">{t(note)}</small></span>
                    </button>
                }).collect_view()}
            </div>

            {move || match setup.opponent.get() {
                Opponent::Person => view! {
                    <div class="field">
                        <label class="check">
                            <input type="checkbox" class="play-turn-board"
                                prop:checked=move || setup.turn_board.get()
                                on:change=move |event| { setup.turn_board.set(event_target_checked(&event)); save(); } />
                            {t("play.turn_board")}
                        </label>
                        <p class="hint">{t("play.turn_board_note")}</p>
                    </div>
                }.into_any(),
                Opponent::Engine => view! {
                    <div class="field">
                        {crate::views::profiles::picker(play.ctx,play.ctx.settings.play_profile)}
                        <label class="lab" for="play-elo">
                            {move || i18n::tf(&language.get(), "play.strength", &[("elo", setup.elo.get().to_string())])}
                        </label>
                        <input id="play-elo" type="range" class="play-elo"
                            min=ENGINE_ELO_MIN max=ENGINE_ELO_MAX step="10"
                            prop:value=move || setup.elo.get().to_string()
                            on:input=move |event| setup.elo.set(event_target_value(&event).parse().unwrap_or(ELO_DEFAULT))
                            on:change=move |_| save() />
                        <div class="strength-scale" title=t("play.strength_note")><span>{ENGINE_ELO_MIN}</span>
                            {crate::views::layouts::link(play.ctx,crate::model::Tab::Engines,"settings.engines")}
                            <span>{ENGINE_ELO_MAX}</span></div>
                    </div>
                }.into_any(),
                Opponent::Ai => ai_fields(play).into_any(),
                Opponent::Watch => watch_fields(play).into_any(),
            }}

            <div class="field" hidden=move || matches!(setup.opponent.get(), Opponent::Ai | Opponent::Watch)>
                <span class="lab">{t("play.time")}</span>
                {chips("play-time", time_choices, setup.time, save)}
            </div>
            <div class="field" hidden=move || setup.opponent.get() == Opponent::Watch>
                <span class="lab">{move || i18n::t(&language.get(), if setup.opponent.get() == Opponent::Person { "play.board_faces" } else { "play.you_play" })}</span>
                {chips("play-color", color_choices, setup.color, save)}
            </div>
            {move ||play.origin.get().map(|doc|view!{<div class="play-origin">
                <strong>{t("position.snapshot")}" · "{doc.title}</strong><code>{doc.fen}</code>
                <button type="button" on:click=move |_|play.origin.set(None)>{t("handoff.reset")}</button>
            </div>})}
            <div class="field" hidden=move || play.origin.with(Option::is_some) || matches!(setup.opponent.get(), Opponent::Ai | Opponent::Watch)>
                <span class="lab">{t("play.start_position")}</span>
                {chips("play-start-position", start_choices, setup.start, save)}
                <p class="hint" hidden=move || setup.start.get() != "chess960">{t("play.chess960_note")}</p>
            </div>
            <button type="button" class="btn primary big play-start"
                disabled=start_blocked
                on:click=move |_| play.start()>
                {move || i18n::t(&language.get(), start_label())}
            </button>
            <p class="match-error" role="alert">{move || play.message.get()}</p>
            {move || (play.offer_bot.get() || (waits_for_knightlm() && setup.opponent.get() == Opponent::Ai && models.runtime.needs_alternative())).then(|| view! {
                <button type="button" class="btn playai-use-bot" on:click=move |_| play.use_bot()>{t("playai.use_bot")}</button>
            })}
            {move || (setup.opponent.get() == Opponent::Watch).then(|| view! {
                <div class="row-btns custom-tools">
                    <button class="custom-spar" on:click=move |_| {
                        play.ctx.practice.practice_mode.set(crate::model::PracticeMode::Spar);
                        crate::handlers::switch_tab(play.ctx)(crate::model::Tab::Practice);
                    }>{t("practice.spar")}</button>
                    <button class="custom-editor" on:click=move |event| {
                        let ctx = play.ctx;
                        crate::handlers::switch_tab(ctx)(crate::model::Tab::Analysis);
                        if !ctx.editor.editor_open.get_untracked() {
                            crate::handlers::open_editor(ctx)(event);
                        }
                        ctx.analysis.detailed_workspaces.update(|set| {
                            set.insert(ctx.shell.active_ws.get_untracked());
                        });
                    }>{t("analysis.edit_position")}</button>
                </div>
            })}
            {move || matches!(setup.opponent.get(), Opponent::Ai | Opponent::Watch).then(|| view! {
                <button class="btn quiet play-providers" on:click=move |_| crate::views::settings::open_providers(play.ctx)>
                    {t("settings.manage_models")}
                </button>
            })}
            {move || (setup.opponent.get() == Opponent::Watch).then(||
                crate::views::layouts::link(play.ctx,crate::model::Tab::Engines,"settings.engines"))}
            <button class="table-link open-table" on:click=move |_|crate::handlers::open_page_tab(play.ctx)(crate::model::WorkspaceKind::Table)>{t("plus.table")}</button>
            {recent_games(play)}
        </div>
    }
}

fn recent_games(play: Play) -> impl IntoView {
    let language = play.language;
    view! {
        <details class="play-recent">
            <summary>{move || i18n::t(&language.get(), "play.recent")}</summary>
            <ul class="match-list">
                {move || {
                    let rows = play.matches.get();
                    if rows.is_empty() {
                        return view! { <li class="hint">{move || i18n::t(&language.get(), "play.empty")}</li> }.into_any();
                    }
                    let lang = language.get();
                    rows.into_iter().take(12).map(|row| {
                        let seat = |seat: &Option<Player>| {
                            seat.as_ref().map(|seat| seat_name(&lang, seat)).unwrap_or_default()
                        };
                        let label = i18n::tf(&lang, "db.vs", &[
                            ("white", seat(&row.white)),
                            ("black", seat(&row.black)),
                        ]);
                        let ended = row.ended.is_some();
                        let id = row.id;
                        let open = id.clone();
                        view! {
                            <li>
                                <button type="button" class="match-card" data-match-id=id
                                    on:click=move |_| play.open(open.clone())>
                                    <span class="match-card-seats">{label}</span>
                                    <span class="hint">{move || i18n::t(&language.get(), if ended { "play.ended" } else { "play.live" })}</span>
                                </button>
                            </li>
                        }
                    }).collect_view().into_any()
                }}
            </ul>
        </details>
    }
}
