use crate::i18n;
use crate::latest::{Latest, Tasks};
use crate::model::*;
use crate::views::AccountsState;
use crate::views::AppState;
use crate::views::LibraryState;
use crate::views::SettingsState;
use crate::views::number_input::{on_number_commit, on_number_input};
use leptos::prelude::*;

/// What each destination on a hub is for, under its name, and the icon it shows.
fn about(tab: Tab) -> (&'static str, &'static str) {
    match tab {
        Tab::Puzzles => ("puzzles", "hub.puzzles_sub"),
        Tab::Openings => ("openings", "newtab.openings_sub"),
        Tab::Study => ("book", "hub.study_sub"),
        Tab::Practice => ("play", "hub.practice_sub"),
        Tab::Review => ("review", "newtab.review_sub"),
        Tab::Analysis => ("analysis", "newtab.analysis_sub"),
        Tab::Database => ("database", "newtab.library_sub"),
        Tab::Engines => ("settings", "hub.engines_sub"),
        Tab::Tournaments => ("trophy", "hub.tournaments_sub"),
        Tab::Assistant => ("assistant", "hub.assistant_sub"),
        Tab::Compare => ("analysis", "hub.compare_sub"),
        Tab::Stats => ("review", "hub.stats_sub"),
        _ => ("home", ""),
    }
}

fn destinations(ctx: AppState, tabs: &'static [Tab]) -> impl IntoView {
    let language = ctx.settings.language;
    view! {
        <div class="destination-grid hub-cards">
            {tabs.iter().map(|&tab| {
                let (ico, sub) = about(tab);
                view! {
                    <button class="newtab-card" data-open-view=tab_name(tab) on:click=move |_| {
                        if tab==Tab::Openings {
                            ctx.openings.opening_mode.set(crate::model::OpeningMode::Explorer);
                            ctx.openings.rep_card.set(None);
                        }
                        if tab==Tab::Study {ctx.training.read_study.set(false);}
                        crate::handlers::switch_tab(ctx)(tab)
                    }>
                        {crate::views::icons::icon(ico)}
                        <span class="newtab-title">{move || i18n::t(&language.get(), tab.label())}</span>
                        <span class="newtab-sub">{move || i18n::t(&language.get(), sub)}</span>
                    </button>
                }
            }).collect_view()}
        </div>
    }
}

pub fn hub(ctx: AppState, tab: Tab, tabs: &'static [Tab]) -> impl IntoView {
    let language = ctx.settings.language;
    super::layouts::hub(
        "panel destination-hub",
        view! {<h1>{move || i18n::t(&language.get(), tab.label())}</h1>},
        view! {
            {destinations(ctx,tabs)}
            <nav class="bench-links" aria-label=move ||i18n::t(&language.get(),"bench.shortcuts")>
                {[Tab::Review,Tab::Compare,Tab::Stats,Tab::Assistant].into_iter().map(|target|view!{
                    <button type="button" data-open-view=tab_name(target) hidden=move ||target==Tab::Assistant && !ctx.show_coach() on:click=move |_|crate::handlers::switch_tab(ctx)(target)>
                        {move || i18n::t(&language.get(),if target==Tab::Stats{"library.insights"}else{target.label()})}
                    </button>
                }).collect_view()}
            </nav>
            {move ||ctx.shell.workspaces.with(|list| (!list.is_empty()).then(||{
                let activate=crate::handlers::activate_workspace(ctx);
                view!{<nav class="hub-resume" aria-label=move ||i18n::t(&language.get(),"ws.label")>
                    <strong>{move ||i18n::t(&language.get(),"ws.label")}</strong>
                    {list.iter().map(|item|{
                        let key=item.key;
                        view!{<button type="button" on:click=move |_|activate(key)>
                            {super::icons::icon(item.kind.as_str())}{item.title.clone()}
                        </button>}
                    }).collect_view()}
                </nav>}
            }))}
        },
    )
}

