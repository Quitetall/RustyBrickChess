//! A study board's moves: a comment and a mark on each move, and arrows and
//! circles kept with each position.
//!
//! Everything is stored in the board's own content, beside its moves:
//! `annotations` is `[{ply, nag, comment}]` where `ply` is the move's index
//! (0 is the first move), as the assistant's board tool writes it, and
//! `ply_shapes` maps a position (0 is the start, n is after n moves) to the
//! shapes drawn there. The server keeps keys it does not model, so older
//! builds carry `ply_shapes` through untouched.

use crate::latest::spawn_detached;
use brick_chess::Shape;
use leptos::prelude::*;
use serde_json::{Value, json};

use crate::api;
use crate::i18n;
use crate::review;

/// Starting comments live in the board PGN, separate from chapter prose.
pub fn at(content: &Value, ply: usize) -> (String, String) {
    match ply.checked_sub(1) {
        Some(i) => note(content, i),
        None => (
            content["notes_md"].as_str().unwrap_or_default().to_owned(),
            String::new(),
        ),
    }
}

/// The comment and mark on move `index`.
pub fn note(content: &Value, index: usize) -> (String, String) {
    content
        .get("annotations")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("ply").and_then(Value::as_u64) == Some(index as u64))
        })
        .map(|item| {
            let text = |key| {
                item.get(key)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            (text("comment"), text("nag"))
        })
        .unwrap_or_default()
}

/// Sets the comment and mark on move `index`; both empty removes the entry.
pub fn set_note(content: &mut Value, index: usize, comment: &str, nag: &str) {
    if !content.is_object() {
        *content = json!({});
    }
    let Some(obj) = content.as_object_mut() else {
        return;
    };
    let items = obj.entry("annotations").or_insert_with(|| json!([]));
    if !items.is_array() {
        *items = json!([]);
    }
    let Some(items) = items.as_array_mut() else {
        return;
    };
    let matching = |item: &Value| item.get("ply").and_then(Value::as_u64) == Some(index as u64);
    let mut item = items
        .iter()
        .position(matching)
        .map(|i| items.remove(i))
        .unwrap_or_else(|| json!({"ply":index}));
    if let Some(fields) = item.as_object_mut() {
        for (key, value) in [("comment", comment.trim()), ("nag", nag)] {
            if value.is_empty() {
                fields.remove(key);
            } else {
                fields.insert(key.into(), json!(value));
            }
        }
        if fields.len() > 1 {
            items.push(item);
            items.sort_by_key(|item| item.get("ply").and_then(Value::as_u64).unwrap_or(0));
        }
    }
}

/// The shapes drawn at position `pos`.
pub fn shapes_at(content: &Value, pos: usize) -> Vec<Shape> {
    content
        .get("ply_shapes")
        .and_then(|map| map.get(pos.to_string()))
        .and_then(|list| serde_json::from_value(list.clone()).ok())
        .unwrap_or_default()
}

/// Adds `shape` at position `pos`, or takes it away if it is there.
pub fn toggle_shape(content: &mut Value, pos: usize, shape: Shape) {
    let mut shapes = shapes_at(content, pos);
    match shapes.iter().position(|s| *s == shape) {
        Some(at) => {
            shapes.remove(at);
        }
        None => shapes.push(shape),
    }
    if !content.is_object() {
        *content = json!({});
    }
    let Some(obj) = content.as_object_mut() else {
        return;
    };
    let map = obj.entry("ply_shapes").or_insert_with(|| json!({}));
    if !map.is_object() {
        *map = json!({});
    }
    let Some(map) = map.as_object_mut() else {
        return;
    };
    if shapes.is_empty() {
        map.remove(&pos.to_string());
    } else {
        map.insert(
            pos.to_string(),
            serde_json::to_value(shapes).unwrap_or_default(),
        );
    }
    if map.is_empty() {
        obj.remove("ply_shapes");
    }
}

