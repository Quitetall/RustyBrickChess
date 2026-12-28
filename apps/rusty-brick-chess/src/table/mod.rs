//! One transient table per server. The guest router never receives AppState.
mod game;
use crate::{
    api::{ApiError, AppState},
    launch_guard::{new_token, same},
};
use axum::{
    Json, Router,
    extract::{ConnectInfo, DefaultBodyLimit, State},
    http::HeaderMap,
    response::{Html, IntoResponse},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, oneshot};

#[derive(Default, Deserialize)]
#[serde(default)]
struct Input {
    action: String,
    id: String,
    text: String,
    revision: Option<u64>,
    seat: Option<usize>,
    variant: String,
    ip: String,
    snapshot: Value,
    cursor: Option<[usize; 2]>,
    study_revision: Option<u64>,
}
fn bad(reason: &str) -> ApiError {
    ApiError::BadRequest(reason.into())
}
struct Table {
    id: String,
    game: game::Game,
    keys: [String; 2],
    seat: usize,
    addr: String,
    until: Instant,
    study: String,
    version: u64,
    cursor: [usize; 2],
    generation: u64,
    chapters: Vec<Value>,
    notes: Vec<String>,
    stop: Option<oneshot::Sender<()>>,
}
impl Drop for Table {
    fn drop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
    }
}
#[derive(Clone)]
struct Hub {
    current: Arc<Mutex<Option<Table>>>,
    offline: Arc<AtomicBool>,
}
type Reply = Result<Json<Value>, ApiError>;
async fn page() -> impl IntoResponse {
    (
        [
            ("cache-control", "no-store"),
            ("referrer-policy", "no-referrer"),
            (
                "content-security-policy",
                "default-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'",
            ),
        ],
        Html(include_str!("page.html")),
    )
}
fn assets<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
    router
        .route(
            "/table.js",
            get(|| async {
                (
                    [("content-type", "text/javascript; charset=utf-8")],
                    include_str!("table.js"),
                )
            }),
        )
        .route(
            "/table.css",
            get(|| async { ([("content-type", "text/css")], include_str!("table.css")) }),
        )
}
pub fn routes(offline: Arc<AtomicBool>) -> Router<AppState> {
    let hub = Hub {
        current: Default::default(),
        offline,
    };
    assets(
        Router::new()
            .route("/table", get(page))
            .route(
                "/api/table",
                post(host).layer(DefaultBodyLimit::max(1048576)),
            )
            .with_state::<AppState>(hub)
            .route("/api/table/library", post(library)),
    )
}
fn local(peer: SocketAddr, headers: &HeaderMap) -> Result<(), ApiError> {
    let host = headers
        .get("host")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.parse::<axum::http::uri::Authority>().ok());
    if !host.is_some_and(|h| {
        h.host() == "localhost"
            || h.host()
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
    }) || !peer.ip().is_loopback()
        || !headers.get("x-rbc").is_some_and(|h| h == "1")
    {
        return Err(ApiError::Unauthorized);
    }
    Ok(())
}
async fn host(
    State(hub): State<Hub>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(input): Json<Input>,
) -> Reply {
    local(peer, &headers)?;
    let mut slot = hub.current.lock().await;
    if input.text.len() > 512 * 1024 {
        return Err(bad("Input too long"));
    }
    if !matches!(input.action.as_str(), "start" | "read" | "restore")
        && slot.as_ref().is_none_or(|t| t.id != input.id)
    {
        return Err(ApiError::Conflict("Table changed".into()));
    }
    if input.action == "stop" {
        slot.take();
        return Ok(Json(Value::Null));
    }
    if input.action == "start" || input.action == "restore" {
        if slot.is_some() {
            return Err(ApiError::Conflict("Close the current table first".into()));
        }
        let restore = input.action == "restore";
        let game = if restore {
            game::Game::restore(&input.snapshot)?
        } else {
            game::Game::new(&input.variant, &input.text)?
        };
        let seat = input.seat.unwrap_or(0);
        if seat > 1 {
            return Err(bad("Choose White or Black"));
        }
        let mut t = Table {
            id: new_token().map_err(|_| bad("Cannot create table"))?,
            game,
            keys: [
                new_token().map_err(|_| bad("Cannot issue invitation"))?,
                new_token().map_err(|_| bad("Cannot issue invitation"))?,
            ],
            seat,
            addr: String::new(),
            until: Instant::now() + Duration::from_secs(4 * 3600),
            study: String::new(),
            version: 0,
            cursor: [0, 0],
            generation: 0,
            chapters: vec![],
            notes: vec![],
            stop: None,
        };
        if restore {
            let study = input.snapshot["study"].as_str().unwrap_or("");
            t.publish(study)?;
            t.notes = serde_json::from_value(input.snapshot["notes"].clone())
                .map_err(|_| bad("Invalid notes"))?;
            if t.notes.len() > 128 || t.notes.iter().any(|n| n.len() > 1100) {
                return Err(bad("Too many notes"));
            }
        } else if !input.ip.is_empty() {
            let ip = input
                .ip
                .parse::<Ipv4Addr>()
                .map_err(|_| bad("Enter this computer’s private IPv4 address"))?;
            if !ip.is_loopback() && (!ip.is_private() || hub.offline.load(Ordering::Acquire)) {
                return Err(bad("LAN requires a private address and online mode"));
            }
            let listener = tokio::net::TcpListener::bind((ip, 0))
                .await
                .map_err(|_| bad("Cannot bind this network address"))?;
            t.addr = listener
                .local_addr()
                .map_err(|_| bad("No address"))?
                .to_string();
            let (tx, rx) = oneshot::channel();
            t.stop = Some(tx);
            // A weak reference avoids keeping a closed desktop application alive.
            let guest = Guest {
                hub: Arc::downgrade(&hub.current),
                offline: hub.offline.clone(),
                addr: t.addr.clone(),
                lan: !ip.is_loopback(),
                until: t.until,
            };
            let monitor = guest.clone();
            let app = assets(
                Router::new()
                    .route("/", get(page))
                    .route("/turn", post(turn)),
            )
            .layer(DefaultBodyLimit::max(1048576))
            .layer(axum::middleware::from_fn(crate::origin_guard::guard))
            .with_state(guest);
            tokio::spawn(async move {
                let shutdown = async move {
                    tokio::select! {_=rx=>{},_=async{while monitor.live(){tokio::time::sleep(Duration::from_secs(1)).await;}}=>{
                        if let Some(h)=monitor.hub.upgrade()&&let Some(t)=h.lock().await.as_mut().filter(|t|t.addr==monitor.addr){t.addr.clear();}
                    }}
                };
                let _ = axum::serve(listener, app)
                    .with_graceful_shutdown(shutdown)
                    .await;
            });
        }
        *slot = Some(t);
    }
    let Some(t) = slot.as_mut() else {
        return Ok(Json(Value::Null));
    };
    let seat = if t.addr.is_empty() {
        input.seat.unwrap_or_else(|| t.game.turn())
    } else {
        t.seat
    };
    t.apply(&input, seat, true)
}
#[derive(Clone)]
struct Guest {
    hub: std::sync::Weak<Mutex<Option<Table>>>,
    offline: Arc<AtomicBool>,
    addr: String,
    lan: bool,
    until: Instant,
}
impl Guest {
    fn live(&self) -> bool {
        Instant::now() < self.until && (!self.lan || !self.offline.load(Ordering::Acquire))
    }
}
async fn turn(State(guest): State<Guest>, headers: HeaderMap, Json(input): Json<Input>) -> Reply {
    if input.text.len() > 1024 {
        return Err(bad("Input too long"));
    }
    if !guest.live() || headers.get("host").and_then(|v| v.to_str().ok()) != Some(&guest.addr) {
        return Err(ApiError::Unauthorized);
    }
    let token = headers
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(ApiError::Unauthorized)?;
    let hub = guest.hub.upgrade().ok_or(ApiError::NotFound)?;
    let mut slot = hub.lock().await;
    let t = slot
        .as_mut()
        .filter(|t| t.addr == guest.addr)
        .ok_or(ApiError::NotFound)?;
    let seat = if same(token, &t.keys[0]) {
        1 - t.seat
    } else if same(token, &t.keys[1]) {
        2
    } else {
        return Err(ApiError::Unauthorized);
    };
    if !matches!(
        input.action.as_str(),
        "read" | "pull" | "snapshot" | "note" | "draw" | "withdraw" | "move" | "resign" | "sensor"
    ) {
        return Err(ApiError::Unauthorized);
    }
    t.apply(&input, seat, false)
}
impl Table {
    fn publish(&mut self, text: &str) -> Result<(), ApiError> {
        if text.len() > 512 * 1024 {
            return Err(bad("Share up to 512 KiB"));
        }
        let mut chapters = Vec::new();
        if !text.is_empty() {
            let doc =
                rbc_db::NewStudy::from_pgn(text, None).map_err(|_| bad("Invalid study PGN"))?;
            let mut total = 0;
            for ch in doc.chapters {
                for b in ch.boards {
                    use shakmaty::{
                        CastlingMode, Chess, EnPassantMode, Position, fen::Fen, san::San,
                    };
                    let mut pos: Chess = b
                        .start_fen
                        .parse::<Fen>()
                        .ok()
                        .and_then(|f| f.into_position(CastlingMode::Chess960).ok())
                        .ok_or_else(|| bad("Invalid chapter start"))?;
                    let data: Value = serde_json::from_str(&b.content_json)
                        .map_err(|_| bad("Invalid chapter"))?;
                    let mut frames = vec![b.start_fen];
                    for token in data["moves"].as_array().into_iter().flatten() {
                        let mv = token
                            .as_str()
                            .and_then(|s| s.parse::<San>().ok())
                            .and_then(|s| s.to_move(&pos).ok())
                            .ok_or_else(|| bad("Invalid chapter move"))?;
                        pos.play_unchecked(mv);
                        frames.push(Fen::from_position(&pos, EnPassantMode::Legal).to_string());
                    }
                    total += frames.len();
                    if total > 4096 {
                        return Err(bad("Share at most 4096 positions"));
                    }
                    chapters.push(json!({"title":ch.title,"frames":frames,"moves":data["moves"]}));
                }
            }
        }
        self.chapters = chapters;
        self.study = text.to_owned();
        self.version += 1;
        self.generation += 1;
        self.cursor = [0, 0];
        self.notes.clear();
        Ok(())
    }
    fn apply(&mut self, input: &Input, seat: usize, host: bool) -> Reply {
        match input.action.as_str() {
            "read" | "pull" => {}
            "start" | "restore" if host => {}
            "sync" if host && self.addr.is_empty() => {
                if input.revision != Some(self.game.revision)
                    || input.study_revision != Some(self.version)
                {
                    return Err(ApiError::Conflict(
                        "Table changed. Review it before syncing.".into(),
                    ));
                }
                let mut next = game::Game::restore(&input.snapshot)?;
                let notes: Vec<String> = serde_json::from_value(input.snapshot["notes"].clone())
                    .map_err(|_| bad("Invalid notes"))?;
                if notes.len() > 128 || notes.iter().any(|n| n.len() > 1100) {
                    return Err(bad("Invalid notes"));
                }
                if !next.follows(&self.game)
                    || !notes.starts_with(&self.notes)
                    || input.snapshot["study"] != self.study
                {
                    return Err(ApiError::Conflict("Different study, moves or notes. Export your local copy and restore separately.".into()));
                }
                next.revision = self.game.revision + 1;
                self.game = next;
                self.notes = notes;
                self.version += 1;
            }
            "snapshot" => {
                let mut out = self.game.snapshot();
                out["study"] = json!(self.study);
                out["notes"] = json!(self.notes);
                return Ok(Json(out));
            }
            "present" if host && !self.study.is_empty() => {
                if input.revision != Some(self.version) {
                    return Err(ApiError::Conflict("Study changed".into()));
                }
                let cursor = input
                    .cursor
                    .ok_or_else(|| bad("Missing chapter and move"))?;
                if !self
                    .chapters
                    .get(cursor[0])
                    .is_some_and(|c| c["frames"].get(cursor[1]).is_some())
                {
                    return Err(bad("Invalid position"));
                }
                self.cursor = cursor;
                self.version += 1;
            }
            "share" if host => {
                if input.revision != Some(self.version) {
                    return Err(ApiError::Conflict("Refresh the shared study first".into()));
                }
                self.publish(&input.text)?;
            }
            "note" if seat < 2 && !self.study.is_empty() => {
                if input.revision != Some(self.version) {
                    return Err(ApiError::Conflict(
                        "Another edit arrived. Refresh before submitting.".into(),
                    ));
                }
                if self.notes.len() >= 128
                    || input.text.trim().is_empty()
                    || input.text.len() > 1024
                {
                    return Err(bad("Use 1–1024 bytes per note and at most 128 notes"));
                }
                self.notes.push(format!(
                    "{} · {} · {}",
                    if seat == 0 { "White" } else { "Black" },
                    format_args!("{}.{}", self.cursor[0] + 1, self.cursor[1]),
                    input.text.trim()
                ));
                self.version += 1;
            }
            _ => self.game.act(seat, input)?,
        }
        let mut v = self.game.view();
        v["id"] = json!(self.id);
        v["seat"] = json!(if host && self.addr.is_empty() {
            3
        } else {
            seat
        });
        v["cursor"] = json!(self.cursor);
        v["generation"] = json!(self.generation);
        v["version"] = json!(self.version);
        v["notes"] = json!(self.notes);
        v["shared"] = json!(!self.study.is_empty());
        if input.action == "pull" || input.action == "share" {
            v["study"] = json!(self.study);
            v["chapters"] = json!(self.chapters);
        }
        if host && !self.addr.is_empty() {
            v["invite"] = json!(format!("http://{}/#{}", self.addr, self.keys[0]));
            v["watch"] = json!(format!("http://{}/#{}", self.addr, self.keys[1]));
        }
        Ok(Json(v))
    }
}

