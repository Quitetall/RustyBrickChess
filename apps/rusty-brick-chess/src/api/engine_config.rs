use super::*;
pub(super) fn variant_uci(name: &str) -> Option<&'static str> {
    match name {
        "atomic" => Some("atomic"),
        "antichess" => Some("antichess"),
        "kingofthehill" => Some("kingofthehill"),
        "3check" => Some("3check"),
        "crazyhouse" => Some("crazyhouse"),
        "racingkings" => Some("racingkings"),
        "horde" => Some("horde"),
        _ => None,
    }
}

pub(super) fn apply_entry_options(
    options: &mut knightlm_engine::EngineOptions,
    entry: Option<&EngineEntry>,
) {
    if let Some(entry) = entry {
        let configured = entry.active().map_or(&entry.options, |p| &p.options);
        for (name, value) in configured {
            if value.trim().is_empty() {
                continue;
            }
            options.extra.push((name.clone(), value.clone()));
        }
    }
}

pub(super) fn engine_options(
    settings: &Settings,
    fen: &str,
    variant: &str,
) -> knightlm_engine::EngineOptions {
    let canonical = rbc_db::normalize_variant(Some(variant));
    let chess960 = canonical == "chess960"
        || knightlm_core::state::parse_chess(fen)
            .map(|(_, mode)| mode.is_chess960())
            .unwrap_or(false);
    knightlm_engine::EngineOptions {
        threads: (settings.threads > 0).then_some(settings.threads),
        hash_mb: (settings.hash_mb > 0).then_some(settings.hash_mb),
        syzygy_path: settings.syzygy_path.clone(),
        chess960,
        variant: variant_uci(&canonical).map(str::to_owned),
        extra: Vec::new(),
    }
}

/// Every position headed for an engine passes here first. A FEN is one short
/// line (the engine wrapper also refuses line breaks); a standard or Chess960
/// FEN must parse, and a finished game is said plainly instead of failing
/// inside the engine with "no best move".
pub(super) fn check_position(fen: &str, variant: &str) -> Result<(), ApiError> {
    if fen.trim().is_empty() || fen.len() > 256 || fen.chars().any(|c| c.is_control()) {
        return Err(ApiError::BadRequest("That is not a valid FEN.".into()));
    }
    if matches!(variant, "standard" | "chess960") {
        let Ok((pos, _)) = knightlm_core::state::parse_chess(fen) else {
            return Err(ApiError::BadRequest("That is not a valid FEN.".into()));
        };
        // Checkmate or stalemate: the engine has no move to give.
        if pos.legal_moves().is_empty() {
            let reason = if pos.is_checkmate() {
                "checkmate"
            } else {
                "stalemate"
            };
            return Err(ApiError::BadRequest(format!(
                "The game is over ({reason}): there is nothing to analyse."
            )));
        }
    }
    Ok(())
}

/// What a variant position gets when no variant engine is set.
pub(super) const NO_VARIANT_ENGINE: &str =
    "configure a variant-capable engine (e.g. Fairy-Stockfish)";

/// The engine and its options for a position: `entry` when the caller named
/// one, else the variant engine for a variant and the default engine for chess.
/// The position passes [`check_position`] first.
pub(crate) fn engine_for(
    settings: &Settings,
    fen: &str,
    variant: &str,
    entry: Option<&EngineEntry>,
) -> Result<(String, knightlm_engine::EngineOptions), ApiError> {
    let variant = rbc_db::normalize_variant(Some(variant));
    check_position(fen, &variant)?;
    let path = match entry {
        Some(entry) => entry.path.clone(),
        None if variant_uci(&variant).is_some() => settings
            .variant_engine_path
            .clone()
            .ok_or(ApiError::Unavailable(NO_VARIANT_ENGINE))?,
        None => settings
            .engine_path
            .clone()
            .ok_or(ApiError::Unavailable(crate::engine_locate::NO_ENGINE))?,
    };
    let mut options = engine_options(settings, fen, &variant);
    let entry = entry.or_else(|| settings.engines.iter().find(|e| e.path == path));
    apply_entry_options(&mut options, entry);
    Ok((path, options))
}

/// The configured engine called `name`, by its name or its path.
pub(crate) fn configured(
    settings: &Settings,
    name: &str,
) -> Result<(EngineEntry, Option<u32>), ApiError> {
    if let Some(id) = name.strip_prefix("profile:") {
        for entry in &settings.engines {
            if let Some(p) = entry.profiles.iter().find(|p| p.id == id && p.valid()) {
                return Ok((entry.configured(p), Some(p.depth)));
            }
        }
        return Err(ApiError::BadRequest("Unknown engine profile".into()));
    }
    let entry = settings
        .engines
        .iter()
        .find(|e| e.path == name)
        .or_else(|| settings.engines.iter().find(|e| e.name == name))
        .ok_or_else(|| ApiError::BadRequest(format!("unknown engine {name}")))?;
    Ok((entry.clone(), entry.active().map(|p| p.depth)))
}