/// Where `line`, played on the board, parts from `stored`: the index of its
/// first different move, `stored.len()` when it only adds moves, or `None`
/// when it is the same line. Check and quality marks are not differences.
pub fn parting(stored: &[String], line: &[String]) -> Option<usize> {
    let plain = |san: &str| san.trim_end_matches(['+', '#', '!', '?']).to_owned();
    let common = stored
        .iter()
        .zip(line)
        .take_while(|(a, b)| plain(a) == plain(b))
        .count();
    (common < stored.len() || common < line.len()).then_some(common)
}

/// Makes the stored line its first `keep` moves followed by `line`'s moves
/// from there. The comments and marks on moves after `keep`, and the shapes
/// on positions after it, belonged to the moves it replaces and go with them.
pub fn set_line(content: &mut Value, line: &[String], keep: usize) {
    if !content.is_object() {
        *content = json!({});
    }
    let Some(obj) = content.as_object_mut() else {
        return;
    };
    let mut moves: Vec<Value> = obj
        .get("moves")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    moves.truncate(keep);
    moves.extend(line.iter().skip(moves.len()).map(|san| json!(san)));
    obj.insert("moves".into(), Value::Array(moves));
    if let Some(items) = obj.get_mut("annotations").and_then(Value::as_array_mut) {
        items.retain(|item| {
            item.get("ply")
                .and_then(Value::as_u64)
                .is_some_and(|ply| ply < keep as u64)
        });
    }
    if let Some(map) = obj.get_mut("ply_shapes").and_then(Value::as_object_mut) {
        map.retain(|pos, _| pos.parse::<usize>().is_ok_and(|pos| pos <= keep));
    }
}

/// "12. e4" for White's move, "12… e5" for Black's, counted from the board's
/// start FEN: its side to move and its move number.
pub fn move_label(start_fen: &str, index: usize, san: &str) -> String {
    format!("{} {san}", review::move_number(index, start_fen))
}

/// The study board's live content and revision, and how it is saved.
#[derive(Clone, Copy)]
pub struct Notes {
    pub board_id: RwSignal<Option<String>>,
    pub content: RwSignal<Value>,
    pub revision: RwSignal<i64>,
    pub message: RwSignal<String>,
    saving: StoredValue<bool>,
    status: RwSignal<&'static str>,
    undo: RwSignal<Vec<Value>>,
    redo: RwSignal<Vec<Value>>,
    again: StoredValue<bool>,
    /// Bumped by every `load`: a save's answer applies only to the load it was
    /// sent from.
    loads: StoredValue<u64>,
}

impl Notes {
    pub fn new(message: RwSignal<String>) -> Self {
        Self {
            board_id: RwSignal::new(None),
            content: RwSignal::new(Value::Null),
            revision: RwSignal::new(0),
            message,
            saving: StoredValue::new(false),
            status: RwSignal::new(""),
            undo: RwSignal::new(vec![]),
            redo: RwSignal::new(vec![]),
            again: StoredValue::new(false),
            loads: StoredValue::new(0),
        }
    }

    /// Takes a freshly loaded board as the one being written to.
    pub fn load(self, board: &api::Board, content: Value) {
        // A change still waiting to be sent belonged to the content this replaces.
        self.again.set_value(false);
        self.loads.update_value(|n| *n = n.wrapping_add(1));
        self.board_id.set(Some(board.id.clone()));
        self.revision.set(board.revision);
        self.content.set(content);
        self.reset_history();
        self.status.set("");
    }

    fn reset_history(self) {
        self.undo.update(Vec::clear);
        self.redo.update(Vec::clear);
    }

    // History never crosses a line edit, a board change or a new revision load.
    fn checkpoint(self, stack: RwSignal<Vec<Value>>) {
        stack.update(|history| {
            if history.len() >= 32 {
                history.remove(0);
            }
            history.push(self.content.get_untracked());
        });
    }

