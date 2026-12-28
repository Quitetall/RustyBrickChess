use super::*;
pub(super) fn instant(date: &str) -> js_sys::Date {
    js_sys::Date::new(&format!("{}Z", date.replace(' ', "T")).into())
}
fn local_date(date: &str, lang: &str) -> String {
    let time = instant(date);
    if time.get_time().is_finite() {
        time.to_locale_string(lang, &wasm_bindgen::JsValue::UNDEFINED)
            .into()
    } else {
        format!("{date} UTC")
    }
}
pub(super) fn due_panel(
    ctx: AppState,
    data: &Data,
    go: impl Fn(Action) + Copy + Send + Sync + 'static,
) -> Option<AnyView> {
    let queue = &data.queue;
    if queue.scheduled == 0 {
        return None;
    }
    let lang = ctx.settings.language.get();
    let t = |k| i18n::t(&lang, k);
    let total = queue.puzzles + queue.cards + queue.studies + queue.mistakes;
    let headline = if total == 0 {
        t("srs.clear").to_owned()
    } else {
        i18n::tn(&lang, total, "srs.one", "srs.many", &[])
    };
    let next = queue
        .next_at
        .as_ref()
        .map(|date| i18n::tf(&lang, "srs.next", &[("date", local_date(date, &lang))]));
    let buttons = [
        (
            "recall",
            "openings.repertoires",
            queue.cards,
            queue.repertoire.map(Action::Due),
        ),
        (
            "mistake",
            "train.mine",
            queue.mistakes,
            Some(Action::ReviewMistake),
        ),
        (
            "puzzle",
            "nav.puzzles",
            queue.puzzles,
            Some(Action::ReviewPuzzle),
        ),
        (
            "chapter",
            "nav.study",
            queue.studies,
            Some(Action::ReviewStudy),
        ),
    ];
    Some(view!{
        <section class="review-schedule" data-due=total>
            <div class="srs-summary"><strong>{headline}</strong><span>{next}</span></div>
            <div class="srs-actions">
                {buttons.into_iter().filter_map(|(kind,key,n,action)|{
                    let action=action?;
                    (n>0).then(||view!{
                        <button data-review-kind=kind on:click=move |_|go(action)>{t(key)}<b>{n}</b>{icon("next")}</button>
                    })
                }).collect_view()}
            </div>
            <details><summary>{t("srs.how")}</summary><p>{t("srs.rule")}</p>
                <span>{i18n::tf(&lang,"srs.total",&[("n",queue.scheduled.to_string())])}</span>
            </details>
        </section>
    }.into_any())
}
