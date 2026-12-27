//! Guided review is a temporary board line. It never edits the recorded game.
use super::*;
use crate::latest::Search;
use crate::views::mistakes;
use brick_chess::Shape;

#[derive(Clone, Copy, PartialEq)]
enum Grade {
    Waiting,
    Checking,
    Played,
    Other,
    Found,
    Close,
    Shown,
    Unknown,
}

#[derive(Clone)]
pub(super) struct Attempt {
    drill: api::YourMistake,
    variant: String,
    best_san: String,
    grade: Grade,
}

impl Attempt {
    pub(super) fn waiting(&self) -> bool {
        self.grade == Grade::Waiting
    }
    pub(super) fn shapes(&self) -> Vec<Shape> {
        if self.grade == Grade::Shown
            && let Some((from, to)) = crate::board::uci_squares(&self.drill.best)
        {
            vec![Shape::Arrow {
                from: from.into(),
                to: to.into(),
                color: "green".into(),
            }]
        } else {
            vec![]
        }
    }
}

#[derive(Clone)]
struct Variation {
    moves: Vec<(String, String)>,
    score: String,
}

#[derive(Clone, Copy)]
pub(super) struct Guide {
    pub active: RwSignal<Option<Attempt>>,
    pub depth: RwSignal<u32>,
    pub search: Search,
    analysis: Search,
    choices: RwSignal<Option<Result<Vec<Variation>, String>>>,
    pub cursor: RwSignal<Option<(usize, usize)>>,
    loading: RwSignal<bool>,
    completed: RwSignal<std::collections::BTreeSet<usize>>,
}

impl Guide {
    pub(super) fn new() -> Self {
        Self {
            active: RwSignal::new(None),
            depth: RwSignal::new(0),
            search: Search::new(),
            analysis: Search::new(),
            choices: RwSignal::new(None),
            cursor: RwSignal::new(None),
            loading: RwSignal::new(false),
            completed: RwSignal::new(Default::default()),
        }
    }
    pub(super) fn reset(self) {
        self.search.cancel();
        self.analysis.cancel();
        self.active.set(None);
        self.choices.set(None);
        self.loading.set(false);
        self.cursor.set(None);
    }
    pub(super) fn back(self, rv: Review) {
        if let Some(a) = self.active.get_untracked() {
            rv.go(a.drill.ply + 1);
        }
    }
    fn begin(self, rv: Review, mut a: Attempt, reveal: bool) {
        rv.go(a.drill.ply);
        a.grade = if reveal { Grade::Shown } else { Grade::Waiting };
        self.active.set(Some(a));
    }
    fn grade(self, rv: Review, ply: usize, grade: Grade) {
        use rbc_wire::ExerciseResult;
        let result = match grade {
            Grade::Found => Some(ExerciseResult::Solved),
            Grade::Close => Some(ExerciseResult::Close),
            Grade::Played | Grade::Other => Some(ExerciseResult::Wrong),
            _ => None,
        };
        if let Some(result) = result
            && let Some(a) = self.active.get_untracked()
            && a.drill.exercise.is_some()
        {
            let m = a.drill;
            let attempt = rbc_wire::ExerciseAttempt {
                game_id: m.game_id,
                ply: m.ply,
                fen: m.fen,
                best: m.best,
                variant: a.variant,
                played: m.played,
                result,
            };
            let refresh = rv.ctx.library.home_refresh;
            let status = rv.ctx.shell.status;
            crate::latest::spawn_detached(async move {
                match api::record_exercise(&attempt).await {
                    Ok(()) => {
                        let _ = refresh.try_update(|n| *n = n.wrapping_add(1));
                    }
                    Err(e) => {
                        let _ = status.try_set(e);
                    }
                }
            });
        }
        self.active.update(|a| {
            if let Some(a) = a {
                a.grade = grade
            }
        });
        if matches!(grade, Grade::Found | Grade::Close) {
            self.completed.update(|done| {
                done.insert(ply);
            });
        }
    }
    pub(super) fn try_move(self, rv: Review, uci: &str, san: &str, fen: &str) -> bool {
        let Some(a) = self.active.get_untracked() else {
            return false;
        };
        if !a.waiting() {
            return true;
        }
        let ply = a.drill.ply;
        rv.line.set(vec![(san.into(), fen.into())]);
        if uci == a.drill.best || san == a.best_san {
            self.grade(rv, ply, Grade::Found);
        } else if san == a.drill.played {
            self.grade(rv, ply, Grade::Played);
        } else {
            self.grade(rv, ply, Grade::Checking);
            let after = fen.to_owned();
            rv.tasks.spawn(self.search.until_cancelled(async move {
                let grade = match mistakes::near_best(&a.drill.fen, &after, &a.variant).await {
                    Some(true) => Grade::Close,
                    Some(false) => Grade::Other,
                    None => Grade::Unknown,
                };
                self.grade(rv, ply, grade);
            }));
        }
        true
    }