    fn restore(self, from: RwSignal<Vec<Value>>, to: RwSignal<Vec<Value>>) {
        if let Some(previous) = from.try_update(Vec::pop).flatten() {
            self.checkpoint(to);
            self.change(|content| *content = previous);
        }
    }

    pub fn annotate(self, edit: impl FnOnce(&mut Value)) {
        self.checkpoint(self.undo);
        self.redo.update(Vec::clear);
        self.change(edit);
    }

    pub fn replace_line(self, line: &[String], keep: usize) {
        self.reset_history();
        self.change(|c| set_line(c, line, keep));
    }

    /// Changes the content and saves it. Saves run one at a time; a change
    /// made while one is on its way is sent when it lands, to the board then
    /// open, at that board's revision.
    pub fn change(self, edit: impl FnOnce(&mut Value)) {
        self.content.update(edit);
        self.status.set("author.saving");
        if self.saving.get_value() {
            self.again.set_value(true);
            return;
        }
        if self.board_id.with_untracked(Option::is_none) {
            return;
        }
        self.saving.set_value(true);
        // Outlives the view: a write is finished even if the view closes.
        spawn_detached(self.save(api::update_board));
    }

    /// Sends the open board's content with `put`, and again for every change
    /// made while a send was on its way.
    async fn save(self, put: impl AsyncFn(&str, i64, &str) -> Result<api::Board, String>) {
        // The save finishes after the editor closes; the editor's state
        // may be gone by then, so every read is a try_ read.
        loop {
            let _ = self.again.try_set_value(false);
            // `load` sets the board, its revision and its content at once,
            // so reading them together always gives one board's values.
            let (Some(Some(id)), Some(body), Some(revision), Some(load)) = (
                self.board_id.try_get_untracked(),
                self.content.try_with_untracked(Value::to_string),
                self.revision.try_get_untracked(),
                self.loads.try_get_value(),
            ) else {
                break;
            };
            let answer = put(&id, revision, &body).await;
            // A board loaded meanwhile (another one, or this one again) keeps
            // its own revision, and a change made on it still has to be sent.
            let reloaded = self.loads.try_get_value() != Some(load);
            match answer {
                Ok(saved) if !reloaded => {
                    self.revision.set(saved.revision);
                    if !self.again.get_value() {
                        self.status.set("author.saved");
                    }
                }
                Ok(_) => {}
                Err(error) => {
                    let _ = self.message.try_set(error);
                    if !reloaded {
                        self.status.set("author.failed");
                    }
                    // Sent again at the same revision, it would fail the same way.
                    if !reloaded {
                        break;
                    }
                }
            }
            if !self.again.try_get_value().unwrap_or(false) {
                break;
            }
        }
        let _ = self.saving.try_set_value(false);
    }
}