pub fn home(ctx: AppState) -> impl IntoView {
    let home_recent = ctx.library.home_recent;
    let language = ctx.settings.language;
    let profile_name = ctx.settings.profile_name;
    let open_game = crate::handlers::open_game(ctx);
    let switch_tab = crate::handlers::switch_tab(ctx);
    super::layouts::hub(
        "home",
        view! {
            <header class="home-heading">
                <h1 class="home-title home-greeting">
                    {move || i18n::tf(&language.get(), "home.welcome", &[("name", profile_name.get())])}
                </h1>
                <button class="home-link" data-home="profile" on:click=move |_| super::settings::open_section(ctx,".home-profile")>
                    {crate::views::icons::icon("settings")}{move ||i18n::t(&language.get(),"nav.settings")}
                </button>
            </header>
        },
        view! {
            {crate::views::you::your_chess(ctx)}
            <section class="home-card home-recent">
                <div class="home-heading">
                    <h2>{move || i18n::t(&language.get(), "home.recent")}</h2>
                    <button class="home-link" on:click=move |_| switch_tab(Tab::Database)>
                        {crate::views::icons::icon("database")}{move || i18n::t(&language.get(), "home.import")}
                    </button>
                </div>
                <div class="table" hidden=move || home_recent.with(Vec::is_empty)>
                    <div class="row head">
                        <span>"ID"</span>
                        <span>{move || i18n::side(&language.get(), true)}</span>
                        <span>{move || i18n::side(&language.get(), false)}</span>
                        <span>{move || i18n::t(&language.get(), "db.result")}</span>
                        <span>{move || i18n::t(&language.get(), "db.event")}</span>
                    </div>
                    {move || {
                        home_recent
                            .get()
                            .into_iter()
                            .map(|g| {
                                let summary = g.clone();
                                view! {
                                    <button
                                        class="row game"
                                        data-game-id=g.id.to_string()
                                        on:click=move |_| open_game(summary.clone())
                                    >
                                        <span>{g.id.to_string()}</span>
                                        <span>{g.white}</span>
                                        <span>{g.black}</span>
                                        <span>{g.result}</span>
                                        <span class="muted">{g.event.unwrap_or_default()}</span>
                                    </button>
                                }
                            })
                            .collect_view()
                    }}
                </div>
                <p class="muted" hidden=move || !home_recent.with(Vec::is_empty)>
                    {move || i18n::t(&language.get(), "you.nobody")}
                </p>
            </section>

        },
    )
}