    fn compare(self, rv: Review, a: Attempt) {
        self.loading.set(true);
        self.choices.set(None);
        let depth = self.depth.get_untracked();
        rv.tasks.spawn(self.analysis.until_cancelled(async move {
            let body = api::AnalyzeBody {
                fen: a.drill.fen.clone(),
                variant: Some(a.variant.clone()),
                depth: Some(depth),
                lines: Some(3),
                engines: api::Engines::Default,
            };
            let choices = api::ask_engines(&body)
                .await
                .and_then(api::AnalyzeReply::lines)
                .map(|lines| {
                    lines
                        .into_iter()
                        .filter_map(|line| {
                            let moves = review::play_line(&a.drill.fen, &line.pv, &a.variant)?;
                            (!moves.is_empty()).then(|| Variation {
                                moves: moves.into_iter().map(|(m, f)| (m.san, f)).collect(),
                                score: crate::model::score_text(line.score_cp, line.mate),
                            })
                        })
                        .collect()
                });
            self.choices.set(Some(choices));
            self.loading.set(false);
        }));
    }

    fn show_line(self, rv: Review, index: usize, count: usize) {
        let Some(moves) = self.choices.with_untracked(|list| {
            let v = list.as_ref()?.as_ref().ok()?.get(index)?;
            Some(v.moves[..count.min(v.moves.len())].to_vec())
        }) else {
            return;
        };
        self.search.cancel();
        if self.cursor.get_untracked().is_none() {
            let pos = rv.pos.get_untracked();
            rv.pos.set(pos.saturating_sub(1));
            rv.navigated.set(true);
        }
        self.cursor.set(Some((index, moves.len())));
        rv.marks.set(vec![]);
        rv.line_eval.set(None);
        rv.line.set(moves);
    }
}

fn drill(rv: Review, ply: usize) -> Option<Attempt> {
    let m = rv.with_report(|(r, _)| r.moves.get(ply).cloned())??;
    let best = m.best_move?;
    rv.with_game(|g| {
        let fen = g.steps.get(ply)?.fen.clone();
        let as_white = white_to_move(&fen);
        let best_san = review::san_of(&fen, &best, &g.variant)?;
        Some(Attempt {
            variant: g.variant.clone(),
            best_san,
            grade: Grade::Waiting,
            drill: api::YourMistake {
                exercise: m.lichess.is_serious().then(|| rbc_wire::Exercise {
                    variant: g.variant.clone(),
                    blunder: m.lichess == api::MoveLabel::Blunder,
                    before: m.win_before,
                    after: m.win_after,
                    depth: rv.guide.depth.get_untracked(),
                    ..Default::default()
                }),
                game_id: rv.id,
                ply,
                fen,
                as_white,
                opponent: g.name(!as_white, &rv.lang()),
                played: m.san.clone(),
                best,
            },
        })
    })?
}

fn train(rv: Review, a: Attempt) {
    let ctx = rv.ctx;
    ctx.training.review_drill.set(Some((a.drill, a.variant)));
    ctx.training.puzzle_source.set(Some("mine"));
    ctx.training.touch(crate::views::trainer::Exercise::Mistake);
    crate::handlers::switch_tab(ctx)(Tab::Puzzles);
}

// A tactical claim needs a legal reply in this position, not just a score drop.
pub(super) fn consequence(rv: Review, ply: usize, lang: &str) -> Option<String> {
    let reply = rv.with_report(|(r, _)| {
        r.moves.get(ply).filter(|m| m.lichess.is_error())?;
        r.moves.get(ply + 1)?.best_move.clone()
    })??;
    let san =
        rv.with_game(|g| review::san_of(&g.steps.get(ply + 1)?.fen, &reply, &g.variant))??;
    let key = if san.ends_with('#') {
        "guide.mate"
    } else if san.ends_with('+') {
        "guide.check"
    } else if san.contains('x') {
        "guide.capture"
    } else {
        return None;
    };
    Some(format!(" {}", i18n::tf(lang, key, &[("san", san)])))
}

pub(super) fn feedback(rv: Review) -> impl IntoView {
    move || {
        let a = rv.guide.active.get()?;
        let lang = rv.lang();
        let (key, result) = match a.grade {
            Grade::Waiting => ("guide.solve", "waiting"),
            Grade::Checking => ("puzzles.checking", "checking"),
            Grade::Found => ("guide.found", "correct"),
            Grade::Close => ("guide.close", "correct"),
            Grade::Other => ("guide.other", "retry"),
            Grade::Played => ("guide.played", "retry"),
            Grade::Unknown => ("guide.unavailable", "unknown"),
            Grade::Shown => ("guide.shown", "shown"),
        };
        let played = rv
            .line
            .with(|l| l.first().map(|(san, _)| san.clone()).unwrap_or_default());
        let turn = i18n::side(&lang, a.drill.as_white);
        let number = review::numbered(0, &a.drill.fen).0.to_string();
        Some(view! {
            <div class="guided-attempt" data-grade=result>
                <strong>{i18n::tf(&lang,"guide.turn",&[("side",turn.to_string()),("number",number)])}</strong>
                <p>{i18n::tf(&lang,key,&[("san",a.best_san),("move",played)])}</p>
            </div>
        })
    }
}

