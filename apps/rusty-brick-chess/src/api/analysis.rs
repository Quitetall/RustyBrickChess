pub mod backlog;
use super::*;
use knightlm_engine::SearchLimit;
use rbc_wire::{
    AnalyzeBody, AnalyzeReply, CloudQuery, EngineAnalysis, EngineLine, Engines, GameOver,
    OpeningQuery, ReportQuery,
};
use scheduler::{Kind, Scheduler};
use std::sync::atomic::Ordering;

/// What the engines say about a position.
pub async fn analyze(
    headers: axum::http::HeaderMap,
    State(state): State<AppState>,
    Json(body): Json<AnalyzeBody>,
) -> Result<Json<AnalyzeReply>, ApiError> {
    let settings = effective(&state).await?;
    let variant = rbc_db::normalize_variant(body.variant.as_deref());
    if variant_uci(&variant).is_some()
        && matches!(&body.engines,Engines::Named(id) if id.starts_with("profile:"))
    {
        return Err(ApiError::BadRequest(
            "Use the configured variant engine".into(),
        ));
    }
    let position = matches!(variant.as_str(), "standard" | "chess960")
        .then(|| knightlm_core::state::parse_chess(&body.fen).ok())
        .flatten()
        .map(|(pos, _)| pos);
    let game_over = position.as_ref().and_then(game_over);
    if position.is_some_and(|pos| pos.legal_moves().is_empty()) {
        return Ok(Json(AnalyzeReply {
            game_over,
            engines: Vec::new(),
        }));
    }
    let named = match &body.engines {
        Engines::Named(name) => Some(configured(&settings, name)?),
        _ => None,
    };
    let entries: Vec<Option<&EngineEntry>> = match &body.engines {
        Engines::Named(_) => vec![named.as_ref().map(|(entry, _)| entry)],
        // A variant has one engine that plays it; chess has every configured one.
        Engines::All if variant_uci(&variant).is_none() => settings
            .engines
            .iter()
            .take(ENGINE_SLOTS)
            .map(Some)
            .collect(),
        Engines::All | Engines::Default => vec![None],
    };
    if entries.is_empty() {
        return Err(ApiError::Unavailable(crate::engine_locate::NO_ENGINE));
    }
    let engines: Vec<Chosen> = entries
        .into_iter()
        .map(|entry| choose(&settings, &body.fen, &variant, entry))
        .collect::<Result<_, _>>()?;
    let depth = depth(
        &settings,
        body.depth
            .or_else(|| named.as_ref().map(|(_, d)| d.unwrap_or(settings.depth))),
    );
    let lines = body
        .lines
        .or_else(|| named.as_ref()?.0.options.get("MultiPV")?.parse().ok())
        .unwrap_or(1)
        .clamp(1, MAX_LINES);
    let kind = if engines.len() > 1 {
        Kind::Compare
    } else if headers.get("x-rbc-engine").is_some_and(|h| h == "play") {
        Kind::Play
    } else {
        Kind::Analysis
    };
    let limit = match headers.get("x-rbc-limit") {
        None => SearchLimit::Depth(depth),
        Some(value) => {
            let parsed = value
                .to_str()
                .ok()
                .and_then(|v| v.split_once('='))
                .and_then(|(unit, n)| Some((unit, n.parse::<u32>().ok()?)));
            match parsed {
                Some(("ms", n @ 50..=30000)) => SearchLimit::MoveTime(n),
                Some(("nodes", n @ 1..=100_000_000)) => SearchLimit::Nodes(n),
                _ => return Err(ApiError::BadRequest("Invalid search limit".into())),
            }
        }
    };
    let input = backlog::Input {
        fen: body.fen,
        variant,
        limit,
        lines,
    };
    let engines = answers(
        kind,
        state,
        engines,
        input,
        headers.get("x-rbc-cache").is_some_and(|v| v == "refresh"),
    )
    .await?;
    Ok(Json(AnalyzeReply { game_over, engines }))
}

/// The deepest search an engine is asked for, and the most lines.
const MAX_DEPTH: u32 = 30;
const MAX_LINES: u32 = 8;
/// Seconds an engine gets to start, and then to finish one search.
const SEARCH_TIMEOUT_S: u64 = 60;

