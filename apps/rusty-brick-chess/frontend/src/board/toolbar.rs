//! Shared transport controls. Owners keep their own replay and scoring rules.
use crate::{
    handlers,
    handoff::{Document, Target},
    i18n,
    model::Tab,
    views::{AppState, icons::icon},
};
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Surface {
    Board,
    Review,
    Play,
}

pub(crate) fn transport(
    surface: Surface,
    language: impl Fn() -> String + Copy + Send + Sync + 'static,
    step: impl Fn(&'static str) + Copy + 'static,
    disabled: impl Fn(&'static str) -> bool + Copy + Send + Sync + 'static,
) -> impl IntoView {
    [
        ("first", "review.first"),
        ("prev", "board.previous"),
        ("next", "board.next"),
        ("last", "review.last"),
        ("flip", "board.flip"),
    ]
    .into_iter()
    .map(|(action, key)| {
        let label = move || i18n::t(&language(), key);
        view! {
            <button type="button" class="btn quiet icon-btn transport-button"
                data-step=action data-review-go=(surface==Surface::Review).then_some(action)
                data-replay=(surface==Surface::Play).then_some(action)
                title=label aria-label=label disabled=move ||disabled(action)
                on:click=move |_|step(action)>
                {icon(action)}<span class="sr-only">{label}</span>
            </button>
        }
    })
    .collect_view()
}

/// Snapshot the position only on activation. No tab change should implicitly
/// grant a coach access or start a search against a remote games service.
pub(crate) fn actions(
    ctx: AppState,
    editing: bool,
    position: impl Fn() -> (String, String) + Copy + Send + Sync + 'static,
    capture: impl Fn() -> Document + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let t = move |key| move || i18n::t(&ctx.settings.language.get(), key);
    let analysis = editing && ctx.shell.tab.get_untracked() == Tab::Analysis;
    let request = move |repertoire| {
        ctx.analysis.detailed_workspaces.update(|items| {
            items.insert(ctx.shell.active_ws.get_untracked());
        });
        ctx.analysis
            .tool_request
            .update(|item| *item = (item.0.wrapping_add(1), repertoire));
    };
    let saving = RwSignal::new(false);
    let studies = RwSignal::new(None::<Vec<crate::api::Study>>);
    let epoch = ctx.settings.database_epoch;
    let loaded = RwSignal::new(None::<u64>);
    let select = NodeRef::<leptos::html::Select>::new();
    let fetch = move |_| {
        let version = epoch.get_untracked();
        crate::latest::spawn_detached(async move {
            let result = crate::api::list_studies().await;
            if epoch.get_untracked() != version || loaded.try_set(Some(version)).is_some() {
                return;
            }
            match result {
                Ok(list) => studies.set(Some(
                    list.into_iter()
                        .filter(|s| !s.locked && s.lifecycle == "draft")
                        .collect(),
                )),
                Err(error) => ctx.shell.status.set(error),
            }
        });
    };
    let open = move |action: &str| {
        let mut doc = capture();
        if doc.fen.is_empty() {
            return;
        }
        let standard = doc.standard();
        if standard {
            doc.variant = "standard".into();
        }
        match action {
            "chapter" if standard && !saving.get_untracked() => {
                let Some(field) = select.get_untracked() else {
                    return;
                };
                let id = field.value();
                let version = epoch.get_untracked();
                if id.is_empty() || loaded.get_untracked() != Some(version) {
                    return;
                }
                saving.set(true);
                crate::latest::spawn_detached(async move {
                    let result =
                        crate::api::add_position(&id, &doc.title, &doc.fen, &doc.note.text).await;
                    if saving.try_set(false).is_some() || epoch.get_untracked() != version {
                        return;
                    }
                    match result {
                        Ok(chapter) => {
                            crate::api::remember_chapter(&id, &chapter.id);
                            ctx.shell.study_id.set(Some(id));
                            handlers::switch_tab(ctx)(Tab::Study);
                            ctx.shell.status.set(t("position.saved")().into());
                        }
                        Err(error) => ctx.shell.status.set(error),
                    }
                });
            }
            "save" => crate::handoff::bookmark(ctx, doc),
            "compare" => crate::handoff::compare(ctx, doc),
            "repertoire" => doc.transfer(ctx, Target::Repertoire),
            "puzzle" => doc.transfer(ctx, Target::Puzzle),
            "coach" => {
                ctx.shell.ask_on_open.set(true);
                doc.analyze(ctx, false);
            }
            "analysis" => doc.analyze(ctx, false),
            "document" => doc.analyze(ctx, true),
            "play" => doc.transfer(ctx, Target::Play),
            "library" => doc.transfer(ctx, Target::Library),
            "research" if standard => {
                let game = match doc.source {
                    crate::handoff::Source::Analysis { game, .. } => game,
                    crate::handoff::Source::Review { game, .. } => Some(game),
                    _ => None,
                };
                ctx.library.research.set(Some(rbc_wire::research::Query {
                    scope: rbc_wire::research::Scope::Exact,
                    fen: doc.fen,
                    game,
                    ..Default::default()
                }));
                handlers::switch_tab(ctx)(Tab::Stats);
            }
            "openings" => doc.transfer(ctx, Target::Explorer),
            "spar" => doc.transfer(ctx, Target::Spar),
            "study" if standard && !saving.get_untracked() => {
                let title = t("position.snapshot")().to_string();
                let epoch = ctx.settings.database_epoch.get_untracked();
                let pgn = doc.position_pgn();
                saving.set(true);
                crate::latest::spawn_detached(async move {
                    let result = crate::api::import_study_pgn(&pgn, Some(&title)).await;
                    if saving.try_set(false).is_some()
                        || ctx.settings.database_epoch.get_untracked() != epoch
                    {
                        return;
                    }
                    match result {
                        Ok(study) => {
                            ctx.shell.study_id.set(Some(study.study_id));
                            handlers::switch_tab(ctx)(Tab::Study);
                            ctx.shell.status.set(t("position.saved")().into());
                        }
                        Err(error) => ctx.shell.status.set(error),
                    }
                });
            }
            _ => {}
        }
    };
    view! {
        <div class="position-actions">
            { [("document","handoff.line"),("analysis","position.analyze"),("play","handoff.play"),("library","db.find_position"),("research","plus.research"),("study","position.study"),("openings","analysis.open_openings"),("spar","practice.spar_from_here")].into_iter().map(|(action,key)|{
                let current=matches!((ctx.shell.tab.get_untracked(),action),(Tab::Openings,"openings")|(Tab::Study,"study"));
                view!{<button type="button" hidden=move ||current || (action=="play" && ctx.shell.tab.get()==Tab::Play) data-position=action
                    disabled=move || (action=="study" && saving.get()) ||matches!(action,"play"|"spar"|"openings"|"study"|"research") && !matches!(position().1.as_str(),"standard"|"chess"|"")
                    on:click=move |_|open(action)>{t(key)}</button>}
            }).collect_view()}
            <button data-position="save" disabled=move ||ctx.library.db_list.with(|l|crate::model::open_database(l).is_none()) on:click=move |_|open("save")>{t("handoff.save")}</button>
            <button data-position="compare" on:click=move |_|open("compare")>{move ||t(if ctx.shell.comparison.with(Vec::is_empty){"handoff.compare"}else{"handoff.second"})()}</button>
            <button data-position="puzzle" disabled=move ||!matches!(position().1.as_str(),"standard"|"chess"|"") on:click=move |_|open("puzzle")>{t("handoff.puzzle")}</button>
            <button data-position="repertoire" hidden=move ||analysis && ctx.analysis.selected_game_id.get().is_some() disabled=move ||!matches!(position().1.as_str(),"standard"|"chess"|"") on:click=move |_|open("repertoire")>{t("handoff.repertoire")}</button>
            <button data-position="coach" hidden=move ||!ctx.show_coach() || !matches!(position().1.as_str(),"standard"|"chess"|"") on:click=move |_|open("coach")>{t("handoff.coach")}</button>
            <details class="handoff-study" hidden=move ||ctx.shell.tab.get()==Tab::Study ||!matches!(position().1.as_str(),"standard"|"chess"|"")>
                <summary on:click=fetch>{t("handoff.study")}</summary>
                <select node_ref=select aria-label=t("study.studies")>
                    {move ||studies.get().unwrap_or_default().into_iter().map(|study|view!{<option value=study.id>{study.title}</option>}).collect_view()}
                </select>
                {move ||studies.with(|s|s.as_ref().is_some_and(Vec::is_empty)).then(||t("handoff.no_studies")())}
                <button data-position="chapter" disabled=move ||saving.get() || loaded.get()!=Some(epoch.get())||studies.with(|s|s.as_ref().is_none_or(Vec::is_empty)) on:click=move |_|open("chapter")>{t("handoff.chapter")}</button>
            </details>
            {analysis.then(||view!{
                <button type="button" data-position="line" hidden=move ||ctx.analysis.selected_game_id.get().is_none()
                    on:click=move |_|request(true)>{t("position.line")}</button>
                <button type="button" data-position="edit" on:click=move |ev|{
                    if !ctx.editor.editor_open.get_untracked(){handlers::open_editor(ctx)(ev);}
                    request(false);
                }>{t("analysis.edit_position")}</button>
            })}
        </div>
    }
}

/// Finished games and review lines have their own cursor. They only expose
/// non-destructive actions for the position currently being shown.
pub(crate) fn replay_menu(
    ctx: AppState,
    position: impl Fn() -> (String, String) + Copy + Send + Sync + 'static,
    capture: impl Fn() -> Document + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let t = move |key| move || i18n::t(&ctx.settings.language.get(), key);
    let menu = NodeRef::<leptos::html::Details>::new();
    let close = move || {
        if let Some(el) = menu.get_untracked() {
            el.set_open(false);
        }
    };
    view! {
        <details class="position-menu" node_ref=menu on:keydown=move |ev:leptos::ev::KeyboardEvent|{
            if ev.key()=="Escape"{ev.stop_propagation();close();}
        }>
            <summary aria-label=t("position.menu") title=t("position.menu")>"•••"</summary>
            <div class="position-sheet" on:click=move |ev:leptos::ev::MouseEvent|{
                use wasm_bindgen::JsCast;
                if ev.target().and_then(|el|el.dyn_into::<web_sys::Element>().ok()).is_some_and(|el|el.tag_name()=="BUTTON"){close();}
            }>
                <div class="position-head">
                    <strong>{t("position.menu")}</strong>
                    <button type="button" aria-label=t("common.cancel")>"×"</button>
                </div>
                {actions(ctx,false,position,capture)}
                <div class="position-actions">
                    <button data-position="copy-pgn" on:click=move |_|{let _=window().navigator().clipboard().write_text(&capture().line_pgn());}>{t("position.copy_pgn")}</button>
                    <button data-position="diagram" on:click=move |_|{
                        let doc=capture();
                        if let Some(mut board)=doc.replay(){
                            if doc.flipped {board.apply(brick_chess::Command::Orient{color:"black".into()});}
                            if let Ok(svg)=board.export("svg"){crate::model::download("position.svg",&svg);}
                        }
                    }>{t("handoff.svg")}</button>
                </div>
                <div class="fen-line">
                    <code>{move ||position().0}</code>
                    <button type="button" on:click=move |_| {
                        let _=window().navigator().clipboard().write_text(&position().0);
                    }>{t("board.copy")}</button>
                </div>
            </div>
        </details>
    }
}
