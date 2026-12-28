//! The panel beside the board during a game and after it.

use leptos::prelude::*;
use rbc_wire::{MatchState, MatchView, Player, Side};

use super::controller::{Play, Then};
use super::seats::*;
use crate::ai_api::MatchAction;
use crate::board::{Board, toolbar};
use crate::i18n;
use crate::latest::spawn_detached;
use crate::views::icons::icon;

/// The scoresheet: numbered rows, each move a button that shows its position.
/// A move with reasoning kept for it is marked.
fn scoresheet(play: Play, payload: &MatchView) -> impl IntoView + use<> {
    let moves: Vec<(String, bool)> = payload
        .moves
        .iter()
        .map(|mv| (mv.san.clone(), mv.comment.is_some()))
        .collect();
    let total = moves.len();
    let finished = payload.result.is_some();
    let language = play.language;
    let t = move |key: &'static str| move || i18n::t(&language.get(), key);
    let list = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        play.replay_ply.track();
        play.panel_tab.track();
        let Some(sheet) = list.get() else { return };
        request_animation_frame(move || {
            use wasm_bindgen::JsCast;
            if let Some(cell) = sheet
                .query_selector("[aria-pressed=true]")
                .ok()
                .flatten()
                .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let top = cell.offset_top();
                if top < sheet.scroll_top()
                    || top + cell.offset_height() > sheet.scroll_top() + sheet.client_height()
                {
                    sheet.set_scroll_top(top - sheet.client_height() / 2);
                }
            } else {
                sheet.set_scroll_top(0);
            }
        });
    });
    let current = move || play.replay_ply.get().unwrap_or(total);
    let cell = move |ply: usize, san: Option<(String, bool)>| match san {
        Some((san, noted)) => view! {
            <button type="button" data-match-ply=ply
                class=move || {
                    let shown = play.replay_ply.get().unwrap_or(total);
                    let pointed = play.coach_ply.get().is_some_and(|(p, _)| p == ply);
                    let state = match (shown == ply, pointed) {
                        (true, _) => "ply cur",
                        (false, true) => "ply pointed",
                        _ => "ply",
                    };
                    if noted { format!("{state} noted") } else { state.to_string() }
                }
                aria-pressed=move || (play.replay_ply.get().unwrap_or(total) == ply).to_string()
                on:click=move |_| play.replay_ply.set(if ply == total { None } else { Some(ply) })>
                {san}
            </button>
        }
        .into_any(),
        None => view! { <span></span> }.into_any(),
    };
    let rows: Vec<_> = moves
        .chunks(2)
        .enumerate()
        .map(|(row, pair)| (row, pair.first().cloned(), pair.get(1).cloned()))
        .collect();
    view! {
        <div class="sheet-heading"><span>"#"</span><span>{t("common.white")}</span><span>{t("common.black")}</span></div>
        <div class="match-moves scoresheet" node_ref=list>
            {rows.into_iter().map(|(row, white, black)| view! {
                <span class="move-no">{format!("{}.", row + 1)}</span>
                {cell(row * 2 + 1, white)}
                {cell(row * 2 + 2, black)}
            }).collect_view()}
            {(total == 0).then(|| view! {
                <span class="hint scoresheet-empty">{move || i18n::t(&language.get(), "play.no_moves")}</span>
            })}
        </div>
        <div class="play-navigation board-transport">
            {toolbar::transport(toolbar::Surface::Play,move ||language.get(),move |action|{
                let next=match action {
                    "first"=>0,"prev"=>current().saturating_sub(1),"next"=>current()+1,"last"=>total,
                    _=>{play.flipped.update(|v| *v = !*v);return;}
                };
                play.replay_ply.set((next<total).then_some(next));
            },move |action|match action{"first"|"prev"=>current()==0,"last"|"next"=>current()>=total,_=>false})}
            {finished.then(||{
                let source=StoredValue::new(payload.clone());
                toolbar::replay_menu(play.ctx,move ||source.with_value(|g|(
                    super::board::shown_fen(g,play.replay_ply.get()),if g.ruleset==rbc_wire::CHESS960_RULESET{"chess960".into()}else{"standard".into()}
                )),move ||source.with_value(|g|{
                    let ply=current();
                    let facing=orientation(g,play.setup.turn_board.get_untracked());
                    let flipped=(facing==Side::Black)!=play.flipped.get_untracked();
                    crate::handoff::Document{
                        source:crate::handoff::Source::Match{id:g.id.clone()},
                        title:format!("{} – {}",seat_name(&language.get_untracked(),&g.white),seat_name(&language.get_untracked(),&g.black)),
                        database:play.ctx.library.db_list.with_untracked(|l|crate::model::open_database(l)),
                        start:super::board::shown_fen(g,Some(0)),moves:g.moves.iter().map(|m|m.san.clone()).collect(),ply,
                        fen:super::board::shown_fen(g,Some(ply)),variant:if g.ruleset==rbc_wire::CHESS960_RULESET{"chess960".into()}else{"standard".into()},
                        flipped,note:crate::handoff::Note{text:ply.checked_sub(1).and_then(|i|g.moves.get(i)?.comment.clone()).unwrap_or_default(),..Default::default()}
                    }
                }))
            })}
        </div>
        {move || play.replay_ply.get().map(|ply| view! {
            <p class="replay-note" role="status">
                {move || i18n::tf(&language.get(), "play.reviewing_ply", &[("ply", ply.to_string())])}
                " "
                <button type="button" class="btn quiet" on:click=move |_| play.replay_ply.set(None)>
                    {move || i18n::t(&language.get(), if finished {"review.last"} else {"play.return_live"})}
                </button>
            </p>
        })}
    }
}

