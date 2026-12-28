//! A position belongs to the conversation that used it. The board itself is
//! never replaced by opening a reference, or granted edit access by pinning.
use super::{Approvals, Chat, Inspector, Turn, approvals, composer, inspector, rail, transcript};
use crate::{
    board::Board,
    i18n,
    latest::Tasks,
    views::{AppState, icons::icon},
};
use leptos::prelude::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub struct Memory {
    sessions: RwSignal<BTreeMap<String, String>>,
    pins: RwSignal<BTreeMap<String, String>>,
    drafts: RwSignal<BTreeMap<String, String>>,
}
impl Memory {
    pub(crate) fn new() -> Self {
        Self {
            sessions: RwSignal::new(BTreeMap::new()),
            pins: RwSignal::new(BTreeMap::new()),
            drafts: RwSignal::new(BTreeMap::new()),
        }
    }
    pub(crate) fn clear(self) {
        self.sessions.set(BTreeMap::new());
        self.pins.set(BTreeMap::new());
        self.drafts.set(BTreeMap::new());
    }
    pub(super) fn bind_draft(self, chat: Chat, draft: RwSignal<String>) {
        Effect::new(move |before: Option<Option<String>>| {
            let current = chat.selected.get();
            if let Some(old) = before.flatten()
                && Some(&old) != current.as_ref()
            {
                self.drafts.update(|map| {
                    map.insert(format!("thread:{old}"), draft.get_untracked());
                });
                draft.set(String::new());
            }
            if let Some(id) = &current
                && let Some(text) = self
                    .drafts
                    .with_untracked(|map| map.get(&format!("thread:{id}")).cloned())
            {
                draft.set(text);
            }
            current
        });
        Effect::new(move |_| {
            let text = draft.get();
            if let Some(id) = chat.selected.get() {
                self.drafts.update(|map| {
                    map.insert(format!("thread:{id}"), text);
                });
            }
        });
    }
    pub(super) fn session(self, key: &str) -> Option<String> {
        self.sessions.with_untracked(|m| m.get(key).cloned())
    }
    pub(super) fn remember(self, key: String, id: String) {
        self.sessions.update(|m| {
            m.insert(key, id);
        });
    }
    pub(crate) fn link_game(self, match_id: &str, id: i64) {
        let key = format!("match:{match_id}");
        let dest = format!("game:{id}");
        if let Some(thread) = self.session(&key) {
            self.remember(dest.clone(), thread);
        }
        self.drafts.update(|map| {
            if let Some(draft) = map.get(&key).cloned() {
                map.insert(dest, draft);
            }
        });
    }
}

#[derive(Clone, Copy)]
pub(super) struct Context {
    ctx: AppState,
    pub fen: RwSignal<String>,
    pub game: RwSignal<bool>,
    pub pgn: Signal<String>,
    pub blocked: Memo<bool>,
    live: Signal<String>,
    pin: RwSignal<Option<String>>,
    pub target: Memo<bool>,
    preview: RwSignal<Option<String>>,
}
impl Context {
    pub(super) fn new(
        ctx: AppState,
        chat: Chat,
        live: Signal<String>,
        pgn: Signal<String>,
    ) -> Self {
        let memory = ctx.assistant.coach;
        let pin = RwSignal::new(None::<String>);
        let fen = RwSignal::new(live.get_untracked());
        let preview = RwSignal::new(None);
        let game = RwSignal::new(false);
        let target = Memo::new(move |_| {
            if chat.scope.is_none() && ctx.assistant.ai_target_board.get().is_some() {
                return true;
            }
            chat.open_session()
                .is_some_and(|s| s.home_board_id.is_some() || s.target_board_id.is_some())
        });
        let blocked = Memo::new(move |_| chat.scope.is_some() && target.get());
        Effect::new(move |last: Option<Option<String>>| {
            let current = chat.selected.get();
            if current.is_some() {
                let saved = current
                    .as_ref()
                    .and_then(|id| memory.pins.with_untracked(|m| m.get(id).cloned()));
                if last.flatten().is_some() || saved.is_some() {
                    pin.set(saved);
                    game.set(false);
                } else {
                    pin.set(pin.get_untracked());
                }
                preview.set(None);
            }
            current
        });
        Effect::new(move |_| {
            let pinned = pin.get();
            if let Some(id) = chat.selected.get_untracked() {
                memory.pins.update(|m| {
                    if let Some(f) = &pinned {
                        m.insert(id, f.clone());
                    } else {
                        m.remove(&id);
                    }
                });
            }
            fen.set(pinned.unwrap_or_else(|| live.get()));
        });
        Self {
            ctx,
            live,
            pin,
            fen,
            pgn,
            game,
            preview,
            target,
            blocked,
        }
    }
}