/// The depth to search: the one asked for, else the saved one.
fn depth(settings: &Settings, asked: Option<u32>) -> u32 {
    asked
        .or_else(|| {
            settings
                .engines
                .iter()
                .find(|e| Some(&e.path) == settings.engine_path.as_ref())?
                .active()
                .map(|p| p.depth)
        })
        .unwrap_or(settings.depth)
        .clamp(1, MAX_DEPTH)
}

/// An engine chosen to answer, and the options it starts with.
struct Chosen {
    name: String,
    path: String,
    options: knightlm_engine::EngineOptions,
}

/// The engine that answers about `fen`: `entry`, else the variant engine for a
/// variant and the default engine for chess. `variant` is normalized.
fn choose(
    settings: &Settings,
    fen: &str,
    variant: &str,
    entry: Option<&EngineEntry>,
) -> Result<Chosen, ApiError> {
    let (path, options) = engine_for(settings, fen, variant, entry)?;
    let name = match entry {
        Some(entry) => entry.name.clone(),
        None if variant_uci(variant).is_some() => "Variant engine".into(),
        None => settings
            .engines
            .iter()
            .find(|e| e.path == path)
            .map_or("Engine", |e| e.name.as_str())
            .into(),
    };
    Ok(Chosen {
        name,
        path,
        options,
    })
}

/// `lines` lines from `engine` at `depth`, in an engine slot.
async fn search(
    scheduler: &Scheduler,
    kind: Kind,
    engine: &Chosen,
    fen: String,
    limit: SearchLimit,
    lines: u32,
) -> anyhow::Result<Vec<knightlm_engine::Analysis>> {
    let path = engine.path.clone();
    scheduler
        .run(kind, engine.options.clone(), move |options, cancel| {
            knightlm_engine::Engine::spawn_cancellable(&path, SEARCH_TIMEOUT_S, options, cancel)?
                .analyse_limited(&fen, limit, lines)
        })
        .await
}

/// Each engine's lines, in the order given. The searches take their slots
/// in turn and run at once as slots allow; an engine that fails costs only its
/// own entry.
async fn answers(
    kind: Kind,
    state: AppState,
    engines: Vec<Chosen>,
    input: backlog::Input,
    refresh: bool,
) -> Result<Vec<EngineAnalysis>, ApiError> {
    let mut searches = tokio::task::JoinSet::new();
    for (index, engine) in engines.into_iter().enumerate() {
        let scheduler = state.scheduler.clone();
        let store = state.backlog.clone();
        let input = input.clone();
        searches.spawn(async move {
            let (lines, error) = match store
                .resolve(&scheduler, kind, &engine, &input, refresh)
                .await
            {
                Ok(lines) => (lines, None),
                Err(error) => {
                    // The reply carries the outermost message; the log keeps the causes.
                    eprintln!("rbc: engine {}: {error:#}", engine.path);
                    (Vec::new(), Some(error.to_string()))
                }
            };
            let answer = EngineAnalysis {
                name: engine.name,
                path: engine.path,
                lines,
                error,
            };
            (index, answer)
        });
    }
    let mut answers = Vec::with_capacity(searches.len());
    while let Some(answer) = searches.join_next().await {
        answers.push(answer?);
    }
    answers.sort_by_key(|(index, _)| *index);
    Ok(answers.into_iter().map(|(_, answer)| answer).collect())
}

/// Why the game is over in `pos`, if it is.
fn game_over(pos: &Chess) -> Option<GameOver> {
    if pos.is_checkmate() {
        Some(GameOver::Checkmate)
    } else if pos.is_stalemate() {
        Some(GameOver::Stalemate)
    } else if pos.is_insufficient_material() {
        Some(GameOver::InsufficientMaterial)
    } else if pos.legal_moves().is_empty() {
        Some(GameOver::NoLegalMoves)
    } else {
        None
    }
}

/// An engine's line as the reply carries it. Every field is named, so a field
/// the engine gains does not compile until it is sent or left out on purpose.
fn wire_line(line: knightlm_engine::Analysis) -> EngineLine {
    let knightlm_engine::Analysis {
        engine,
        version,
        depth,
        best_move,
        score_cp,
        mate,
        pv,
        nodes,
        nps,
        multipv,
    } = line;
    EngineLine {
        source: None,
        engine,
        version,
        depth,
        best_move,
        score_cp,
        mate,
        pv,
        nodes,
        nps,
        multipv,
    }
}

