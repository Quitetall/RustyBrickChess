//! Every signal the app shares, created once in `AppState::new()`, grouped by
//! the part of the app that owns it.
//!
//! Signals are `Copy`, so each area and the whole state are too: pass `AppState`
//! by value to a view or a handler, which names the areas it uses
//! (`let ShellState { status, .. } = ctx.shell;`). A new piece of shared state
//! is one field and one initialiser in its area.

use leptos::prelude::*;

use crate::api;
use crate::api::*;
use crate::board::Keybinds;
use crate::model::*;
use brick_chess::Shape;

#[derive(Clone, Copy)]
pub struct AppState {
    pub nav: super::layouts::Navigation,
    pub training: super::train::Training,
    pub shell: ShellState,
    pub settings: SettingsState,
    pub analysis: AnalysisState,
    pub editor: EditorState,
    pub clock: ClockState,
    pub dock: DockState,
    pub library: LibraryState,
    pub accounts: AccountsState,
    pub practice: PracticeState,
    pub puzzles: PuzzlesState,
    pub openings: OpeningState,
    pub assistant: AssistantState,
}

impl AppState {
    pub fn show_coach(self) -> bool {
        self.assistant
            .visible
            .get()
            .unwrap_or_else(|| self.settings.chat_model_configured())
    }

    pub fn new() -> Self {
        let shell = ShellState::new();
        Self {
            nav: super::layouts::Navigation::new(),
            training: super::train::Training::new(),
            shell,
            settings: SettingsState::new(crate::look::current()),
            analysis: AnalysisState::new(shell),
            editor: EditorState::new(),
            clock: ClockState::new(),
            dock: DockState::new(),
            library: LibraryState::new(),
            accounts: AccountsState::new(),
            practice: PracticeState::new(),
            puzzles: PuzzlesState::new(),
            openings: OpeningState::new(),
            assistant: AssistantState::new(),
        }
    }
}

/// The window around the pages: the tab strip and its workspaces, the command
/// bar, the status line, notices, the board strip and the saved session.
#[derive(Clone, Copy)]
pub struct ShellState {
    pub tab: RwSignal<Tab>,
    /// The match the Play page shows: You opens one there.
    pub play_match_id: RwSignal<Option<String>>,
    /// One-shot entry into Custom, even when Play has a match to resume.
    pub custom_setup: RwSignal<bool>,
    pub ask_on_open: RwSignal<bool>,
    pub bookmark_revision: RwSignal<u32>,
    pub comparison: RwSignal<Vec<crate::handoff::Document>>,
    pub play_origin: RwSignal<Option<crate::handoff::Document>>,
    pub explorer_origin: RwSignal<Option<crate::handoff::Document>>,
    /// Shared Study retains the destination from which it was opened.
    pub study_hub: RwSignal<Tab>,
    pub opening_hub: RwSignal<Tab>,
    /// The study the Study page shows: You opens one there.
    pub study_id: RwSignal<Option<String>>,
    pub workspaces: RwSignal<Vec<Workspace>>,
    /// The command bar (`/`, Ctrl+K) is open.
    pub palette_open: RwSignal<bool>,
    /// The keyboard shortcut sheet (`?`) is open.
    pub keys_open: RwSignal<bool>,
    /// The tab whose context menu is open, and where (client x, y).
    pub tab_menu: RwSignal<Option<(u32, i32, i32)>>,
    /// The tab waiting on the unsaved-moves prompt.
    pub confirm_close: RwSignal<Option<u32>>,
    /// The tab being dragged in the strip.
    pub drag_ws: RwSignal<Option<u32>>,
    pub active_ws: RwSignal<u32>,
    pub ws_seq: RwSignal<u32>,
    pub renaming_ws: RwSignal<Option<u32>>,
    pub rename_text: RwSignal<String>,
    pub session_restored: RwSignal<bool>,
    pub status: RwSignal<String>,
    /// The last board error, shown in the strip.
    pub boards_msg: RwSignal<String>,
    /// Whether a board request is in flight.
    pub boards_busy: RwSignal<bool>,
    /// The workspace key a board would be moved to.
    pub board_move_target: RwSignal<String>,
    /// Closed server workspaces that hold boards, as the board tree lists them.
    pub closed_workspaces: RwSignal<Vec<rbc_wire::Workspace>>,
    /// How many older sessions were set aside, while the notice is shown.
    pub reset_notice: RwSignal<Option<i64>>,
    /// The server copy of the session: only the newest change is sent.
    pub session_save: crate::latest::Latest,
}