/// Give the recorded move's cost without leaking the solution during a retry.
pub(super) fn lesson(rv: Review) -> impl IntoView {
    move || {
        let a = rv.guide.active.get()?;
        let lang = rv.lang();
        let ply = a.drill.ply;
        let name = rv.with_game(|g| g.named(ply))?;
        let verdict = rv.with_report(|(r, _)| r.moves.get(ply).cloned())??;
        let again = a.clone();
        let show = a.clone();
        let solved = matches!(a.grade, Grade::Found | Grade::Close | Grade::Shown);
        let error = verdict.lichess.is_error();
        let compare = a.clone();
        Some(view! {
            <section class="guide-lesson panel">
                {(!a.waiting()&&a.grade!=Grade::Checking).then(||view!{
                    <p class="review-move"><b>{name}</b>
                        <span class=format!("review-badge {}",verdict.lichess)>{i18n::t(&lang,review::label_key(verdict.lichess))}</span>
                    </p>
                    {error.then(||view!{
                        <p>{i18n::tf(&lang,"guide.cost",&[("from",review::pct(verdict.win_before)),("to",review::pct(verdict.win_after))])}{consequence(rv,ply,&lang)}</p>
                    })}
                })}
                {a.waiting().then(||view!{<p class="muted">{i18n::t(&lang,"guide.rules")}</p>})}
                <div class="guide-row">
                    {(!a.waiting()).then(||view!{<button class="guide-again" on:click=move |_|rv.guide.begin(rv,again.clone(),false)>{i18n::t(&lang,"review.retry")}</button>})}
                    {(!solved).then(||view!{<button class="guide-reveal" on:click=move |_|rv.guide.begin(rv,show.clone(),true)>{i18n::t(&lang,"guide.reveal")}</button>})}
                    {solved.then(||view!{<button class="guide-review-lines" on:click=move |_|{
                        rv.go(ply+1);
                        rv.guide.compare(rv,compare.clone());
                    }>{i18n::t(&lang,"guide.compare")}</button>})}
                    <button class="guide-back" on:click=move |_|rv.guide.back(rv)>{i18n::t(&lang,"review.back")}</button>
                </div>
            </section>
        })
    }
}

// Walk remaining mistakes in game order. Completed points are still
// available from the overview and via the graph.
fn next_moment(
    moments: &[usize],
    done: &std::collections::BTreeSet<usize>,
    pos: usize,
) -> Option<usize> {
    let start = moments.partition_point(|&ply| ply < pos);
    moments[start..]
        .iter()
        .chain(&moments[..start])
        .copied()
        .find(|p| !done.contains(p))
        .or_else(|| moments.first().copied())
}
pub(super) fn controls(rv: Review, pane: RwSignal<&'static str>) -> impl IntoView {
    let guide = rv.guide;
    move || {
        let lang = rv.lang();
        let moments = rv.with_report(|(r, _)| review::key_moments(r, 6))?;
        let active = guide.active.get();
        let pos = active.as_ref().map_or(rv.pos.get(), |a| a.drill.ply + 1);
        let attempt = active.clone().or_else(|| drill(rv, pos.checked_sub(1)?));
        let next = guide
            .completed
            .with(|done| next_moment(&moments, done, pos));
        let done = guide
            .completed
            .with(|d| moments.iter().filter(|p| d.contains(*p)).count());
        let total = moments.len();
        let label = if done == total && total > 0 && pos > 0 {
            "guide.finished"
        } else if pos == 0 && total > 0 && done == 0 {
            "guide.start"
        } else {
            "position.next"
        };
        let at_start = pos == 0;
        let errors = rv
            .with_report(|(r, _)| {
                r.moves
                    .iter()
                    .filter(|m| {
                        m.lichess.is_serious()
                            && m.best_move.as_ref().is_some_and(|best| best != &m.uci)
                    })
                    .count()
            })
            .unwrap_or_default();
        let ordinary = active.is_none() && rv.line.with(Vec::is_empty);
        let show = attempt.clone();
        let retry = attempt.clone();
        let exercise = attempt.filter(|a| a.best_san != a.drill.played);
        Some(view! {
            <div class="guided-controls" hidden=move||pane.get()=="chat"||guide.cursor.get().is_some()>
            {(at_start && errors>0).then(||view!{<small class="drill-generated">{i18n::tf(&lang,"drill.generated",&[("n",errors.to_string())])}</small>})}
            <div class="moment-actions">
                {(!at_start && ordinary).then(||view!{
                    <button class="retry-move" on:click=move |_|{
                        if let Some(a)=retry.clone(){pane.set("overview");guide.begin(rv,a,false)}else{rv.go(pos-1)}
                    }>{i18n::t(&lang,"position.retry")}</button>
                })}
                {next.map(|ply|view!{
                    <button class="next-moment" on:click=move |_|{if done==total && pos>0{rv.go(0);pane.set("overview")}else{rv.go(ply+1)}}>{i18n::t(&lang,label)}{crate::views::icons::icon("next")}</button>
                })}
            </div>
            <div class="guide-row">
                {(ordinary && !at_start).then(||show.map(|a|view!{
                    <button class="guide-best" on:click=move |_|{pane.set("overview");guide.begin(rv,a.clone(),true)}>{i18n::t(&lang,"guide.reveal")}</button>
                }))}
                {exercise.filter(|_|ordinary).map(|a|view!{<button class="guide-train" on:click=move |_|train(rv,a.clone())>{i18n::t(&lang,"guide.train")}</button>})}
                {(total>0).then(||view!{<small class="guide-progress">{i18n::tf(&lang,"guide.progress",&[("done",done.to_string()),("total",total.to_string())])}</small>})}
            </div>
            </div>
        })
    }
}