/// The reasoning kept for the move on the board: the latest, or the one picked
/// in the scoresheet. Shown once any move has some.
fn reasoning_box(play: Play, payload: &MatchView) -> impl IntoView + use<> {
    let notes: Vec<(String, Option<String>)> = payload
        .moves
        .iter()
        .map(|mv| (mv.san.clone(), mv.comment.clone()))
        .collect();
    let total = notes.len();
    let language = play.language;
    notes.iter().any(|(_, note)| note.is_some()).then(move || {
        view! {
            <section class="ply-reasoning" aria-live="polite">
                {move || {
                    let lang = language.get();
                    let ply = play.replay_ply.get().unwrap_or(total);
                    let shown = ply.checked_sub(1).and_then(|at| notes.get(at));
                    let head = shown.map(|(san, _)| {
                        i18n::tf(&lang, "play.reasoning_for", &[("move", move_label(ply, san))])
                    });
                    let text = shown.and_then(|(_, note)| note.clone());
                    let none = i18n::t(&lang, "play.no_reasoning");
                    view! {
                        {head.map(|head| view! { <h3>{head}</h3> })}
                        {match text {
                            Some(text) => view! { <p>{text}</p> }.into_any(),
                            None => view! { <p class="hint">{none}</p> }.into_any(),
                        }}
                    }
                }}
            </section>
        }
    })
}