/// The comment box and mark palette for the move the board is on.
pub fn editor(
    language: RwSignal<String>,
    notes: Notes,
    moves: RwSignal<Vec<String>>,
    start_fen: Signal<String>,
    ply: RwSignal<usize>,
    read_only: Signal<bool>,
) -> impl IntoView {
    let t = move |key: &'static str| i18n::t(&language.get(), key);
    // The move the board shows: the last one played to reach this position.
    let index = move || {
        ply.get()
            .checked_sub(1)
            .filter(|i| *i < moves.with(Vec::len))
    };
    let current = move || notes.content.with(|c| at(c, ply.get()));
    let disabled = move || read_only.get();
    view!{
        <div class="move-note" data-move-index=move ||index().map(|i|i.to_string()).unwrap_or_default()>
            <div class="annotation-actions">
                <button class="note-undo" disabled=move ||disabled() || notes.undo.with(Vec::is_empty)
                    on:click=move |_|notes.restore(notes.undo,notes.redo)>{move ||t("author.undo")}</button>
                <button class="note-redo" disabled=move ||disabled() || notes.redo.with(Vec::is_empty)
                    on:click=move |_|notes.restore(notes.redo,notes.undo)>{move ||t("author.redo")}</button>
                <span role="status" class="annotation-state">{move ||t(notes.status.get())}</span>
            </div>
            <label class="move-note-label">
                {move ||match index(){
                    None=>t("author.start").to_owned(),
                    Some(i)=>{
                        let san=moves.with(|m|m.get(i).cloned().unwrap_or_default());
                        i18n::tf(&language.get(),"study.comment_on",&[("move",move_label(&start_fen.get(),i,&san))])
                    }
                }}
                <textarea class="move-comment" rows="3"
                    placeholder=move ||t("study.comment_placeholder")
                    prop:value=move ||current().0
                    disabled=disabled
                    on:change=move |ev|{
                        if disabled(){return;}
                        let text=event_target_value(&ev);
                        let pos=ply.get_untracked();
                        notes.annotate(|c|match pos.checked_sub(1){
                            Some(i)=>{let (_,nag)=note(c,i);set_note(c,i,&text,&nag);}
                            None=>{c["notes_md"]=json!(text.trim());}
                        });
                    }></textarea>
            </label>
            {move ||index().map(|i|crate::views::annotation::palette(language,read_only,
                move |_,g|current().1.split_whitespace().any(|m|m==g),
                move |n,g|notes.annotate(|c|{
                    let (comment,nag)=note(c,i);
                    set_note(c,i,&comment,&crate::views::annotation::toggle(&nag,n,g));
                })))}
            <div class="annotation-actions">
                <span class="muted move-note-hint">{move ||t("study.shapes_hint")}</span>
                <button class="clear-diagram" disabled=disabled
                    hidden=move ||notes.content.with(|c|shapes_at(c,ply.get()).is_empty())
                    on:click=move |_|{
                        let key=ply.get_untracked().to_string();
                        notes.annotate(|c|{if let Some(map)=c["ply_shapes"].as_object_mut(){map.remove(&key);}});
                    }>{move ||t("author.clear")}</button>
            </div>
        </div>
    }.into_any()
}

/// One entry per annotated position, including diagrams without text.
pub(super) fn index_view(page: super::Page) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let t = move |key| page.t(key);
    let rows = Memo::new(move |_| {
        let moves = page.board_moves.get();
        let start = page
            .board
            .with(|b| b.as_ref().map(|b| b.start_fen.clone()).unwrap_or_default());
        page.move_notes.content.with(|c| {
            let mut entries = std::collections::BTreeMap::new();
            let intro = at(c, 0).0;
            if !intro.is_empty() {
                entries.insert(0, (intro, String::new(), false));
            }
            for item in c["annotations"].as_array().into_iter().flatten() {
                if let Some(i) = item["ply"]
                    .as_u64()
                    .and_then(|i| usize::try_from(i).ok())
                    .filter(|i| *i < moves.len())
                {
                    let field = |key: &str| item[key].as_str().unwrap_or_default().to_owned();
                    entries.insert(i + 1, (field("comment"), field("nag"), false));
                }
            }
            if let Some(shapes) = c["ply_shapes"].as_object() {
                for (key, items) in shapes {
                    if let Ok(pos) = key.parse::<usize>()
                        && pos <= moves.len()
                        && items.as_array().is_some_and(|a| !a.is_empty())
                    {
                        entries.entry(pos).or_default().2 = true;
                    }
                }
            }
            entries
                .into_iter()
                .map(|(pos, (text, nag, diagram))| {
                    let label = pos
                        .checked_sub(1)
                        .map(|i| move_label(&start, i, &moves[i]))
                        .unwrap_or_else(|| t("author.start").to_owned());
                    (pos, label, text, nag, diagram)
                })
                .collect::<Vec<_>>()
        })
    });
    view!{
        <section class="annotation-index" hidden=move ||rows.with(Vec::is_empty)>
            <input class="annotation-search" type="search" placeholder=move ||t("author.search")
                aria-label=move ||t("author.search") on:input=move |ev|query.set(event_target_value(&ev))/>
            <ul class="annotation-rows" aria-label=move ||t("study.comments")>
                {move ||{
                    let needle=query.get().trim().to_lowercase();
                    rows.get().into_iter().filter_map(|(pos,label,text,nag,diagram)|{
                        let badge=if diagram{t("author.diagram")}else{""};
                        if !format!("{label} {nag} {text} {badge}").to_lowercase().contains(&needle){return None;}
                        Some(view!{
                            <li class="annotation-row">
                                <button type="button" class="link annotation-move" data-position=pos
                                    aria-current=move ||(page.board_ply.get()==pos).to_string()
                                    on:click=move |_|page.goto_ply.set(Some(pos))>{label}" "{nag}" "{badge}</button>
                                <span class="annotation-text">{text}</span>
                            </li>
                        })
                    }).collect_view()
                }}
            </ul>
        </section>
    }.into_any()
}