impl ShellState {
    fn new() -> Self {
        Self {
            tab: RwSignal::new(Tab::Home),
            play_match_id: RwSignal::new(None::<String>),
            custom_setup: RwSignal::new(false),
            ask_on_open: RwSignal::new(false),
            bookmark_revision: RwSignal::new(0),
            comparison: RwSignal::new(Vec::new()),
            play_origin: RwSignal::new(None),
            explorer_origin: RwSignal::new(None),
            opening_hub: RwSignal::new(
                if crate::store::get(crate::store::OPENING_HUB).as_deref() == Some("workbench") {
                    Tab::Workbench
                } else {
                    Tab::Train
                },
            ),
            study_hub: RwSignal::new(
                if crate::store::get(crate::store::STUDY_HUB).as_deref() == Some("workbench") {
                    Tab::Workbench
                } else {
                    Tab::Train
                },
            ),
            study_id: RwSignal::new(None),
            palette_open: RwSignal::new(false),
            keys_open: RwSignal::new(false),
            tab_menu: RwSignal::new(None),
            confirm_close: RwSignal::new(None),
            drag_ws: RwSignal::new(None),
            workspaces: RwSignal::new(Vec::<Workspace>::new()),
            active_ws: RwSignal::new(0u32),
            ws_seq: RwSignal::new(1u32),
            renaming_ws: RwSignal::new(None::<u32>),
            rename_text: RwSignal::new(String::new()),
            session_restored: RwSignal::new(false),
            status: RwSignal::new(String::new()),
            boards_msg: RwSignal::new(String::new()),
            boards_busy: RwSignal::new(false),
            board_move_target: RwSignal::new(String::new()),
            closed_workspaces: RwSignal::new(Vec::new()),
            reset_notice: RwSignal::new(None),
            session_save: crate::latest::Latest::new(),
        }
    }
}

mod preferences;
pub use preferences::SettingsState;
/// The Analysis board: the open game or line, its move tree, annotations and
/// tags, what the engine says about it, and a game against the engine.
#[derive(Clone, Copy)]
pub struct AnalysisState {
    pub selected_pgn: RwSignal<String>,
    pub game_detail: RwSignal<Option<Game>>,
    pub flipped: RwSignal<bool>,
    pub tree_current: RwSignal<String>,
    pub ann_ply: RwSignal<i64>,
    pub evals: RwSignal<Vec<EvalRow>>,
    pub eval_hover: RwSignal<Option<usize>>,
    pub shapes: RwSignal<Vec<Shape>>,
    pub cloud: RwSignal<Option<CloudEval>>,
    pub annotating: RwSignal<bool>,
    pub show_tags: RwSignal<bool>,
    pub tag_event: RwSignal<String>,
    pub tag_site: RwSignal<String>,
    pub tag_date: RwSignal<String>,
    pub tag_round: RwSignal<String>,
    pub tag_white: RwSignal<String>,
    pub tag_black: RwSignal<String>,
    pub tag_result: RwSignal<String>,
    pub tag_white_elo: RwSignal<String>,
    pub tag_black_elo: RwSignal<String>,
    pub tag_time_control: RwSignal<String>,
    pub vs_engine: RwSignal<bool>,
    pub play_as: RwSignal<String>,
    pub play_uci: RwSignal<Option<String>>,
    pub thinking: RwSignal<bool>,
    pub load_fen_sig: RwSignal<Option<(String, String)>>,
    pub tb_result: RwSignal<Option<TablebaseReply>>,
    pub tb_status: RwSignal<String>,
    pub variant_only: RwSignal<bool>,
    pub board_variant: RwSignal<String>,
    pub engine_results: RwSignal<Vec<EngineAnalysis>>,
    pub analysis_rep: RwSignal<i64>,
    /// The game whose moves the Edit moves box holds; the box shows only
    /// while that game is selected.
    pub edit_moves_for: RwSignal<Option<i64>>,
    pub moves_text: RwSignal<String>,
    pub fen: RwSignal<String>,
    pub analysis: RwSignal<Option<EngineLine>>,
    pub search: crate::latest::Search,
    pub search_origin: StoredValue<Option<(AnalysisPosition, String)>>,
    pub analyzing: RwSignal<bool>,
    pub selected_game_id: RwSignal<Option<i64>>,
    pub report: RwSignal<Option<GameReport>>,
    pub reporting: RwSignal<bool>,
    pub selected_moves: RwSignal<Vec<String>>,
    pub selected_title: RwSignal<String>,
    pub tree_ply: RwSignal<usize>,
    pub goto_sig: RwSignal<Option<usize>>,
    pub annotations: RwSignal<Vec<api::Annotation>>,
    pub ann_text: RwSignal<String>,
    pub ann_nag: RwSignal<i64>,
    pub lines: RwSignal<Vec<EngineLine>>,
    /// Loads of the open game's annotations, details and evals: only the
    /// newest game's answers are applied.
    pub game_load: crate::latest::Latest,
    /// The engine's reply move in a game against it: a newer position or a
    /// stopped game makes an older reply stale.
    pub reply_search: crate::latest::Search,
    pub engine_reply: crate::latest::Latest,
    /// The position the engine panes answer for: an answer for another one is
    /// stale.
    pub analysis_position: Memo<AnalysisPosition>,
    /// The workspaces that show the detailed analysis layout.
    pub tool_request: RwSignal<(u32, bool)>,
    pub detailed_workspaces: RwSignal<std::collections::BTreeSet<u32>>,
}