pub(super) fn game_panel(play: Play, payload: MatchView) -> impl IntoView {
    let language = play.language;
    let t = move |key: &'static str| move || i18n::t(&language.get(), key);
    let lang = language.get_untracked();
    let turn = payload.turn;
    let local = is_local(&payload);
    let watching = !is_person(&payload.white) && !is_person(&payload.black);
    let tournament = payload.tournament;
    let event = payload.id.rsplit_once("-r").map(|(id, _)| id.to_owned());
    let opponent_name = your_side(&payload).map(|you| seat_name(&lang, payload.seat(you.other())));
    let has_model = [&payload.white, &payload.black]
        .into_iter()
        .any(|seat| matches!(seat, Player::Model { .. }));
    let machine_turn = machine_route(&payload).is_some() && !watching;
    let title = match (&opponent_name, local) {
        (_, true) => i18n::t(&lang, "play.over_the_board").to_string(),
        (Some(name), _) => i18n::tf(&lang, "play.versus", &[("name", name.clone())]),
        _ => i18n::tf(
            &lang,
            "db.vs",
            &[
                ("white", seat_name(&lang, &payload.white)),
                ("black", seat_name(&lang, &payload.black)),
            ],
        ),
    };
    let name = opponent_name.unwrap_or_default();
    let paused = payload.state == MatchState::Paused;
    let status = move || {
        let lang = language.get();
        let side_turn = || {
            let side = i18n::side(&lang, turn == Side::White);
            i18n::tf(&lang, "play.side_turn", &[("side", side.to_string())])
        };
        if tournament {
            i18n::t(&lang, "play.tournament_step_hint").to_string()
        } else if watching && paused {
            format!("{} · {}", i18n::t(&lang, "play.paused"), side_turn())
        } else if watching || local {
            side_turn()
        } else if !machine_turn {
            i18n::t(&lang, "play.your_turn").to_string()
        } else if play.busy.get() {
            i18n::tf(&lang, "play.is_thinking", &[("name", name.clone())])
        } else {
            i18n::tf(&lang, "play.to_move", &[("name", name.clone())])
        }
    };
    let plies = payload.moves.len();
    let claimable = payload.can_claim_draw;
    // Moves only: no takebacks, no chat, the model's reasoning after the game.
    let competitive = payload.competitive && !watching;
    let chat = has_model && !watching && !competitive;
    let confirming = RwSignal::new(false);
    let pgn = named_pgn(&lang, &payload);
    let variant = if payload.ruleset == rbc_wire::CHESS960_RULESET {
        "play.start_chess960"
    } else {
        "play.start_standard"
    };
    let time = crate::model::pgn_tag(&pgn, "TimeControl").and_then(|tag| {
        let (seconds, increment) = tag.split_once(['+', ':']).unwrap_or((tag, "0"));
        let seconds = seconds.parse::<u32>().ok()?;
        let increment = increment.parse::<u32>().ok()?;
        Some(if seconds.is_multiple_of(60) {
            format!("{}+{increment}", seconds / 60)
        } else {
            format!("{}:{:02}+{increment}", seconds / 60, seconds % 60)
        })
    });
    let tab = move |id: &'static str, key: &'static str| {
        view! {
            <button class="btn quiet" data-game-tab=id aria-pressed=move || (play.panel_tab.get()==id).to_string()
                on:click=move |_| play.panel_tab.set(id)>{t(key)}</button>
        }
    };
    view! {
        <div class="play-game">
            <header class="play-meta"><span>{t(if watching {"play.spectating"} else {variant})}
                {time.map(|value|format!(" · {value}"))}</span>
                <button type="button" class="btn quiet play-leave" on:click=move |_| play.new_game()>{t("play.leave")}</button>
            </header>
            <h2>{title}</h2>
            <div class="match-status" role="status">{status}</div>
            {move || play.vote.get().map(|vote| {
                let summary = i18n::tf(&language.get(), "play.knightlm_vote", &[
                    ("votes", vote.winning_votes.to_string()),
                    ("legal", vote.legal_samples.to_string()),
                    ("samples", vote.samples.to_string()),
                    ("direct", vote.direct_move),
                ]);
                view! { <p class="hint">{summary}</p> }
            })}
            {competitive.then(|| view! { <p class="hint match-competitive">{t("play.competitive_game")}</p> })}
            <div class="play-tabs">
                {tab("moves","board.moves")}
                {chat.then(||tab("chat","analysis.ai_chat"))}
                {tab("details","play.details")}
            </div>
            <div class="play-notation" hidden=move || play.panel_tab.get()!="moves">
                {scoresheet(play, &payload)}
                {reasoning_box(play, &payload)}
            </div>
            {chat.then(|| view!{<div class="game-content" hidden=move || play.panel_tab.get()!="chat">{chat_box(play)}</div>})}
            <div class="game-content" hidden=move || play.panel_tab.get()!="details">
                <pre>{pgn.clone()}</pre>
                <button class="btn" on:click=move |_|crate::model::download("game.pgn",&pgn)>{t("play.export")}</button>
            </div>
            <p class="match-error" role="alert">{move || play.message.get()}</p>
            {move || play.offer_bot.get().then(|| view! {
                <button type="button" class="btn playai-use-bot" on:click=move |_| {
                    play.new_game();
                    play.use_bot();
                }>{t("playai.use_bot")}</button>
            })}
            <div class="match-actions">
                {tournament.then(||view!{<button type="button" class="btn return-event" on:click=move |_|{
                    play.ctx.library.event.set(event.clone());play.ctx.library.watching.set(true);
                    crate::handlers::switch_tab(play.ctx)(crate::model::Tab::Tournaments)
                }>{t("plus.backevent")}</button>})}
                {(machine_turn && !tournament).then(|| view! {
                    <button type="button" class="btn match-model-move" hidden=move || play.busy.get()
                        on:click=move |_| play.ask_move()>{t("play.ask_move")}</button>
                })}
                {(has_model && !tournament).then(|| view! {
                    <button type="button" class="btn match-stop" hidden=move || !play.busy.get() && !play.waiting_elsewhere.get()
                        on:click=move |_| stop(play)>{t("play.stop")}</button>
                })}
                {(!watching && !competitive && !tournament).then(|| view! {
                    <button type="button" class="btn match-takeback"
                        disabled=move || play.busy.get() || plies == 0
                        on:click=move |_| play.takeback()>{t("play.takeback")}</button>
                })}
                {(claimable && !watching && !tournament).then(|| view! {
                    <button type="button" class="btn match-claim-draw" disabled=move || play.busy.get()
                        on:click=move |_| play.act(MatchAction::Draw)>{t("play.claim_draw")}</button>
                })}
                {(local && !claimable && !tournament).then(|| view! {
                    <button type="button" class="btn match-draw" disabled=move || play.busy.get()
                        on:click=move |_| play.act(MatchAction::Draw)>{t("play.draw")}</button>
                })}
                {(!watching && !tournament).then(|| view! {
                    <button type="button" class="btn match-resign" disabled=move || play.busy.get()
                        on:click=move |_| confirming.set(true)>{t("play.resign")}</button>
                })}
                {(watching && !tournament).then(|| view! {
                    <button type="button" class="btn primary match-step" disabled=move || play.busy.get()
                        on:click=move |_| play.act(MatchAction::Step(1))>{t("play.step")}</button>
                    <button type="button" class="btn match-step-5" disabled=move || play.busy.get()
                        on:click=move |_| play.act(MatchAction::Step(5))>{t("play.step5")}</button>
                    <button type="button" class="btn match-pause" hidden=paused
                        on:click=move |_| play.act(MatchAction::Pause)>{t("common.pause")}</button>
                    <button type="button" class="btn match-resume" hidden=!paused
                        on:click=move |_| play.act(MatchAction::Resume)>{t("play.resume")}</button>
                    <button type="button" class="btn match-reset"
                        on:click=move |_| confirming.set(true)>{t("common.reset")}</button>
                })}
            </div>
            {move || confirming.get().then(||view!{
                <div class="match-confirm" role="alert">
                    <button class="btn cancel-action" on:click=move |_| confirming.set(false)>{t("common.cancel")}</button>
                    <button class="btn primary confirm-action" disabled=move || play.busy.get() on:click=move |_| {
                        confirming.set(false);
                        if watching {play.act(MatchAction::Reset)} else {play.resign()}
                    }>{t(if watching {"play.confirm_reset"} else {"play.confirm_resign"})}</button>
                </div>
            })}
        </div>
    }
}