#[cfg(test)]
mod annotation_tests {
    use super::*;
    #[test]
    fn editing_keeps_unmodelled_fields_and_the_intro() {
        let mut c = json!({"notes_md":"Plan","annotations":[{"ply":0,"comment":"old","clock":60}]});
        set_note(&mut c, 0, "new", "! +=");
        assert_eq!(at(&c, 0).0, "Plan");
        assert_eq!(at(&c, 1), ("new".into(), "! +=".into()));
        assert_eq!(c["annotations"][0]["clock"], 60);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_set_changed_and_removed_by_move_index() {
        let mut content =
            json!({"moves": ["e4", "e5"], "annotations": [{"ply": 0, "comment": "old"}]});
        assert_eq!(note(&content, 0), ("old".into(), String::new()));
        set_note(&mut content, 1, "  a reply ", "!?");
        set_note(&mut content, 0, "new", "");
        assert_eq!(note(&content, 1), ("a reply".into(), "!?".into()));
        assert_eq!(note(&content, 0), ("new".into(), String::new()));
        assert_eq!(content["annotations"][0]["ply"], 0, "kept in move order");
        set_note(&mut content, 0, " ", "");
        assert_eq!(
            content["annotations"].as_array().unwrap().len(),
            1,
            "an empty note is removed"
        );
        assert_eq!(content["moves"], json!(["e4", "e5"]), "other keys are kept");
    }

    #[test]
    fn shapes_toggle_per_position() {
        let mut content = json!({});
        let arrow = Shape::Arrow {
            from: "e2".into(),
            to: "e4".into(),
            color: "green".into(),
        };
        toggle_shape(&mut content, 3, arrow.clone());
        assert_eq!(shapes_at(&content, 3), vec![arrow.clone()]);
        assert!(shapes_at(&content, 2).is_empty());
        toggle_shape(&mut content, 3, arrow);
        assert!(shapes_at(&content, 3).is_empty());
        assert!(content.get("ply_shapes").is_none(), "nothing left, no key");
    }

    fn sans(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn a_played_line_parts_where_its_moves_first_differ() {
        let stored = sans("e4 e5 Nf3+ Nc6");
        assert_eq!(
            parting(&stored, &sans("e4 e5 Nf3 Nc6")),
            None,
            "marks differ only"
        );
        assert_eq!(parting(&stored, &sans("e4 e5 Nf3 Nc6 Bb5")), Some(4));
        assert_eq!(parting(&stored, &sans("e4 e5 Bc4")), Some(2));
        assert_eq!(parting(&[], &sans("d4")), Some(0));
    }

    #[test]
    fn a_new_line_drops_the_notes_of_the_moves_it_replaces() {
        let mut content = json!({
            "moves": ["e4", "e5", "Nf3+", "Nc6"],
            "annotations": [{"ply": 1, "comment": "kept"}, {"ply": 2, "nag": "!"}, {"ply": 3, "comment": "gone"}],
            "ply_shapes": {"0": [], "2": [{"kind": "circle", "square": "e5", "color": "red"}], "3": [], "4": []},
            "notes_md": "kept too"
        });
        set_line(&mut content, &sans("e4 e5 Bc4"), 2);
        assert_eq!(content["moves"], json!(["e4", "e5", "Bc4"]));
        assert_eq!(
            content["annotations"],
            json!([{"ply": 1, "comment": "kept"}])
        );
        let positions: Vec<&String> = content["ply_shapes"].as_object().unwrap().keys().collect();
        assert_eq!(
            positions,
            ["0", "2"],
            "the position the lines share keeps its shapes"
        );
        assert_eq!(content["notes_md"], "kept too");

        // Adding a move keeps the stored moves as they were written.
        set_line(&mut content, &sans("e4 e5 Bc4 Nf6"), 3);
        assert_eq!(content["moves"], json!(["e4", "e5", "Bc4", "Nf6"]));
        let mut empty = json!({});
        set_line(&mut empty, &sans("d4"), 0);
        assert_eq!(empty, json!({"moves": ["d4"]}));
    }

    #[test]
    fn move_labels_count_from_the_start_position() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        assert_eq!(move_label(start, 0, "e4"), "1. e4");
        assert_eq!(move_label(start, 3, "Nc6"), "2… Nc6");
        let black = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
        assert_eq!(move_label(black, 0, "e5"), "1… e5");
        assert_eq!(move_label(black, 1, "Nf3"), "2. Nf3");
        let late = "8/8/8/8/8/8/k7/K7 b - - 0 30";
        assert_eq!(move_label(late, 0, "Kb1"), "30… Kb1");
        assert_eq!(move_label(late, 1, "Ka3"), "31. Ka3");
    }

    fn board(id: &str, revision: i64) -> api::Board {
        api::Board {
            id: id.to_owned(),
            kind: "study".to_owned(),
            variant: "standard".to_owned(),
            revision,
            mutability: "mutable".to_owned(),
            lifecycle: "draft".to_owned(),
            content_json: "{}".to_owned(),
            ..Default::default()
        }
    }

    /// Runs a save to its end; its sends never wait.
    fn run(save: impl Future<Output = ()>) {
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(std::pin::pin!(save).poll(&mut cx).is_ready());
    }

    /// Saves board A, during which `meanwhile` runs; A's save fails, and later
    /// sends succeed. Returns the board and revision of each send.
    fn fail_first_save(notes: Notes, meanwhile: impl Fn()) -> Vec<(String, i64)> {
        notes.load(&board("a", 3), json!({}));
        notes.saving.set_value(true);
        let sent = std::cell::RefCell::new(Vec::new());
        run(notes.save(async |id: &str, revision, _body: &str| {
            sent.borrow_mut().push((id.to_owned(), revision));
            if id == "a" && revision == 3 {
                meanwhile();
                return Err("conflict".to_owned());
            }
            Ok(board(id, revision + 1))
        }));
        assert!(!notes.saving.get_value());
        assert_eq!(notes.message.get_untracked(), "conflict");
        sent.into_inner()
    }

    #[test]
    fn a_change_on_a_board_opened_during_a_failed_save_is_still_sent() {
        Owner::new().with(|| {
            let notes = Notes::new(RwSignal::new(String::new()));
            let sent = fail_first_save(notes, || {
                notes.load(&board("b", 7), json!({}));
                notes.change(|c| set_note(c, 0, "on b", ""));
            });
            assert_eq!(sent, [("a".to_owned(), 3), ("b".to_owned(), 7)]);
            assert_eq!(notes.revision.get_untracked(), 8);
        });
    }

    #[test]
    fn a_failed_save_is_not_sent_again_at_the_same_revision() {
        Owner::new().with(|| {
            let notes = Notes::new(RwSignal::new(String::new()));
            let sent = fail_first_save(notes, || notes.change(|c| set_note(c, 0, "on a", "")));
            assert_eq!(sent, [("a".to_owned(), 3)]);
            assert_eq!(notes.revision.get_untracked(), 3);
        });
    }
}
