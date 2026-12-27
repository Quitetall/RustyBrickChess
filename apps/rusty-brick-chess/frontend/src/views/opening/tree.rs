use super::*;
use rbc_wire::book::{Action, Book, Edit, ours, split};
use std::collections::{BTreeMap, VecDeque};

type Path = Vec<(String, String)>;

// One predecessor per position for jumps. Navigation keeps the actual path,
// including alternate orders and deliberate repetitions.
#[derive(Default)]
struct Index {
    parent: BTreeMap<String, (String, String)>,
    incoming: BTreeMap<String, Vec<(String, String)>>,
    gaps: Vec<String>,
}

impl Index {
    fn build(book: &Book, color: &str) -> Self {
        let mut index = Self::default();
        let mut pending = VecDeque::from(book.roots.clone());
        for k in &book.roots {
            index.parent.insert(k.clone(), Default::default());
        }
        while let Some(k) = pending.pop_front() {
            let node = &book.nodes[&k];
            if !node.terminal && node.moves.is_empty() && ours(&k, color) {
                index.gaps.push(k.clone());
            }
            for branch in &node.moves {
                let edge = (k.clone(), branch.san.clone());
                index
                    .incoming
                    .entry(branch.target.clone())
                    .or_default()
                    .push(edge.clone());
                if !index.parent.contains_key(&branch.target) {
                    index.parent.insert(branch.target.clone(), edge);
                    pending.push_back(branch.target.clone());
                }
            }
        }
        index
    }

    fn path(&self, key: &str) -> Path {
        let mut k = key;
        let mut path = vec![];
        while !k.is_empty() {
            let (parent, san) = &self.parent[k];
            path.push((k.to_owned(), san.clone()));
            k = parent;
        }
        path.reverse();
        path
    }
}

#[derive(Clone, Copy)]
struct Editor {
    id: i64,
    data: RwSignal<(Book, Index)>,
    path: RwSignal<Path>,
    note: RwSignal<String>,
    busy: RwSignal<bool>,
    error: RwSignal<String>,
    confirm: RwSignal<String>,
    tasks: Tasks,
    color: StoredValue<String>,
    ctx: StoredValue<AppState>,
}

impl Editor {
    fn go(self, path: Path) {
        let key = &path.last().unwrap().0;
        self.note
            .set(self.data.with_untracked(|(b, _)| b.nodes[key].note.clone()));
        self.confirm.set(String::new());
        self.path.set(path);
        self.error.set(String::new());
    }

    fn request(self, action: Option<Action>) {
        if self.busy.get_untracked() {
            return;
        }
        let ctx = self.ctx.get_value();
        let epoch = ctx.settings.database_epoch.get_untracked();
        let mut path = self.path.get_untracked();
        let edit = action.map(|action| Edit {
            revision: self.data.with_untracked(|(b, _)| b.revision),
            position: path.last().unwrap().0.clone(),
            action,
        });
        let played = match edit.as_ref().map(|e| &e.action) {
            Some(Action::Play(u)) => Some(u.clone()),
            _ => None,
        };
        self.busy.set(true);
        self.tasks.spawn(async move {
            let result = api::repertoire_book(self.id, edit).await;
            if self.busy.try_get_untracked().is_none()
                || ctx.settings.database_epoch.get_untracked() != epoch
            {
                return;
            }
            self.busy.set(false);
            match result {
                Ok(book) => {
                    let index = Index::build(&book, &self.color.get_value());
                    if let Some(uci) = played {
                        if let Some(m) = book.nodes[&path.last().unwrap().0]
                            .moves
                            .iter()
                            .find(|m| m.uci == uci)
                        {
                            path.push((m.target.clone(), m.san.clone()));
                        }
                    } else if path.windows(2).any(|w| {
                        !book
                            .nodes
                            .get(&w[0].0)
                            .is_some_and(|node| node.moves.iter().any(|m| m.target == w[1].0))
                    }) {
                        path = index.path(&path.last().unwrap().0);
                    } else if path.is_empty() {
                        path = index.path(&book.roots[0]);
                    }
                    self.data.set((book, index));
                    self.go(path);
                    if let Ok(list) = api::repertoires().await
                        && ctx.settings.database_epoch.get_untracked() == epoch
                    {
                        ctx.openings.reps.set(list);
                    }
                }
                Err(e) => {
                    self.error.set(e);
                    self.path.update(|_| {});
                }
            }
        });
    }

