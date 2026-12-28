use super::*;
pub(super) fn board_colors(language: RwSignal<String>) -> impl IntoView {
    let chosen = RwSignal::new(crate::colors::saved());
    let tr = move |key: &'static str| i18n::t(&language.get(), key);
    view! {
        <p class="muted">{move || tr("colors.hint")}</p>
        <div class="color-grid">
            {crate::colors::CHOICES.iter().map(|choice| {
                let var = choice.var;
                let default = choice.default;
                let value = move || chosen.with(|c| c.get(var).cloned()).unwrap_or_else(|| default.to_owned());
                let changed = move || chosen.with(|c| c.contains_key(var));
                view! {
                    <label class="color-choice" data-color=var>
                        <input type="color" prop:value=value
                            on:input=move |ev| {
                                let hex = event_target_value(&ev);
                                crate::colors::set(var, Some(&hex));
                                chosen.set(crate::colors::saved());
                            } />
                        <span>{move || tr(choice.label)}</span>
                        <button type="button" class="link" hidden=move || !changed()
                            on:click=move |ev| {
                                ev.prevent_default();
                                crate::colors::set(var, None);
                                chosen.set(crate::colors::saved());
                            }>{move || tr("colors.reset")}</button>
                    </label>
                }
            }).collect_view()}
        </div>
    }
}