pub(super) fn profile_panel(ctx: AppState, tasks: Tasks) -> impl IntoView {
    let account_msg = ctx.accounts.account_msg;
    let LibraryState { players, .. } = ctx.library;
    let SettingsState {
        language,
        profile_name,
        profile_player,
        settings_status,
        ..
    } = ctx.settings;

    // The chosen player's record, fetched in Home and Settings. Only the newest
    // choice's answer applies, and a failed fetch is shown, not hidden.
    let profile = RwSignal::new(None::<Result<crate::api::Profile, String>>);
    let profile_load = Latest::new();
    Effect::new(move |_| {
        let player = profile_player.get().trim().to_owned();
        let ticket = profile_load.ticket();
        profile.set(None);
        if player.is_empty() {
            return;
        }
        tasks.spawn(async move {
            let answer = crate::api::profile(&player).await;
            if ticket.current() {
                profile.set(Some(answer));
            }
        });
    });
    let persist_settings = crate::handlers::persist_settings(ctx);
    view! {
            <details class="home-profile" open>
                <summary>{move || i18n::t(&language.get(), "home.profile_settings")}</summary>
                <div class="home-local">
                    <div class="home-hero">
                        <label for="home-name">{move || i18n::t(&language.get(), "home.display_name")}</label>
                        <div class="home-hero-actions">
                            <input id="home-name"
                                type="text"
                                placeholder=move || i18n::t(&language.get(), "home.display_name")
                                prop:value=move || profile_name.get()
                                on:input=move |ev| profile_name.set(event_target_value(&ev))
                            />
                            <button on:click=move |_| persist_settings()>{move || i18n::t(&language.get(), "home.save_profile")}</button>
                        </div>
                    </div>
                    <div class="home-player">
                        <label for="home-player">{move || i18n::t(&language.get(), "home.profile")}</label>
                        <select id="home-player"
                            prop:value=move || profile_player.get()
                            on:change=move |ev| profile_player.set(event_target_value(&ev))
                        >
                            <option value="">{move || i18n::t(&language.get(), "home.choose_player")}</option>
                            {move || {
                                players
                                    .get()
                                    .into_iter()
                                    .map(|p| {
                                        let selected_name = p.name.clone();
                                        let games = move || i18n::tn(&language.get(), p.games, "db.count_1", "db.count", &[]);
                                        view! {
                                            <option selected=move || profile_player.get() == selected_name value=p.name.clone()>
                                                {format!("{} ({})", p.name, games())}
                                            </option>
                                        }
                                    })
                                    .collect_view()
                            }}
                        </select>
                        {move || match profile.get() {
                            None => ().into_any(),
                            Some(Err(error)) => view! { <div class="muted" role="alert">{error}</div> }.into_any(),
                            Some(Ok(p)) => {
                                let lang = language.get();
                                let decided = p.wins + p.draws + p.losses;
                                let games = i18n::tn(&lang, decided, "db.count_1", "db.count", &[]);
                                view! {
                                    <div class="profile-card">
                                        <div class="profile-name">{p.name.clone()}</div>
                                        <div class="profile-record">
                                            {i18n::tf(&lang, "home.record", &[
                                                ("wins", p.wins.to_string()),
                                                ("draws", p.draws.to_string()),
                                                ("losses", p.losses.to_string()),
                                            ])}
                                        </div>
                                        <div class="profile-score">
                                            {i18n::tf(&lang, "home.score", &[
                                                ("pct", format!("{:.1}", p.score_pct)),
                                                ("games", games),
                                            ])}
                                        </div>
                                        <div class="muted">
                                            {i18n::tf(&lang, "home.sides", &[
                                                ("white", p.as_white.to_string()),
                                                ("black", p.as_black.to_string()),
                                                ("unfinished", p.unfinished.to_string()),
                                            ])}
                                        </div>
                                    </div>
                                }
                                .into_any()
                            }
                        }}
                        <div class="row-btns">
                            <button on:click=move |_| {
                                persist_settings();
                                // Fetches Your chess and the record above again for this player.
                                profile_player.set(profile_player.get_untracked());
                            }>{move || i18n::t(&language.get(), "home.use_account")}</button>
                        </div>
                    </div>
                </div>
                <div class="home-info">
                    <span class="muted">{move || i18n::t(&language.get(), "home.local_hint")}</span>
                    <span class="status" role="status">{move || settings_status.get()}</span>

                </div>
                <div class="accounts">
                    <div class="account-grid">
                        {account_card(ctx, LICHESS, ctx.accounts.lichess_user_input, Some(ctx.accounts.lichess_token_input))}
                        {account_card(ctx, CHESSCOM, ctx.accounts.chesscom_user_input, None)}
                    </div>
                    <span class="muted" role="status">{move || account_msg.get()}</span>
                </div>
            </details>
    }
}
/// What differs between the account cards on Home.
#[derive(Clone, Copy)]
struct AccountKind {
    provider: &'static str,
    label: &'static str,
    user_key: &'static str,
    import_key: &'static str,
    hint_key: &'static str,
    /// The provider's own line about the player: Lichess counts games,
    /// Chess.com says whether they are online.
    detail: fn(&crate::api::AccountProfile, &str) -> Option<String>,
}

