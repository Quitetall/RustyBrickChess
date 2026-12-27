//! The visible page and selection share the database identity returned with
//! the rows. A page request must never retarget an existing selection.
use super::AppState;
use crate::{api, handlers, i18n, latest::spawn_detached, model};
use leptos::prelude::*;
use rbc_wire::bulk::MAX_SELECTION;
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
pub struct Browse {
    pub extra: RwSignal<api::Extra>,
    pub offset: RwSignal<usize>,
    pub trash: RwSignal<bool>,
    duplicates: RwSignal<bool>,
    pub partial: RwSignal<bool>,
    pub selected: RwSignal<BTreeSet<i64>>,
    file: RwSignal<String>,
    anchor: StoredValue<Option<i64>>,
    pub loading: RwSignal<bool>,
    pub busy: RwSignal<bool>,
    message: RwSignal<String>,
}

impl Browse {
    pub(super) fn new() -> Self {
        Self {
            extra: RwSignal::new(Default::default()),
            offset: RwSignal::new(0),
            trash: RwSignal::new(false),
            duplicates: RwSignal::new(false),
            partial: RwSignal::new(false),
            selected: RwSignal::new(BTreeSet::new()),
            file: RwSignal::new(String::new()),
            anchor: StoredValue::new(None),
            loading: RwSignal::new(false),
            busy: RwSignal::new(false),
            message: RwSignal::new(String::new()),
        }
    }
    fn deselect(self) {
        self.selected.set(BTreeSet::new());
        self.anchor.set_value(None);
    }
    pub fn clear(self) {
        self.extra.set(Default::default());
        self.offset.set(0);
        self.trash.set(false);
        self.duplicates.set(false);
        self.partial.set(false);
        self.deselect();
        self.file.set(String::new());
        self.message.set(String::new());
        self.busy.set(false);
        self.loading.set(false);
    }
    pub fn list(self, ctx: AppState, filters: api::Filters, offset: usize, append: bool) {
        self.fetch(ctx, filters, offset, append, false)
    }
    pub fn position(self, ctx: AppState, filters: api::Filters, partial: bool) {
        self.fetch(ctx, filters, 0, false, partial)
    }
    fn fetch(
        self,
        ctx: AppState,
        filters: api::Filters,
        offset: usize,
        append: bool,
        partial: bool,
    ) {
        let l = ctx.library;
        let ticket = l.library_page.ticket();
        self.loading.set(true);
        spawn_detached(async move {
            let result = if let Some((fen, variant)) = filters.position.as_ref().filter(|_| partial)
            {
                api::partial_page(fen, variant).await
            } else {
                api::library_page(&filters, offset).await
            };
            if !ticket.current() {
                return;
            }
            self.loading.set(false);
            match result {
                Ok((page, file)) => {
                    let same = self.file.with_untracked(|f| *f == file)
                        && l.listed.with_value(|old| *old == filters)
                        && partial == self.partial.get_untracked();
                    if offset > 0 && self.file.with_untracked(|s| !s.is_empty() && *s != file) {
                        self.clear();
                        l.games.set(vec![]);
                        l.total.set(0);
                        self.message.set(
                            i18n::t(
                                &ctx.settings.language.get_untracked(),
                                "api.database_switched",
                            )
                            .to_owned(),
                        );
                        return;
                    }
                    if !same {
                        self.deselect();
                        self.message.set(String::new());
                    }
                    if self.file.get_untracked() != file {
                        self.file.set(file);
                    }
                    self.anchor.set_value(None);
                    self.trash.set(filters.trash);
                    self.duplicates.set(filters.extra.duplicates);
                    self.partial.set(partial);
                    if filters.position.is_some() {
                        ctx.shell.status.set(
                            i18n::t(&ctx.settings.language.get_untracked(), "status.m19").into(),
                        );
                    }
                    if offset > 0 && page.games.is_empty() {
                        self.fetch(
                            ctx,
                            filters,
                            ((page.total.max(1) as usize - 1) / api::PAGE) * api::PAGE,
                            false,
                            partial,
                        );
                        return;
                    }
                    l.listed.set_value(filters);
                    if append
                        && same
                        && page.total == l.total.get_untracked()
                        && page.total <= 200
                        && l.games.with_untracked(Vec::len) == offset
                        && self.offset.get_untracked() == 0
                    {
                        l.games.update(|g| g.extend(page.games));
                    } else {
                        self.offset.set(offset);
                        l.games.set(page.games);
                    }
                    l.total.set(page.total);
                }
                Err(e) => {
                    self.message.set(e.clone());
                    ctx.shell.status.set(e);
                }
            }
        });
    }
    fn page(self, ctx: AppState, index: usize) {
        let last = (ctx.library.total.get_untracked().max(1) as usize - 1) / api::PAGE;
        self.list(
            ctx,
            ctx.library.listed.get_value(),
            index.min(last) * api::PAGE,
            false,
        );
    }
    pub fn toggle(self, ctx: AppState, id: i64, range: bool) {
        let anchor = self.anchor.get_value();
        let mut ids = vec![id];
        if range && let Some(first) = anchor {
            ctx.library.games.with_untracked(|games| {
                let at = |key| games.iter().position(|g| g.id == key);
                if let (Some(a), Some(b)) = (at(first), at(id)) {
                    ids = games[a.min(b)..=a.max(b)].iter().map(|g| g.id).collect();
                }
            });
        }
        self.anchor.set_value(Some(id));
        let add = self.selected.with_untracked(|s| !s.contains(&id));
        self.mark(ctx, ids, add);
    }
    fn mark(self, ctx: AppState, ids: Vec<i64>, add: bool) {
        if self.busy.get_untracked() || self.loading.get_untracked() {
            return;
        }
        let mut selection = self.selected.get_untracked();
        for id in ids {
            if add {
                selection.insert(id);
            } else {
                selection.remove(&id);
            }
        }
        if selection.len() > MAX_SELECTION {
            self.message
                .set(i18n::t(&ctx.settings.language.get_untracked(), "bulk.limit").into());
        } else {
            self.selected.set(selection);
            self.message.set(String::new());
        }
    }
    fn run(self, ctx: AppState, action: api::BulkAction) {
        use api::BulkAction::*;
        if self.busy.get_untracked() || self.loading.get_untracked() {
            return;
        }
        let ids: Vec<_> = self.selected.get_untracked().into_iter().collect();
        if ids.is_empty() {
            return;
        }
        let file = self.file.get_untracked();
        let lang = ctx.settings.language.get_untracked();
        let question = match action {
            Trash => Some("bulk.confirm"),
            Merge => Some("bulk.confirm_merge"),
            _ => None,
        };
        if let Some(key) = question {
            let message = i18n::tf(&lang, key, &[("n", ids.len().to_string())]);
            if !web_sys::window()
                .and_then(|w| w.confirm_with_message(&message).ok())
                .unwrap_or(false)
            {
                return;
            }
        }
        let epoch = ctx.settings.database_epoch.get_untracked();
        let filters = ctx.library.listed.get_value();
        let filters_are_trash = filters.trash;
        let partial = self.partial.get_untracked();
        // Any navigation after this write starts takes precedence over its refresh.
        let page_ticket = ctx.library.library_page.ticket();
        self.busy.set(true);
        self.message.set(String::new());
        spawn_detached(async move {
            let answer = api::bulk(ids, action, &file).await;
            if ctx.settings.database_epoch.get_untracked() != epoch {
                return;
            }
            self.busy.set(false);
            match answer {
                Err(e) => self.message.set(e),
                Ok(receipt) => {
                    if let Some(pgn) = receipt.pgn {
                        model::download("RBC-selection.pgn", &pgn);
                    } else {
                        if !receipt.removed.is_empty() {
                            handlers::forget_removed(ctx, &receipt.removed);
                        }
                        if page_ticket.current()
                            && self.file.get_untracked() == file
                            && ctx.library.listed.get_value() == filters
                        {
                            self.deselect();
                            // Preserve the applied query even if the user has typed another filter.
                            let offset = self.offset.get_untracked();
                            self.fetch(ctx, filters, offset, false, partial);
                        }
                        ctx.library.home_refresh.update(|v| *v += 1);
                        if let Ok(list) = api::collections().await
                            && ctx.settings.database_epoch.get_untracked() == epoch
                        {
                            ctx.library.collections.set(list);
                        }
                        if !receipt.removed.is_empty() || filters_are_trash {
                            if let Ok(list) = api::players().await
                                && ctx.settings.database_epoch.get_untracked() == epoch
                            {
                                ctx.library.players.set(list);
                            }
                            if let Ok(list) = api::events().await
                                && ctx.settings.database_epoch.get_untracked() == epoch
                            {
                                ctx.library.events.set(list);
                            }
                            if let Ok(stats) = api::stats().await
                                && ctx.settings.database_epoch.get_untracked() == epoch
                            {
                                ctx.library.stats.set(stats);
                            }
                        }
                    }
                    if ctx.settings.database_epoch.get_untracked() == epoch {
                        self.message.set(i18n::tf(
                            &lang,
                            "bulk.done",
                            &[("n", receipt.changed.to_string())],
                        ));
                    }
                }
            }
        });
    }
}

