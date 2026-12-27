//! The app's settings: what `GET /api/settings` answers and `PUT` changes.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The looks the frontend ships (`styles/tokens.css`).
pub const UI_LOOKS: [&str; 4] = ["deep", "hall", "hall-dark", "informator"];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EngineEntry {
    pub name: String,
    pub path: String,
    /// UCI options applied when this engine is spawned (Hash, Threads,
    /// MultiPV, SyzygyPath, Skill Level, UCI_Elo, ...).
    #[serde(default)]
    pub options: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<EngineProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_profile: Option<String>,
}

/// Profiles own a snapshot of the UCI overrides. The executable belongs to
/// the parent registration, so relocating a binary preserves every profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineProfile {
    pub id: String,
    pub name: String,
    pub depth: u32,
    #[serde(default)]
    pub options: BTreeMap<String, String>,
}

impl EngineProfile {
    pub fn key(&self) -> String {
        format!("profile:{}", self.id)
    }
    pub fn valid(&self) -> bool {
        !self.id.is_empty()
            && self.id.len() <= 80
            && self
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            && !self.name.trim().is_empty()
            && self.name.len() <= 120
            && !self.name.contains(['\r', '\n'])
            && (1..=30).contains(&self.depth)
            && self.options.iter().all(|(name, value)| {
                if name.is_empty() || name.contains(['\r', '\n']) || value.contains(['\r', '\n']) {
                    return false;
                }
                let number =
                    |min, max| value.parse::<u32>().is_ok_and(|v| (min..=max).contains(&v));
                match name.as_str() {
                    "Hash" => number(1, 65536),
                    "Threads" => number(1, 256),
                    "MultiPV" => number(1, 8),
                    "Skill Level" => number(0, 20),
                    "UCI_Elo" => number(1, 10000),
                    "UCI_LimitStrength" => matches!(value.as_str(), "true" | "false"),
                    "SyzygyPath" => !value.trim().is_empty(),
                    _ => false,
                }
            })
    }
}

impl EngineEntry {
    pub fn active(&self) -> Option<&EngineProfile> {
        let id = self.active_profile.as_ref()?;
        self.profiles.iter().find(|p| &p.id == id)
    }
    /// A named request is resolved to an ephemeral engine. Never rewrite
    /// the registry or promote this override to the default.
    pub fn configured(&self, profile: &EngineProfile) -> Self {
        Self {
            name: format!("{} · {}", self.name, profile.name),
            path: self.path.clone(),
            options: profile.options.clone(),
            ..Default::default()
        }
    }
}

pub fn valid_registry(entries: &[EngineEntry]) -> bool {
    let mut ids = std::collections::HashSet::new();
    entries.iter().all(|e| {
        let mut names = std::collections::HashSet::new();
        (e.active_profile.is_none() || e.active().is_some())
            && e.profiles.iter().all(|p| {
                p.valid() && ids.insert(&p.id) && names.insert(p.name.trim().to_lowercase())
            })
    })
}

/// The settings in force, as `GET /api/settings` answers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub engine_path: Option<String>,
    pub model_url: Option<String>,
    pub depth: u32,
    pub theme: String,
    /// The app's look: deep (default), hall, hall-dark or informator.
    pub ui_look: String,
    pub pieces: String,
    pub board_light: String,
    pub board_dark: String,
    pub show_coords: bool,
    pub language: String,
    pub threads: u32,
    pub hash_mb: u32,
    pub syzygy_path: Option<String>,
    pub variant_engine_path: Option<String>,
    pub animate_last_move: bool,
    pub sound_enabled: bool,
    pub sound_theme: String,
    pub sound_volume: u32,
    pub piece_animation_ms: u32,
    /// Worked out from your puzzle attempts; no request sets it.
    pub puzzle_rating: i32,
    pub profile_name: String,
    pub profile_player: Option<String>,
    pub keybinds: String,
    pub engines: Vec<EngineEntry>,
}

