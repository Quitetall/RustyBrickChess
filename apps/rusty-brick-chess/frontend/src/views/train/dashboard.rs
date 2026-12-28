use super::*;
pub(super) async fn load(ctx: AppState) -> Data {
    let player = ctx.settings.profile_player.get_untracked();
    let study = ctx.shell.study_id.get_untracked();
    let theme = ctx.puzzles.puzzle_theme.get_untracked();
    let query = rbc_wire::repetition::DashboardQuery {
        player: (!player.trim().is_empty()).then(|| player.trim().to_owned()),
        chapter: study.as_deref().and_then(api::last_chapter),
        study,
        board: ctx.training.chapter.get_untracked().map(|c| c.board),
        rating: ctx.settings.puzzle_rating.get_untracked(),
        theme: (!theme.is_empty()).then_some(theme),
    };
    let Ok(d) = api::training_dashboard(&query).await else {
        return Data {
            failed: true,
            ..Data::default()
        };
    };
    let sets = d.sets.as_deref().unwrap_or_default();
    Data {
        epoch: 0,
        sets: sets.len(),
        count: sets.iter().map(|s| s.due).sum(),
        sets_loaded: d.sets,
        failed: d.failed,
        reading: d.reading,
        due: d.due,
        puzzle: d.puzzle,
        mistake: d.mistake,
        queue: d.queue,
    }
}