pub(super) fn context_bar(c: Context, chat: Chat, ctx: AppState) -> impl IntoView {
    let t = move |key| move || i18n::t(&chat.language.get(), key);
    let mode = move || {
        if c.target.get() {
            "target"
        } else {
            match c.pin.get() {
                None => "follow",
                Some(f) if f.is_empty() => "general",
                _ => "pin",
            }
        }
    };
    let expand = move |_| {
        if let Some(id) = chat.selected.get_untracked() {
            if !c.target.get_untracked() {
                ctx.assistant.coach.pins.update(|m| {
                    m.insert(id.clone(), c.fen.get_untracked());
                });
            }
            crate::handlers::pin_session(ctx)(id);
        }
    };
    view! {
        <div class="coach-context">
            <select aria-label=t("coach.context") title=move ||if c.fen.with(String::is_empty){t("coach.no_position")().to_owned()}else{c.fen.get()} prop:value=mode
                disabled=move ||c.target.get() || chat.in_flight.with(Option::is_some)
                on:change=move |e|{
                    let value=match event_target_value(&e).as_str(){
                        "pin"=>Some(c.live.get_untracked()),
                        "general"=>Some(String::new()),
                        _=>None
                    };
                    c.pin.set(value);
                    c.game.set(false);
                }>
                <option value="follow">{t("coach.follow")}</option>
                <option value="pin" disabled=move ||c.live.with(String::is_empty)>{move ||if mode()=="pin"{t("coach.pinned")()}else{t("coach.pin")()}}</option>
                <option value="general">{t("coach.general")}</option>
                <option value="target" hidden=true>{t("coach.target")}</option>
            </select>
            {move || (!c.target.get() && !c.fen.with(String::is_empty)).then(||view!{
                <button class="coach-position" title=move ||c.fen.get() on:click=move |_|c.preview.set(Some(c.fen.get_untracked()))>
                    {move ||position_title(&c.fen.get(),&chat.language.get())}
                </button>
            })}
            {move ||(!c.pgn.with(String::is_empty) && mode()!="general" && !c.target.get()).then(||view!{
                <label><input type="checkbox" prop:checked=move ||c.game.get() on:change=move |e|c.game.set(event_target_checked(&e))/>{t("coach.game")}</label>
            })}
            {chat.scope.is_some().then(||view!{
                <button class="coach-expand" title=t("coach.expand") aria-label=t("coach.expand") disabled=move ||chat.selected.get().is_none() on:click=expand>{icon("workbench")}</button>
            })}
        </div>
        {move ||c.blocked.get().then(||view!{<p role="status">{t("coach.editing")}</p>})}
        {move ||c.preview.get().map(|position|{
            let pin=position.clone();
            let work=position.clone();
            view!{
                <section class="coach-preview">
                    <button class="coach-dismiss" aria-label=t("common.cancel") on:click=move |_|c.preview.set(None)>{icon("close")}</button>
                    <Board board_only=true read_only=true pgn=Signal::derive(String::new)
                        load_fen=Signal::derive(move ||Some((position.clone(),"standard".into())))/>
                    <div class="coach-preview-actions">
                    <button disabled=move ||c.target.get() on:click=move |_|{c.pin.set(Some(pin.clone()));c.game.set(false);c.preview.set(None)}>{t("coach.link")}</button>
                    <button on:click=move |_|{
                        let pgn=crate::model::line_pgn(&work,&[],"standard");
                        c.preview.set(None);
                        crate::handlers::create_analysis_workspace(ctx)(position_title(&work,&chat.language.get_untracked()),pgn,Vec::new(),"standard".into(),0);
                    }>{t("study.open_board")}</button>
                    </div>
                </section>
            }
        })}
    }
}
fn position_title(fen: &str, lang: &str) -> String {
    let fields = fen.split_whitespace().collect::<Vec<_>>();
    format!(
        "{} · {}",
        fields.get(5).unwrap_or(&"1"),
        i18n::side(lang, fields.get(1) != Some(&"b"))
    )
}
pub(super) fn reference(
    turn: &rbc_wire::AiTurn,
    c: Context,
    language: RwSignal<String>,
) -> impl IntoView + use<> {
    let position = (turn.role == "assistant")
        .then(|| serde_json::from_str::<serde_json::Value>(&turn.context_json).ok())
        .flatten()
        .and_then(|v| v.pointer("/position/fen")?.as_str().map(str::to_owned))
        .filter(|fen| brick_chess::Widget::from_fen(fen).is_ok());
    let content = turn.content.clone();
    position.map(|fen|{
        let text=fen.clone();
        let lines=legal_lines(&fen,&content);
        let lesson=lesson_from_reply(&content,&fen);
        view!{<button class="coach-reference" on:click=move |_|c.preview.set(Some(fen.clone()))>
            {icon("analysis")}{move ||format!("{} · {}",i18n::t(&language.get(),"coach.preview"),position_title(&text,&language.get()))}
        </button>
        {lesson.map(|lesson|view!{<button class="coach-lesson" on:click=move |_|{
            c.ctx.training.lesson.set(Some(lesson.clone()));crate::handlers::switch_tab(c.ctx)(crate::model::Tab::Train);
        }>{move||i18n::t(&language.get(),"plus.reviewlesson")}</button>})}
        {lines.into_iter().map(|(label,position)|view!{
            <button class="coach-line" on:click=move |_|c.preview.set(Some(position.clone()))>{icon("play")}{label}</button>
        }).collect_view()}}
    })
}

