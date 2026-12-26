//! Study controls stay mounted while the board moves or panes resize.
use super::{Page, first_board, moves};
use crate::{api, latest::Latest, views::icons::icon};
use leptos::prelude::*;

pub(super) fn toolbar(page: Page) -> impl IntoView {
    let t = move |key| move || page.t(key);
    let split = page.split;
    view! {
        <div class="study-toolbar">
            <button class="toggle-chapters" aria-expanded=move ||split.left.get().to_string() on:click=move |_|{if page.ctx.nav.focus.get_untracked(){page.ctx.nav.focus.set(false);split.left.set(true)}else{split.left.update(|v|*v = !*v)}}>
                {icon("book")}{t("study.chapters")}
            </button>
            <strong>{move ||page.chapters.with(|list|list.iter().find(|c|Some(&c.id)==page.active_chapter.get().as_ref()).map(|c|c.title.clone()))}</strong>
            <div class="study-modes" hidden=move ||page.active_chapter.get().is_none()>
            {[(true,"study.read"),(false,"study.edit")].into_iter().map(|(read,key)|view!{
                <button data-mode=if read{"read"}else{"edit"} aria-pressed=move ||(!page.practising.get()&&page.preview.get()==read).to_string()
                    on:click=move |_|{
                        page.ctx.nav.focus.set(false);
                        page.practising.set(false);
                        page.preview.set(read);
                        page.inspector.set("lesson");
                        split.right.set(true);
                    }>{t(key)}</button>
            }).collect_view()}
            <button data-mode="practice" aria-pressed=move ||page.practising.get().to_string()
                disabled=move ||page.board_moves.with(Vec::is_empty)
                on:click=move |_|{split.right.set(true);page.practising.set(true)}>{t("study.practice_mode")}</button>
            </div>
            <button class="toggle-lesson" title=t("study.lesson") aria-label=t("study.lesson") aria-expanded=move ||split.right.get().to_string()
                disabled=move ||page.practising.get() on:click=move |_|{if page.ctx.nav.focus.get_untracked(){page.ctx.nav.focus.set(false);split.right.set(true)}else{split.right.update(|v|*v = !*v)}}>{icon("sidebar")}</button>
        </div>
    }
}

pub(super) fn next(page: Page) -> impl IntoView {
    let following = move || {
        page.chapters.with(|items| {
            let at = items
                .iter()
                .position(|ch| Some(&ch.id) == page.active_chapter.get().as_ref())?;
            items.get(at + 1).cloned()
        })
    };
    view! {
        <button class="study-next" hidden=move ||following().is_none() disabled=move ||following().is_none() on:click=move |_|{
            if let Some(ch)=following(){
                api::remember_chapter(&ch.study_id,&ch.id);
                page.typed_notes.set(None);
                page.filter.set(String::new());
                page.active_chapter.set(Some(ch.id.clone()));
                page.active_board.set(Some(first_board(&ch)));
                page.board_tick.update(|v|*v=v.wrapping_add(1));
            }
        }>{move ||page.t("study.next_chapter")}{icon("next")}</button>
    }
}

pub(super) fn current_note(page: Page) -> impl IntoView {
    view! {<div class="current-comment" aria-live="polite">
        {move ||page.board_ply.get().checked_sub(1).and_then(|index|{
            let (comment,_)=page.move_notes.content.with(|c|moves::note(c,index));
            (!comment.is_empty()).then_some(comment)
        })}
    </div>}
}

pub(super) fn inspector(page: Page) -> impl IntoView {
    let t = move |key| move || page.t(key);
    let question = RwSignal::new(String::new());
    let conversation = RwSignal::new(false);
    let answer = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let latest = Latest::new();
    let position = Memo::new(move |_| {
        let board = page.board.get()?;
        let fen = page.board_fen.get();
        (!fen.is_empty() && page.active_board.get().as_ref() == Some(&board.id)).then_some((
            board.id,
            fen,
            board.variant,
        ))
    });
    Effect::new(move |_| {
        position.track();
        page.inspector.track();
        page.practising.track();
        latest.cancel();
        busy.set(false);
        answer.set(String::new());
    });
    let ask = move |engine: bool| {
        let Some((_, fen, variant)) = position.get_untracked() else {
            return;
        };
        let prompt = question.get_untracked();
        if !engine && prompt.trim().is_empty() {
            return;
        }
        let depth = page.ctx.settings.settings_depth.get_untracked();
        let ticket = latest.ticket();
        busy.set(true);
        answer.set(String::new());
        page.tasks.spawn(async move {
            let result = if engine {
                api::analyze(&fen, depth, &variant).await.map(|line| {
                    let pv = crate::review::play_line(&fen, &line.pv, &variant)
                        .map(|moves| {
                            moves
                                .into_iter()
                                .map(|(m, _)| m.san)
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .unwrap_or_else(|| line.pv.join(" "));
                    format!(
                        "{} · {} · {}\n{}",
                        line.engine,
                        line.depth,
                        crate::model::score_text(line.score_cp, line.mate),
                        pv
                    )
                })
            } else {
                // Study questions are read-only. Never apply returned board actions.
                api::chat(&fen, prompt.trim())
                    .await
                    .map(|reply| reply.reply)
            };
            if ticket.current() {
                busy.set(false);
                answer.set(result.unwrap_or_else(|e| e));
            }
        });
    };
    view! {
        <div class="study-tabs">
            {[("lesson","study.lesson"),("moves","board.moves"),("engine","study.engine"),("assistant","nav.assistant")].into_iter().map(|(id,key)|view!{
                <button hidden=move ||id=="assistant" && !page.ctx.show_coach() data-study-tab=id aria-pressed=move ||(page.inspector.get()==id).to_string() on:click=move |_|{
                    if id=="assistant"{conversation.set(true);}
                    page.inspector.set(id);
                }>{t(key)}</button>
            }).collect_view()}
        </div>
        {move ||conversation.get().then(||{
            let id=page.active_board.get().unwrap_or_default();
            view!{<div class="study-conversation" hidden=move ||page.inspector.get()!="assistant">
                {super::super::assistant::panel(page.ctx,format!("study:{id}"),Signal::derive(move ||page.board_fen.get()),Signal::derive(move ||page.board.with(|b|b.as_ref().map(|b|crate::board::pgn_for(b,&page.board_moves.get())).unwrap_or_default())))}
            </div>}
        })}
        <button class="study-conversation-toggle" hidden=move ||page.inspector.get()!="assistant" on:click=move |_|conversation.update(|v|*v = !*v)>
            {move ||page.t(if conversation.get(){"coach.quick"}else{"review.coach"})}
        </button>
        <div class="study-tools" hidden=move ||conversation.get() && page.inspector.get()=="assistant" ||!matches!(page.inspector.get(),"engine"|"assistant")>
            <textarea class="study-question" hidden=move ||page.inspector.get()!="assistant"
                placeholder=t("play.chat_placeholder") aria-label=t("play.chat_placeholder")
                prop:value=move ||question.get() on:input=move |e|question.set(event_target_value(&e))></textarea>
            <button class="study-ask" disabled=move ||busy.get()|| position.with(Option::is_none) ||(page.inspector.get()=="assistant"&&question.with(|q|q.trim().is_empty()))
                on:click=move |_|ask(page.inspector.get_untracked()=="engine")>
                {move ||page.t(if busy.get(){"analysis.analyzing"}else if page.inspector.get()=="engine"{"analysis.analyze"}else{"play.chat_send"})}
            </button>
            <p role="status">{move ||answer.get()}</p>
        </div>
    }
}
