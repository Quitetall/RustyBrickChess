//! The host is a normal Play workspace. Only the server owns the game.
use super::{AppState, icons::icon};
use crate::{api, board::Board, handlers, i18n, latest::Tasks, model, store};
use leptos::prelude::*;
use serde_json::{Value, json};
mod extras;

const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const RULES: [(&str, &str); 8] = [
    ("chess", "table.standard"),
    ("atomic", "table.atomic"),
    ("kingofthehill", "table.hill"),
    ("antichess", "table.anti"),
    ("3check", "table.three"),
    ("horde", "table.horde"),
    ("racingkings", "table.race"),
    ("crazyhouse", "table.crazy"),
];

#[derive(Clone, Copy)]
struct Host {
    ctx: AppState,
    tasks: Tasks,
    game: RwSignal<Value>,
    ready: RwSignal<bool>,
    loading: RwSignal<bool>,
    busy: RwSignal<bool>,
    scans: RwSignal<std::collections::VecDeque<(String, String)>>,
    error: RwSignal<String>,
    notice: RwSignal<String>,
    flipped: RwSignal<bool>,
    refresh: RwSignal<u32>,
    saved: RwSignal<Option<(String, i64)>>,
    replay: RwSignal<Option<usize>>,
    pane: RwSignal<&'static str>,
    marks: RwSignal<Vec<String>>,
    chapters: RwSignal<Value>,
    cursor: RwSignal<[usize; 2]>,
    follow: RwSignal<bool>,
    studies: RwSignal<Vec<api::Study>>,
    study: RwSignal<String>,
    note: RwSignal<String>,
}
fn string(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}
impl Host {
    fn t(self, k: &'static str) -> &'static str {
        i18n::t(&self.ctx.settings.language.get(), k)
    }
    fn label(self) -> &'static str {
        self.game.with(|g| {
            self.t(RULES
                .iter()
                .find(|r| r.0 == g["variant"])
                .map_or("table.title", |r| r.1))
        })
    }
    fn active(self) -> bool {
        self.game.with(|g| !g.is_null())
    }
    fn legal(self) -> bool {
        self.replay.get().is_none()
            && self
                .game
                .with(|g| g["result"] == "*" && (g["seat"] == 3 || g["seat"] == g["turn"]))
    }
    fn status(self, k: &'static str) {
        self.notice.set(self.t(k).to_owned());
    }
    fn scan(self, text: String) {
        let value = text.trim();
        if value.is_empty() {
            return;
        }
        if value.len() > 512 || self.scans.with_untracked(|q| q.len() >= 64) {
            self.scans.update(|q| q.clear());
            self.error.set(self.t("table.rescan").into());
            return;
        }
        let id = self.game.with_untracked(|g| string(g, "id"));
        self.scans.update(|q| q.push_back((id, value.into())));
    }

    // Only interpret the next sample after the previous response updated the
    // game. Never replay a burst into a new table or past a rejected move.
    fn drain(self) {
        while let Some((id, value)) = self.scans.try_update(|q| q.pop_front()).flatten() {
            if !self.game.with_untracked(|g| g["id"] == id) {
                continue;
            }
            if self.game.with_untracked(|g| {
                string(g, "fen").split_whitespace().next() == value.split_whitespace().next()
            }) {
                continue;
            }
            if !self.legal() {
                self.scans.update(|q| q.clear());
                self.error.set(self.t("table.rescan").into());
                return;
            }
            self.send(
                if value.contains('/') {
                    "sensor"
                } else {
                    "move"
                },
                value,
                Value::Null,
            );
            return;
        }
    }