/// Render only legal continuations from the actual stored position. Text
/// from a model is never a board command or trusted HTML.
fn lesson_from_reply(content: &str, fen: &str) -> Option<rbc_wire::plans::Lesson> {
    #[derive(serde::Deserialize)]
    struct Proposal {
        title: String,
        line: Vec<String>,
        hint: String,
        explanation: String,
    }
    let raw = content.trim();
    let raw = raw
        .strip_prefix("```json")
        .and_then(|s| s.strip_suffix("```"))
        .unwrap_or(raw);
    let p: Proposal = serde_json::from_str(raw).ok()?;
    if p.title.trim().is_empty()
        || p.title.len() > 160
        || p.hint.len() > 500
        || p.explanation.len() > 4000
        || !(1..=128).contains(&p.line.len())
    {
        return None;
    }
    let steps = crate::review::play_line(fen, &p.line, "standard")?;
    Some(rbc_wire::plans::Lesson {
        title: p.title,
        fen: fen.to_string(),
        line: steps.into_iter().map(|(m, _)| m.uci).collect(),
        hint: p.hint,
        explanation: p.explanation,
        mode: rbc_wire::plans::Mode::Lesson,
        prerequisite: String::new(),
        alternatives: vec![],
        course: String::new(),
        branches: vec![],
    })
}

fn legal_lines(fen: &str, content: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    for line in content.lines().take(32) {
        let mut moves = Vec::new();
        for word in line.split_whitespace().take(80) {
            let san = word.trim_matches(|ch: char| "*`(),;:!?".contains(ch));
            let san = san.rsplit('.').next().unwrap_or_default();
            if san.is_empty() {
                continue;
            }
            if (san.len() <= 9
                && san.chars().any(|c| c.is_ascii_digit())
                && san.chars().all(|c| "RNBQKabcdefgh12345678x+#=".contains(c)))
                || matches!(san, "O-O" | "O-O-O")
            {
                moves.push(san.to_owned());
                if moves.len() == 12 {
                    break;
                }
            } else if !moves.is_empty() {
                break;
            }
        }
        if !moves.is_empty() {
            let steps = crate::review::replay(fen, &moves, "standard");
            if steps.len() == moves.len() + 1
                && let Some(last) = steps.last()
            {
                out.push((moves.join(" "), last.fen.clone()));
            }
        }
        if out.len() == 3 {
            break;
        }
    }
    out
}

