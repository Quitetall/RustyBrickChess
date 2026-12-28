//! The Play screen. The board is the hero, with a player bar and clock above
//! and below it; one panel beside it goes from setting up a game, to the game
//! (moves, actions, chat), to the result.
//!
//! The opponent is a person at this device, an engine at a chosen strength, or
//! an AI model. Every game goes through the match routes (`/api/ai/matches/...`).
//! `controller` holds the game and what changes it; `seats` and `premove` hold
//! the pure parts (configs, names, clocks, results, premoves).

mod board;
mod controller;
pub(super) mod knightlm;
mod models;
mod panels;
mod premove;
pub mod seats;
mod setup;

use crate::latest::Tasks;
use leptos::prelude::*;

use crate::i18n;
use crate::views::AppState;
use board::{board, play_keys, player_bar};
use controller::Play;
use panels::{game_panel, result_panel};
use premove::premove_legal;
use seats::your_side;
use setup::setup_panel;

fn now_ms() -> i64 {
    js_sys::Date::now() as i64
}

pub fn play(ctx: AppState) -> impl IntoView {
    let language = ctx.settings.language;
    let tasks = Tasks::new();
    let alive = crate::latest::alive();
    let play = Play::new(ctx, tasks, alive);
    // Discover providers only for model and custom seats, including resumed games.
    Effect::new(move |loaded: Option<bool>| {
        if loaded == Some(true) {
            return true;
        }
        let needed = matches!(
            play.setup.opponent.get(),
            seats::Opponent::Ai | seats::Opponent::Watch
        ) || play.detail.with(|m| {
            m.as_ref().is_some_and(|game| {
                matches!(game.white, rbc_wire::Player::Model { .. })
                    || matches!(game.black, rbc_wire::Player::Model { .. })
            })
        });
        if needed {
            play.models.runtime.poll();
            play.models.load(play.setup);
        }
        needed
    });
    play.reload_list();
    // The first queued premove plays as soon as it is your turn, if it is still
    // legal there; if it is not, the whole queue goes, as on Chess.com.
    Effect::new(move |_| {
        let queue = play.premove.get();
        let Some(uci) = queue.first().cloned() else {
            return;
        };
        if play.busy.get() {
            return;
        }
        let Some(payload) = play.detail.get() else {
            return;
        };
        let Some(you) = your_side(&payload) else {
            play.premove.set(Vec::new());
            return;
        };
        if payload.result.is_some() {
            play.premove.set(Vec::new());
            return;
        }
        if payload.turn != you {
            return;
        }
        let fen = payload.fen;
        if premove_legal(&fen, &uci) {
            play.premove.set(queue[1..].to_vec());
            play.play_move(uci);
        } else {
            play.premove.set(Vec::new());
        }
    });
    play_keys(play);
    let material = Memo::new(move |_| board::material(play));
    if let Some(doc) = ctx.shell.play_origin.get_untracked() {
        ctx.shell.play_origin.set(None);
        play.new_game();
        play.setup.opponent.set(seats::Opponent::Person);
        play.setup.position_side(doc.flipped);
        play.origin.set(Some(doc));
    } else if ctx.shell.custom_setup.get_untracked() {
        ctx.shell.custom_setup.set(false);
        play.new_game();
        play.setup.opponent.set(seats::Opponent::Watch);
    } else {
        play.resume();
    }
    // KnightLM is the default AI once it is on this computer.
    Effect::new(move |_| {
        if !play.setup.ai_chosen.get_untracked() && play.models.runtime.installed() {
            play.setup.ai.set("knightlm".into());
        }
    });
    // The clocks run between server updates.
    if let Ok(handle) = set_interval_with_handle(
        move || {
            let timed = play.detail.with_untracked(|payload| {
                payload
                    .as_ref()
                    .is_some_and(|p| p.clock.is_some() && p.result.is_none())
            });
            if timed {
                play.now.set(now_ms());
                play.check_low_time();
                play.check_flag();
            }
        },
        std::time::Duration::from_millis(200),
    ) {
        on_cleanup(move || handle.clear());
    }

    let game_key = Memo::new(move |_| (play.detail.with(Option::is_some), play.selected.get()));
    view! {
        // data-match-id names the game on the board (empty in setup), for tests and tools.
        <section class="play play-screen" data-layout="board" data-match-id=move || play.selected.get().unwrap_or_default()>
            {crate::views::layouts::board("play-stage","play-panel",view!{
                {move || player_bar(play, true, material)}
                {move || {
                    // A new board only for another game (or the setup): within a
                    // game the board follows it through signals.
                    let _ = game_key.get();
                    untrack(move || board(play))
                }}
                {move || player_bar(play, false, material)}
            },view!{
                <span id="play-heading" class="sr-only">{move || i18n::t(&language.get(), "nav.play")}</span>
                {move || match play.detail.get() {
                    None if play.selected.get().is_some() => view! {
                        <div class="play-resuming">
                            <p role="status">{move || i18n::t(&language.get(), "play.resuming")}</p>
                            <button class="btn quiet play-leave" on:click=move |_| play.new_game()>
                                {move || i18n::t(&language.get(), "play.new_game")}
                            </button>
                        </div>
                    }.into_any(),
                    None => setup_panel(play).into_any(),
                    Some(payload) => {
                        play.shown(&payload);
                        if payload.result.is_none() {
                            game_panel(play, payload).into_any()
                        } else {
                            result_panel(play, payload).into_any()
                        }
                    }
                }}
            })}
        </section>
    }
}
