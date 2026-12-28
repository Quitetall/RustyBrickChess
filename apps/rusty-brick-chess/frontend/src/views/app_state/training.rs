use super::*;
/// Practice: guess the move, spar from a position, and engine matches.
#[derive(Clone, Copy)]
pub struct PracticeState {
    pub practice_mode: RwSignal<PracticeMode>,
    pub practice_game: RwSignal<Option<Game>>,
    pub practice_sans: RwSignal<Vec<String>>,
    pub practice_step: RwSignal<usize>,
    pub practice_hits: RwSignal<u32>,
    pub practice_misses: RwSignal<u32>,
    pub practice_feedback: RwSignal<String>,
    pub practice_pgn: RwSignal<String>,
    pub practice_goto: RwSignal<Option<usize>>,
    pub practice_pick: RwSignal<i64>,
    pub practice_query: RwSignal<String>,
    pub match_white: RwSignal<String>,
    pub match_black: RwSignal<String>,
    pub match_depth: RwSignal<u32>,
    pub match_position: RwSignal<String>,
    pub match_start_fen: RwSignal<String>,
    pub match_pgn: RwSignal<String>,
    pub match_play: RwSignal<Option<String>>,
    pub match_running: RwSignal<bool>,
    pub match_search: crate::latest::Search,
    pub match_epoch: RwSignal<u32>,
    pub match_status: RwSignal<String>,
    pub match_moves: RwSignal<Vec<String>>,
    pub match_result: RwSignal<String>,
    pub practice_games: RwSignal<Vec<Game>>,
    pub spar_pgn: RwSignal<String>,
    pub spar_fen: RwSignal<String>,
    pub spar_color: RwSignal<String>,
    pub spar_play: RwSignal<Option<String>>,
    pub spar_search: crate::latest::Search,
    pub spar_epoch: RwSignal<u32>,
    pub spar_player: RwSignal<String>,
    pub spar_finished: RwSignal<bool>,
    pub spar_thinking: RwSignal<bool>,
    pub spar_status: RwSignal<String>,
    /// The game Guess the move loads: only the one asked for last is shown.
    pub practice_load: crate::latest::Latest,
}

impl PracticeState {
    pub(super) fn new() -> Self {
        Self {
            practice_mode: RwSignal::new(PracticeMode::Guess),
            practice_game: RwSignal::new(None::<api::Game>),
            practice_sans: RwSignal::new(Vec::<String>::new()),
            practice_step: RwSignal::new(0usize),
            practice_hits: RwSignal::new(0u32),
            practice_misses: RwSignal::new(0u32),
            practice_feedback: RwSignal::new(String::new()),
            practice_pgn: RwSignal::new(String::new()),
            practice_goto: RwSignal::new(None::<usize>),
            practice_pick: RwSignal::new(0i64),
            practice_query: RwSignal::new(String::new()),
            match_white: RwSignal::new(String::new()),
            match_black: RwSignal::new(String::new()),
            match_depth: RwSignal::new(10u32),
            match_position: RwSignal::new(String::new()),
            match_start_fen: RwSignal::new(String::new()),
            match_pgn: RwSignal::new(String::new()),
            match_play: RwSignal::new(None::<String>),
            match_running: RwSignal::new(false),
            match_search: crate::latest::Search::new(),
            match_epoch: RwSignal::new(0u32),
            match_status: RwSignal::new(String::new()),
            match_moves: RwSignal::new(Vec::<String>::new()),
            match_result: RwSignal::new(String::new()),
            practice_games: RwSignal::new(Vec::<api::Game>::new()),
            spar_pgn: RwSignal::new(String::new()),
            spar_fen: RwSignal::new(String::new()),
            spar_color: RwSignal::new("white".to_string()),
            spar_play: RwSignal::new(None::<String>),
            spar_search: crate::latest::Search::new(),
            spar_epoch: RwSignal::new(0u32),
            spar_player: RwSignal::new("white".to_string()),
            spar_finished: RwSignal::new(false),
            spar_thinking: RwSignal::new(false),
            spar_status: RwSignal::new(String::new()),
            practice_load: crate::latest::Latest::new(),
        }
    }
}