/// A change to the settings (`PUT /api/settings`). An absent or null field
/// leaves its setting alone, and an empty string unsets an optional one.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SettingsInput {
    #[serde(default)]
    pub engine_path: Option<String>,
    #[serde(default)]
    pub model_url: Option<String>,
    #[serde(default)]
    pub depth: Option<u32>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub ui_look: Option<String>,
    #[serde(default)]
    pub pieces: Option<String>,
    #[serde(default)]
    pub board_light: Option<String>,
    #[serde(default)]
    pub board_dark: Option<String>,
    #[serde(default)]
    pub show_coords: Option<bool>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub threads: Option<u32>,
    #[serde(default)]
    pub hash_mb: Option<u32>,
    #[serde(default)]
    pub syzygy_path: Option<String>,
    #[serde(default)]
    pub variant_engine_path: Option<String>,
    #[serde(default)]
    pub animate_last_move: Option<bool>,
    #[serde(default)]
    pub sound_enabled: Option<bool>,
    #[serde(default)]
    pub sound_theme: Option<String>,
    #[serde(default)]
    pub sound_volume: Option<u32>,
    #[serde(default)]
    pub piece_animation_ms: Option<u32>,
    #[serde(default)]
    pub profile_name: Option<String>,
    #[serde(default)]
    pub profile_player: Option<String>,
    #[serde(default)]
    pub keybinds: Option<String>,
    #[serde(default)]
    pub engines: Option<Vec<EngineEntry>>,
}

impl From<Settings> for SettingsInput {
    /// The change that sets every setting to `settings`; an optional setting
    /// with no value is left alone.
    fn from(settings: Settings) -> Self {
        let Settings {
            engine_path,
            model_url,
            depth,
            theme,
            ui_look,
            pieces,
            board_light,
            board_dark,
            show_coords,
            language,
            threads,
            hash_mb,
            syzygy_path,
            variant_engine_path,
            animate_last_move,
            sound_enabled,
            sound_theme,
            sound_volume,
            piece_animation_ms,
            puzzle_rating: _,
            profile_name,
            profile_player,
            keybinds,
            engines,
        } = settings;
        Self {
            engine_path,
            model_url,
            depth: Some(depth),
            theme: Some(theme),
            ui_look: Some(ui_look),
            pieces: Some(pieces),
            board_light: Some(board_light),
            board_dark: Some(board_dark),
            show_coords: Some(show_coords),
            language: Some(language),
            threads: Some(threads),
            hash_mb: Some(hash_mb),
            syzygy_path,
            variant_engine_path,
            animate_last_move: Some(animate_last_move),
            sound_enabled: Some(sound_enabled),
            sound_theme: Some(sound_theme),
            sound_volume: Some(sound_volume),
            piece_animation_ms: Some(piece_animation_ms),
            profile_name: Some(profile_name),
            profile_player,
            keybinds: Some(keybinds),
            engines: Some(engines),
        }
    }
}

/// `PUT /api/session`: the open boards and tabs of one browser, as JSON text.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveSession {
    pub client: String,
    pub payload: String,
}

/// `GET /api/session`: which browser's session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionQuery {
    pub client: String,
}

/// `GET /api/session`: what that browser saved last, if anything.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredSession {
    pub payload: Option<String>,
}

/// `GET /api/session/notice`: whether this database was reset, and how many
/// old sessions the reset set aside.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionNotice {
    pub reset: bool,
    pub legacy_sessions: i64,
}

#[cfg(test)]
mod engine_tests {
    use super::*;
    #[test]
    fn legacy_and_named_profiles_have_independent_options() {
        let mut e: EngineEntry =
            serde_json::from_str(r#"{"name":"Old","path":"/bin/uci","options":{"Threads":"1"}}"#)
                .unwrap();
        assert!(e.active().is_none());
        let p = EngineProfile {
            id: "stable-1".into(),
            name: "Deep".into(),
            depth: 20,
            options: BTreeMap::from([("Threads".into(), "2".into())]),
        };
        e.active_profile = Some(p.id.clone());
        assert!(!valid_registry(&[e.clone()]));
        e.profiles.push(p.clone());
        assert!(valid_registry(&[e.clone()]));
        assert_eq!(e.configured(&p).options["Threads"], "2");
        assert_eq!(e.options["Threads"], "1");
        assert!(!valid_registry(&[e.clone(), e.clone()]));
        e.profiles[0].options.insert("Hash".into(), "0".into());
        assert!(!valid_registry(&[e]));
    }
}
