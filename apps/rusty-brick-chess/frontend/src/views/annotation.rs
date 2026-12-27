//! One PGN vocabulary for Analysis, Study and the PGN codec.
use crate::i18n;
use leptos::prelude::*;
use rbc_wire::marks::MARKS;

fn label(code: u32) -> &'static str {
    match code {
        1 => "mark.1",
        2 => "mark.2",
        3 => "mark.3",
        4 => "mark.4",
        5 => "mark.5",
        6 => "mark.6",
        7 => "mark.7",
        10 => "mark.10",
        13 => "mark.13",
        14 => "mark.14",
        15 => "mark.15",
        16 => "mark.16",
        17 => "mark.17",
        18 => "mark.18",
        19 => "mark.19",
        22 => "mark.22",
        146 => "mark.146",
        _ => "study.marks",
    }
}

pub(super) fn palette(
    language: RwSignal<String>,
    locked: Signal<bool>,
    active: impl Fn(u32, &'static str) -> bool + Copy + Send + Sync + 'static,
    choose: impl Fn(u32, &'static str) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let group = move |range: std::ops::Range<usize>| {
        view! {
            <div class="move-glyphs" role="group" aria-label=move ||i18n::t(&language.get(),"study.marks")>
            {MARKS[range].iter().map(|&(code,glyph)|view!{
                <button type="button" data-nag=glyph
                    title=move ||i18n::t(&language.get(),label(code))
                    aria-label=move ||i18n::t(&language.get(),label(code))
                    aria-pressed=move ||active(code,glyph).to_string()
                    disabled=move ||locked.get()
                    on:click=move |_|choose(code,glyph)>{glyph}</button>
            }).collect_view()}
            </div>
        }
    };
    view! {
        <div class="annotation-palette">
            {group(0..6)}
            <details><summary>{move ||i18n::t(&language.get(),"author.more")}</summary>
                {group(6..MARKS.len())}
            </details>
        </div>
    }
    .into_any()
}

// Move quality and evaluation are independent. Preserve other imported
// marks (including unrecognised NAGs) even when changing one of these.
pub(super) fn toggle(marks: &str, code: u32, glyph: &str) -> String {
    let family = |n| match n {
        1..=7 => 1,
        10..=19 => 2,
        _ => n,
    };
    let selected = marks.split_whitespace().any(|m| m == glyph);
    let mut kept: Vec<_> = marks
        .split_whitespace()
        .filter(|m| {
            if selected {
                return *m != glyph;
            }
            !MARKS
                .iter()
                .any(|&(n, g)| g == *m && family(n) == family(code))
        })
        .collect();
    if !selected {
        kept.push(glyph);
    }
    kept.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_one_kind_of_mark_preserves_the_others() {
        assert_eq!(toggle("! += $87", 3, "!!"), "+= $87 !!");
        assert_eq!(toggle("! += $87", 14, "+="), "! $87");
        assert_eq!(toggle("! += N", 15, "=+"), "! N =+");
        assert_eq!(toggle("! += N", 146, "N"), "! +=");
    }
}