pub(super) fn filters(ctx: AppState) -> impl IntoView {
    let extra = ctx.library.browse().extra;
    let tr = move |key: &'static str| i18n::t(&ctx.settings.language.get(), key);
    view! {
    <div class="bulk-filters">
    <label>{move||tr("common.white")}<input class="filter-white" prop:value=move||extra.get().white on:input=move|ev|extra.update(|v|v.white=event_target_value(&ev))/></label>
    <label>{move||tr("common.black")}<input class="filter-black" prop:value=move||extra.get().black on:input=move|ev|extra.update(|v|v.black=event_target_value(&ev))/></label>
    <label>{move||tr("bulk.min")}<input type="number" min="0" class="filter-min" prop:value=move||extra.get().min on:input=move|ev|extra.update(|v|v.min=event_target_value(&ev))/></label>
    <label>{move||tr("bulk.max")}<input type="number" min="0" class="filter-max" prop:value=move||extra.get().max on:input=move|ev|extra.update(|v|v.max=event_target_value(&ev))/></label>
    <label>{move||tr("bulk.tag")}<input class="filter-tag" prop:value=move||extra.get().tag on:input=move|ev|extra.update(|v|v.tag=event_target_value(&ev))/></label>
    <label>{move||tr("bulk.review")}<select class="filter-review" prop:value=move||extra.get().review on:change=move|ev|extra.update(|v|v.review=event_target_value(&ev))>
    <option value="">{move||tr("db.any")}</option><option value="yes">{move||tr("bulk.reviewed")}</option><option value="no">{move||tr("bulk.unreviewed")}</option>
    </select></label>
    <label class="checkline"><input type="checkbox" class="filter-duplicates" prop:checked=move||extra.get().duplicates on:change=move|ev|extra.update(|v|v.duplicates=event_target_checked(&ev)) />{move||tr("bulk.duplicates")}</label>
    </div>
    }
}

