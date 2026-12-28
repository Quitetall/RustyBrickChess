use super::*;
/// The saved settings, one signal each so a view redraws only for the setting
/// it shows, and the Settings page's working state.
#[derive(Clone, Copy)]
pub struct SettingsState {
    pub settings_engine: RwSignal<String>,
    pub settings_model: RwSignal<String>,
    pub settings_depth: RwSignal<u32>,
    pub settings_theme: RwSignal<String>,
    /// The app's look (`styles/tokens.css`); `crate::look` applies it to the page.
    pub ui_look: RwSignal<String>,
    pub settings_pieces: RwSignal<String>,
    pub settings_light: RwSignal<String>,
    pub settings_dark: RwSignal<String>,
    pub settings_coords: RwSignal<bool>,
    pub language: RwSignal<String>,
    pub settings_threads: RwSignal<u32>,
    pub settings_hash: RwSignal<u32>,
    pub settings_syzygy: RwSignal<String>,
    pub settings_variant_engine: RwSignal<String>,
    pub animate_last_move: RwSignal<bool>,
    pub sound_enabled: RwSignal<bool>,
    pub sound_theme: RwSignal<String>,
    pub sound_volume: RwSignal<u32>,
    pub piece_animation_ms: RwSignal<u32>,
    pub puzzle_rating: RwSignal<i32>,
    pub profile_name: RwSignal<String>,
    pub profile_player: RwSignal<String>,
    pub keybinds: RwSignal<Keybinds>,
    pub profile_draft: RwSignal<rbc_wire::EngineProfile>,
    pub analysis_profile: RwSignal<String>,
    pub spar_profile: RwSignal<String>,
    pub play_profile: RwSignal<String>,
    pub engines: RwSignal<Vec<EngineEntry>>,
    pub saved_preferences: RwSignal<Option<crate::views::settings::profiles::Preferences>>,
    pub settings_status: RwSignal<String>,
    pub pending_settings: RwSignal<Option<api::Settings>>,
    pub saving_settings: RwSignal<bool>,
    /// Settings came from the server. Until they do, the signals hold
    /// defaults, and saving them would overwrite the saved settings.
    pub settings_loaded: RwSignal<bool>,
    pub database_epoch: RwSignal<u64>,
    pub load_request: crate::latest::Latest,
    pub custom_sets: RwSignal<Vec<api::PieceSet>>,
    pub piece_set_name: RwSignal<String>,
    pub piece_set_msg: RwSignal<String>,
    pub piece_upload_busy: RwSignal<bool>,
    pub vision: RwSignal<Option<VisionStatus>>,
    pub vision_busy: RwSignal<bool>,
    pub vision_msg: RwSignal<String>,
    pub sound_msg: RwSignal<String>,
    pub new_engine_name: RwSignal<String>,
    pub new_engine_path: RwSignal<String>,
    pub engine_dialog: RwSignal<Option<usize>>,
    pub engine_test: RwSignal<Option<EngineInfo>>,
    pub engine_test_busy: RwSignal<bool>,
    /// The open engine dialog's test: an answer applies only while the dialog
    /// that asked is still open on that engine.
    pub engine_test_load: crate::latest::Latest,
}

impl SettingsState {
    /// `look` is the page's look until the saved one loads.
    pub(super) fn new(look: String) -> Self {
        Self {
            settings_engine: RwSignal::new(String::new()),
            settings_model: RwSignal::new(String::new()),
            settings_depth: RwSignal::new(15u32),
            settings_theme: RwSignal::new("look".to_string()),
            ui_look: RwSignal::new(look),
            settings_pieces: RwSignal::new("cburnett".to_string()),
            settings_light: RwSignal::new("#eeeed2".to_string()),
            settings_dark: RwSignal::new("#769656".to_string()),
            settings_coords: RwSignal::new(true),
            language: RwSignal::new("en".to_string()),
            settings_threads: RwSignal::new(0u32),
            settings_hash: RwSignal::new(0u32),
            settings_syzygy: RwSignal::new(String::new()),
            settings_variant_engine: RwSignal::new(String::new()),
            animate_last_move: RwSignal::new(false),
            sound_enabled: RwSignal::new(true),
            sound_theme: RwSignal::new("sfx".to_string()),
            sound_volume: RwSignal::new(70u32),
            piece_animation_ms: RwSignal::new(0u32),
            puzzle_rating: RwSignal::new(1500i32),
            profile_name: RwSignal::new("Player".to_string()),
            profile_player: RwSignal::new(String::new()),
            keybinds: RwSignal::new(Keybinds::default()),
            profile_draft: RwSignal::new(crate::views::profiles::draft(
                &EngineEntry::default(),
                15,
            )),
            analysis_profile: RwSignal::new(String::new()),
            spar_profile: RwSignal::new(String::new()),
            play_profile: RwSignal::new(String::new()),
            engines: RwSignal::new(Vec::<api::EngineEntry>::new()),
            saved_preferences: RwSignal::new(None),
            settings_status: RwSignal::new(String::new()),
            pending_settings: RwSignal::new(None::<api::Settings>),
            saving_settings: RwSignal::new(false),
            settings_loaded: RwSignal::new(false),
            database_epoch: RwSignal::new(0),
            load_request: crate::latest::Latest::new(),
            custom_sets: RwSignal::new(Vec::<api::PieceSet>::new()),
            piece_set_name: RwSignal::new(String::new()),
            piece_set_msg: RwSignal::new(String::new()),
            piece_upload_busy: RwSignal::new(false),
            vision: RwSignal::new(None::<api::VisionStatus>),
            vision_busy: RwSignal::new(false),
            vision_msg: RwSignal::new(String::new()),
            sound_msg: RwSignal::new(String::new()),
            new_engine_name: RwSignal::new(String::new()),
            new_engine_path: RwSignal::new(String::new()),
            engine_dialog: RwSignal::new(None::<usize>),
            engine_test: RwSignal::new(None::<api::EngineInfo>),
            engine_test_busy: RwSignal::new(false),
            engine_test_load: crate::latest::Latest::new(),
        }
    }