/// Replay a stored game, evaluate every position with Stockfish, and classify
/// the moves with Lichess labels + clean-room Expected Points V2. A review kept
/// at the same depth is answered as it is: editing the moves deletes it.
pub async fn game_report(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<ReportQuery>,
) -> Result<Json<ReportResponse>, ApiError> {
    let game = state
        .with_db(move |db| db.get(id))
        .await?
        .ok_or(ApiError::NotFound)?;
    let settings = effective(&state).await?;
    let variant = rbc_db::normalize_variant(game.variant.as_deref());
    let depth = q.depth.unwrap_or(settings.depth).clamp(1, 20);
    let plies = game.moves.split_whitespace().count();
    let stored = state
        .with_db(move |db| db.stored_review(id, depth, plies))
        .await?
        .and_then(|json| serde_json::from_str::<brick_chess_analysis::GameReport>(&json).ok())
        .filter(|report| {
            report
                .moves
                .iter()
                .map(|played| played.san.as_str())
                .eq(game.moves.split_whitespace())
        });
    if let Some(report) = stored {
        return Ok(Json(ReportResponse { report }));
    }
    let (path, options) = engine_for(&settings, &game.fen, &variant, None)?;
    let (start, moves) = (game.fen.clone(), game.moves.clone());
    let (report, eval_rows) = state
        .scheduler
        .run(Kind::Review, options, move |options, left| {
            let variant_type = knightlm_core::state::variant_for_name(&variant);
            let mode = if variant_type == shakmaty::variant::Variant::Chess {
                if variant == "chess960" {
                    shakmaty::CastlingMode::Chess960
                } else {
                    shakmaty::CastlingMode::Standard
                }
            } else {
                shakmaty::CastlingMode::Standard
            };
            let (mut pos, mode) =
                knightlm_core::state::parse_variant_fen(&start, variant_type, mode)?;
            let white_first = pos.turn() == shakmaty::Color::White;
            let sans: Vec<String> = moves.split_whitespace().map(str::to_owned).collect();
            let mut ucis = Vec::new();
            let mut fens = vec![fen_of(&pos)];
            for san in &sans {
                let mv = SanPlus::from_ascii(san.as_bytes())?.san.to_move(&pos)?;
                ucis.push(UciMove::from_move(mv, mode).to_string());
                pos = pos.play(mv)?;
                fens.push(fen_of(&pos));
            }
            let mut engine =
                knightlm_engine::Engine::spawn_cancellable(&path, 120, options, left.clone())?;
            let mut evals = Vec::with_capacity(fens.len());
            for f in &fens {
                anyhow::ensure!(!left.load(Ordering::Relaxed), "the review was left");
                let terminal = knightlm_core::state::parse_variant_fen(f, variant_type, mode)
                    .ok()
                    .filter(|(pos, _)| pos.legal_moves().is_empty())
                    .map(|(pos, _)| pos.is_checkmate());
                if let Some(mated) = terminal {
                    // No move for the engine to play: mated (the side to move has lost)
                    // or stalemated (a draw).
                    evals.push(knightlm_engine::Analysis {
                        engine: String::new(),
                        version: String::new(),
                        depth,
                        best_move: "-".into(),
                        score_cp: (!mated).then_some(0),
                        mate: mated.then_some(0),
                        pv: Vec::new(),
                        nodes: None,
                        nps: None,
                        multipv: None,
                    });
                } else {
                    evals.push(engine.analyse(f, depth)?);
                }
            }
            let eval_rows: Vec<(i64, Option<i32>, Option<i32>)> = evals
                .iter()
                .enumerate()
                .map(|(i, a)| (i as i64, a.score_cp, a.mate))
                .collect();
            let mut inputs = Vec::with_capacity(sans.len());
            for i in 0..ucis.len() {
                inputs.push(MoveInput {
                    san: sans[i].clone(),
                    uci: ucis[i].clone(),
                    eval_before: to_eval(&evals[i]),
                    // The eval after the move is from the opponent's point of view. A
                    // mated opponent (mate 0) has lost: for the mover that is a won
                    // position, which negating mate 0 would not say.
                    eval_after: if evals[i + 1].mate == Some(0) {
                        Eval::Mate(1)
                    } else {
                        negate(to_eval(&evals[i + 1]))
                    },
                    best_move: Some(evals[i].best_move.clone()),
                });
            }
            Ok((
                brick_chess_analysis::analyze(
                    &inputs,
                    &AnalysisConfig {
                        white_first,
                        ..AnalysisConfig::default()
                    },
                ),
                eval_rows,
            ))
        })
        .await?;

    let report_json = serde_json::to_string(&report)?;
    let kept = state
        .with_db(move |db| db.save_report_if(&game, depth, &eval_rows, &report_json))
        .await?;
    if !kept {
        return Err(ApiError::Conflict(
            "The game changed while it was being reviewed, so the review was not kept. \
             Review it again."
                .into(),
        ));
    }
    Ok(Json(ReportResponse { report }))
}