const LICHESS: AccountKind = AccountKind {
    provider: "lichess",
    label: "Lichess",
    user_key: "home.lichess_user",
    import_key: "home.import_games",
    hint_key: "home.lichess_hint",
    detail: |p, lang| {
        p.games
            .map(|games| i18n::tn(lang, games, "db.count_1", "db.count", &[]))
    },
};

const CHESSCOM: AccountKind = AccountKind {
    provider: "chesscom",
    label: "Chess.com",
    user_key: "home.chesscom_user",
    import_key: "home.import_month",
    hint_key: "home.chesscom_hint",
    detail: |p, _| p.status.clone(),
};

/// A linked account with its import, or the form that links one. Only
/// Lichess takes a token.
fn account_card(
    ctx: AppState,
    kind: AccountKind,
    user: RwSignal<String>,
    token: Option<RwSignal<String>>,
) -> impl IntoView {
    let AccountsState {
        account_busy,
        account_import_max,
        accounts,
        ..
    } = ctx.accounts;
    let SettingsState { language, .. } = ctx.settings;
    let tr = move |key: &'static str| i18n::t(&language.get(), key);
    let import_count = move || {
        token.map(|_| {
            view! {
                <div class="account-actions">
                    <label>
                        {move || tr("home.import_count")}
                        <input
                            type="number"
                            min="1"
                            max="500"
                            prop:value=move || account_import_max.get().to_string()
                            on:input=on_number_input(account_import_max)
                            on:change=on_number_commit(account_import_max, 1, 500)
                        />
                    </label>
                </div>
            }
        })
    };
    move || {
        let account =
            accounts.with(|list| list.iter().find(|a| a.provider == kind.provider).cloned());
        match account.filter(|a| a.linked) {
            Some(account) => {
                let profile = account.profile;
                let username = profile
                    .as_ref()
                    .map(|p| p.username.clone())
                    .unwrap_or_default();
                let about = profile
                    .as_ref()
                    .map(|p| {
                        [
                            p.name.clone(),
                            p.rating.map(|r| {
                                i18n::tf(
                                    &language.get(),
                                    "home.rating",
                                    &[("rating", r.to_string())],
                                )
                            }),
                            (kind.detail)(p, &language.get()),
                        ]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" · ")
                    })
                    .unwrap_or_default();
                view! {
                    <div class="account-card">
                        <div class="account-head">
                            <span class="account-name">{kind.label}</span>
                            <span class="best">{username}</span>
                        </div>
                        <div class="muted">{about}</div>
                        {import_count()}
                        <div class="row-btns">
                            <button
                                disabled=move || account_busy.get()
                                on:click=move |_| crate::handlers::import_account(ctx)(kind.provider)
                            >
                                {move || tr(kind.import_key)}
                            </button>
                            <button on:click=move |_| crate::handlers::unlink_account(ctx)(kind.provider)>{move || tr("home.unlink")}</button>
                        </div>
                    </div>
                }
                .into_any()
            }
            None => view! {
                <div class="account-card">
                    <div class="account-head">
                        <span class="account-name">{kind.label}</span>
                    </div>
                    <div class="account-form">
                        <input
                            type="text"
                            aria-label=move || tr(kind.user_key)
                            placeholder=move || tr(kind.user_key)
                            prop:value=move || user.get()
                            on:input=move |ev| user.set(event_target_value(&ev))
                        />
                        {token.map(|token| view! {
                            <input
                                type="text"
                                autocomplete="off"
                                aria-label=move || tr("home.token")
                                placeholder=move || tr("home.token")
                                prop:value=move || token.get()
                                on:input=move |ev| token.set(event_target_value(&ev))
                            />
                        })}
                        <button
                            disabled=move || account_busy.get()
                            on:click=move |_| crate::handlers::link_account(ctx)(kind.provider)
                        >
                            {move || tr("home.link")}
                        </button>
                    </div>
                    <div class="muted">{move || tr(kind.hint_key)}</div>
                    {import_count()}
                </div>
            }
            .into_any(),
        }
    }
}