pub(super) fn toolbar(ctx: AppState) -> impl IntoView {
    use api::BulkAction::*;
    let l = ctx.library;
    let b = l.browse();
    let lang = ctx.settings.language;
    let tr = move |key: &'static str| i18n::t(&lang.get(), key);
    let selected = b.selected;
    let count = move || selected.with(BTreeSet::len);
    let page = move || b.offset.get() / api::PAGE;
    let last = move || (l.total.get().max(1) as usize - 1) / api::PAGE;
    let locked = move || b.busy.get() || b.loading.get();
    let all = move || {
        l.games.with(|games| {
            !games.is_empty() && selected.with(|ids| games.iter().all(|g| ids.contains(&g.id)))
        })
    };
    let collection = RwSignal::new(0i64);
    let tag = RwSignal::new(String::new());
    let operation = RwSignal::new("add".to_string());
    Effect::new(move |_| {
        b.file.track();
        collection.set(0);
        tag.set(String::new());
        operation.set("add".to_owned());
    });
    let apply = move |_| {
        let id = collection.get_untracked();
        let label = tag.get_untracked();
        let action = match operation.get_untracked().as_str() {
            "remove" => Remove { collection: id },
            "tag" => Tag { tag: label },
            "untag" => Untag { tag: label },
            "merge" => Merge,
            "trash" => Trash,
            "export" => Export,
            _ => Add { collection: id },
        };
        b.run(ctx, action);
    };
    let collecting = move || matches!(operation.get().as_str(), "add" | "remove");
    let tagging = move || matches!(operation.get().as_str(), "tag" | "untag");
    let action_disabled = move || {
        locked()
            || count() == 0
            || (collecting() && collection.get() == 0)
            || (tagging() && tag.get().trim().is_empty())
            || (operation.get() == "merge" && count() < 2)
    };
    view! {
    <div class="bulk-bar">
    <div class="bulk-controls">
    <label class="page-check" title=move||tr("bulk.hint")><input type="checkbox" class="select-page" prop:checked=all disabled=move||locked()||l.games.with(Vec::is_empty)
    on:change=move|ev|b.mark(ctx,l.games.with_untracked(|g|g.iter().map(|game|game.id).collect()),event_target_checked(&ev))/>
    {move||tr("bulk.page")}</label>
    <button type="button" class="bulk-trash" aria-pressed=move||b.trash.get().to_string() disabled=locked on:click=move |_|{
    if b.trash.get_untracked(){handlers::reload(ctx)()}else{b.list(ctx,api::Filters{trash:true,..Default::default()},0,false)}
    }>{move||tr(if b.trash.get(){"bulk.return"}else{"bulk.trash"})}</button>
    {saved(ctx)}
    {move||(!b.partial.get()&&l.total.get()>200).then(||view!{
    <div class="page-jump">
    <button class="page-prev" disabled=move||locked()||page()==0 on:click=move |_|b.page(ctx,page().saturating_sub(1)) aria-label=move||tr("bulk.prev")>"‹"</button>
    <input type="number" min="1" disabled=locked max=move||{last()+1} aria-label=move||tr("bulk.jump") prop:value=move||(page()+1).to_string()
    on:change=move|ev|{if let Ok(n)=event_target_value(&ev).parse::<usize>(){b.page(ctx,n.saturating_sub(1))}} />
    <span>"/ "{move||last()+1}</span>
    <button class="page-next" disabled=move||{locked()||page()>=last()} on:click=move |_|b.page(ctx,page()+1) aria-label=move||tr("bulk.next")>"›"</button>
    </div>
    })}
    </div>
    <small class="muted" hidden=move||!b.duplicates.get()>{move||tr("bulk.match")}</small>
    <div hidden=move||!b.trash.get() class="trash-note">{move||tr("bulk.trash_hint")}</div>
    <div class="bulk-actions" hidden=move||count()==0>
    <strong>{move||i18n::tf(&lang.get(),"bulk.selected",&[("n",count().to_string())])}</strong>
    <button class="bulk-clear" disabled=locked on:click=move |_|b.deselect()>{move||tr("bulk.clear")}</button>
    <button class="bulk-restore" hidden=move||!b.trash.get() disabled=locked on:click=move |_|b.run(ctx,Restore)>{move||tr("bulk.restore")}</button>
    <div class="bulk-choices" hidden=move||b.trash.get()>
    <select class="bulk-operation" aria-label=move||tr("bulk.action") prop:value=move||operation.get() on:change=move|ev|operation.set(event_target_value(&ev))>
    { [("add","bulk.add"),("remove","bulk.remove"),("tag","bulk.tag_add"),("untag","bulk.untag"),("export","bulk.export"),("merge","bulk.merge"),("trash","bulk.delete")].into_iter().map(|(id,key)|view!{<option value=id>{move||tr(key)}</option>}).collect_view() }
    </select>
    <select class="bulk-collection" hidden=move||!collecting() aria-label=move||tr("bulk.collection") prop:value=move||collection.get().to_string() on:change=move|ev|collection.set(event_target_value(&ev).parse().unwrap_or_default())>
    <option value="0">{move||tr("bulk.collection")}</option>
    {move||l.collections.get().into_iter().map(|c|view!{<option value=c.id.to_string() selected=collection.get()==c.id>{c.name}</option>}).collect_view()}
    </select>
    <input class="bulk-tag" hidden=move||!tagging() maxlength="48" aria-label=move||tr("bulk.tag") placeholder=move||tr("bulk.tag") prop:value=move||tag.get() on:input=move|ev|tag.set(event_target_value(&ev))/>
    <button class="bulk-apply" disabled=action_disabled on:click=apply>{move||tr(if b.busy.get(){"bulk.working"}else{"bulk.apply"})}</button>
    </div>
    </div>
    <small class="muted" hidden=move||{!b.partial.get()||l.total.get()<500}>{move||tr("bulk.partial")}</small>
    <div role="status" class="bulk-message">{move||b.message.get()}</div>
    </div>
    }
}

