//! Short drills, separate from the rated queue. Generation and grading stay local.
use super::*;
use shakmaty::{CastlingMode, Chess, Position, fen::Fen};

const TYPES: [&str; 5] = [
    "plus.coords",
    "plus.rebuild",
    "plus.attack",
    "plus.defend",
    "plus.blind",
];
const BOARDS: [(&str, &str); 4] = [
    ("7k/8/5KQ1/8/8/8/8/8 w - - 0 1", "g6g7"),
    ("7k/5K2/8/8/8/8/8/R7 w - - 0 1", "a1h1"),
    ("8/4k3/8/4K3/4P3/8/8/8 w - - 0 1", "e5d5 e7d7"),
    ("8/6p1/8/2P5/8/7k/8/K7 w - - 0 1", "c5c6 g7g5 c6c7"),
];
struct Prompt {
    fen: String,
    question: String,
    answer: String,
}
fn prompt(kind: usize, n: usize) -> Option<Prompt> {
    let (start, line) = BOARDS[n % BOARDS.len()];
    let mut fen = start.to_string();
    let (question, answer) = match kind {
        0 => {
            let square = brick_chess::scene::index_to_name((n * 37 + 28) % 64);
            (square.clone(), square)
        }
        1 => {
            let pieces = model::pieces_from_fen(start)
                .iter()
                .enumerate()
                .filter_map(|(i, p)| {
                    p.map(|c| format!("{c}{}", brick_chess::scene::index_to_name(i)))
                })
                .collect::<Vec<_>>();
            (String::new(), pieces.join(" "))
        }
        2 | 3 => {
            let moves = [
                "e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "g8f6", "d2d3", "f8c5",
            ];
            let line = moves[..3 + n % 6]
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>();
            fen = review::play_line(START, &line, "standard")?.pop()?.1;
            let pos: Chess = fen
                .parse::<Fen>()
                .ok()?
                .into_position(CastlingMode::Standard)
                .ok()?;
            let board = pos.board();
            let choices = board
                .occupied()
                .into_iter()
                .filter_map(|sq| {
                    let color = board.color_at(sq)?;
                    let set = board.attacks_to(
                        sq,
                        if kind == 2 { !color } else { color },
                        board.occupied(),
                    );
                    set.any().then(|| {
                        (
                            sq.to_string(),
                            set.into_iter()
                                .map(|s| s.to_string())
                                .collect::<Vec<_>>()
                                .join(" "),
                        )
                    })
                })
                .collect::<Vec<_>>();
            choices.get(n % choices.len().max(1))?.clone()
        }
        _ => {
            let line = line
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>();
            let mut steps = review::play_line(start, &line, "standard")?;
            let last = steps.pop()?.1;
            let idx = brick_chess::scene::name_to_index(line.last()?.get(2..4)?)?;
            let piece = model::pieces_from_fen(&last)[idx]?;
            (
                format!(
                    "{} · {}",
                    brick_chess::scene::index_to_name(idx),
                    review::line_text(start, &line, "standard")?
                ),
                piece.to_string(),
            )
        }
    };
    Some(Prompt {
        fen,
        question,
        answer,
    })
}
fn matches_words(text: &str, answer: &str) -> bool {
    fn sorted(v: &str) -> Vec<&str> {
        let mut t = v.split_whitespace().collect::<Vec<_>>();
        t.sort_unstable();
        t
    }
    sorted(text) == sorted(answer)
}
pub(super) fn lab(s: Daily) -> impl IntoView {
    let kind = RwSignal::new(0usize);
    let round = RwSignal::new(0usize);
    let time = RwSignal::new(8u32);
    let score = RwSignal::new((0u32, 0u32));
    move || {
        let k = kind.get();
        let task = prompt(k, round.get())?;
        let memory = matches!(k, 1 | 4);
        let remaining = RwSignal::new(if memory { time.get() } else { 0 });
        let draft = RwSignal::new(String::new());
        let verdict = RwSignal::new(None::<bool>);
        if memory
            && let Ok(handle) = set_interval_with_handle(
                move || {
                    if remaining.try_get_untracked().is_some_and(|n| n > 0) {
                        remaining.update(|n| *n -= 1);
                    }
                },
                std::time::Duration::from_secs(1),
            )
        {
            on_cleanup(move || handle.clear());
        }
        let answer = task.answer.clone();
        let target = StoredValue::new(task.answer);
        let check = move |text: String| {
            if verdict.get_untracked().is_some() || remaining.get_untracked() > 0 {
                return;
            }
            let ok = target.with_value(|a| matches_words(&text, a));
            verdict.set(Some(ok));
            score.update(|(a, b)| {
                *a += u32::from(ok);
                *b += 1;
            });
        };

        let board = view! {<div class="daily-board" class:concealed=move||memory&&remaining.get()==0&&verdict.get().is_none()>
        {if k==0{view!{<div class="coord-grid">{(0..64).map(|i|{
            let name=brick_chess::scene::index_to_name(i^56);
            view!{<button class:dark=(i/8+i%8)%2==1 aria-label=name.clone() disabled=move||verdict.get().is_some() on:click=move |_|check(name.clone())></button>}
        }).collect_view()}</div>}.into_any()}else{
            view!{<Board pgn=Signal::derive(String::new) board_only=true read_only=true load_fen=Signal::derive(move||Some((task.fen.clone(),"standard".into())))/>}.into_any()
        }}</div>};
        let panel = view! {
        <h2>{s.tr("plus.lab")}</h2>
        <select class="lab-mode" aria-label=s.tr("plan.kind") on:change=move|e|{kind.set(event_target_value(&e).parse().unwrap_or(0));round.set(0);score.set((0,0));}>
        {TYPES.into_iter().enumerate().map(|(i,key)|view!{<option value=i.to_string() selected=k==i>{s.tr(key)}</option>}).collect_view()}</select>
        <strong>{task.question}</strong>
        {memory.then(||view!{<label>{s.tr("plus.look")}<input type="number" min="1" max="60" prop:value=move||time.get().to_string() on:change=move|e|time.set(event_target_value(&e).parse::<u32>().unwrap_or(8).clamp(1,60))/></label>
        <button class="lab-hide" hidden=move||remaining.get()==0 on:click=move |_|remaining.set(0)>{s.tr("plan.hide")}" · "{move||remaining.get()}</button>})}
        { (k!=0).then(||view!{
        <small>{s.tr("plus.labhelp")}</small>
        <input class="lab-entry" aria-label=s.tr("plan.check") disabled=move||(remaining.get()>0)||verdict.get().is_some() on:input=move |e|draft.set(event_target_value(&e))/>
        <button class="lab-check" disabled=move||(remaining.get()>0)||verdict.get().is_some()||draft.with(|d|d.trim().is_empty()) on:click=move |_|check(draft.get_untracked())>{s.tr("plan.check")}</button>
        })}
        <div role="status" class="lab-result">{move||verdict.get().map(|ok|format!("{} · {}",if ok{s.tr("plan.right")}else{s.tr("plan.revealed")},answer))}</div>
        <span>{move||score.with(|(a,b)|format!("{a} / {b}"))}</span>
        <button class="primary lab-next" on:click=move |_|round.update(|n|*n+=1)>{s.tr("plus.again")}</button>};
        Some(
            view! {<div class="daily-stage">{crate::views::layouts::board("daily-stage-board","daily-card daily-controls",board,panel)}</div>},
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tasks_are_playable() {
        for k in 0..5 {
            for n in 0..64 {
                assert!(
                    prompt(k, n).is_some_and(|p| !p.answer.is_empty()),
                    "{k} {n}"
                );
            }
        }
        assert!(matches_words("Kd1 e8", "e8 Kd1"));
        assert!(!matches_words("kd1 e8", "e8 Kd1"));
    }
}