/// Stop the model call the game waits on. The call itself answers with what
/// it played, so this only asks.
fn stop(play: Play) {
    let Some(id) = play.id() else { return };
    play.waiting_elsewhere.set(false);
    // Outlives the view: a stop asked for is sent even if the view closes.
    spawn_detached(async move {
        let _ = crate::api::post_empty(&format!("/api/ai/matches/{id}/stop"))
            .done()
            .await;
    });
}

fn chat_box(play: Play) -> impl IntoView {
    let language = play.language;
    let t = move |key: &'static str| move || i18n::t(&language.get(), key);
    view! {
        <div class="match-chat">
            {move || if play.models.chat_on.get() {
                view! {
                    <ul class="chat-log" aria-live="polite">
                        {move || play.chat_log.get().into_iter().map(|(role, text)| view! {
                            <li class=format!("chat-line {role}")>{text}</li>
                        }).collect_view()}
                    </ul>
                    {move || play.coach_ply.get().map(|(ply, fen)| view! {
                        <div class="coach-pointer" role="status">
                            <span>{i18n::tf(&language.get(), "play.coach_pointing", &[("ply", ply.to_string())])}</span>
                            <Board
                                pgn=Signal::derive(String::new)
                                load_fen=Signal::derive(move || Some((fen.clone(), "standard".into())))
                                board_only=true
                                read_only=true
                            />
                        </div>
                    })}
                    <div class="chat-compose">
                        <input class="chat-input" type="text"
                            placeholder=t("play.chat_placeholder")
                            prop:value=move || play.chat_input.get()
                            on:input=move |event| play.chat_input.set(event_target_value(&event))
                            on:keydown=move |event| if event.key() == "Enter" { play.send_chat(); } />
                        <button type="button" class="btn chat-send" disabled=move || play.busy.get()
                            on:click=move |_| play.send_chat()>{t("play.chat_send")}</button>
                    </div>
                }.into_any()
            } else {
                view! { <p class="hint">{t("play.chat_off_note")}</p> }.into_any()
            }}
        </div>
    }
}