type Searches = std::collections::BTreeMap<String, (api::Filters, bool)>;

fn saved(ctx: AppState) -> impl IntoView {
    let l = ctx.library;
    let b = l.browse();
    let lang = ctx.settings.language;
    let tr = move |key: &'static str| i18n::t(&lang.get(), key);
    let name = RwSignal::new(String::new());
    let entries = RwSignal::new(Searches::new());
    let key = move || format!("rbc.library.searches.{}", b.file.get_untracked());
    Effect::new(move |_| {
        b.file.track();
        name.set(String::new());
        entries.set(crate::store::get_json(&key()).unwrap_or_default());
    });
    let write = move |next: Searches| {
        crate::store::set_json(&key(), &next);
        if crate::store::get_json::<Searches>(&key()).as_ref() == Some(&next) {
            entries.set(next);
            name.set(String::new());
            b.message.set(String::new());
        } else {
            b.message.set(tr("bulk.storage").into());
        }
    };
    let save = move |_| {
        let label = name.get_untracked().trim().to_string();
        let mut next = entries.get_untracked();
        if label.is_empty() || next.contains_key(&label) {
            b.message.set(tr("bulk.exists").into());
            return;
        }
        next.insert(label, (l.listed.get_value(), b.partial.get_untracked()));
        write(next);
    };
    let load = move |filters: api::Filters, partial: bool| {
        l.query.set(filters.player.clone());
        l.event_filter.set(filters.event.clone());
        l.active_collection.set(filters.collection);
        l.filter_date_from.set(filters.date_from.clone());
        l.filter_date_to.set(filters.date_to.clone());
        l.filter_result.set(filters.result.clone());
        l.filter_elo_min.set(filters.elo_min.clone());
        l.filter_elo_max.set(filters.elo_max.clone());
        l.filter_variant.set(if filters.variant.is_empty() {
            "any".to_owned()
        } else {
            filters.variant.clone()
        });
        l.sort_by.set(if filters.sort.is_empty() {
            "newest".to_owned()
        } else {
            filters.sort.clone()
        });
        b.extra.set(filters.extra.clone());
        let (fen, variant) = filters
            .position
            .clone()
            .unwrap_or_else(|| (String::new(), "standard".into()));
        l.position_fen.set(fen);
        l.position_variant.set(variant);
        l.partial_search.set(partial);
        b.fetch(ctx, filters, 0, false, partial);
    };
    view! {
    <details class="saved-search" hidden=move||b.trash.get()>
    <summary>{move||tr("bulk.saved")}</summary>
    <div class="saved-content">
    {move||entries.get().into_iter().map(|(label,(filters,partial))|{
    let remove=label.clone();
    view!{<div class="saved-row">
    <button class="saved-open" on:click=move |_|load(filters.clone(),partial)>{label}</button>
    <button class="saved-remove" aria-label=move||tr("bulk.forget") on:click=move |_|{
    let mut next=entries.get_untracked();next.remove(&remove);write(next);
    }>"×"</button>
    </div>}
    }).collect_view()}
    <div class="saved-row">
    <input class="search-name" maxlength="60" placeholder=move||tr("bulk.name") aria-label=move||tr("bulk.name") prop:value=move||name.get() on:input=move|ev|name.set(event_target_value(&ev))/>
    <button class="save-search" disabled=move||b.loading.get()||b.file.with(String::is_empty)||name.with(|s|s.trim().is_empty()) on:click=save title=move||tr("bulk.save")>{move||tr("common.save")}</button>
    </div>
    </div>
    </details>
    }
}
