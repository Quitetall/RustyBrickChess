use super::*;
#[derive(Clone, Copy)]
pub(super) enum Action {
    Resume(Exercise),
    Due(i64),
    Puzzle,
    Import,
    Read,
    Explorer,
    Guess,
    Spar,
    Mistakes,
    ReviewStudy,
    ReviewPuzzle,
    ReviewMistake,
}

pub(super) fn launch(ctx: AppState, action: Action, data: Option<&Data>) {
    let reading = data.and_then(|d| d.reading.as_ref());
    let t = ctx.training;
    let o = ctx.openings;
    let target = match action {
        Action::ReviewStudy => {
            let Some(item) = data.and_then(|d| d.queue.study.as_ref()) else {
                return;
            };
            ctx.shell.study_id.set(Some(item.study.clone()));
            api::remember_chapter(&item.study, &item.chapter);
            t.resume_board
                .set(Some((item.board.clone(), item.revision)));
            t.read_study.set(true);
            Tab::Study
        }
        Action::ReviewPuzzle => {
            let Some(item) = data.and_then(|d| d.queue.puzzle.clone()) else {
                return;
            };
            t.puzzle_source.set(Some("library"));
            t.start_puzzle.set(Some(item));
            Tab::Puzzles
        }
        Action::ReviewMistake => {
            let Some(item) = data.and_then(|d| d.queue.mistake) else {
                return;
            };
            t.mistake.set(Some(item));
            t.puzzle_source.set(Some("mine"));
            Tab::Puzzles
        }
        Action::Read | Action::Resume(Exercise::Chapter) => {
            if let Some(r) = reading {
                ctx.shell.study_id.set(Some(r.id.clone()));
                api::remember_chapter(&r.id, &r.chapter);
                if matches!(action, Action::Resume(_)) {
                    t.resume_board
                        .set(Some((r.board.id.clone(), r.board.revision)));
                }
                t.read_study.set(true);
            }
            Tab::Study
        }
        Action::Resume(Exercise::Recall) => Tab::Openings,
        Action::Due(id) => {
            o.opening_mode.set(OpeningMode::Repertoire);
            t.review.set(Some(id));
            Tab::Openings
        }
        Action::Explorer => {
            o.opening_mode.set(OpeningMode::Explorer);
            o.rep_card.set(None);
            Tab::Openings
        }
        Action::Spar | Action::Guess | Action::Resume(Exercise::Guess | Exercise::Spar) => {
            ctx.practice.practice_mode.set(
                if matches!(action, Action::Spar | Action::Resume(Exercise::Spar)) {
                    PracticeMode::Spar
                } else {
                    PracticeMode::Guess
                },
            );
            Tab::Practice
        }
        _ => {
            t.puzzle_source.set(Some(
                if matches!(action, Action::Mistakes | Action::Resume(Exercise::Mistake)) {
                    "mine"
                } else {
                    "library"
                },
            ));
            t.start_puzzle.set(
                data.filter(|_| matches!(action, Action::Puzzle))
                    .and_then(|d| d.puzzle.clone()),
            );
            t.import_csv.set(matches!(action, Action::Import));
            Tab::Puzzles
        }
    };
    handlers::switch_tab(ctx)(target);
}
