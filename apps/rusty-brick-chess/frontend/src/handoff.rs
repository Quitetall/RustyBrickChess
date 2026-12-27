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
                    if let Some(json) = a
                        .game_detail
                        .with_untracked(|d| d.as_ref()?.movetext.clone())
                    {
                        let nodes = crate::api::parse_movetext(&json);
                        if let Some(imported) = crate::api::move_notes(&nodes).get(&pos.node) {
                            if note.text.is_empty() {
                                note.text = imported.comment.clone().unwrap_or_default();
                            }
                            if note.glyph.is_empty() {
                                note.glyph = imported.glyphs.clone();
                            }
                        }
                    }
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
        if ctx.shell.tab.get_untracked() == Tab::Openings
            && let Some(mut origin) = ctx.shell.explorer_origin.get_untracked()
            && origin.fen == w.initial_fen()
            && origin.standard()
            && origin.ply <= origin.moves.len()
        {
            if w.history_len() > 1 {
                origin.moves.truncate(origin.ply);
                origin.moves.extend(w.san_moves());
                origin.ply += w.history_index();
                origin.note = note;
                origin.fen = w.fen();
            }
            origin.flipped = w.orientation() == Orientation::Black;
            return origin;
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

    pub fn analysis(ctx: AppState) -> Self {
        let mut w = Widget::new();
        w.apply(Command::LoadPgn {
            pgn: ctx.analysis.selected_pgn.get_untracked(),
        });
        w.apply(Command::Goto {
            index: ctx.analysis.tree_ply.get_untracked(),
        });
        let mut doc = Self::capture(ctx, &w);
        doc.flipped = ctx.analysis.flipped.get_untracked();
        doc.fen = ctx.analysis.fen.get_untracked();
        doc.variant = ctx.analysis.board_variant.get_untracked();
        doc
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
            Target::Puzzle => {
                let lang = ctx.settings.language.get_untracked();
                let Some(uci) = self.replay().and_then(|w| w.move_uci_at(self.ply + 1)) else {
                    ctx.shell
                        .status
                        .set(i18n::t(&lang, "handoff.puzzle_hint").into());
                    return;
                };
                if !ctx.puzzles.puzzle_csv.with_untracked(String::is_empty) {
                    ctx.shell.status.set(i18n::t(&lang, "handoff.draft").into());
                    return;
                }
                let id = js_sys::Date::now() as u64;
                let rating = ctx.settings.puzzle_rating.get_untracked();
                ctx.puzzles.puzzle_csv.set(format!("PuzzleId,FEN,Moves,Rating,RatingDeviation,Popularity,NbPlays,Themes,GameUrl,OpeningTags\nrbc{id},{fen},{uci},{rating},100,0,0,personal,,"));
                ctx.training.puzzle_source.set(Some("library"));
                ctx.training.import_csv.set(true);
                handlers::switch_tab(ctx)(Tab::Puzzles);
            }
            Target::Repertoire => {
                let lang = ctx.settings.language.get_untracked();
                if self.ply == 0 || self.replay().is_none() {
                    ctx.shell.status.set(i18n::t(&lang, "status.m25").into());
                    return;
                }
                if !ctx.openings.rep_pgn_input.with_untracked(String::is_empty) {
                    ctx.shell.status.set(i18n::t(&lang, "handoff.draft").into());
                    return;
                }
                ctx.openings.rep_pgn_input.set(model::line_pgn(
                    &self.start,
                    &self.moves[..self.ply],
                    "standard",
                ));
                ctx.openings.opening_mode.set(OpeningMode::Repertoire);
                ctx.openings.rep_card.set(None);
                if let Some(id) = ctx
                    .openings
                    .reps
                    .with_untracked(|l| l.first().map(|r| r.id))
                {
                    ctx.openings.rep_selected.set(id);
                }
                handlers::switch_tab(ctx)(Tab::Openings);
            }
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
                ctx.practice.spar_search.cancel();
                ctx.practice.spar_epoch.update(|n| *n = n.wrapping_add(1));
                ctx.practice.spar_pgn.set(String::new());
                ctx.practice.spar_thinking.set(false);
                ctx.practice.spar_finished.set(false);
                ctx.practice
                    .spar_color
                    .set(if self.flipped { "black" } else { "white" }.to_string());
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
    Puzzle,
    Repertoire,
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

/// Device-local bookmarks use the actual database path, never its display name.
fn bookmark_key(ctx: AppState) -> Option<String> {
    ctx.library
        .db_list
        .with(|l| model::open_database(l))
        .map(|path| format!("rbc:positions:v1:{path}"))
}

pub fn bookmark(ctx: AppState, doc: Document) {
    let Some(key) = bookmark_key(ctx) else { return };
    let mut saved: Vec<Document> = crate::store::get_json(&key).unwrap_or_default();
    saved.retain(|d| d != &doc);
    saved.insert(0, doc);
    persist(ctx, &key, &saved);
}

fn persist(ctx: AppState, key: &str, docs: &[Document]) {
    crate::store::set_json(key, docs);
    let ok = crate::store::get_json::<Vec<Document>>(key).as_deref() == Some(docs);
    ctx.shell
        .bookmark_revision
        .update(|n| *n = n.wrapping_add(1));
    ctx.shell.status.set(
        i18n::t(
            &ctx.settings.language.get_untracked(),
            if ok {
                "handoff.updated"
            } else {
                "handoff.storage_error"
            },
        )
        .into(),
    );
}

pub fn bookmarks(ctx: AppState) -> impl IntoView {
    let t = move |key| move || i18n::t(&ctx.settings.language.get(), key);
    let saved = Memo::new(move |_| {
        ctx.shell.bookmark_revision.track();
        bookmark_key(ctx)
            .and_then(|k| crate::store::get_json::<Vec<Document>>(&k))
            .unwrap_or_default()
    });
    let drawer = ctx.assistant.drawer;
    view! {
        <details class="position-bookmarks">
            <summary>{t("handoff.saved")}" · "{move ||saved.with(Vec::len)}</summary>
            <p class="muted">{t("handoff.local")}</p>
            {move ||saved.get().into_iter().enumerate().map(|(index,doc)|{
                let ply=doc.ply;
                let title=doc.title.clone();
                let fen=doc.fen.clone();
                let restore=doc.clone();
                let compare=doc.clone();
                view!{
                    <div class="bookmark">
                        <strong>{title}" · "{move ||i18n::tf(&ctx.settings.language.get(),"handoff.ply",&[("n",ply.to_string())])}</strong>
                        <code>{fen}</code>
                        <button class="restore-line" on:click=move |_|{drawer.set("");restore.clone().analyze(ctx,true)}>{t("handoff.line")}</button>
                        <button class="restore-position" on:click=move |_|{drawer.set("");doc.clone().analyze(ctx,false)}>{t("position.snapshot")}</button>
                        <button class="compare-position" on:click=move |_|{
                            drawer.set("");
                            crate::handoff::compare(ctx,compare.clone());
                        }>{t("nav.compare")}</button>
                        <button class="forget-position" on:click=move |_|{
                            if let Some(key)=bookmark_key(ctx){
                                let mut docs=saved.get_untracked();
                                if index<docs.len(){docs.remove(index);persist(ctx,&key,&docs);}
                            }
                        }>{t("common.delete")}</button>
                    </div>
                }
            }).collect_view()}
        </details>
    }
}

pub fn compare(ctx: AppState, doc: Document) {
    ctx.shell.comparison.update(|pair| {
        if pair.len() >= 2 {
            pair.clear();
        }
        pair.push(doc);
    });
    ctx.shell
        .status
        .set(if ctx.shell.comparison.with_untracked(Vec::len) == 1 {
            i18n::t(&ctx.settings.language.get_untracked(), "handoff.pick").into()
        } else {
            String::new()
        });
}
pub fn comparison(ctx: AppState) -> impl IntoView {
    let pair = ctx.shell.comparison;
    let language = ctx.settings.language;
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    Effect::new(move || {
        let len = pair.with(Vec::len);
        if let Some(el) = dialog.get() {
            if len == 2 && !el.open() {
                let _ = el.show_modal();
            } else if len != 2 && el.open() {
                el.close();
            }
        }
    });
    view! {
        <dialog class="position-comparison" node_ref=dialog on:cancel=move |_:web_sys::Event|pair.set(Vec::new()) aria-label=move ||i18n::t(&language.get(),"nav.compare")>
            <div class="panel-head">
                <strong>{move ||i18n::t(&language.get(),"nav.compare")}</strong>
                <button on:click=move |_|pair.set(Vec::new())>{move ||i18n::t(&language.get(),"common.close")}</button>
            </div>
            {move ||pair.with(|docs|(docs.len()==2).then(||{
                let black=docs[0].flipped;
                view!{<div class="comparison-pair">
                    {docs.iter().cloned().map(|doc|{
                        let pgn=doc.position_pgn();
                        view!{<section>
                            <strong>{doc.title.clone()}</strong>
                            <crate::board::Board pgn=Signal::derive(move ||pgn.clone()) orientation=Signal::derive(move ||if black{"black".to_owned()}else{"white".to_owned()}) board_only=true read_only=true />
                            <code>{doc.fen.clone()}</code>
                            <button on:click=move |_|{pair.set(Vec::new());doc.clone().analyze(ctx,true)}>{i18n::t(&language.get(),"handoff.line")}</button>
                        </section>}
                    }).collect_view()}
                </div>}
            }))}
        </dialog>
    }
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
