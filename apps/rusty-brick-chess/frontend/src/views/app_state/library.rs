use super::*;
/// The game Library: its list, filters, collections, imports and databases,
/// and Home's recent games.
#[derive(Clone, Copy)]
pub struct LibraryState {
    pub prepare_focus: RwSignal<bool>,
    pub research: RwSignal<Option<rbc_wire::research::Query>>,
    pub benchmarks: RwSignal<bool>,
    pub watching: RwSignal<bool>,
    pub event: RwSignal<Option<String>>,
    // Keep the Library-only handles out of every copied WASM event closure.
    browse: StoredValue<crate::views::bulk::Browse>,
    pub home_recent: RwSignal<Vec<Game>>,
    pub games: RwSignal<Vec<Game>>,
    pub total: RwSignal<i64>,
    /// The filters `games` was listed with, for its next page.
    pub listed: StoredValue<api::Filters>,
    pub query: RwSignal<String>,
    pub import_text: RwSignal<String>,
    /// A paste or online import is running: another would store the games twice.
    pub import_busy: RwSignal<bool>,
    pub recent_files: RwSignal<Vec<(String, usize)>>,
    pub collections: RwSignal<Vec<Collection>>,
    pub active_collection: RwSignal<Option<i64>>,
    pub new_collection: RwSignal<String>,
    pub add_collection: RwSignal<i64>,
    pub players: RwSignal<Vec<PlayerRow>>,
    pub events: RwSignal<Vec<EventRow>>,
    pub event_filter: RwSignal<Option<String>>,
    pub db_list: RwSignal<Vec<DatabaseInfo>>,
    pub stats: RwSignal<Stats>,
    pub online_provider: RwSignal<String>,
    pub online_user: RwSignal<String>,
    pub online_max: RwSignal<u32>,
    pub partial_search: RwSignal<bool>,
    pub position_variant: RwSignal<String>,
    pub manage_collection: RwSignal<i64>,
    pub collection_name: RwSignal<String>,
    pub new_database: RwSignal<String>,
    pub position_fen: RwSignal<String>,
    pub filter_date_from: RwSignal<String>,
    pub filter_date_to: RwSignal<String>,
    pub filter_result: RwSignal<String>,
    pub filter_elo_min: RwSignal<String>,
    pub filter_elo_max: RwSignal<String>,
    pub filter_variant: RwSignal<String>,
    pub sort_by: RwSignal<String>,
    /// Library list loads and position searches: only the newest answer is shown.
    pub library_load: crate::latest::Latest,
    /// Show more pages: a reload or a newer page makes an older one stale.
    pub library_page: crate::latest::Latest,
    pub home_refresh: RwSignal<u64>,
}

impl LibraryState {
    pub(crate) fn browse(self) -> crate::views::bulk::Browse {
        self.browse.get_value()
    }
    pub(super) fn new() -> Self {
        Self {
            prepare_focus: RwSignal::new(false),
            research: RwSignal::new(None),
            benchmarks: RwSignal::new(false),
            watching: RwSignal::new(false),
            event: RwSignal::new(None),
            browse: StoredValue::new(crate::views::bulk::Browse::new()),
            home_recent: RwSignal::new(Vec::<api::Game>::new()),
            games: RwSignal::new(Vec::<api::Game>::new()),
            total: RwSignal::new(0i64),
            listed: StoredValue::new(api::Filters::default()),
            query: RwSignal::new(String::new()),
            import_text: RwSignal::new(String::new()),
            import_busy: RwSignal::new(false),
            recent_files: RwSignal::new(read_recent_files()),
            collections: RwSignal::new(Vec::<api::Collection>::new()),
            active_collection: RwSignal::new(None::<i64>),
            new_collection: RwSignal::new(String::new()),
            add_collection: RwSignal::new(0i64),
            players: RwSignal::new(Vec::<api::PlayerRow>::new()),
            events: RwSignal::new(Vec::<api::EventRow>::new()),
            event_filter: RwSignal::new(None::<String>),
            db_list: RwSignal::new(Vec::<api::DatabaseInfo>::new()),
            stats: RwSignal::new(api::Stats::default()),
            online_provider: RwSignal::new("lichess".to_string()),
            online_user: RwSignal::new(String::new()),
            online_max: RwSignal::new(30u32),
            partial_search: RwSignal::new(false),
            position_variant: RwSignal::new("standard".to_string()),
            manage_collection: RwSignal::new(0i64),
            collection_name: RwSignal::new(String::new()),
            new_database: RwSignal::new(String::new()),
            position_fen: RwSignal::new(String::new()),
            filter_date_from: RwSignal::new(String::new()),
            filter_date_to: RwSignal::new(String::new()),
            filter_result: RwSignal::new(String::new()),
            filter_elo_min: RwSignal::new(String::new()),
            filter_elo_max: RwSignal::new(String::new()),
            filter_variant: RwSignal::new("any".to_string()),
            sort_by: RwSignal::new("newest".to_string()),
            library_load: crate::latest::Latest::new(),
            library_page: crate::latest::Latest::new(),
            home_refresh: RwSignal::new(0_u64),
        }
    }
}

/// Linked lichess and chess.com accounts and their imports.
#[derive(Clone, Copy)]
pub struct AccountsState {
    pub accounts: RwSignal<Vec<AccountView>>,
    pub lichess_user_input: RwSignal<String>,
    pub lichess_token_input: RwSignal<String>,
    pub chesscom_user_input: RwSignal<String>,
    pub account_busy: RwSignal<bool>,
    pub account_msg: RwSignal<String>,
    pub account_import_max: RwSignal<u32>,
}

impl AccountsState {
    pub(super) fn new() -> Self {
        Self {
            accounts: RwSignal::new(Vec::<api::AccountView>::new()),
            lichess_user_input: RwSignal::new(String::new()),
            lichess_token_input: RwSignal::new(String::new()),
            chesscom_user_input: RwSignal::new(String::new()),
            account_busy: RwSignal::new(false),
            account_msg: RwSignal::new(String::new()),
            account_import_max: RwSignal::new(20u32),
        }
    }
}