    fn play(self, uci: String) {
        let mut path = self.path.get_untracked();
        let found = self.data.with_untracked(|(b, _)| {
            b.nodes[&path.last().unwrap().0]
                .moves
                .iter()
                .find(|m| m.uci == uci)
                .cloned()
        });
        if let Some(m) = found {
            path.push((m.target, m.san));
            self.go(path);
        } else {
            self.request(Some(Action::Play(uci)));
        }
    }
}

fn label(path: &Path) -> String {
    let moves = path
        .iter()
        .skip(1)
        .map(|(_, s)| s.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    if moves.is_empty() {
        path[0].0.clone()
    } else {
        moves
    }
}

pub(super) fn editor(
    ctx: AppState,
    tasks: Tasks,
    selected: RwSignal<Option<(i64, u64)>>,
    id: i64,
    train: Callback<i64>,
) -> impl IntoView {
    let lang = ctx.settings.language;
    let t = move |k: &str| i18n::t(&lang.get(), k);
    let (name, color) = ctx.openings.reps.with_untracked(|rs| {
        rs.iter()
            .find(|r| r.id == id)
            .map(|r| (r.name.clone(), r.color.clone()))
            .unwrap_or_default()
    });
    let ed = Editor {
        id,
        data: RwSignal::new(Default::default()),
        path: RwSignal::new(vec![]),
        note: RwSignal::new(String::new()),
        busy: RwSignal::new(false),
        error: RwSignal::new(String::new()),
        confirm: RwSignal::new(String::new()),
        tasks,
        color: StoredValue::new(color.clone()),
        ctx: StoredValue::new(ctx),
    };
    ed.request(None);
    let dirty = move || {
        ed.path.with(|p| {
            p.last().is_some_and(|(k, _)| {
                ed.data
                    .with(|(b, _)| b.nodes.get(k).is_some_and(|n| n.note != ed.note.get()))
            })
        })
    };
    let locked = move || ed.busy.get() || dirty();
    let position = Signal::derive(move || {
        ed.path.with(|path| {
            path.last().map(|(k, _)| {
                let (variant, fen) = split(k);
                (format!("{fen} 0 1"), variant.to_string())
            })
        })
    });
    let flipped = RwSignal::new(color == "black");
    let limit = RwSignal::new(100usize);
    let content = move || {
        let path = ed.path.get();
        let (key, _) = path.last()?;
        ed.data.with(|(book,index)|{
            let node=book.nodes.get(key)?;
            let incoming=index.incoming.get(key).cloned().unwrap_or_default();
            let mine=ours(key,&ed.color.get_value());
            let summary=if node.terminal{"tree.end"}else if mine && node.moves.is_empty(){"tree.gap"}else if mine{"tree.ours"}else{"tree.theirs"};
            let jump=|k:&String|{
                let p=index.path(k);
                let name=label(&p);
                view!{<button class="tree-jump" on:click=move |_|ed.go(p.clone())>{name}</button>}
            };
            let saved=node.note.clone();
            Some(view!{
                <fieldset disabled=locked>
                    <div class="tree-trail">
                        {path.iter().enumerate().map(|(i,(_,san))|{
                            let title=if i==0{t("tree.start").to_string()}else{san.clone()};
                            view!{<button aria-current=(i+1==path.len()).to_string() on:click=move |_|ed.go(ed.path.with_untracked(|p|p[..=i].to_vec()))>{title}</button>}
                        }).collect_view()}
                    </div>
                    <div class="panel-head">
                        <strong>{t(summary)}</strong>
                        <button disabled=path.len().lt(&2) on:click=move |_|ed.go(ed.path.with_untracked(|p|p[..p.len()-1].to_vec()))>{t("tree.back")}</button>
                    </div>
                    {(incoming.len()>1).then(||view!{
                        <details class="tree-shared"><summary>{t("tree.shared")}" · "{incoming.len()}</summary>
                        {incoming.into_iter().map(|(parent,san)|{
                            let mut p=index.path(&parent);
                            p.push((key.clone(),san));
                            let name=label(&p);
                            view!{<button class="tree-jump" on:click=move |_|ed.go(p.clone())>{name}</button>}
                        }).collect_view()}</details>
                    })}
                    <div class="tree-lines">
                    {node.moves.iter().enumerate().map(|(i,m)|{
                        let u=StoredValue::new(m.uci.clone());
                        let refs=index.incoming.get(&m.target).map_or(0,Vec::len);
                        view!{
                            <div class="tree-line" data-uci=m.uci.clone()>
                                <button class="tree-step" on:click=move |_|ed.play(u.get_value())>
                                    <strong>{m.san.clone()}</strong>
                                    {(i==0).then(||t("tree.main"))}
                                    {(refs>1).then(||format!(" ↗ {refs}"))}
                                </button>
                                {(i>0).then(||view!{<button on:click=move |_|ed.request(Some(Action::Promote(u.get_value())))>{t("tree.promote")}</button>})}
                                <button on:click=move |_|ed.confirm.set(u.get_value())>{t("tree.remove")}</button>
                                {move ||(ed.confirm.get()==u.get_value()).then(||view!{
                                    <div class="tree-confirm">{t("tree.confirm")}
                                    <button on:click=move |_|ed.request(Some(Action::Remove(u.get_value())))>{t("tree.remove")}</button>
                                    <button on:click=move |_|ed.confirm.set(String::new())>{t("tree.cancel")}</button></div>
                                })}
                            </div>
                        }
                    }).collect_view()}
                    </div>
                    <span class="muted">{t("tree.hint")}</span>
                </fieldset>
                <label>{t("tree.note")}
                    <textarea rows="3" maxlength="4096" disabled=move ||ed.busy.get() prop:value=move ||ed.note.get() on:input=move |ev|ed.note.set(event_target_value(&ev))></textarea>
                </label>
                {move ||dirty().then({
                    let saved=saved.clone();
                    move ||view!{<div class="row-btns">
                    <button disabled=move ||ed.busy.get() on:click=move |_|ed.request(Some(Action::Note(ed.note.get_untracked())))>{t("tree.save")}</button>
                    <button disabled=move ||ed.busy.get() on:click=move |_|ed.note.set(saved.clone())>{t("tree.cancel")}</button>
                    </div>}
                })}
                <fieldset disabled=locked>
                    <details class="tree-gaps"><summary>{t("tree.gaps")}" · "{index.gaps.len()}</summary>
                        {index.gaps.iter().take(limit.get()).map(jump).collect_view()}
                        {(index.gaps.len()>limit.get()).then(||view!{<button on:click=move |_|limit.update(|n|*n+=100)>{t("tree.more")}</button>})}
                    </details>
                    {(book.roots.len()>1).then(||view!{<details><summary>{t("tree.roots")}" · "{book.roots.len()}</summary>
                        {book.roots.iter().map(jump).collect_view()}</details>})}
                </fieldset>
            }.into_any())
        })
    };
    view!{
        <div class="book-editor">
            <Board board_only=true pgn=Signal::derive(String::new) load_fen=position
                orientation=Signal::derive(move ||if flipped.get(){"black".to_owned()}else{"white".to_owned()})
                interaction_disabled=Signal::derive(move ||locked() || ed.path.with(Vec::is_empty))
                on_move=Callback::new(move |(uci,_,_)|ed.play(uci))/>
            <aside class="panel">
                <div class="panel-head">
                    <button disabled=locked on:click=move |_|selected.set(None)>{move ||t("openings.repertoires")}</button>
                    <button on:click=move |_|flipped.update(|v|*v=!*v)>{move ||t("tree.flip")}</button>
                    <button disabled=locked on:click=move |_|{ctx.openings.rep_feedback.set(String::new());train.run(id);} >{move ||t("openings.train")}</button>
                </div>
                <h2>{name}</h2>
                <span class="muted" role="status">{move ||ed.error.get()}{move ||ctx.openings.rep_feedback.get()}</span>
                {content}
            </aside>
        </div>
    }.into_any()
}