/// Depth cap for a strength-limited opponent: a weakened engine gains
/// nothing from a deep search and should answer quickly.
const LIMITED_DEPTH: u32 = 14;

/// The `setoption` pairs that limit an engine to `elo`.
pub(crate) fn strength_options(elo: Option<u32>) -> Vec<(String, String)> {
    match elo {
        Some(elo) => vec![
            ("UCI_LimitStrength".into(), "true".into()),
            (
                "UCI_Elo".into(),
                elo.clamp(rbc_wire::ENGINE_ELO_MIN, rbc_wire::ENGINE_ELO_MAX)
                    .to_string(),
            ),
        ],
        None => Vec::new(),
    }
}

/// One move for an engine seat in a match: the named engine (or the default
/// one when `engine` is empty), limited to `elo` when given.
pub(crate) async fn engine_seat_move(
    kind: Kind,
    state: &AppState,
    fen: &str,
    engine: &str,
    elo: Option<u32>,
    limit: Option<SearchLimit>,
) -> Result<String, ApiError> {
    let settings = effective(state).await?;
    let entry = (!engine.trim().is_empty())
        .then(|| configured(&settings, engine))
        .transpose()?;
    let mut chosen = choose(&settings, fen, "standard", entry.as_ref().map(|(e, _)| e))?;
    // The seat's strength wins over any strength option the entry carries.
    if elo.is_some() {
        chosen.options.extra.retain(|(name, _)| {
            !matches!(
                name.as_str(),
                "UCI_LimitStrength" | "UCI_Elo" | "Skill Level"
            )
        });
        chosen.options.extra.extend(strength_options(elo));
    }
    let requested = entry.as_ref().map(|(_, d)| d.unwrap_or(settings.depth));
    let depth = depth(&settings, requested);
    let depth = if elo.is_some() {
        depth.min(LIMITED_DEPTH)
    } else {
        depth
    };
    let best = search(
        &state.scheduler,
        kind,
        &chosen,
        fen.to_owned(),
        limit.unwrap_or(SearchLimit::Depth(depth)),
        1,
    )
    .await?;
    Ok(best
        .into_iter()
        .next()
        .map(|line| line.best_move)
        .unwrap_or_default())
}

#[derive(Serialize)]
pub struct ReportResponse {
    pub report: brick_chess_analysis::GameReport,
}

/// The open tablebase, with the path it was opened from so a changed path
/// reopens rather than silently serving the old one.
type TablebaseSlot = Option<(String, Tablebase<Chess>)>;

static TABLEBASE: OnceLock<Mutex<TablebaseSlot>> = OnceLock::new();

pub async fn table_files(State(state): State<AppState>) -> Result<Json<Vec<String>>, ApiError> {
    let Some(path) = effective(&state).await?.syzygy_path else {
        return Ok(Json(vec![]));
    };
    let names = tokio::task::spawn_blocking(move || {
        let entries = std::fs::read_dir(&path)
            .map_err(|_| ApiError::Unavailable("the syzygy path could not be read"))?;
        let mut files: Vec<_> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let (material, ext) = name.split_once('.')?;
                (matches!(ext, "rtbw" | "rtbz")
                    && material.starts_with('K')
                    && material.contains("vK")
                    && material.len() <= 8
                    && material.chars().all(|c| "KQRBNPv".contains(c))
                    && e.file_type().ok()?.is_file())
                .then_some(name)
            })
            .take(4096)
            .collect();
        files.sort_unstable();
        Ok::<_, ApiError>(files)
    })
    .await??;
    Ok(Json(names))
}