    /// Show the settings the server holds. Every field is named, so a setting
    /// added to `api::Settings` does not compile until it is shown here.
    pub fn load(self, saved: api::Settings) {
        self.saved_preferences.set(Some(
            crate::views::settings::profiles::Preferences::from_settings(&saved),
        ));
        let api::Settings {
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
            puzzle_rating,
            profile_name,
            profile_player,
            keybinds,
            engines,
        } = saved;
        self.settings_engine.set(engine_path.unwrap_or_default());
        self.settings_model.set(model_url.unwrap_or_default());
        self.settings_depth.set(depth);
        self.settings_theme.set(theme);
        self.ui_look.set(ui_look);
        self.settings_pieces.set(pieces);
        self.settings_light.set(board_light);
        self.settings_dark.set(board_dark);
        self.settings_coords.set(show_coords);
        self.language.set(language);
        self.settings_threads.set(threads);
        self.settings_hash.set(hash_mb);
        self.settings_syzygy.set(syzygy_path.unwrap_or_default());
        self.settings_variant_engine
            .set(variant_engine_path.unwrap_or_default());
        self.animate_last_move.set(animate_last_move);
        self.sound_enabled.set(sound_enabled);
        self.sound_theme.set(sound_theme);
        self.sound_volume.set(sound_volume);
        self.piece_animation_ms.set(piece_animation_ms);
        self.puzzle_rating.set(puzzle_rating);
        self.profile_name.set(profile_name);
        self.profile_player.set(profile_player.unwrap_or_default());
        if let Ok(binds) = serde_json::from_str::<Keybinds>(&keybinds) {
            self.keybinds.set(binds);
        }
        #[cfg(target_arch = "wasm32")]
        if !self.settings_loaded.get_untracked() {
            for (selected, key) in [
                (self.play_profile, "rbc.engine.play"),
                (self.analysis_profile, "rbc.engine.analysis"),
                (self.spar_profile, "rbc.engine.train"),
            ] {
                if let Some(value) = crate::store::get(key) {
                    selected.set(value);
                }
            }
        }
        for selected in [self.analysis_profile, self.spar_profile, self.play_profile] {
            if !engines
                .iter()
                .flat_map(|e| &e.profiles)
                .any(|p| p.key() == selected.get_untracked())
            {
                selected.set(String::new());
            }
        }
        self.engines.set(engines);
        self.settings_loaded.set(true);
    }

    /// The settings as shown, to save: an empty text box unsets its setting.
    pub fn snapshot(self) -> api::Settings {
        let text = |v: RwSignal<String>| {
            let v = v.get_untracked();
            (!v.trim().is_empty()).then_some(v)
        };
        api::Settings {
            engine_path: text(self.settings_engine),
            model_url: text(self.settings_model),
            depth: self.settings_depth.get_untracked(),
            theme: self.settings_theme.get_untracked(),
            ui_look: self.ui_look.get_untracked(),
            pieces: self.settings_pieces.get_untracked(),
            board_light: self.settings_light.get_untracked(),
            board_dark: self.settings_dark.get_untracked(),
            show_coords: self.settings_coords.get_untracked(),
            language: self.language.get_untracked(),
            threads: self.settings_threads.get_untracked(),
            hash_mb: self.settings_hash.get_untracked(),
            syzygy_path: text(self.settings_syzygy),
            variant_engine_path: text(self.settings_variant_engine),
            animate_last_move: self.animate_last_move.get_untracked(),
            sound_enabled: self.sound_enabled.get_untracked(),
            sound_theme: self.sound_theme.get_untracked(),
            sound_volume: self.sound_volume.get_untracked(),
            piece_animation_ms: self.piece_animation_ms.get_untracked(),
            puzzle_rating: self.puzzle_rating.get_untracked(),
            profile_name: self.profile_name.get_untracked(),
            profile_player: text(self.profile_player),
            keybinds: serde_json::to_string(&self.keybinds.get_untracked()).unwrap_or_default(),
            engines: self.engines.get_untracked(),
        }
    }

    /// Whether a chat model is set: the saved Model URL, else the MODEL_URL
    /// the server started with (/api/settings returns the one in effect). The
    /// Assistant and Review's Ask answer only through it, or through LAMU.
    pub fn chat_model_configured(&self) -> bool {
        !self.settings_model.get().trim().is_empty()
    }
}
