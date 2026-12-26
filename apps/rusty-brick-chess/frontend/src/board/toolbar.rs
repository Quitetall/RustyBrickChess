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
            "analysis" => doc.analyze(ctx, false),
            "document" => doc.analyze(ctx, true),
            "play" => doc.transfer(ctx, Target::Play),
            "library" => doc.transfer(ctx, Target::Library),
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
            { [("document","handoff.line"),("analysis","position.analyze"),("play","handoff.play"),("library","db.find_position"),("study","position.study"),("openings","analysis.open_openings"),("spar","practice.spar_from_here")].into_iter().map(|(action,key)|{
                let current=matches!((ctx.shell.tab.get_untracked(),action),(Tab::Openings,"openings")|(Tab::Study,"study"));
                view!{<button type="button" hidden=move ||current || (action=="play" && ctx.shell.tab.get()==Tab::Play) data-position=action
                    disabled=move || (action=="study" && saving.get()) ||matches!(action,"play"|"spar"|"openings"|"study") && !matches!(position().1.as_str(),"standard"|"chess"|"")
                    on:click=move |_|open(action)>{t(key)}</button>}
            }).collect_view()}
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
            <div class="position-sheet" on:click=move |_|close()>
                <div class="position-head">
                    <strong>{t("position.menu")}</strong>
                    <button type="button" aria-label=t("common.cancel")>"×"</button>
                </div>
                {actions(ctx,false,position,capture)}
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
