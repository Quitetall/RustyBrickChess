//! Browsing and feedback for the current player's automatically extracted drills.
use super::*;

const FILTERS: [(&str, &str); 14] = [
    ("", "drill.pending"),
    ("due", "srs.due"),
    ("repeat", "drill.repeat"),
    ("blunder", "review.label.blunder"),
    ("mistake", "review.label.mistake"),
    ("opening", "drill.opening"),
    ("middle", "drill.middle"),
    ("endgame", "drill.endgame"),
    ("mate", "drill.mate"),
    ("capture", "drill.capture"),
    ("check", "drill.check"),
    ("promotion", "drill.promotion"),
    ("advantage", "drill.advantage"),
    ("solved", "drill.solved"),
];

fn label(value: &str) -> &'static str {
    FILTERS
        .iter()
        .find(|(key, _)| *key == value)
        .map_or("drill.quiet", |(_, key)| key)
}

pub(super) fn matches(m: &api::YourMistake, filter: &str, term: &str) -> bool {
    let Some(e) = &m.exercise else {
        return filter.is_empty() && term.is_empty();
    };
    let category = match filter {
        "" | "solved" => true,
        "blunder" => e.blunder,
        "mistake" => !e.blunder,
        "due" => e.due,
        "repeat" => e.occurrences > 1,
        v => e.motif == v || e.phase == v,
    };
    category
        && (term.is_empty()
            || m.opponent.to_lowercase().contains(term)
            || e.opening
                .as_ref()
                .is_some_and(|s| s.to_lowercase().contains(term)))
}

pub(super) fn list(mine: Mine) -> impl IntoView {
    let limit = RwSignal::new(40usize);
    view!{
        {move ||mine.left.with(|items|{
            items.iter().take(limit.get()).cloned().map(|m|{
                let title=format!("{} · {}",m.opponent,played(&m));
                let key=(m.game_id,m.ply);
                view!{
                    <button class="drill-select" data-game=key.0 data-ply=key.1
                        aria-pressed=move ||mine.solver.current.with(|item|item.as_ref().is_some_and(|c|(c.game_id,c.ply)==key)).to_string()
                        on:click=move |_|mine.start(m.clone())>{title}</button>
                }
            }).collect_view()
        })}
        {move ||(mine.left.with(Vec::len)>limit.get()).then(||view!{
            <button class="drill-more" on:click=move |_|limit.update(|n|*n+=40)>{mine.tr("drill.more")}</button>
        })}
    }.into_any()
}

pub(super) fn filters(mine: Mine) -> impl IntoView {
    let reset = move || {
        mine.solver.close();
        if let Some(m) = mine.left.with_untracked(|items| items.first().cloned()) {
            mine.start(m);
        }
    };
    view!{
        {move ||mine.you.with(|y|y.as_ref().and_then(|r|r.as_ref().err()).cloned()).map(|e|view!{<p role="alert">{e}</p>})}
        <div class="drill-filters" hidden=move ||!mine.you.with(|y|matches!(y,Some(Ok(y)) if !y.mistakes.is_empty()))>
            <select class="drill-filter" aria-label=move ||mine.tr("drill.filter")
                prop:value=move ||mine.filter.get()
                on:change=move |ev|{mine.filter.set(event_target_value(&ev));reset();}>
                {FILTERS.into_iter().chain([("quiet","drill.quiet")]).map(|(value,key)|view!{
                    <option value=value>{move ||mine.tr(key)}</option>
                }).collect_view()}
            </select>
            <input class="drill-query" type="search" placeholder=move ||mine.tr("drill.search") aria-label=move ||mine.tr("drill.search")
                prop:value=move ||mine.query.get()
                on:input=move |ev|{mine.query.set(event_target_value(&ev));reset();}/>
        </div>
    }.into_any()
}

pub(super) fn context(mine: Mine, m: api::YourMistake) -> impl IntoView {
    let Some(e) = m.exercise.clone() else {
        return ().into_any();
    };
    let key = (m.game_id, m.ply);
    let best = crate::review::san_of(&m.fen, &m.best, &e.variant).unwrap_or_else(|| m.best.clone());
    let again = m.clone();
    let e = StoredValue::new(e);
    view!{
        <div class="drill-context" data-source-game=key.0 data-source-ply=key.1>
            {move ||e.with_value(|e|{
                let severity=mine.tr(if e.blunder{"review.label.blunder"}else{"review.label.mistake"});
                let phase=if e.phase.is_empty(){String::new()}else{format!(" · {}",mine.tr(label(&e.phase)))};
                let repeat=(e.occurrences>1).then(||mine.tf("drill.seen",&[("n",e.occurrences.to_string())]));
                view!{
                    <div><strong>{severity}</strong>{phase}</div>
                    {e.opening.clone().map(|name|view!{<span>{name}</span>})}
                    {(e.attempts>0).then(||view!{<span>{mine.tf("drill.attempts",&[("n",e.attempts.to_string())])}</span>})}
                    {e.due.then(||view!{<span class="drill-repeat">{mine.tr("srs.due")}</span>})}
                    {repeat.map(|text|view!{<span class="drill-repeat">{text}</span>})}
                }
            })}
            {move ||mine.solver.done().then(||e.with_value(|e|{
                let loss=mine.tf("drill.loss",&[("played",m.played.clone()),("before",format!("{:.0}",e.before)),("after",format!("{:.0}",e.after))]);
                let reason=(!e.motif.is_empty()).then(||mine.tr(label(&e.motif)));
                let depth=mine.tf("drill.depth",&[("depth",e.depth.to_string())]);
                let retry=again.clone();
                view!{
                    <div class="drill-feedback">
                        <span>{loss}</span>
                        <strong>{best.clone()}" · "{depth}</strong>
                        {reason.map(|r|view!{<span>{r}</span>})}
                        <button data-mine="retry" on:click=move |_|mine.start(retry.clone())>{mine.tr("position.retry")}</button>
                    </div>
                }
            }))}
        </div>
    }.into_any()
}
