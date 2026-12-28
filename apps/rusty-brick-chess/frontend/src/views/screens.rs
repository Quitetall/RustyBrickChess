//! The screen is a presentation choice. Tab and WorkspaceKind remain the
//! serialized addresses of documents and deep links, including older sessions.
use super::{
    AppState, analysis, assistant, compare, database, home, layouts, newtab, opening, play,
    practice, puzzle, review, settings, stats, study, text_mode, tournaments,
};
use crate::model::{PracticeMode, Tab};
use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Play,
    Train,
    Trainer,
    Openings,
    Study,
    Workbench,
    Analysis,
    Library,
    Competition,
    Assistant,
    Settings,
}

impl Screen {
    pub fn for_tab(tab: Tab, practice: PracticeMode) -> Self {
        match tab {
            Tab::Home | Tab::Blank => Self::Home,
            Tab::Play | Tab::Table => Self::Play,
            Tab::Train => Self::Train,
            Tab::Practice if practice == PracticeMode::Engine => Self::Competition,
            Tab::Puzzles | Tab::Practice => Self::Trainer,
            Tab::Openings => Self::Openings,
            Tab::Study | Tab::Compare => Self::Study,
            Tab::Workbench => Self::Workbench,
            Tab::Analysis | Tab::Review => Self::Analysis,
            Tab::Database | Tab::Stats => Self::Library,
            Tab::Tournaments => Self::Competition,
            Tab::Assistant => Self::Assistant,
            Tab::Settings | Tab::Engines => Self::Settings,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Play => "play",
            Self::Train => "train",
            Self::Trainer => "trainer",
            Self::Openings => "openings",
            Self::Study => "study",
            Self::Workbench => "workbench",
            Self::Analysis => "analysis",
            Self::Library => "library",
            Self::Competition => "competition",
            Self::Assistant => "assistant",
            Self::Settings => "settings",
        }
    }
}

pub const TRAIN: &[Tab] = &[Tab::Puzzles, Tab::Openings, Tab::Study, Tab::Practice];
pub const WORKBENCH: &[Tab] = &[
    Tab::Analysis,
    Tab::Database,
    Tab::Study,
    Tab::Openings,
    Tab::Engines,
    Tab::Tournaments,
];

pub fn current(ctx: AppState) -> Screen {
    let tab = ctx.shell.tab.get();
    if tab == Tab::Openings && ctx.openings.rep_card.with(Option::is_some) {
        return Screen::Trainer;
    }
    let mode = if tab == Tab::Practice {
        ctx.practice.practice_mode.get()
    } else {
        PracticeMode::Guess
    };
    Screen::for_tab(tab, mode)
}

// Read mode signals only in their owners. Changing a practice mode must not
// destroy a live board, timer or in-flight exercise.
pub fn render(ctx: AppState, tab: Tab) -> AnyView {
    match Screen::for_tab(tab, ctx.practice.practice_mode.get_untracked()) {
        Screen::Home if tab == Tab::Blank => newtab::new_tab(ctx).into_any(),
        Screen::Home => home::home(ctx).into_any(),
        Screen::Play if tab == Tab::Table => super::table::workspace(ctx).into_any(),
        Screen::Play => play::play(ctx).into_any(),
        Screen::Train => super::train::hub(ctx, TRAIN).into_any(),
        Screen::Workbench => home::hub(ctx, tab, WORKBENCH).into_any(),
        Screen::Trainer | Screen::Competition if tab == Tab::Practice => {
            practice::practice(ctx).into_any()
        }
        Screen::Trainer => puzzle::puzzle(ctx).into_any(),
        Screen::Openings => opening::opening(ctx).into_any(),
        Screen::Study if tab == Tab::Compare => view! {<compare::CompareView ctx=ctx />}.into_any(),
        Screen::Study => study::study(ctx).into_any(),
        Screen::Analysis if tab == Tab::Review => review::review(ctx).into_any(),
        Screen::Analysis => view! {
            {move || text_mode::on().get().then(|| text_mode::panel(ctx))}
            {analysis::analysis(ctx)}
        }
        .into_any(),
        Screen::Library if tab == Tab::Stats => stats::stats_view(ctx).into_any(),
        Screen::Library => database::database(ctx).into_any(),
        Screen::Competition => tournaments::tournaments(ctx).into_any(),
        Screen::Assistant => assistant::assistant(ctx).into_any(),
        Screen::Settings if tab == Tab::Engines => layouts::settings(
            ctx,
            true,
            view! {
                <div class="settings-form">{settings::engine_card(ctx)}</div>
            },
        )
        .into_any(),
        Screen::Settings => settings::settings(ctx).into_any(),
    }
}

#[cfg(test)]
mod tests {
    use super::{PracticeMode, Screen, TRAIN, Tab, WORKBENCH};
    use crate::model::{tab_from_name, tab_name};
    #[test]
    fn saved_addresses_survive_screen_consolidation() {
        let tabs = [
            Tab::Home,
            Tab::Play,
            Tab::Train,
            Tab::Workbench,
            Tab::Settings,
            Tab::Blank,
            Tab::Review,
            Tab::Assistant,
            Tab::Compare,
            Tab::Stats,
        ]
        .into_iter()
        .chain(TRAIN.iter().chain(WORKBENCH).copied());
        let mut screens = std::collections::BTreeSet::new();
        for tab in tabs {
            assert!(tab_from_name(tab_name(tab)) == Some(tab));
            screens.insert(Screen::for_tab(tab, PracticeMode::Guess).key());
        }
        assert_eq!(screens.len(), 12);
        assert_eq!(
            Screen::for_tab(Tab::Practice, PracticeMode::Engine),
            Screen::Competition
        );
        assert_eq!(
            Screen::for_tab(Tab::Practice, PracticeMode::Spar),
            Screen::Trainer
        );
    }
}