fn chat(ctx: AppState, tasks: Tasks, alive: crate::latest::Ticket, key: String) -> Chat {
    Chat {
        scope: Some(StoredValue::new(key)),
        tasks,
        alive,
        language: ctx.settings.language,
        sessions: RwSignal::new(vec![]),
        selected: RwSignal::new(None),
        turns: RwSignal::new(vec![]),
        in_flight: RwSignal::new(None),
        creating: RwSignal::new(false),
        error: RwSignal::new(String::new()),
    }
}

/// Mounted on first open. Switching the inspector must not interrupt a stream.
pub fn panel(
    mut ctx: AppState,
    key: String,
    live: Signal<String>,
    pgn: Signal<String>,
) -> impl IntoView {
    let tasks = Tasks::new();
    let alive = crate::latest::alive();
    let memory = ctx.assistant.coach;
    let chat = chat(ctx, tasks, alive, key.clone());
    let draft = RwSignal::new(
        memory
            .drafts
            .with_untracked(|m| m.get(&key).cloned().unwrap_or_default()),
    );
    ctx.assistant.assistant_draft = draft;
    memory.bind_draft(chat, draft);
    Effect::new(move |_| {
        let text = draft.get();
        memory.drafts.update(|m| {
            m.insert(key.clone(), text);
        });
    });
    let context = Context::new(ctx, chat, live, pgn);
    let language = chat.language;
    let inspector = Inspector::new(chat, context.fen, ctx.assistant.boards_changed);
    let approvals = Approvals::new(chat, ctx.assistant);
    let turn = Turn::new(chat, inspector, approvals, draft);
    view! {
            <div class="assistant-chat embedded-coach">
                <div class="chat-header">
                    <strong class="chat-title">{move ||i18n::t(&language.get(),"review.coach")}</strong>
                    {rail::rail(chat,ctx)}
                </div>
                {transcript::transcript(chat,turn,inspector,context)}
                <details class="conversation-tools" prop:open=move ||ctx.assistant.pending_approvals.with(|items|!items.is_empty())>
                        <summary>{move ||crate::i18n::t(&language.get(),"coach.advanced")}</summary>
                        <div class="chat-tools-row">{approvals::toggle(approvals,language)}{inspector::buttons(inspector,chat)}</div>
    </details>
                {approvals::queue(approvals,chat)}
                {inspector::panel(inspector,language)}
                {composer::composer(chat,turn,ctx,context)}
            </div>
        }
}

pub fn drawer(ctx: AppState) -> impl IntoView {
    let tasks = Tasks::new();
    let alive = crate::latest::alive();
    let chat = chat(ctx, tasks, alive, String::from("drawer"));
    Effect::new(move |_| {
        if let Some(id) = chat.selected.get() {
            ctx.assistant.drawer.set("");
            crate::handlers::pin_session(ctx)(id);
        }
    });
    view! {<div class="drawer-sessions assistant-chat">{rail::rail(chat,ctx)}</div>}
}

#[cfg(test)]
mod tests {
    #[test]
    fn lesson_proposals_use_the_recorded_position() {
        let fen = "7k/8/5KQ1/8/8/8/8/8 w - - 0 1";
        let raw = r#"{"title":"Mate","hint":"Look","explanation":"Safe queen","line":["g6g7"],"fen":"ignored"}"#;
        let l = super::lesson_from_reply(raw, fen).expect("legal lesson");
        assert_eq!(l.fen, fen);
        assert!(super::lesson_from_reply(&raw.replace("g6g7", "e2e4"), fen).is_none());
    }
    #[test]
    fn preview_only_legal_lines() {
        let items =
            super::legal_lines(crate::model::START_FEN, "1.e4 e5 2.Nf3\n1. e5 e4\n<script>");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].0, "e4 e5 Nf3");
        assert!(items[0].1.contains("5N2"));
    }
}