pub async fn daily_puzzle() -> Reply {
    crate::api::blocking(||{
        let mut response=crate::net::agent(crate::net::LOOKUP).get("https://lichess.org/api/puzzle/daily").call().map_err(|_|ApiError::Unavailable("Lichess daily puzzle unavailable"))?;
        let data:Value=response.body_mut().with_config().limit(256*1024).read_json().map_err(|_|bad("Invalid puzzle response"))?;
        let p=&data["puzzle"];
        let id=p["id"].as_str().filter(|v|v.len()<=20&&!v.is_empty()&&v.bytes().all(|b|b.is_ascii_alphanumeric())).ok_or_else(||bad("Invalid puzzle id"))?;
        let fen=p["fen"].as_str().ok_or_else(||bad("Missing position"))?;
        let line=p["solution"].as_array().filter(|a|(1..=128).contains(&a.len())).ok_or_else(||bad("Missing solution"))?;
        let mut game=game::Game::new("chess",fen)?;
        for m in line{
            game.act(game.turn(),&Input{action:"move".into(),text:m.as_str().unwrap_or_default().into(),revision:Some(game.revision),..Default::default()})?;
        }
        Ok(Json(json!({"version":1,"lessons":[{"mode":"tactics","title":format!("Lichess · {id}"),"fen":fen,"line":line,"explanation":format!("https://lichess.org/training/{id}")}]})))
    }).await?
}