/// The Puzzles page: the puzzle on the board, its themes and your attempts.
#[derive(Clone, Copy)]
pub struct PuzzlesState {
    pub puzzle_theme: RwSignal<String>,
    pub puzzle_themes: RwSignal<Vec<ThemeCount>>,
    pub puzzle_pgn: RwSignal<String>,
    pub puzzle_orientation: RwSignal<String>,
    pub puzzle_solution: RwSignal<Vec<String>>,
    pub puzzle_san: RwSignal<Vec<String>>,
    pub puzzle_step: RwSignal<usize>,
    pub puzzle_state: RwSignal<PuzzleState>,
    pub puzzle_recorded: RwSignal<bool>,
    pub puzzle_delta: RwSignal<Option<(i32, i32)>>,
    pub attempts: RwSignal<Vec<PuzzleAttempt>>,
    pub puzzle: RwSignal<Option<Puzzle>>,
    pub show_solution: RwSignal<bool>,
    pub puzzle_csv: RwSignal<String>,
}

impl PuzzlesState {
    pub(super) fn new() -> Self {
        Self {
            puzzle_theme: RwSignal::new(String::new()),
            puzzle_themes: RwSignal::new(Vec::<api::ThemeCount>::new()),
            puzzle_pgn: RwSignal::new(String::new()),
            puzzle_orientation: RwSignal::new("white".to_string()),
            puzzle_solution: RwSignal::new(Vec::<String>::new()),
            puzzle_san: RwSignal::new(Vec::<String>::new()),
            puzzle_step: RwSignal::new(0usize),
            puzzle_state: RwSignal::new(PuzzleState::Waiting),
            puzzle_recorded: RwSignal::new(false),
            puzzle_delta: RwSignal::new(None::<(i32, i32)>),
            attempts: RwSignal::new(Vec::<api::PuzzleAttempt>::new()),
            puzzle: RwSignal::new(None::<api::Puzzle>),
            show_solution: RwSignal::new(false),
            puzzle_csv: RwSignal::new(String::new()),
        }
    }
}

/// The Openings page: the explorer and the repertoire trainer.
#[derive(Clone, Copy)]
pub struct OpeningState {
    pub opening_source: RwSignal<String>,
    pub opening_mode: RwSignal<OpeningMode>,
    pub reps: RwSignal<Vec<Repertoire>>,
    pub rep_name: RwSignal<String>,
    pub rep_color: RwSignal<String>,
    pub rep_selected: RwSignal<i64>,
    pub rep_pgn_input: RwSignal<String>,
    pub rep_id: RwSignal<i64>,
    pub rep_card: RwSignal<Option<RepertoireCard>>,
    pub rep_board: RwSignal<String>,
    pub rep_feedback: RwSignal<String>,
    pub opening_fen: RwSignal<String>,
}

impl OpeningState {
    pub(super) fn new() -> Self {
        Self {
            opening_source: RwSignal::new("local".to_string()),
            opening_mode: RwSignal::new(OpeningMode::Explorer),
            reps: RwSignal::new(Vec::<api::Repertoire>::new()),
            rep_name: RwSignal::new(String::new()),
            rep_color: RwSignal::new("white".to_string()),
            rep_selected: RwSignal::new(0i64),
            rep_pgn_input: RwSignal::new(String::new()),
            rep_id: RwSignal::new(0i64),
            rep_card: RwSignal::new(None::<api::RepertoireCard>),
            rep_board: RwSignal::new(String::new()),
            rep_feedback: RwSignal::new(String::new()),
            opening_fen: RwSignal::new(START_FEN.to_string()),
        }
    }
}
