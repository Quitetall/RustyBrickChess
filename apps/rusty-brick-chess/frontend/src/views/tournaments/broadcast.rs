//! A read-only window on live matches. The tournament driver owns the clocks.
use super::*;
use crate::{latest::Search, model};
use rbc_wire::{MatchView, Outcome};
use std::collections::HashMap;
fn result(o: Option<Outcome>) -> &'static str {
    match o {
        Some(Outcome::White) => "1-0",
        Some(Outcome::Black) => "0-1",
        Some(Outcome::Draw) => "1/2-1/2",
        None => "*",
    }
}
fn report(detail: &TournamentDetail, names: &HashMap<String, String>) -> String {
    let mut text = String::from("rank,competitor,points,played,wins,buchholz,sonneborn_berger\n");
    for (i, row) in detail.standings.iter().enumerate() {
        let name = names.get(&row.competitor).unwrap_or(&row.competitor);
        text.push_str(&format!(
            "{},{},{},{},{},{},{}\n",
            i + 1,
            super::super::research::csv_cell(name),
            row.points,
            row.played,
            row.wins,
            row.buchholz,
            row.sonneborn_berger
        ));
    }
    text.push_str("\nround,board,white,black,result,termination\n");
    for (i, round) in detail.tournament.schedule.rounds.iter().enumerate() {
        for (j, g) in round.games.iter().enumerate() {
            let name = |id: &String| super::super::research::csv_cell(names.get(id).unwrap_or(id));
            let end = detail
                .matches
                .get(i)
                .and_then(|r| r.get(j))
                .and_then(Option::as_ref)
                .and_then(|m| m.termination.as_deref())
                .unwrap_or_default();
            text.push_str(&format!(
                "{},{},{},{},{},{}\n",
                round.number,
                j + 1,
                name(&g.white),
                name(&g.black),
                result(g.outcome),
                super::super::research::csv_cell(end)
            ));
        }
    }
    text
}
pub(super) fn panel(page: Page) -> impl IntoView {
    let t = move |k| page.tr(k);
    let enabled = page.ctx.library.watching;
    let boards = RwSignal::new(Vec::<(String, MatchView)>::new());
    let batch = RwSignal::new(0usize);
    let selected = page.selected;
    let reader = Search::new();
    let notice = RwSignal::new(String::new());
    Effect::new(move |_| {
        selected.get();
        page.ctx.settings.database_epoch.get();
        reader.cancel();
        boards.set(vec![]);
        batch.set(0);
        notice.set(String::new());
    });
    Effect::new(move |_| {
        reader.cancel();
        if !enabled.get() {
            boards.set(vec![]);
            return;
        }
        let Some(id) = selected.get() else { return };
        let Some(detail) = page.detail.get() else {
            return;
        };
        let names = detail::names(
            &detail,
            &page.providers.get(),
            &page.ctx.settings.engines.get(),
        );
        let mut ids = Vec::new();
        for (r, round) in detail.tournament.schedule.rounds.iter().enumerate().rev() {
            for (i, g) in round.games.iter().enumerate() {
                if let Some(Some(m)) = detail.matches.get(r).and_then(|v| v.get(i))
                    && m.id.starts_with(&format!("{id}-r"))
                {
                    let title = format!(
                        "{}.{} · {} – {} · {}",
                        round.number,
                        i + 1,
                        names.get(&g.white).unwrap_or(&g.white),
                        names.get(&g.black).unwrap_or(&g.black),
                        result(g.outcome)
                    );
                    ids.push((g.outcome.is_some(), m.id.clone(), title));
                }
            }
        }
        ids.sort_by_key(|v| v.0);
        let offset = batch.get();
        page.tasks.spawn(reader.until_cancelled(async move {
            let mut next = Vec::new();
            let mut error = String::new();
            for (_, game, label) in ids.into_iter().skip(offset).take(8) {
                match ai_api::get_ai_match(&game).await {
                    Ok(m) => next.push((label, m)),
                    Err(e) => error = e,
                }
            }
            notice.set(error);
            boards.set(next);
        }));
    });
    view! {<div class="broadcast" hidden=move||page.detail.with(Option::is_none)>
    <button class="event-watch" aria-pressed=move||enabled.get().to_string() on:click=move |_|enabled.update(|v|*v= !*v)>{t("plus.watch")}</button>
    <button class="event-csv" on:click=move |_|if let Some(d)=page.detail.get_untracked(){
        let names=detail::names(&d,&page.providers.get_untracked(),&page.ctx.settings.engines.get_untracked());
        model::download("tournament.csv",&report(&d,&names));
    }>{t("plus.csv")}</button>
    {move||page.detail.with(|d|d.as_ref().map(|d|{
        let event=&d.tournament;
        view!{<small>{t("plus.drawlimit")}" · "{event.max_plies.unwrap_or(300)}" · FEN × "{event.openings.len()}{event.nodes.map(|n|format!(" · N={n}"))}{event.move_ms.map(|n|format!(" · {n} ms"))}</small>}
    }))}
    <div hidden=move||!enabled.get()>
    <p role="status">{move||notice.get()}</p>
    {move||page.detail.with(|d|d.as_ref().filter(|d|d.matches.iter().flatten().flatten().next().is_none()).map(|_|view!{<p class="event-empty">{t("plus.eventempty")}</p>}))}
    <button hidden=move||page.detail.with(|d|d.as_ref().is_none_or(|d|d.matches.iter().flatten().flatten().count()<=8)) disabled=move||batch.get()==0 on:click=move |_|batch.update(|n|*n=n.saturating_sub(8))>{t("plan.prev")}</button>
    <button hidden=move||page.detail.with(|d|d.as_ref().is_none_or(|d|d.matches.iter().flatten().flatten().count()<=8)) disabled=move||page.detail.with(|d|d.as_ref().is_none_or(|d|d.matches.iter().flatten().flatten().count()<=batch.get()+8)) on:click=move |_|batch.update(|n|*n+=8)>{t("plan.forward")}</button>
    <div class="event-grid">{move||boards.with(|rows|rows.iter().map(|(name,m)|{
        let id=m.id.clone();
        let line=m.moves.iter().rev().take(4).rev().map(|mv|mv.san.as_str()).collect::<Vec<_>>().join(" ");
        view!{<article class="event-board"><strong>{name.clone()}</strong>
        {super::super::you::still_board(m.fen.clone(),"white")}
        <button class="open-event-game" on:click=move |_|{page.ctx.shell.play_match_id.set(Some(id.clone()));crate::handlers::switch_tab(page.ctx)(model::Tab::Play);}>{t("tour.open_game")}" · "{m.moves.len()}" · "{line}</button></article>}
    }).collect_view())}</div>
    </div></div>}
}