impl AnalysisState {
    /// `analysis_position` follows the board in front, which `shell` holds.
    fn new(shell: ShellState) -> Self {
        let ShellState {
            workspaces,
            active_ws,
            ..
        } = shell;
        let fen = RwSignal::new(String::new());
        let board_variant = RwSignal::new("standard".to_string());
        let tree_ply = RwSignal::new(0usize);
        let tree_current = RwSignal::new(String::new());
        let analysis_position = Memo::new(move |_| {
            let workspace = active_ws.get();
            AnalysisPosition {
                workspace,
                board: workspaces.with(|items| {
                    items
                        .iter()
                        .find(|item| item.key == workspace)
                        .and_then(Workspace::active_board_ref)
                        .map(|board| board.id.clone())
                }),
                fen: fen.get(),
                variant: board_variant.get(),
                ply: tree_ply.get(),
                node: tree_current.get(),
            }
        });
        Self {
            selected_pgn: RwSignal::new(String::new()),
            game_detail: RwSignal::new(None::<api::Game>),
            flipped: RwSignal::new(false),
            tree_current,
            ann_ply: RwSignal::new(0i64),
            evals: RwSignal::new(Vec::<api::EvalRow>::new()),
            eval_hover: RwSignal::new(None::<usize>),
            shapes: RwSignal::new(Vec::<brick_chess::Shape>::new()),
            cloud: RwSignal::new(None::<api::CloudEval>),
            annotating: RwSignal::new(false),
            show_tags: RwSignal::new(false),
            tag_event: RwSignal::new(String::new()),
            tag_site: RwSignal::new(String::new()),
            tag_date: RwSignal::new(String::new()),
            tag_round: RwSignal::new(String::new()),
            tag_white: RwSignal::new(String::new()),
            tag_black: RwSignal::new(String::new()),
            tag_result: RwSignal::new(String::new()),
            tag_white_elo: RwSignal::new(String::new()),
            tag_black_elo: RwSignal::new(String::new()),
            tag_time_control: RwSignal::new(String::new()),
            vs_engine: RwSignal::new(false),
            play_as: RwSignal::new("white".to_string()),
            play_uci: RwSignal::new(None::<String>),
            thinking: RwSignal::new(false),
            load_fen_sig: RwSignal::new(None::<(String, String)>),
            tb_result: RwSignal::new(None::<api::TablebaseReply>),
            tb_status: RwSignal::new(String::new()),
            variant_only: RwSignal::new(false),
            board_variant,
            engine_results: RwSignal::new(Vec::<api::EngineAnalysis>::new()),
            analysis_rep: RwSignal::new(0i64),
            edit_moves_for: RwSignal::new(None),
            moves_text: RwSignal::new(String::new()),
            fen,
            analysis: RwSignal::new(None::<api::EngineLine>),
            search: crate::latest::Search::new(),
            search_origin: StoredValue::new(None),
            analyzing: RwSignal::new(false),
            selected_game_id: RwSignal::new(None::<i64>),
            report: RwSignal::new(None::<api::GameReport>),
            reporting: RwSignal::new(false),
            selected_moves: RwSignal::new(Vec::<String>::new()),
            selected_title: RwSignal::new(String::new()),
            tree_ply,
            goto_sig: RwSignal::new(None::<usize>),
            annotations: RwSignal::new(Vec::<api::Annotation>::new()),
            ann_text: RwSignal::new(String::new()),
            ann_nag: RwSignal::new(0i64),
            lines: RwSignal::new(Vec::<api::EngineLine>::new()),
            game_load: crate::latest::Latest::new(),
            reply_search: crate::latest::Search::new(),
            engine_reply: crate::latest::Latest::new(),
            analysis_position,
            tool_request: RwSignal::new((0, false)),
            detailed_workspaces: RwSignal::new(std::collections::BTreeSet::new()),
        }
    }
}