pub async fn tablebase(
    State(state): State<AppState>,
    Query(q): Query<OpeningQuery>,
) -> Result<Json<TablebaseReply>, ApiError> {
    let path = effective(&state)
        .await?
        .syzygy_path
        .ok_or(ApiError::Unavailable("syzygy path is not set"))?;
    if rbc_db::normalize_variant(q.variant.as_deref()) != "standard" {
        return Err(ApiError::Unavailable(
            "tablebases are only supported for standard chess",
        ));
    }
    let pos: Chess = Fen::from_ascii(q.fen.trim().as_bytes())
        .ok()
        .and_then(|fen| fen.into_position(CastlingMode::Standard).ok())
        .ok_or_else(|| ApiError::BadRequest("That is not a valid FEN.".into()))?;
    let pieces = pos.board().occupied().count();
    if pieces > 7 {
        return Err(ApiError::BadRequest(
            "Tablebases cover positions of at most 7 pieces.".into(),
        ));
    }
    let out = tokio::task::spawn_blocking(move || -> Result<TablebaseReply, ApiError> {
        let mut guard = lock(TABLEBASE.get_or_init(|| Mutex::new(None)));
        if guard.as_ref().is_none_or(|(loaded, _)| loaded != &path) {
            let mut tb = Tablebase::new();
            tb.add_directory(&path)
                .map_err(|_| ApiError::Unavailable("the syzygy path could not be read"))?;
            *guard = Some((path.clone(), tb));
        }
        let tb = &guard.as_ref().expect("tablebase").1;
        let refused = |error: shakmaty_syzygy::SyzygyError| match error {
            shakmaty_syzygy::SyzygyError::MissingTable { .. } => {
                ApiError::Unavailable("no tablebase file on the syzygy path covers this position")
            }
            shakmaty_syzygy::SyzygyError::Castling => ApiError::BadRequest(
                "Tablebases do not cover positions where castling is still possible.".into(),
            ),
            other => ApiError::Internal(other.into()),
        };
        let wdl = match tb.probe_wdl_after_zeroing(&pos).map_err(refused)? {
            shakmaty_syzygy::Wdl::Win => "win",
            shakmaty_syzygy::Wdl::CursedWin => "cursed-win",
            shakmaty_syzygy::Wdl::Draw => "draw",
            shakmaty_syzygy::Wdl::BlessedLoss => "blessed-loss",
            shakmaty_syzygy::Wdl::Loss => "loss",
        };
        let best = tb
            .best_move(&pos)
            .map_err(refused)?
            .map(|(mv, _)| UciMove::from_move(mv, CastlingMode::Standard).to_string());
        let current_wdl = tb.probe_wdl(&pos).ok().map(|outcome| {
            use shakmaty_syzygy::AmbiguousWdl::*;
            match outcome {
                Win => "win",
                MaybeWin => "maybe-win",
                CursedWin => "cursed-win",
                Draw => "draw",
                BlessedLoss => "blessed-loss",
                MaybeLoss => "maybe-loss",
                Loss => "loss",
            }
            .to_owned()
        });
        let (dtz, rounded) = match tb.probe_dtz(&pos).ok() {
            Some(shakmaty_syzygy::MaybeRounded::Rounded(d)) => (Some(d.0), true),
            Some(shakmaty_syzygy::MaybeRounded::Precise(d)) => (Some(d.0), false),
            None => (None, false),
        };
        Ok(TablebaseReply {
            current_wdl,
            dtz,
            rounded,
            wdl: wdl.to_owned(),
            best_move: best,
            pieces,
            path,
        })
    })
    .await??;
    Ok(Json(out))
}

/// Lichess cloud evaluation for a position (no key required).
pub async fn cloud_eval(Query(q): Query<CloudQuery>) -> Result<Json<serde_json::Value>, ApiError> {
    let url = format!(
        "https://lichess.org/api/cloud-eval?fen={}&multiPv=1",
        crate::net::url_component(q.fen.trim())
    );
    let value = tokio::task::spawn_blocking(move || -> anyhow::Result<serde_json::Value> {
        let agent = crate::net::agent(crate::net::LOOKUP);
        match agent.get(&url).call() {
            Ok(mut response) => Ok(response.body_mut().read_json::<serde_json::Value>()?),
            Err(ureq::Error::StatusCode(404)) => Ok(serde_json::json!({ "available": false })),
            Err(error) => Err(error.into()),
        }
    })
    .await??;
    Ok(Json(value))
}