pub(super) fn alternatives(rv: Review) -> impl IntoView {
    let guide = rv.guide;
    move || {
        let lang = rv.lang();
        if guide.active.get().is_some() {
            return None;
        }
        let cursor = guide.cursor.get();
        let ply = if cursor.is_some() {
            rv.pos.get()
        } else {
            if !rv.line.with(Vec::is_empty) {
                return None;
            }
            rv.pos.get().checked_sub(1)?
        };
        let a = drill(rv, ply)?;
        let loading = guide.loading.get();
        let choices = guide.choices.get();
        let heading = i18n::tf(
            &lang,
            "guide.lines",
            &[
                ("side", i18n::side(&lang, a.drill.as_white).to_owned()),
                ("depth", guide.depth.get().to_string()),
            ],
        );
        let selected = cursor.and_then(|(index, n)| {
            Some((
                index,
                n,
                choices.as_ref()?.as_ref().ok()?.get(index)?.moves.len(),
            ))
        });
        Some(view! {
            <section class="guide-lines">
            {choices.is_some().then(||view!{<small class="muted">{heading}</small>})}
            {if let Some((index,n,len))=selected{
                view!{<div class="guide-row">
                <button class="guide-prev" disabled=n==0 on:click=move |_|guide.show_line(rv,index,n.saturating_sub(1))>{i18n::t(&lang,"guide.prev")}</button>
                <span>{n}" / "{len}</span>
                <button class="guide-step" disabled=n==len on:click=move |_|guide.show_line(rv,index,n+1)>{i18n::t(&lang,"guide.step")}</button>
                <button class="guide-return" on:click=move |_|rv.go(ply+1)>{i18n::t(&lang,"review.back")}</button>
                </div>}.into_any()
            }else if loading{
                view!{<button class="guide-cancel" on:click=move |_|{guide.analysis.cancel();guide.loading.set(false)}>{i18n::t(&lang,"play.stop")}</button>}.into_any()
            }else{
                view!{<button class="guide-compare" on:click=move |_|guide.compare(rv,a.clone())>{i18n::t(&lang,"guide.compare")}</button>}.into_any()
            }}
            {choices.map(|answer|match answer{
                Err(e)=>view!{<p role="alert">{e}</p>}.into_any(),
                Ok(lines) if lines.is_empty()=>view!{<p>{i18n::t(&lang,"api.no_line")}</p>}.into_any(),
                Ok(lines)=>view!{{lines.into_iter().enumerate().map(|(i,v)|{
                    let text=v.moves.iter().take(6).map(|(san,_)|san.as_str()).collect::<Vec<_>>().join(" ");
                    view!{<button class="guide-pv" aria-pressed=cursor.is_some_and(|(k,_)|k==i).to_string() on:click=move |_|guide.show_line(rv,i,1)><strong>{v.score}</strong><span>{text}</span></button>}
                }).collect_view()}}.into_any(),
            })}
            </section>
        })
    }
}

#[cfg(test)]
mod tests {
    use super::next_moment;
    #[test]
    fn the_tour_wraps_and_skips_solved_positions() {
        let moments = [1, 3, 9];
        let done = [3].into_iter().collect();
        assert_eq!(next_moment(&moments, &done, 2), Some(9));
        assert_eq!(next_moment(&moments, &done, 10), Some(1));
        assert_eq!(next_moment(&[], &done, 0), None);
    }
}