pub(super) fn result_panel(play: Play, payload: MatchView) -> impl IntoView {
    let language = play.language;
    let t = move |key: &'static str| move || i18n::t(&language.get(), key);
    let (head, why) = result_keys(&payload).unwrap_or(("play.result_over", "play.game_over"));
    let plies = payload.moves.len();
    // The names the screen shows, as in the Library copy.
    let pgn = named_pgn(&language.get_untracked(), &payload);
    let tournament = payload.tournament;
    let event = payload.id.rsplit_once("-r").map(|(id, _)| id.to_owned());
    let coach = RwSignal::new(false);
    let moves_only = RwSignal::new(false);
    let mounted = RwSignal::new(false);
    let game = StoredValue::new(payload.clone());
    let game_pgn = StoredValue::new(pgn.clone());
    view! {
        <div class="play-result" class:show-coach=move ||coach.get() class:moves-only=move ||moves_only.get()>
            <div class="coach-tabs">
                <button aria-pressed=move ||(!coach.get()&&!moves_only.get()).to_string() on:click=move |_|{coach.set(false);moves_only.set(false)}>{t("coach.results")}</button>
                <button class="result-moves" aria-pressed=move ||moves_only.get().to_string() on:click=move |_|{coach.set(false);moves_only.set(true)}>{t("board.moves")}</button>
                <button class="coach-launch" hidden=move ||!play.ctx.show_coach() aria-pressed=move ||coach.get().to_string() on:click=move |_|{if !mounted.get_untracked(){mounted.set(true);};moves_only.set(false);coach.set(true)}>{icon("assistant")}{t("review.coach")}</button>
            </div>
            {move ||mounted.get().then(||crate::views::assistant::panel(play.ctx,format!("match:{}",game.with_value(|g|g.id.clone())),
                Signal::derive(move ||game.with_value(|g|super::board::shown_fen(g,play.replay_ply.get()))),
                Signal::derive(move ||game_pgn.get_value())))}
            <header class="play-meta">
                <button type="button" class="btn match-save" class:saved=move || play.saved.get() disabled=move || play.saved.get() || play.saving.get()
                    on:click=move |_| play.save(Then::Stay)>
                    {move || i18n::t(&language.get(), if play.saved.get() { "play.saved" } else { "play.save" })}
                </button>
                <button type="button" class="btn match-export"
                    on:click=move |_| crate::model::download("game.pgn", &pgn)>{t("play.export")}</button>
            </header>
            <div class="result-symbol">{icon("trophy")}</div>
            <p class="result-head" role="status">{t(head)}</p>
            <p class="result-why">
                {move || i18n::tn(&language.get(), plies.div_ceil(2), "play.result_line_1", "play.result_line", &[
                    ("why", i18n::t(&language.get(), why).to_string()),
                ])}
            </p>
            <div class="result-score">
                <span>{seat_name(&language.get_untracked(),&payload.white)}</span>
                <b>{payload.result.as_ref().map(|r|r.score.pgn().replace("1/2","½").replace('-', " – "))}</b>
                <span>{seat_name(&language.get_untracked(),&payload.black)}</span>
            </div>
            <div class="play-notation">
                {scoresheet(play, &payload)}
                {reasoning_box(play, &payload)}
            </div>
            <div class="result-actions">
                {tournament.then(||view!{<button type="button" class="btn return-event" on:click=move |_|{
                    play.ctx.library.event.set(event.clone());play.ctx.library.watching.set(true);
                    crate::handlers::switch_tab(play.ctx)(crate::model::Tab::Tournaments)
                }>{t("plus.backevent")}</button>})}
                {(!tournament).then(|| view! {
                    <button type="button" class="btn match-rematch" disabled=move || play.busy.get()
                        on:click=move |_| play.rematch()>{t("play.rematch")}</button>
                })}
                <button type="button" class="btn primary match-review" on:click=move |_| play.save(Then::Review)>{t("review.open")}</button>
                <button type="button" class="btn match-open" on:click=move |_| play.save(Then::Analyse)>{t("play.analyse")}</button>
                <button type="button" class="btn quiet match-new" on:click=move |_| play.new_game()>{t("play.new_game")}</button>
            </div>
            <p class="match-error" role="alert">{move || play.message.get()}</p>
        </div>
    }
}
