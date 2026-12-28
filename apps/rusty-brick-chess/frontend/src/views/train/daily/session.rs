use super::*;

pub(super) fn run(s: Daily) -> impl IntoView {
    move || {
        s.data.with(|d| {
            let session = d.as_ref()?.session.as_ref()?;
            let index = session.results.len();
            let elapsed=session.seconds.iter().sum::<u32>();
            let timed_out=session.options.minutes>0&&elapsed>=session.options.minutes*60;
            if let Some(card) = session.cards.get(index).filter(|_|!timed_out) {
                Some(exercise(s,session,index,card.clone()).into_any())
            } else {
                let clean = session
                    .results
                    .iter()
                    .filter(|g| **g == Grade::Correct)
                    .count();
                let skipped = session
                    .results
                    .iter()
                    .filter(|g| **g == Grade::Skipped)
                    .count();
                Some(view!{<section class="daily-card daily-summary">
 <h2>{s.tr("plan.done")}</h2><strong>{clean}" / "{index}" "{s.tr("plan.clean")}</strong>
 <p>{format!("{}:{:02}",elapsed/60,elapsed%60)}" · "{s.tr("plan.streak")}" "{session.results.split(|g|*g!=Grade::Correct).map(<[Grade]>::len).max().unwrap_or(0)}</p>
 <p>{s.tr("plan.skipped")}" · "{skipped}</p>
 {session.cards.iter().zip(&session.results).filter(|(_,g)|**g!=Grade::Correct).map(|(c,_)|{
 let fen=c.lesson.fen.clone();let title=c.lesson.title.clone();
 view!{<button on:click=move |_|s.analyze(fen.clone(),title.clone())>{s.label(c.lesson.mode)}" · "{review::line_text(&c.lesson.fen,&c.lesson.line,"standard").unwrap_or_default()}</button>}
 }).collect_view()}
 <button class="primary" on:click=move |_|s.go(Page::Plan)>{s.tr("plan.today")}</button>
 <button on:click=move |_|s.send(Action::Read,Page::Report)>{s.tr("plan.report")}</button>
 </section>}.into_any())
            }
        })
    }
}