/// The Analysis board's position editor.
#[derive(Clone, Copy)]
pub struct EditorState {
    pub editor_open: RwSignal<bool>,
    pub editor_pieces: RwSignal<[Option<char>; 64]>,
    pub editor_palette: RwSignal<Option<char>>,
    pub editor_turn: RwSignal<String>,
    pub editor_castling: RwSignal<String>,
    pub editor_ep: RwSignal<String>,
    pub editor_variant: RwSignal<String>,
}

impl EditorState {
    fn new() -> Self {
        Self {
            editor_open: RwSignal::new(false),
            editor_pieces: RwSignal::new([None::<char>; 64]),
            editor_palette: RwSignal::new(Some('P')),
            editor_turn: RwSignal::new("w".to_string()),
            editor_castling: RwSignal::new("KQkq".to_string()),
            editor_ep: RwSignal::new("-".to_string()),
            editor_variant: RwSignal::new("standard".to_string()),
        }
    }
}

/// The game clock on the Analysis board, and whether the moves played against
/// it are stored in the open game.
#[derive(Clone, Copy)]
pub struct ClockState {
    pub clock: RwSignal<Option<(i64, i64)>>,
    pub clock_inc: RwSignal<i64>,
    pub clock_epoch: RwSignal<u32>,
    pub clock_game: RwSignal<Option<i64>>,
    pub clock_active: RwSignal<bool>,
    pub clock_base_input: RwSignal<u32>,
    pub clock_inc_input: RwSignal<u32>,
    pub record_moves: RwSignal<bool>,
}

impl ClockState {
    fn new() -> Self {
        Self {
            clock: RwSignal::new(None::<(i64, i64)>),
            clock_inc: RwSignal::new(0i64),
            clock_epoch: RwSignal::new(0u32),
            clock_game: RwSignal::new(None::<i64>),
            clock_active: RwSignal::new(false),
            clock_base_input: RwSignal::new(180u32),
            clock_inc_input: RwSignal::new(0u32),
            record_moves: RwSignal::new(false),
        }
    }
}

/// The Analysis dock: the chat about the position and the engine console.
#[derive(Clone, Copy)]
pub struct DockState {
    pub chat_text: RwSignal<String>,
    /// What the dock shows; `None` while it is closed.
    pub dock: RwSignal<Option<Dock>>,
    pub chat_messages: RwSignal<Vec<(String, String)>>,
    pub chat_tools: RwSignal<Vec<String>>,
    pub ai_shapes: RwSignal<Vec<Shape>>,
    pub console_running: RwSignal<bool>,
    pub console_name: RwSignal<String>,
    pub console_log: RwSignal<Vec<String>>,
    pub console_cmd: RwSignal<String>,
    pub console_path: RwSignal<String>,
    pub console_busy: RwSignal<bool>,
    /// The Analysis chat: only the reply to the newest message is shown.
    pub chat_reply: crate::latest::Latest,
}

impl DockState {
    fn new() -> Self {
        Self {
            chat_text: RwSignal::new(String::new()),
            dock: RwSignal::new(None::<Dock>),
            chat_messages: RwSignal::new(Vec::<(String, String)>::new()),
            chat_tools: RwSignal::new(Vec::<String>::new()),
            ai_shapes: RwSignal::new(Vec::<brick_chess::Shape>::new()),
            console_running: RwSignal::new(false),
            console_name: RwSignal::new(String::new()),
            console_log: RwSignal::new(Vec::<String>::new()),
            console_cmd: RwSignal::new(String::new()),
            console_path: RwSignal::new(String::new()),
            console_busy: RwSignal::new(false),
            chat_reply: crate::latest::Latest::new(),
        }
    }
}