    fn send(self, action: &'static str, text: String, extra: Value) {
        if self.busy.get_untracked() {
            return;
        }
        let read = action == "read";
        if read && self.loading.get_untracked() {
            return;
        }
        if read {
            self.loading.set(true)
        } else {
            self.busy.set(true);
            self.error.set(String::new());
            self.notice.set(String::new());
            self.refresh.update(|n| *n = n.wrapping_add(1));
        }
        let stamp = self.refresh.get_untracked();
        let mut body=self.game.with_untracked(|g|json!({"id":string(g,"id"),"action":action,"text":text,"revision":g[if matches!(action,"note"|"share"|"present"){"version"}else{"revision"}],"study_revision":g["version"]}));
        if let Value::Object(fields) = extra {
            for (k, v) in fields {
                body[k] = v;
            }
        }
        self.tasks.spawn(async move {
            let result = api::table_request(&body).await;
            if read {
                self.loading.try_set(false);
            }
            if self.refresh.try_get_untracked() != Some(stamp) {
                return;
            }
            if !read {
                self.busy.set(false);
            }
            if !self.ready.get_untracked() {
                self.ready.set(true);
            }
            match result {
                Err(e) => {
                    if !read {
                        self.scans.update(|q| q.clear());
                    }
                    self.error.set(e);
                    self.refresh.update(|n| *n = n.wrapping_add(1));
                }
                Ok(mut g) => {
                    if action == "snapshot" {
                        model::download("chess-table.rbc.json", &g.to_string());
                        return;
                    }
                    if action == "pull" && g["shared"] == true {
                        self.chapters.set(g["chapters"].take());
                    }
                    let (new, changed) = self.game.with_untracked(|old| {
                        (old["id"] != g["id"], old["generation"] != g["generation"])
                    });
                    if g["invite"].is_null() && self.pane.get_untracked() == "table.invite" {
                        self.pane.set("table.game");
                    }
                    if new {
                        self.scans.update(|q| q.clear());
                        self.saved.set(None);
                        self.replay.set(None);
                        self.flipped.set(g["seat"] == 1);
                        self.marks.set(vec![]);
                        self.pane.set(if g["invite"].is_string() {
                            "table.invite"
                        } else {
                            "table.game"
                        });
                    }
                    if new || changed {
                        self.note.set(String::new());
                        self.follow.set(true);
                        self.cursor.set([0, 0]);
                        if action != "pull" {
                            self.chapters.set(Value::Null);
                        }
                    }
                    if self.follow.get_untracked()
                        && let Ok(c) = serde_json::from_value::<[usize; 2]>(g["cursor"].clone())
                        && self.cursor.get_untracked() != c
                    {
                        self.cursor.set(c);
                    }
                    if new && g.is_null() {
                        self.notice.set(String::new());
                    }
                    if action == "note" {
                        self.note.set(String::new());
                    }
                    if action == "sensor" {
                        self.status("table.accepted");
                    }
                    if action == "sync" {
                        self.status("table.synced");
                    }
                    if let Some(o) = g.as_object_mut() {
                        o.remove("chapters");
                        o.remove("study");
                    }
                    let pull = g["shared"] == true
                        && self.chapters.with_untracked(Value::is_null)
                        && action != "pull";
                    if self.game.with_untracked(|old| *old != g) {
                        self.game.set(g);
                    }
                    if pull {
                        self.send("pull", String::new(), Value::Null);
                    }
                }
            }
        });
    }
    fn act(self, action: &'static str) {
        self.send(action, String::new(), Value::Null);
    }
    fn confirm(self, k: &'static str) -> bool {
        window().confirm_with_message(self.t(k)).unwrap_or(false)
    }
    fn library(self, action: &'static str) {
        if self.busy.get_untracked() {
            return;
        }
        let epoch = self.ctx.settings.database_epoch.get_untracked();
        let version = self
            .game
            .with_untracked(|g| (g["id"].clone(), g["version"].clone()));
        let study = self.study.get_untracked();
        let g = self.game.get_untracked();
        if action == "save"
            && let Some((pgn, id)) = self.saved.get_untracked()
            && g["pgn"] == pgn
        {
            self.tasks.spawn(async move {
                let result = api::get_game(id).await;
                if self.ctx.settings.database_epoch.get_untracked() != epoch {
                    return;
                }
                match result {
                    Ok(game) => handlers::open_game(self.ctx)(game),
                    Err(e) => {
                        self.saved.set(None);
                        self.error.set(e);
                    }
                }
            });
            return;
        }
        self.error.set(String::new());
        self.notice.set(String::new());
        self.busy.set(true);
        self.tasks.spawn(async move {
            let answer = async {
                let body = match action {
                    "study" => json!({"action":"study","text":study}),
                    "save" | "save_copy" => json!({"action":action,"text":g["pgn"],"id":g["id"],"revision":g["revision"]}),
                    "copy" | "download" => {
                        let r = api::table_request(&json!({"action":"pull","id":g["id"]})).await?;
                        if action == "download" {
                            return Ok(r);
                        }
                        json!({"action":"copy","text":r["study"],"snapshot":r["notes"]})
                    }
                    _ => return Err(String::new()),
                };
                api::table_library(&body).await
            }
            .await;
            if self.busy.try_set(false).is_some()
                || self.ctx.settings.database_epoch.get_untracked() != epoch
            {
                return;
            }
            match answer {
                Err(e) => self.error.set(e),
                Ok(v) => match action {
                    "study"
                        if self.game.with_untracked(|g| {
                            g["id"] == version.0 && g["version"] == version.1
                        }) =>
                    {
                        self.send("share", v.as_str().unwrap_or_default().into(), Value::Null)
                    }
                    "download" => model::download("shared.pgn", &string(&v, "study")),
                    "save_copy" => {
                        self.status("table.saved");
                        handlers::reload(self.ctx)();
                    }
                    "save" => {
                        if let Some(id) = v["id"].as_i64() {
                            self.saved.set(Some((string(&g, "pgn"), id)));
                        }
                        self.status("table.saved");
                        handlers::reload(self.ctx)();
                    }
                    "copy" => {
                        self.status("table.copied");
                        handlers::open_study(self.ctx)(string(&v, "id"));
                    }
                    _ => self.error.set(self.t("table.changed").into()),
                },
            }
        });
    }
}
pub fn workspace(ctx: AppState) -> impl IntoView {
    let tasks = Tasks::new();
    let h = Host {
        ctx,
        tasks,
        game: RwSignal::new(Value::Null),
        ready: RwSignal::new(false),
        loading: RwSignal::new(false),
        busy: RwSignal::new(false),
        scans: RwSignal::new(Default::default()),
        error: RwSignal::new(String::new()),
        notice: RwSignal::new(String::new()),
        flipped: RwSignal::new(false),
        refresh: RwSignal::new(0),
        saved: RwSignal::new(None),
        replay: RwSignal::new(None),
        pane: RwSignal::new("table.game"),
        marks: RwSignal::new(vec![]),
        chapters: RwSignal::new(Value::Null),
        cursor: RwSignal::new([0, 0]),
        follow: RwSignal::new(true),
        studies: RwSignal::new(vec![]),
        study: RwSignal::new(ctx.shell.study_id.get_untracked().unwrap_or_default()),
        note: RwSignal::new(String::new()),
    };
    Effect::new(move |_| {
        if !h.busy.get() && h.scans.with(|q| !q.is_empty()) {
            untrack(move || h.drain());
        }
    });
    h.act("read");
    if let Ok(timer) = set_interval_with_handle(
        move || {
            if !document().hidden() {
                h.act("read")
            }
        },
        std::time::Duration::from_millis(1500),
    ) {
        on_cleanup(move || timer.clear());
    }
    Effect::new(move |_| {
        let epoch = ctx.settings.database_epoch.get();
        h.saved.set(None);
        h.studies.set(vec![]);
        tasks.spawn(async move {
            if let Ok(list) = api::list_studies().await
                && ctx.settings.database_epoch.get_untracked() == epoch
            {
                if !list.iter().any(|s| s.id == h.study.get_untracked()) {
                    h.study
                        .set(list.first().map(|s| s.id.clone()).unwrap_or_default());
                }
                h.studies.set(list);
            }
        });
    });
    let active = Memo::new(move |_| h.active());
    let pos = Memo::new(move |_| {
        if let Some(at) = h.replay.get() {
            let g = h.game.get();
            let moves: Vec<String> = serde_json::from_value(g["moves"].clone()).unwrap_or_default();
            let variant = string(&g, "variant");
            let steps = crate::review::replay(&string(&g, "start"), &moves, &variant);
            if let Some(step) = steps.get(at) {
                return (step.fen.clone(), variant);
            }
        }
        h.game.with(|g| {
            (
                g["fen"].as_str().unwrap_or(START).to_owned(),
                g["variant"].as_str().unwrap_or("chess").to_owned(),
            )
        })
    });
    let in_study =
        Memo::new(move |_| h.pane.get() == "table.study" && h.chapters.with(Value::is_array));
    let studying = move || in_study.get();
    let position = Signal::derive(move || {
        h.refresh.track();
        if studying() {
            let [c, i] = h.cursor.get();
            let fen = h
                .chapters
                .with(|v| v[c]["frames"][i].as_str().map(str::to_owned));
            if let Some(fen) = fen {
                return Some((fen, "standard".into()));
            }
        }
        Some(pos.get())
    });
    let board = view! {
      <header><strong>{move||if studying(){h.t("table.study")}else{h.label()}}</strong><span>{move||h.game.with(|g|if g["seat"]==0{h.t("table.white")}else if g["seat"]==1{h.t("table.black")}else{""})}</span></header>
      <Board pgn=Signal::derive(String::new) load_fen=position board_only=true resize_key="table"
       orientation=Signal::derive(move||if h.flipped.get(){"black".to_string()}else{"white".to_string()})
       interaction_disabled=Signal::derive(move||studying()||!h.legal()||h.busy.get())
       shapes=Signal::derive(move||{
          let mut shapes=vec![];if studying()||h.replay.get().is_some(){return shapes;}
          if let Some((a,b))=h.game.with(|g|crate::board::uci_squares(&string(g,"last")).map(|(a,b)|(a.to_owned(),b.to_owned()))){shapes.push(brick_chess::Shape::Highlight{squares:vec![a,b],color:"last".into()})}
          for square in h.marks.get(){shapes.push(brick_chess::Shape::Circle{square,color:"red".into()});}
          shapes
       })
       on_move=Callback::new(move |(uci,_,_):(String,String,String)|h.send("move",uci,Value::Null))/>
       <footer><span hidden=move||studying()||h.replay.get().is_some()>{move||h.game.with(|g|if g.is_null(){h.t("table.setup").into()}else if g["result"]!="*"{string(g,"result")}else{i18n::side(&ctx.settings.language.get(),g["turn"]==0).to_owned()+" · "+h.t("table.turn")})}</span>
       <button hidden=move||studying()||h.replay.get().is_none() on:click=move |_|h.replay.set(None)>{h.t("table.live")}</button>
       <button class="table-flip" on:click=move |_|h.flipped.update(|f|*f= !*f)>{icon("flip")}{move||h.t("table.flip")}</button></footer>
    };
    let panel = view! {
       <header><h2>{move||h.t("table.title")}</h2>
       <button class="table-play" on:click=move |_|handlers::switch_tab(ctx)(model::Tab::Play)>{icon("play")}{move||h.t("nav.play")}</button></header>
       <div role="alert" class="table-error">{move||h.error.get()}</div>
       <div role="status" class="table-notice">{move||h.notice.get()}</div>
       {move||if !h.ready.get(){h.t("train.loading").into_any()}else if active.get(){active_panel(h).into_any()}else{setup(h).into_any()}}
    };
    view! {<section class="table-workspace" data-layout="board">{super::layouts::board("table-stage","table-panel",board,panel)}</section>}
}
fn setup(h: Host) -> impl IntoView {
    let lan = RwSignal::new(false);
    let ip = RwSignal::new(String::new());
    let start = RwSignal::new(String::new());
    let rules = RwSignal::new("chess".to_string());
    let black = RwSignal::new(false);
    view! {
    <div class="table-setup">
    <div class="table-tabs">{[false,true].into_iter().map(|net|view!{<button class="table-mode" aria-pressed=move||(lan.get()==net).to_string() on:click=move |_|lan.set(net)>{h.t(if net{"table.lan"}else{"table.local"})}</button>}).collect_view()}</div>
    <label>{h.t("table.rules")}<select class="table-rules" on:change=move|e|rules.set(event_target_value(&e))>
    {RULES.into_iter().map(|(id,k)|view!{<option value=id>{h.t(k)}</option>}).collect_view()}</select></label>
    <div class="table-network" hidden=move||!lan.get()>
    <label>{h.t("table.address")}<input class="table-address" placeholder="192.168.1.20" on:input=move|e|ip.set(event_target_value(&e))/></label>
    <label><input type="checkbox" on:change=move|e|black.set(event_target_checked(&e))/>{h.t("table.black")}</label>
    <small>{h.t("table.warning")}</small></div>
    <details><summary>{h.t("table.start")}</summary><small>{h.t("table.hint")}</small><input aria-label="FEN" placeholder="FEN" prop:value=move||start.get() on:input=move|e|start.set(event_target_value(&e))/>
    <button on:click=move |_|start.set(h.ctx.analysis.fen.get_untracked())>{h.t("plus.usefen")}</button></details>
    <button class="primary table-start" disabled=move||h.busy.get()||(lan.get()&&ip.with(|s|s.trim().is_empty())) on:click=move |_|{
       h.send("start",start.get_untracked().trim().into(),json!({"variant":rules.get_untracked(),"seat":u8::from(black.get_untracked()),"ip":if lan.get_untracked(){ip.get_untracked().trim().to_owned()}else{String::new()}}))
    }>{h.t("table.open")}</button>

    <details><summary>{h.t("table.restore")}</summary>{extras::file(h,"restore","table.snapshotfile")}</details>
    </div>}
}
fn active_panel(h: Host) -> impl IntoView {
    view! {
    <nav class="table-tabs">{["table.game","table.study","table.tools","table.invite"].into_iter().map(|k|view!{
    <button hidden=move||k=="table.invite"&&!h.game.with(|g|g["invite"].is_string()) aria-pressed=move||(h.pane.get()==k).to_string() on:click=move |_|h.pane.set(k)>{h.t(k)}</button>
    }).collect_view()}</nav>
    <div hidden=move||h.pane.get()!="table.game">{game(h)}</div>
    <div hidden=move||h.pane.get()!="table.study">{extras::study(h)}</div>
    <div hidden=move||h.pane.get()!="table.tools">{extras::tools(h)}</div>
    <div hidden=move||h.pane.get()!="table.invite">{extras::invite(h)}</div>
    <small>{h.t("table.reopen")}</small>
    <button class="table-stop" disabled=move||h.busy.get() on:click=move |_|if h.confirm("table.confirm"){h.act("stop")}>{h.t("table.close")}</button>
    }
}
fn game(h: Host) -> impl IntoView {
    let typed = RwSignal::new(String::new());
    view! {
    <div class="table-moves">{move||h.game.with(|g|{
        let start=string(g,"start");
        let moves=g["moves"].as_array().cloned().unwrap_or_default();
        let count=moves.len();
        view!{
        {(count==0).then(||h.t("table.first"))}
        {moves.into_iter().enumerate().map(|(i,m)|{
            let (n,white)=crate::review::numbered(i,&start);
            view!{<button data-table-ply=i+1 aria-pressed=move||(h.replay.get().unwrap_or(count)==i+1).to_string()
                on:click=move |_|h.replay.set((i+1<count).then_some(i+1))>
                {(white||i==0).then(||format!("{n}{} ",if white{"."}else{"…"}))}{m.as_str().unwrap_or_default().to_owned()}</button>}
        }).collect_view()}
        }
    })}</div>
    <div class="table-row">
        <button class="table-before" disabled=move||h.replay.get()==Some(0)||h.game.with(|g|g["moves"].as_array().is_none_or(Vec::is_empty)) on:click=move |_|{
            let count=h.game.with_untracked(|g|g["moves"].as_array().map_or(0,Vec::len));
            h.replay.set(Some(h.replay.get_untracked().unwrap_or(count).saturating_sub(1)));
        }>{icon("prev")}{h.t("plan.prev")}</button>
        <button class="table-live" disabled=move||h.replay.get().is_none() on:click=move |_|h.replay.set(None)>{h.t("table.live")}</button>
    </div>
    <form class="table-uci" on:submit=move|e|{e.prevent_default();if h.legal()&&!h.busy.get_untracked(){h.send("move",typed.get_untracked(),Value::Null);typed.set(String::new());}}>
    <input placeholder=h.t("table.uci") aria-label="UCI" prop:value=move||typed.get() on:input=move |e|typed.set(event_target_value(&e))/>
    <button disabled=move||!h.legal()||h.busy.get()>{h.t("table.move")}</button></form>
    <div class="table-row" hidden=move||h.replay.get().is_some()||h.game.with(|g|g["result"]!="*")>
    <button on:click=move |_|{
       let mut extra=Value::Null;let action=h.game.with_untracked(|g|if g["seat"]==3&&g["draw"].is_number(){extra=json!({"seat":1-g["draw"].as_u64().unwrap_or(0)});"draw"}else if g["draw"]==g["seat"]{"withdraw"}else{"draw"});
       h.send(action,String::new(),extra)
    }>{move||h.game.with(|g|h.t(if g["draw"].is_null(){"table.offer"}else if g["draw"]==g["seat"]{"table.withdraw"}else{"table.accept"}))}</button>
    <button on:click=move |_|if h.confirm("table.resignq"){h.act("resign")}>{h.t("table.resign")}</button></div>
    <button class="primary table-analysis" on:click=move |_|{
       let g=h.game.get_untracked();let moves:Vec<String>=serde_json::from_value(g["moves"].clone()).unwrap_or_default();let ply=h.replay.get_untracked().unwrap_or(moves.len());
       handlers::create_analysis_workspace(h.ctx)(h.label().to_owned(),string(&g,"pgn"),moves,if g["variant"]=="chess"{"standard".to_owned()}else{string(&g,"variant")},ply);
    }>{h.t("nav.analysis")}</button>
    <div class="table-row"><button class="table-save" disabled=move||h.busy.get() on:click=move |_|h.library("save")>{move||h.t(if h.saved.with(|s|s.as_ref().is_some_and(|(p,_)|h.game.with(|g|g["pgn"]==*p))){"table.savedgame"}else{"table.save"})}</button>
    <button class="table-save-copy" hidden=move||!h.saved.with(|s|s.as_ref().is_some_and(|(p,_)|h.game.with(|g|g["pgn"]==*p))) disabled=move||h.busy.get() on:click=move |_|h.library("save_copy")>{h.t("table.savecopy")}</button>
    <button on:click=move |_|model::download("chess-table.pgn",&h.game.with_untracked(|g|string(g,"pgn")))> "PGN"</button></div>
    <details><summary>{h.t("table.sync")}</summary><input readonly aria-label="FEN" prop:value=move||h.game.with(|g|string(g,"fen"))/>
    <button on:click=move |_|h.act("snapshot")>{h.t("table.snapshot")}</button>
    <div hidden=move||h.game.with(|g|g["invite"].is_string())>{extras::file(h,"sync","table.update")}</div></details>
    }
}