pub async fn test_engine(
    State(state): State<AppState>,
    Json(body): Json<rbc_wire::EngineTest>,
) -> Json<rbc_wire::EngineInfo> {
    let info = state
        .scheduler
        .run(Kind::Probe, Default::default(), move |_, cancel| {
            Ok(crate::console::probe(&body.path, cancel))
        })
        .await
        .unwrap_or_else(|e| rbc_wire::EngineInfo {
            ok: false,
            name: String::new(),
            author: String::new(),
            options: Vec::new(),
            error: Some(e.to_string()),
        });
    Json(info)
}

pub async fn console_start(
    State(state): State<AppState>,
    Json(body): Json<rbc_wire::ConsoleStart>,
) -> Result<Json<rbc_wire::ConsoleStarted>, ApiError> {
    let settings = effective(&state).await?;
    let path = body
        .path
        .filter(|p| !p.trim().is_empty())
        .or_else(|| settings.engines.first().map(|e| e.path.clone()))
        .ok_or(ApiError::Unavailable("no engine is configured"))?;
    let (path, mut options) = if path.starts_with("profile:") {
        let (entry, _) = configured(&settings, &path)?;
        let mut options = knightlm_engine::EngineOptions::default();
        apply_entry_options(&mut options, Some(&entry));
        (entry.path, options)
    } else {
        (path, Default::default())
    };
    let slot = state.console.clone();
    let _ = console_stop(State(state.clone())).await?;
    let lease = state
        .scheduler
        .admit(Kind::Console, &mut options)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    let commands = options.commands();
    let name = tokio::task::spawn_blocking(move || -> anyhow::Result<String> {
        let mut guard = lock(&slot);
        anyhow::ensure!(!lease.cancel.load(Ordering::Relaxed), "Console cancelled");
        let mut console = crate::console::Console::spawn(&path, lease.cancel.clone())?;
        for command in commands {
            console.send(&command)?;
        }
        let name = console.name.clone();
        *guard = Some((console, lease));
        Ok(name)
    })
    .await??;
    Ok(Json(rbc_wire::ConsoleStarted {
        running: true,
        name: if name.is_empty() {
            "engine".to_string()
        } else {
            name
        },
    }))
}

pub async fn console_command(
    State(state): State<AppState>,
    Json(body): Json<rbc_wire::ConsoleCommand>,
) -> Result<Json<rbc_wire::ConsoleOutput>, ApiError> {
    let slot = state.console.clone();
    let output = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<String>> {
        let mut guard = lock(&slot);
        let (console, lease) = guard
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("engine console is not running"))?;
        lease.reserve_command(&body.command)?;
        console.command(&body.command, body.wait_ms.unwrap_or(500))
    })
    .await??;
    Ok(Json(rbc_wire::ConsoleOutput { output }))
}

pub async fn console_stop(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let slot = state.console.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = lock(&slot);
        if let Some((console, _lease)) = guard.take() {
            console.stop();
        }
    })
    .await?;
    Ok(Json(serde_json::json!({ "running": false })))
}

#[cfg(test)]
mod report_tests {
    use super::*;

    /// The Review page reads a report as rbc-wire's `ReportReply`, so a field
    /// renamed in brick-chess-analysis fails here rather than as a blank review.
    #[test]
    fn a_report_reads_as_the_review_page_reads_it() {
        let played = |san: &str, uci: &str, before: i32, after: i32| MoveInput {
            san: san.into(),
            uci: uci.into(),
            eval_before: Eval::Cp(before),
            eval_after: Eval::Cp(after),
            best_move: Some("e2e4".into()),
        };
        let report = brick_chess_analysis::analyze(
            &[played("e4", "e2e4", 30, 30), played("f6", "f7f6", 30, -250)],
            &AnalysisConfig::default(),
        );
        let sent = serde_json::to_value(ReportResponse { report }).unwrap();
        let read: rbc_wire::ReportReply = serde_json::from_value(sent).unwrap();
        let labels: Vec<_> = read.report.moves.iter().map(|m| m.lichess).collect();
        assert_eq!(labels[0], rbc_wire::MoveLabel::Best);
        assert!(labels[1].is_error(), "{labels:?}");
        assert_eq!(read.report.moves[1].uci, "f7f6");
        assert_eq!(read.report.white_counts.best, 1);
        assert_ne!(read.report.black_counts, rbc_wire::LabelCounts::default());
    }
}
