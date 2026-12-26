//! A click captures one immutable chess document. Source identifiers are
//! provenance only, never permission to write to a game or stored board.
use crate::{
    handlers, i18n,
    model::{self, OpeningMode, PracticeMode, Tab},
    views::AppState,
};
use brick_chess::{Command, Orientation, Shape, Widget};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    Analysis {
        workspace: u32,
        board: Option<String>,
        game: Option<i64>,
        node: String,
    },
    Review {
        game: i64,
        branch_at: usize,
    },
    Match {
        id: String,
    },
    Study {
        study: String,
        chapter: String,
        board: String,
        revision: i64,
    },
    Opening {
        repertoire: Option<i64>,
    },
    Assistant {
        board: Option<String>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub text: String,
    pub glyph: String,
    pub marks: Vec<Shape>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub source: Source,
    pub database: Option<String>,
    pub title: String,
    pub start: String,
    pub moves: Vec<String>,
    pub ply: usize,
    pub fen: String,
    pub variant: String,
    pub flipped: bool,
    pub note: Note,
}

impl Document {
    pub fn capture(ctx: AppState, w: &Widget) -> Self {
        let a = ctx.analysis;
        let mut note = Note::default();
        let mut title =
            i18n::t(&ctx.settings.language.get_untracked(), "position.snapshot").to_owned();
        let source = match ctx.shell.tab.get_untracked() {
            Tab::Analysis => {
                let pos = a.analysis_position.get_untracked();
                title = a.selected_title.get_untracked();
                if pos.fen == w.fen() {
                    note.text = a.ann_text.get_untracked();
                    let nag = a.ann_nag.get_untracked();
                    if nag != 0 {
                        note.glyph = format!("${nag}");
                    }
                    note.marks = a.shapes.get_untracked();
                }
                Source::Analysis {
                    workspace: pos.workspace,
                    board: pos.board,
                    game: a.selected_game_id.get_untracked(),
                    node: pos.node,
                }
            }
            Tab::Assistant => Source::Assistant {
                board: ctx.assistant.ai_target_board.get_untracked(),
            },
            _ => Source::Opening {
                repertoire: (ctx.openings.opening_mode.get_untracked() == OpeningMode::Repertoire)
                    .then(|| ctx.openings.rep_selected.get_untracked())
                    .filter(|id| *id > 0),
            },
        };
        if note.marks.is_empty() {
            note.marks = w.shapes().to_vec();
        }
        Self {
            source,
            title,
            database: ctx
                .library
                .db_list
                .with_untracked(|list| model::open_database(list)),
            start: w.initial_fen(),
            moves: w.san_moves(),
            ply: w.history_index(),
            fen: w.fen(),
            variant: w.variant().to_string(),
            flipped: w.orientation() == Orientation::Black,
            note,
        }
    }

    pub fn standard(&self) -> bool {
        matches!(self.variant.as_str(), "standard" | "chess" | "")
    }
    pub fn position_pgn(&self) -> String {
        model::line_pgn(&self.fen, &[], &self.variant)
    }
    pub fn line_pgn(&self) -> String {
        model::line_pgn(&self.start, &self.moves, &self.variant)
    }
    // Reject stale cursors and partial replays rather than opening the wrong move.
    pub fn replay(&self) -> Option<Widget> {
        if self.ply > self.moves.len() || self.fen.is_empty() {
            return None;
        }
        let mut w = Widget::new();
        let events = w.apply(Command::LoadPgn {
            pgn: self.line_pgn(),
        });
        if events
            .iter()
            .any(|e| matches!(e, brick_chess::Event::Error { .. }))
            || w.history_len() != self.moves.len() + 1
        {
            return None;
        }
        w.apply(Command::Goto { index: self.ply });
        (self.fen == w.fen()).then_some(w)
    }

    pub fn analyze(self, ctx: AppState, line: bool) {
        let (pgn, moves, ply) = if line {
            if self.replay().is_none() {
                ctx.shell
                    .status
                    .set(i18n::t(&ctx.settings.language.get_untracked(), "handoff.stale").into());
                return;
            }
            (self.line_pgn(), self.moves.clone(), self.ply)
        } else {
            (self.position_pgn(), vec![], 0)
        };
        handlers::create_analysis_workspace(ctx)(
            self.title.clone(),
            pgn,
            moves,
            self.variant.clone(),
            ply,
        );
        let key = ctx.shell.active_ws.get_untracked();
        ctx.shell.workspaces.update(|list| {
            if let Some(ws) = list.iter_mut().find(|ws| ws.key == key) {
                ws.origin = Some(Box::new(self));
            }
        });
    }

    pub fn transfer(self, ctx: AppState, to: Target) {
        if !self.standard() && !matches!(to, Target::Library) {
            return;
        }
        let fen = self.fen.clone();
        match to {
            Target::Library => {
                ctx.library.position_fen.set(fen);
                ctx.library.position_variant.set(self.variant.clone());
                ctx.library.partial_search.set(false);
                handlers::switch_tab(ctx)(Tab::Database);
                handlers::find_position(ctx);
            }
            Target::Explorer => {
                ctx.openings.opening_fen.set(fen);
                ctx.openings.opening_mode.set(OpeningMode::Explorer);
                ctx.openings.opening_source.set("local".into());
                ctx.openings.rep_card.set(None);
                ctx.shell.explorer_origin.set(Some(self));
                handlers::switch_tab(ctx)(Tab::Openings);
            }
            Target::Spar => {
                ctx.practice.spar_fen.set(fen);
                ctx.practice.practice_mode.set(PracticeMode::Spar);
                handlers::switch_tab(ctx)(Tab::Practice);
            }
            Target::Play => {
                ctx.shell.play_origin.set(Some(self));
                handlers::switch_tab(ctx)(Tab::Play);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Target {
    Library,
    Explorer,
    Spar,
    Play,
}

pub fn origin(ctx: AppState) -> Memo<Option<Document>> {
    Memo::new(move |_| {
        let key = ctx.shell.active_ws.get();
        ctx.shell.workspaces.with(|list| {
            list.iter()
                .find(|ws| ws.key == key)
                .and_then(|ws| ws.origin.as_deref().cloned())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line() -> Document {
        Document {
            source: Source::Review {
                game: 17,
                branch_at: 1,
            },
            database: Some("one.db".into()),
            title: "Line".into(),
            start: model::START_FEN.into(),
            moves: vec!["e4".into(), "e5".into()],
            ply: 1,
            fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
            variant: "standard".into(),
            flipped: true,
            note: Note {
                text: "Check the centre".into(),
                ..Note::default()
            },
        }
    }
    #[test]
    fn cursor_is_not_the_end_and_stale_lines_do_not_open() {
        let mut d = line();
        assert_eq!(d.replay().unwrap().history_index(), 1);
        d.ply = 2;
        assert!(d.replay().is_none());
        d.ply = 3;
        assert!(d.replay().is_none());
    }
    #[test]
    fn workspace_round_trip_never_adopts_the_source_game() {
        let mut ws = model::Workspace::new(7, model::WorkspaceKind::Analysis, "Copy".into());
        ws.origin = Some(Box::new(line()));
        let mut copy: model::Workspace =
            serde_json::from_str(&serde_json::to_string(&ws).unwrap()).unwrap();
        assert_eq!(copy.origin, ws.origin);
        assert_eq!(copy.game_id(), None);
        copy.settle_game("other.db");
        assert_eq!(copy.game_id(), None);
        assert_eq!(copy.origin.unwrap().database.as_deref(), Some("one.db"));
    }
}