async fn library(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    on: crate::api::OnOpenDatabase,
    Json(input): Json<Input>,
) -> Reply {
    local(peer, &headers)?;
    let value = state
        .with_db(move |db| {
            let _guard = on.require(db)?;
            let invalid = || rbc_db::Refusal::Invalid("Invalid shared study".into());
            Ok(match input.action.as_str() {
                "list" => json!(
                    db.studies()?
                        .iter()
                        .map(|s| json!({"id":s.id,"title":s.title}))
                        .collect::<Vec<_>>()
                ),
                "study" => json!(db.study_pgn(&input.text)?),
                "save" if !input.id.is_empty() => json!({"id":db.save_table_game(&input.id, input.revision.ok_or_else(invalid)?, &input.text)?}),
                "save" | "save_copy" => json!({"id":db.import_pgn(&input.text,None)?[0]}),
                "copy" => {
                    let mut study = rbc_db::NewStudy::from_pgn(&input.text, None)?;
                    let notes = input
                        .snapshot
                        .as_array()
                        .filter(|v| v.len() <= 128)
                        .ok_or_else(invalid)?;
                    for n in notes {
                        let note = n.as_str().filter(|n| n.len() <= 1100).ok_or_else(invalid)?;
                        study.description_md.push_str("\n\n");
                        study.description_md.push_str(note);
                    }
                    let saved = db.import_study(&study)?;
                    json!({"id":saved.id,"chapters":study.chapters.len()})
                }
                _ => anyhow::bail!(invalid()),
            })
        })
        .await?;
    Ok(Json(value))
}