fn exercise(s: Daily, session: &Session, index: usize, card: Card) -> impl IntoView + use<> {
    let id = session.id;
    let total = session.cards.len();
    let elapsed = session.seconds.iter().sum::<u32>();
    let minutes = session.options.minutes;
    let auto = session.options.auto;
    let deferred = session.options.deferred;
    let started = js_sys::Date::now();
    let seconds = move || ((js_sys::Date::now() - started) / 1000.).round() as u32;
    let clock = RwSignal::new(elapsed);
    if let Ok(timer) = set_interval_with_handle(
        move || clock.set(elapsed + seconds()),
        std::time::Duration::from_secs(1),
    ) {
        on_cleanup(move || timer.clear());
    }
    let lesson = card.lesson;
    let mode = lesson.mode;
    let line = lesson.line.clone();
    let first = lesson.fen.clone();
    let moves = review::play_line(&first, &line, "standard").unwrap_or_default();
    let solution = moves
        .iter()
        .map(|(m, _)| m.san.clone())
        .collect::<Vec<_>>()
        .join(" ");
    let white = model::white_to_move(&first);
    // Ask for the occupant after the supplied line, without moving the board.
    let target = if mode == Mode::Vision {
        moves.last().and_then(|(_, fen)| {
            let before = model::pieces_from_fen(&first);
            let after = model::pieces_from_fen(fen);
            after
                .iter()
                .enumerate()
                .find(|(i, p)| p.is_some() && **p != before[*i])
                .or_else(|| after.iter().enumerate().find(|(_, p)| p.is_some()))
                .map(|(i, p)| {
                    (
                        format!("{}{}", (b'a' + i as u8 % 8) as char, 1 + i / 8),
                        p.unwrap_or_default(),
                    )
                })
        })
    } else {
        None
    };
    let answer = target.as_ref().map(|(_, piece)| piece.to_string());
    let objective = match mode {
        Mode::Vision => format!(
            "{} · {} · {}",
            solution,
            s.tr("plan.occupant"),
            target.as_ref().map_or("—", |(sq, _)| sq.as_str())
        ),
        Mode::Calculation if lesson.title == "#1" => s.tr("plan.mate1").to_owned(),
        Mode::Calculation if lesson.title == "#2" => s.tr("plan.mate2").to_owned(),
        Mode::Calculation => lesson.title.clone(),
        Mode::Endgame if lesson.title == "KP–K" => s.tr("plan.promote").to_owned(),
        Mode::Endgame | Mode::Tactics
            if lesson.title == "#1" || lesson.title == "KQ–K" || lesson.title == "KR–K" =>
        {
            s.tr("plan.mate1").to_owned()
        }
        _ => s.tr("plan.find").to_owned(),
    };
    let solution = if let Some(piece) = answer.as_ref() {
        format!("{solution} · {piece}")
    } else {
        solution
    };
    let title = if matches!(mode, Mode::Calculation | Mode::Vision) {
        s.label(mode).to_string()
    } else {
        lesson.title.clone()
    };
    let hint = lesson.hint.clone();
    let explanation = lesson.explanation;
    let load = RwSignal::new(first.clone());
    let hidden = RwSignal::new(false);
    let helped = RwSignal::new(false);
    let message = RwSignal::new("");
    let answers = RwSignal::new(Vec::<String>::new());
    let finished = RwSignal::new(None::<Grade>);
    let draft = RwSignal::new(String::new());
    let result = RwSignal::new(String::new());
    let reveal = RwSignal::new(false);
    let refresh = move || load.update(|_| {});
    let expected = StoredValue::new(line);
    let path = StoredValue::new(moves);
    let alternatives = StoredValue::new(card.alternatives);
    let candidates = RwSignal::new(Vec::<String>::new());
    let hint_square = RwSignal::new(String::new());
    let verify = move |uci: String| {
        hint_square.set(String::new());
        if finished.get_untracked().is_some() || s.busy.get_untracked() {
            return;
        }
        let ply = answers.with_untracked(Vec::len) * 2;
        if expected.with_value(|m| m.get(ply) == Some(&uci))
            || alternatives.with_value(|a| a.contains(&uci))
        {
            answers.update(|a| a.push(uci));
            if ply + 2 >= expected.with_value(Vec::len) {
                finished.set(Some(if helped.get_untracked() {
                    Grade::Assisted
                } else {
                    Grade::Correct
                }));
                hidden.set(false);
                message.set("plan.right");
                reveal.set(true);
            } else {
                load.set(path.with_value(|p| p[ply + 1].1.clone()));
                message.set("plan.continue");
            }
        } else {
            helped.set(true);
            if deferred {
                finish_failed(finished);
            }
            message.set("plan.retry");
            refresh();
        }
    };
    let full = mode == Mode::Calculation || mode == Mode::Vision;
    let check = move |_| {
        let tokens = draft
            .get_untracked()
            .split_whitespace()
            .map(String::from)
            .collect::<Vec<_>>();
        let san = review::replay(&load.get_untracked(), &tokens, "standard");
        let played = if let Some(piece) = answer.as_ref() {
            if draft.get_untracked().trim() == piece {
                expected.get_value()
            } else {
                vec![]
            }
        } else if san.len() == tokens.len() + 1 {
            san.iter()
                .filter_map(|st| st.played.as_ref().map(|m| m.uci.clone()))
                .collect::<Vec<_>>()
        } else {
            tokens
        };
        if mode == Mode::Calculation {
            let common =
                expected.with_value(|m| m.iter().zip(&played).take_while(|(a, b)| a == b).count());
            let text = draft.get_untracked();
            candidates.update(|c| {
                if c.len() >= 6 {
                    c.remove(0);
                }
                c.push(format!(
                    "{text} · {common}/{}",
                    expected.with_value(Vec::len)
                ));
            });
        }
        if expected.with_value(|m| *m == played) {
            answers.set(played.into_iter().step_by(2).collect());
            finished.set(Some(if helped.get_untracked() {
                Grade::Assisted
            } else {
                Grade::Correct
            }));
            hidden.set(false);
            message.set("plan.right");
            reveal.set(true);
            if let Some(fen) = path.with_value(|p| p.last().map(|s| s.1.clone())) {
                load.set(fen);
            }
        } else {
            helped.set(true);
            if deferred {
                finish_failed(finished);
            }
            message.set("plan.retry");
        }
    };
    let show = move |_| {
        if let Some(fen) = path.with_value(|p| p.last().map(|s| s.1.clone())) {
            load.set(fen);
        }
        hidden.set(false);
        reveal.set(true);
        message.set("plan.revealed");
        finished.set(Some(Grade::Revealed));
    };
    let submit = move |grade| {
        s.send(
            Action::Grade {
                seconds: seconds(),
                id,
                index,
                grade,
                answers: answers.get_untracked(),
            },
            Page::Run,
        )
    };
    Effect::new(move |_| {
        if let Some(grade) = finished.get()
            && (auto || deferred)
        {
            submit(grade);
        }
    });
    let board = view! {<div class="daily-board" class:concealed=move||hidden.get()>
    <Board pgn=Signal::derive(String::new) board_only=true resize_key="daily"
    load_fen=Signal::derive(move ||Some((load.get(),"standard".into())))
    orientation=Signal::derive(move||if white{"white".to_owned()}else{"black".to_owned()})
    interaction_disabled=Signal::derive(move||full||finished.get().is_some()||s.busy.get())
    on_move=Callback::new(move |(uci,_,_):(String,String,String)|verify(uci))/>
    </div>};
    let panel = view! {
    <div class="daily-count"><strong>{s.label(mode)}</strong><span>{index+1}" / "{total}</span></div>
    <small class="daily-clock">{move||{let t=clock.get();format!("{}:{:02}",t/60,t%60)}}{(minutes>0).then(||format!(" / {minutes}:00"))}</small>
    <progress max=total value=index aria-label=s.tr("trainer.progress")></progress>
    <h2>{title}</h2>
    <p>{i18n::side(&s.ctx.settings.language.get_untracked(),white)}" · "{objective}</p>
    {(mode==Mode::Calculation).then(||view!{<small>{s.tr("plan.predict")}</small>})}
    {full.then(||view!{<label>{s.tr(if mode==Mode::Vision{"plan.piece"}else{"plan.line"})}<input class="daily-line" autocomplete="off" prop:value=move||draft.get() on:input=move|ev|draft.set(event_target_value(&ev))/></label>
    <button class="primary daily-check" disabled=move||finished.get().is_some()||draft.with(|q|q.trim().is_empty()) on:click=check>{s.tr("plan.check")}</button>})}
    {(mode==Mode::Calculation&&!deferred).then(||view!{<small>{s.tr("plan.matched")}</small><ol>{move||candidates.get().into_iter().map(|line|view!{<li>{line}</li>}).collect_view()}</ol>})}
    {(mode==Mode::Vision).then(||view!{<button class="daily-hide" disabled=move||finished.get().is_some() on:click=move |_|hidden.update(|v|*v= !*v)>{move||s.tr(if hidden.get(){"plan.show"}else{"plan.hide"})}</button>})}
    {(mode==Mode::Endgame).then(||view!{<button class="daily-probe" on:click=move |_|{
    helped.set(true);let fen=load.get_untracked();result.set(s.tr("train.loading").into());
    let ticket=s.latest.ticket();
    s.tasks.spawn(async move{let r=probe_text(&fen).await;if ticket.current()&&result.try_get_untracked().is_some(){result.set(r);}});
    }>{s.tr("plan.probe")}</button><p role="status">{move||result.get()}</p>})}
    <div role="status" hidden=deferred class="daily-feedback">{move||if message.get().is_empty(){""}else{s.tr(message.get())}}</div>
    {move||helped.get().then(||view!{<p>{hint.clone()}</p>})}
    <div class="daily-explain" hidden=move||deferred||!reveal.get()><strong>{solution}</strong><div class="lesson-markdown" inner_html=crate::markdown::render(&explanation)></div></div>
    {move||if let Some(g)=finished.get(){
    view!{<button class="primary daily-next" disabled=move||s.busy.get() on:click=move |_|submit(g)>{s.tr(if index+1==total{"plan.finish"}else{"plan.next"})}</button>}.into_any()
    }else{
    view!{<div class="daily-buttons">
    <button on:click=move |_|{helped.set(true);let ply=answers.with_untracked(Vec::len)*2;let square=expected.with_value(|l|l.get(ply).and_then(|m|m.get(..2)).unwrap_or_default().to_string());hint_square.set(square);message.set("plan.hint");}>{s.tr("plan.hint")}</button>
    <button class="daily-reveal" hidden=deferred on:click=show>{s.tr("plan.reveal")}</button>
    </div>}.into_any()
    }}
    <span>{move||hint_square.get()}</span>
    <button class="daily-skip" disabled=move||s.busy.get() on:click=move |_|submit(Grade::Skipped)>{s.tr("plan.skip")}</button>
    <button on:click=move |_|s.analyze(load.get_untracked(),s.label(mode).into())>{s.tr("nav.analysis")}</button>
    };
    view! {<div class="daily-stage" data-exercise="daily">{crate::views::layouts::board("daily-stage-board","daily-card daily-controls",board,panel)}</div>}
}
async fn probe_text(fen: &str) -> String {
    match api::tablebase(fen, "standard").await {
        Ok(r) => format!(
            "WDL {} · 50 {} · DTZ {}{} · {}",
            r.wdl,
            r.current_wdl.as_deref().unwrap_or("—"),
            if r.rounded { "≈" } else { "" },
            r.dtz.map_or_else(|| "—".to_string(), |d| d.to_string()),
            r.best_move.as_deref().unwrap_or("—")
        ),
        Err(e) => e,
    }
}
pub(super) fn probe(s: Daily) -> impl IntoView {
    let fen = RwSignal::new("7k/8/5KQ1/8/8/8/8/8 w - - 0 1".to_owned());
    let position = RwSignal::new(fen.get_untracked());
    let material = RwSignal::new("KQvK".to_string());
    let examples = [
        ("KQvK", "7k/8/5KQ1/8/8/8/8/8 w - - 0 1"),
        ("KRvK", "7k/5K2/8/8/8/8/8/R7 w - - 0 1"),
        ("KBBvK", "7k/5K2/8/8/8/8/8/1B4B1 w - - 0 1"),
        ("KBNvK", "7k/5K2/8/6N1/8/6B1/8/8 w - - 0 1"),
        ("KPvK", "8/4k3/8/4K3/4P3/8/8/8 w - - 0 1"),
        ("KPvKP", "8/6p1/8/2P5/8/7k/8/K7 w - - 0 1"),
        ("KRPvKR", "1K6/1P2k3/8/8/8/8/r7/3R4 w - - 0 1"),
        ("KBPvK", "k7/P7/2K5/8/8/8/8/2B5 w - - 0 1"),
    ];
    let result = RwSignal::new(String::new());
    let resistance = RwSignal::new(false);
    let trace = RwSignal::new(Vec::<String>::new());
    let reply = move |_| {
        let current = fen.get_untracked();
        let ticket = s.latest.ticket();
        let optimal = resistance.get_untracked();
        s.tasks.spawn(async move {
            let choice = if optimal {
                api::tablebase(&current, "standard")
                    .await
                    .map(|r| r.best_move)
            } else {
                api::analyze(&current, 8, "standard")
                    .await
                    .map(|r| Some(r.best_move))
            };
            if !ticket.current() || fen.try_get_untracked().is_none() {
                return;
            }
            match choice {
                Ok(Some(uci)) => {
                    if let Some((mv, next)) = review::play_line(&current, &[uci], "standard")
                        .and_then(|mut line| line.pop())
                    {
                        trace.update(|v| v.push(mv.san));
                        position.set(next.clone());
                        fen.set(next);
                        result.set(String::new());
                    } else {
                        result.set(s.tr("plan.no_move").into());
                    }
                }
                Ok(None) => result.set(s.tr("plan.no_move").into()),
                Err(e) => result.set(e),
            }
        });
    };
    let query = move |_| {
        let value = fen.get_untracked();
        let ticket = s.latest.ticket();
        position.set(value.clone());
        result.set(s.tr("train.loading").to_owned());
        s.tasks.spawn(async move {
            let text = probe_text(&value).await;
            if ticket.current() && result.try_get_untracked().is_some() {
                result.set(text);
            }
        });
    };
    view! {<div class="daily-stage">
       <div class="daily-board"><Board pgn=Signal::derive(String::new) board_only=true
       load_fen=Signal::derive(move||Some((position.get(),"standard".into())))
       on_move=Callback::new(move |(_,san,f):(String,String,String)|{
        s.latest.cancel();trace.update(|v|v.push(san));fen.set(f.clone());position.set(f);
        result.set(String::new());})/></div>
       <div class="daily-card"><h2>{s.tr("plan.probe")}</h2><p>{s.tr("plan.tb_help")}</p>
       <label>{s.tr("plan.material")}<select class="endgame-material" on:change=move |ev|{
        let key=event_target_value(&ev);
        if let Some((_,start))=examples.iter().find(|(label,_)|*label==key){fen.set((*start).to_string());position.set((*start).to_string());material.set(key);trace.set(Vec::new());s.latest.cancel();result.set(String::new());}
       }>{examples.into_iter().map(|(label,_)|view!{<option>{label}</option>}).collect_view()}</select></label>
       <button class="daily-generate" on:click=move |_|{
          let ticket=s.latest.ticket();let key=material.get_untracked();
          s.tasks.spawn(async move{
          let answer=api::endgame(&key).await;
          if ticket.current()&&fen.try_get_untracked().is_some(){match answer{
          Ok(f)=>{trace.set(Vec::new());position.set(f.clone());fen.set(f);result.set(String::new());}
          Err(e)=>result.set(e)
          }}
          });
       }>{s.tr("plan.generate")}</button>
       <label>"FEN"<input class="daily-fen" prop:value=move||fen.get() on:input=move|e|{trace.set(Vec::new());fen.set(event_target_value(&e));result.set(String::new());s.latest.cancel();}/></label>
       <button class="primary daily-query" on:click=query>{s.tr("plan.query")}</button>
       <p role="status">{move||result.get()}</p>
       <small>{s.tr("plan.wdl")}</small>
       <label>{s.tr("plan.resistance")}<select class="daily-resistance" on:change=move|e|resistance.set(event_target_value(&e)=="optimal")>
       <option value="practical">{s.tr("plan.engine8")}</option><option value="optimal">{s.tr("plan.optimal")}</option></select></label>
       <button class="daily-reply" on:click=reply>{s.tr("plan.reply")}</button>
       <p class="daily-trace">{move||trace.with(|moves|moves.join(" "))}</p>
       <button on:click=move |_|{s.mode.set(Mode::Endgame);s.go(Page::Plan)}>{s.tr("plan.endgame")}</button>
       <button class="daily-spar" on:click=move |_|{
    let mut doc=crate::handoff::Document::analysis(s.ctx);doc.fen=fen.get_untracked();doc.start=doc.fen.clone();doc.moves.clear();doc.ply=0;doc.variant="standard".into();doc.flipped= !model::white_to_move(&doc.fen);doc.transfer(s.ctx,crate::handoff::Target::Spar);
    }>{s.tr("plan.spar")}</button>
    <button on:click=move |_|s.analyze(position.get_untracked(),s.tr("plan.endgame").into())>{s.tr("nav.analysis")}</button>
       </div></div>}
}

fn finish_failed(f: RwSignal<Option<Grade>>) {
    f.set(Some(Grade::Revealed));
}
