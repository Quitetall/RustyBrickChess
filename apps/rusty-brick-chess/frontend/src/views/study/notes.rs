//! The notes column: the chapter's markdown notes, and the study's
//! description, tags and publishing.

use crate::latest::spawn_detached;
use leptos::prelude::*;

use super::{Page, notes_for, open_in, take_saved_notes};
use crate::api;
use crate::i18n;

pub(super) fn column(page: Page) -> impl IntoView {
    let Page {
        studies,
        study_id: open_id,
        shown,
        chapters,
        active_chapter,
        typed_notes,
        preview,
        ..
    } = page;
    let message = page.ctx.shell.status;
    let t = move |key: &'static str| page.t(key);
    view! {
        <section class="study-notes">
            {move || match (shown.get(), active_chapter.get()) {
                (Some((study_id, published)), Some(chapter_id)) => {
                    let draft=chapter_id.clone();
                    let chapter_save = chapter_id.clone();
                    let description = page.field(|study| study.description_md.clone());
                    let tags = page.field(|study| study.tags());
                    let frozen = page.frozen(published);
                    view! {
                        <div class="notes-head">
                            <span>{move || t("study.notes")}</span>
                            <span class="lesson-draft" hidden=move ||!typed_notes.with(|m|m.contains_key(&draft))>{move ||t("author.unsaved")}</span>
                            <button
                                class="notes-preview-toggle"
                                on:click=move |_| {page.inspector.set("lesson"); preview.update(|on| *on = !*on)}
                            >
                                {move || if preview.get() { t("study.edit") } else { t("study.preview") }}
                            </button>
                            <button
                                class="notes-save"
                                prop:disabled=frozen
                                on:click={
                                    let study_id = study_id.clone();
                                    let chapter_save = chapter_save.clone();
                                    move |_| {
                                        let text = untrack(|| notes_for(typed_notes, chapters, &chapter_save));
                                        let study_id = study_id.clone();
                                        let chapter_save = chapter_save.clone();
                                        // Outlives the view: a write is finished even if the view closes.
                                        spawn_detached(async move {
                                            let result = api::update_chapter(&study_id, &chapter_save, None, Some(&text)).await;
                                            if result.is_ok() {
                                                take_saved_notes(chapters, typed_notes, &chapter_save, text);
                                                message.set(t("study.notes_saved").to_owned());
                                            }
                                            page.reload_after(study_id, result);
                                        });
                                    }
                                }
                            >{move || t("common.save")}</button>
                        </div>
                        {move || if preview.get() {
                            // `render` escapes every character the note contains
                            // before adding its own tags, so a note cannot inject
                            // markup into the page.
                            view! {
                                <div
                                    class="notes-preview"
                                    inner_html=crate::markdown::render(&notes_for(typed_notes, chapters, &chapter_id))
                                ></div>
                            }.into_any()
                        } else {
                            let shown = chapter_id.clone();
                            let typed = chapter_id.clone();
                            let input=NodeRef::<leptos::html::Textarea>::new();
                            let id=StoredValue::new(chapter_id.clone());
                            view! {
                                <div class="lesson-format">
                                    {[( "author.heading","## ",""),("author.bold","**","**"),("author.em","*","*"),("author.list","- ",""),("author.quote","> ","")].into_iter().map(|(key,left,right)|view!{
                                        <button type="button" disabled=frozen on:click=move |_|{
                                            let Some(el)=input.get_untracked() else{return;};
                                            let start=el.selection_start().ok().flatten().unwrap_or(0);
                                            let end=el.selection_end().ok().flatten().unwrap_or(start);
                                            let text=el.value();
                                            let selected=String::from_utf16_lossy(&text.encode_utf16().skip(start as usize).take((end-start) as usize).collect::<Vec<_>>());
                                            if el.set_range_text(&format!("{left}{selected}{right}")).is_ok(){
                                                typed_notes.update(|m|{m.insert(id.get_value(),el.value());});
                                                let _=el.focus();
                                                let offset=left.len() as u32;
                                                let _=el.set_selection_range(start+offset,end+offset);
                                            }
                                        }>{move ||t(key)}</button>
                                    }).collect_view()}
                                </div>
                                <textarea node_ref=input
                                    class="notes-editor"
                                    prop:disabled=frozen
                                    prop:value=move || notes_for(typed_notes, chapters, &shown)
                                    on:input=move |event| typed_notes.update(|m|{m.insert(typed.clone(), event_target_value(&event));})
                                ></textarea>
                            }.into_any()
                        }}
                        <button class="study-make-lesson" disabled=move||page.board_moves.with(Vec::is_empty) on:click=move |_|{
                          if let Some(b)=page.board.get_untracked(){
                            let Some(ch)=page.chapters.with_untracked(|list|list.iter().find(|ch|Some(&ch.id)==page.active_chapter.get_untracked().as_ref()).cloned())else{return};
                            if !matches!(b.variant.as_str(),"standard"|"chess"|""){message.set(t("plan.no_chapter").into());return}
                            page.ctx.training.lesson.set(Some(rbc_wire::plans::Lesson{
                              title:ch.title,fen:b.start_fen,line:page.board_moves.get_untracked(),mode:rbc_wire::plans::Mode::Lesson,
                              hint:String::new(),alternatives:vec![],course:String::new(),branches:vec![],prerequisite:String::new(),explanation:notes_for(typed_notes,chapters,&ch.id)
                            }));
                            crate::handlers::switch_tab(page.ctx)(crate::model::Tab::Train);
                          }
                        }>{move||t("plan.make")}</button>
                        <div class="study-meta">
                            <label>
                                {move || t("study.description")}
                                <textarea
                                    class="study-description"
                                    prop:value=move || description.get()
                                    prop:disabled=frozen
                                    on:change=move |event| {
                                        let description = event_target_value(&event);
                                        let id = open_id.get_untracked();
                                        // Outlives the view: a write is finished even if the view closes.
                                        spawn_detached(async move {
                                            if let Some(id) = id {
                                                match api::update_study(&id, None, Some(&description)).await {
                                                    Ok(updated) => page.adopt(updated),
                                                    Err(error) => message.set(error),
                                                }
                                            }
                                        });
                                    }
                                ></textarea>
                            </label>
                            <label>
                                {move || t("study.tags")}
                                <input
                                    class="study-tags"
                                    placeholder=move || t("study.tags_placeholder")
                                    prop:value=move || tags.get().join(", ")
                                    prop:disabled=frozen
                                    on:change={
                                        let id = study_id.clone();
                                        move |event| {
                                            let raw = event_target_value(&event);
                                            let tags: Vec<String> = raw
                                                .split(',')
                                                .map(str::trim)
                                                .filter(|tag| !tag.is_empty())
                                                .map(str::to_string)
                                                .collect();
                                            let id = id.clone();
                                            // Outlives the view: a write is finished even if the view closes.
                                            spawn_detached(async move {
                                                match api::update_study_tags(&id, &tags).await {
                                                    Ok(updated) => page.adopt(updated),
                                                    Err(error) => message.set(error),
                                                }
                                            });
                                        }
                                    }
                                />
                            </label>
                            <button
                                class="study-publish"
                                prop:disabled=frozen
                                on:click=move |_| {
                                    let open = studies.with_untracked(|list| {
                                        open_in(list, open_id.get_untracked().as_deref())
                                            .map(|study| (study.id.clone(), study.current_version))
                                    });
                                    let Some((id, version)) = open else {
                                        return;
                                    };
                                    // Outlives the view: a write is finished even if the view closes.
                                    spawn_detached(async move {
                                        match api::publish_study(&id, version).await {
                                            Ok(published) => {
                                                message.set(i18n::tf(&page.ctx.settings.language.get_untracked(), "study.published_version", &[("version", published.version.to_string())]));
                                                page.reload_studies();
                                            }
                                            Err(error) => message.set(error),
                                        }
                                    });
                                }
                            >
                                {move || t("study.publish")}
                            </button>
                        </div>
                    }.into_any()
                }
                // With no study open, the column stays empty and is hidden.
                _ if shown.with(Option::is_none) => ().into_any(),
                _ => view! { <p class="study-empty">{t("study.no_chapter")}</p> }.into_any(),
            }}
        </section>
    }
}