mod library;
pub use library::{AccountsState, LibraryState};
mod training;
pub use training::{OpeningState, PracticeState, PuzzlesState};
/// The Assistant's conversation, the board it writes to, which the board
/// strip marks, and the writes waiting for a person.
#[derive(Clone, Copy)]
pub struct AssistantState {
    pub visible: RwSignal<Option<bool>>,
    pub drawer: RwSignal<&'static str>,
    pub coach: super::assistant::Memory,
    /// The assistant composer draft, shared so another view can prefill it.
    pub assistant_draft: RwSignal<String>,
    /// The assistant session whose target the board strip marks.
    pub ai_session_id: RwSignal<Option<String>>,
    /// The board the assistant is writing to, when it is not the visible one.
    pub ai_target_board: RwSignal<Option<String>>,
    /// Bumped after the assistant or an approval writes a stored board, so
    /// whatever shows boards reads them again.
    pub boards_changed: RwSignal<u64>,
    /// Writes waiting for a person, from the Assistant and from MCP clients,
    /// oldest first. `len()` is the count a badge shows.
    pub pending_approvals: RwSignal<Vec<rbc_wire::ApprovalRequest>>,
    approvals_load: crate::latest::Latest,
}

/// How often the approval queue is read while the app is open. A request
/// expires after 15 minutes, so a person sees it long before then.
const APPROVALS_POLL_MS: u32 = 15_000;

impl AssistantState {
    fn new() -> Self {
        Self {
            visible: RwSignal::new(crate::store::get_json("rbc.coach.visible")),
            drawer: RwSignal::new(""),
            coach: super::assistant::Memory::new(),
            assistant_draft: RwSignal::new(String::new()),
            ai_session_id: RwSignal::new(read_active_ai_session()),
            ai_target_board: RwSignal::new(None::<String>),
            boards_changed: RwSignal::new(0),
            pending_approvals: RwSignal::new(Vec::new()),
            approvals_load: crate::latest::Latest::new(),
        }
    }

    /// Read the approval queue again. Only the newest read applies, and an
    /// unchanged queue is not set again, so an open list keeps its focus.
    pub async fn reload_approvals(self) -> Result<(), String> {
        let ticket = self.approvals_load.ticket();
        let list = crate::ai_api::list_approvals().await?;
        if ticket.current()
            && self
                .pending_approvals
                .with_untracked(|shown| *shown != list)
        {
            self.pending_approvals.set(list);
        }
        Ok(())
    }

    /// Keep the approval queue current for as long as the app is open: an MCP
    /// client's request arrives without anything on screen asking for it.
    pub fn watch_approvals(self) {
        crate::latest::spawn_detached(async move {
            loop {
                let _ = self.reload_approvals().await;
                gloo_timers::future::TimeoutFuture::new(APPROVALS_POLL_MS).await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::SettingsState;
    use crate::board::Keybinds;
    use leptos::prelude::*;
    use serde_json::json;

    #[test]
    fn the_settings_shown_are_the_settings_saved() {
        Owner::new().with(|| {
            let keybinds = Keybinds {
                previous: "j".into(),
                next: "k".into(),
                start: "g".into(),
                end: "G".into(),
                flip: "f".into(),
            };
            // A different value in every field, so one loaded into another's
            // signal comes back in the wrong place.
            let saved: crate::api::Settings = serde_json::from_value(json!({
                "engine_path": "/bin/sf", "model_url": "http://model", "depth": 21,
                "theme": "custom", "ui_look": "hall", "pieces": "alpha",
                "board_light": "#111111", "board_dark": "#222222", "show_coords": false,
                "language": "es", "threads": 3, "hash_mb": 64, "syzygy_path": "/tb",
                "variant_engine_path": "/bin/fsf", "animate_last_move": true,
                "sound_enabled": false, "sound_theme": "wood", "sound_volume": 40,
                "piece_animation_ms": 120, "puzzle_rating": 1720, "profile_name": "Ann",
                "profile_player": "ann",
                "keybinds": serde_json::to_string(&keybinds).expect("keybinds"),
                "engines": [{"name": "sf", "path": "/bin/sf", "options": {"Threads": "2"}}],
            }))
            .expect("the server's settings");
            let settings = SettingsState::new("deep".into());
            settings.load(saved.clone());
            assert!(settings.settings_loaded.get_untracked());
            let shown = settings.snapshot();
            assert_eq!(
                serde_json::to_value(&shown).expect("shown"),
                serde_json::to_value(&saved).expect("saved")
            );
            assert_eq!(shown.puzzle_rating, 1720);

            settings.profile_player.set("  ".into());
            assert_eq!(
                settings.snapshot().profile_player,
                None,
                "a blank box unsets"
            );
        });
    }
}
