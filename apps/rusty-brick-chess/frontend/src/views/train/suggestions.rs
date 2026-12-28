use super::*;
pub(super) fn suggestion(ctx: AppState, data: &Data, lang: &str) -> Suggestion {
    let tr = |key| i18n::t(lang, key).to_owned();
    let p = ctx.practice;
    let q = ctx.puzzles;
    let o = ctx.openings;
    let resume = |kind, title, detail, fen, black| Suggestion {
        label: "train.resume",
        title,
        detail,
        fen,
        black,
        action: Action::Resume(kind),
        button: "train.resume",
    };
    for kind in ctx.training.recent.get() {
        match kind {
            Exercise::Puzzle
                if q.puzzle.with(Option::is_some)
                    && matches!(
                        q.puzzle_state.get(),
                        PuzzleState::Waiting | PuzzleState::Correct
                    ) =>
            {
                return resume(
                    kind,
                    tr("nav.puzzles"),
                    tr("puzzles.library"),
                    last_fen(q.puzzle_pgn.get()),
                    q.puzzle_orientation.get() == "black",
                );
            }
            Exercise::Guess if p.practice_step.get() < p.practice_sans.with(Vec::len) => {
                if let Some(g) = p.practice_game.get() {
                    let sans = p.practice_sans.get();
                    return resume(
                        kind,
                        tr("practice.guess"),
                        i18n::tf(
                            lang,
                            "db.vs",
                            &[("white", g.white.clone()), ("black", g.black.clone())],
                        ),
                        last_fen(line_pgn(
                            &g.fen,
                            &sans[..p.practice_step.get()],
                            g.variant_name(),
                        )),
                        false,
                    );
                }
            }
            Exercise::Spar if !p.spar_pgn.with(String::is_empty) && !p.spar_finished.get() => {
                return resume(
                    kind,
                    tr("practice.spar"),
                    p.spar_status.get(),
                    last_fen(p.spar_pgn.get()),
                    p.spar_player.get() == "black",
                );
            }
            Exercise::Recall if o.rep_feedback.with(String::is_empty) => {
                if let Some(card) = o.rep_card.get() {
                    return resume(
                        kind,
                        tr("openings.rep_training"),
                        tr("nav.openings"),
                        card.fen.clone(),
                        !white_to_move(&card.fen),
                    );
                }
            }
            Exercise::Chapter => {
                if let Some(r) = &data.reading
                    && r.done < r.total
                {
                    let run = ctx
                        .training
                        .chapter
                        .get()
                        .filter(|s| s.board == r.board.id && s.revision == r.board.revision);
                    return Suggestion {
                        label: "nav.study",
                        title: r.title.clone(),
                        detail: r.name.clone(),
                        button: "train.chapter",
                        action: Action::Resume(kind),
                        black: run.as_ref().is_some_and(|s| !s.white),
                        fen: run.map_or_else(|| r.board.start_fen.clone(), |s| s.fen),
                    };
                }
            }
            _ => {}
        }
    }
    if let Some((rep, card)) = &data.due {
        return Suggestion {
            label: "train.due",
            title: rep.name.clone(),
            detail: due_count(lang, rep.due),
            button: "train.review",
            action: Action::Due(rep.id),
            fen: card.fen.clone(),
            black: rep.color == "black",
        };
    }
    if let Some(m) = &data.mistake
        && (data.queue.mistake.is_some() || data.queue.puzzle.is_none())
    {
        return Suggestion {
            label: "train.mine",
            title: tr("train.tactics"),
            detail: i18n::tf(lang, "you.puzzle_from", &[("name", m.opponent.clone())]),
            button: "train.try",
            action: if data.queue.mistake.is_some() {
                Action::ReviewMistake
            } else {
                Action::Mistakes
            },
            fen: m.fen.clone(),
            black: !m.as_white,
        };
    }
    if let Some(puzzle) = data.queue.puzzle.as_ref().or(data.puzzle.as_ref()) {
        let setup = puzzle.moves.split_whitespace().count() > 1;
        let san = puzzle
            .moves_san
            .split_whitespace()
            .take(usize::from(setup))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        return Suggestion {
            label: "nav.puzzles",
            title: tr("train.tactics"),
            detail: i18n::tf(
                lang,
                "puzzles.title",
                &[
                    ("id", puzzle.id.clone()),
                    ("rating", puzzle.rating.to_string()),
                ],
            ),
            button: "train.try",
            action: if data.queue.puzzle.is_some() {
                Action::ReviewPuzzle
            } else {
                Action::Puzzle
            },
            fen: last_fen(line_pgn(&puzzle.fen, &san, "standard")),
            black: white_to_move(&puzzle.fen) == setup,
        };
    }
    Suggestion {
        label: "train.new",
        title: tr("train.library"),
        detail: tr("train.puzzles"),
        button: "puzzles.import_csv",
        action: Action::Import,
        fen: START_FEN.to_owned(),
        black: false,
    }
}
