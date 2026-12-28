use super::*;
use sha2::{Digest, Sha256};
fn digest(pack: &Pack) -> Result<String, serde_json::Error> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(pack)?)))
}
fn decode(text: &str) -> Option<Pack> {
    let doc: serde_json::Value = serde_json::from_str(text).ok()?;
    let pack: Pack = serde_json::from_value(doc.clone()).ok()?;
    if doc
        .get("format")
        .is_some_and(|format| format != "rbc-training/1")
    {
        return None;
    }
    if pack.version != 1 || pack.lessons.is_empty() || pack.lessons.len() > 200 {
        return None;
    }
    if let Some(expected) = doc.get("sha256")
        && expected.as_str()? != digest(&pack).ok()?
    {
        return None;
    }
    Some(pack)
}

const CATALOG: [(&str, &str); 2] = [
    (
        "board-essentials.rbc.json",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../docs/assets/board-essentials.rbc.json"
        )),
    ),
    (
        "endgame-workshop.rbc.json",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../docs/assets/endgame-workshop.rbc.json"
        )),
    ),
];
fn catalog(s: Daily) -> impl IntoView {
    view! {<details class="pack-catalog"><summary>{s.tr("plus.catalog")}</summary>
        {CATALOG.into_iter().filter_map(|(file,raw)|{
            let doc:serde_json::Value=serde_json::from_str(raw).ok()?;
            let pack=decode(raw)?;
            let keys=["title","author","source","license"].map(|k|doc[k].as_str().unwrap_or_default().to_owned());
            let name=keys[0].clone();
            let installed=s.data.with_untracked(|o|o.as_ref().is_some_and(|o|o.installed.iter().any(|p|p.metadata==keys)));
            let info=format!("{} · {} · {} B · {}",keys[1],pack.lessons.len(),raw.len(),keys[3]);
            Some(view!{<article><strong>{name}</strong><small>{info}</small>
                <button class="pack-install" disabled=move||installed||s.busy.get() on:click=move |_|s.send(Action::Import{pack:pack.clone(),metadata:keys.clone()},Page::Editor)>{s.tr(if installed{"plus.installed"}else{"plus.install"})}</button>
                <button on:click=move |_|model::download(file,raw)>{s.tr("plus.download")}</button>
            </article>})
        }).collect_view()}
    </details>}
}
fn blank() -> Lesson {
    Lesson {
        alternatives: vec![],
        course: String::new(),
        branches: vec![],
        prerequisite: String::new(),
        mode: Mode::Lesson,
        title: String::new(),
        fen: START.into(),
        line: vec![],
        hint: String::new(),
        explanation: String::new(),
    }
}
pub(super) fn lessons(s: Daily) -> impl IntoView {
    let memory = s.ctx.training.lesson_draft;
    let from_study = s.ctx.training.lesson.get_untracked();
    s.ctx.training.lesson.set(None);
    let prior = memory.get_untracked().filter(|_| from_study.is_none());
    let seed = from_study
        .or_else(|| prior.as_ref().map(|p| p.value.clone()))
        .unwrap_or_else(blank);
    let line = RwSignal::new(
        prior
            .as_ref()
            .map_or_else(|| seed.line.join(" "), |p| p.line.clone()),
    );
    let branches = RwSignal::new(prior.as_ref().map_or_else(
        || {
            seed.branches
                .iter()
                .map(|r| r.join(" "))
                .collect::<Vec<_>>()
                .join("\n")
        },
        |p| p.branches.clone(),
    ));
    let original = RwSignal::new(prior.and_then(|p| p.original));
    let draft = RwSignal::new(seed);
    let dirty = Memo::new(move |_| {
        let baseline = original.get().unwrap_or_else(blank);
        draft.get() != baseline
            || line.get() != baseline.line.join(" ")
            || branches.get()
                != baseline
                    .branches
                    .iter()
                    .map(|r| r.join(" "))
                    .collect::<Vec<_>>()
                    .join("\n")
    });
    Effect::new(move |_| {
        let value = draft.get();
        let line = line.get();
        let branches = branches.get();
        let original = original.get();
        memory.set(dirty.get().then_some(super::super::LessonDraft {
            value,
            line,
            branches,
            original,
        }));
    });
    let removing = RwSignal::new(false);
    let choose = move |item: Option<Lesson>| {
        removing.set(false);
        original.set(item.clone());
        let value = item.unwrap_or_else(blank);
        line.set(value.line.join(" "));
        branches.set(
            value
                .branches
                .iter()
                .map(|r| r.join(" "))
                .collect::<Vec<_>>()
                .join("\n"),
        );
        draft.set(value);
    };
    let chapter = move |_| {
        let Some(id) = s.ctx.shell.study_id.get_untracked() else {
            s.error.set(s.tr("plan.no_chapter").into());
            return;
        };
        let ticket = s.latest.ticket();
        s.tasks.spawn(async move {
            let fetch = async {
                let chapters = api::list_chapters(&id).await?;
                let selected = api::last_chapter(&id);
                let ch = chapters
                    .iter()
                    .find(|c| Some(&c.id) == selected.as_ref())
                    .or_else(|| chapters.first())
                    .ok_or_else(|| s.tr("plan.no_chapter").to_string())?;
                let board = api::get_board(&ch.primary_board_id).await?;
                let content: serde_json::Value =
                    serde_json::from_str(&board.content_json).map_err(|e| e.to_string())?;
                let moves: Vec<String> =
                    serde_json::from_value(content["moves"].clone()).map_err(|e| e.to_string())?;
                if moves.is_empty() || !matches!(board.variant.as_str(), "" | "standard" | "chess")
                {
                    return Err(s.tr("plan.no_chapter").to_owned());
                }
                Ok(Lesson {
                    title: ch.title.clone(),
                    fen: board.start_fen,
                    line: moves,
                    explanation: ch.notes_md.clone(),
                    ..blank()
                })
            }
            .await;
            if ticket.current() && draft.try_get_untracked().is_some() {
                match fetch {
                    Ok(value) => {
                        choose(None);
                        line.set(value.line.join(" "));
                        draft.set(value);
                        s.error.set(String::new());
                    }
                    Err(e) => s.error.set(e),
                }
            }
        });
    };
    let preview = RwSignal::new(false);
    let save = move |_| {
        let mut lesson = draft.get_untracked();
        lesson.branches = branches
            .get_untracked()
            .lines()
            .filter(|v| !v.trim().is_empty())
            .map(|v| v.split_whitespace().map(String::from).collect())
            .collect();
        if lesson.mode != Mode::Lesson {
            lesson.branches.clear();
        }
        lesson.line = line
            .get_untracked()
            .split_whitespace()
            .map(String::from)
            .collect();
        s.send(
            Action::Save {
                lesson,
                previous: original.get_untracked().map(Box::new),
            },
            Page::Editor,
        );
    };
    let receipt = s.receipt;
    let metadata = s.metadata;
    let upload = move |ev: leptos::ev::Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&ev);
        let Some(file) = input.files().and_then(|f| f.get(0)) else {
            return;
        };
        input.set_value("");
        if file.size() > 1_000_000.0 {
            s.error.set(s.tr("plan.bad_pack").into());
            return;
        }
        let epoch = s.ctx.settings.database_epoch.get_untracked();
        model::read_file_as(&file, model::ReadAs::Text, move |text| {
            if s.page.try_get_untracked() != Some(Page::Editor)
                || s.ctx.settings.database_epoch.get_untracked() != epoch
            {
                return;
            }
            match text.and_then(|t| {
                let pack = decode(&t)?;
                let doc: serde_json::Value = serde_json::from_str(&t).ok()?;
                let values = ["title", "author", "source", "license"]
                    .map(|k| doc[k].as_str().unwrap_or_default().to_string());
                metadata.try_set(values);
                receipt.try_set(format!("{} B · SHA-256 {}", t.len(), digest(&pack).ok()?));
                Some(pack)
            }) {
                Some(pack) => s.send(
                    Action::Import {
                        pack,
                        metadata: metadata.get_untracked(),
                    },
                    Page::Editor,
                ),
                None => s.error.set(s.tr("plan.bad_pack").into()),
            }
        });
    };
    let export = move |_| {
        let lessons = s
            .data
            .with_untracked(|v| v.as_ref().map(|d| d.lessons.clone()).unwrap_or_default());
        let pack = Pack {
            version: 1,
            lessons,
        };
        let Ok(checksum) = digest(&pack) else { return };
        let [title, author, source, license] = metadata.get_untracked();
        let json=serde_json::json!({"version":1,"lessons":pack.lessons,"author":author,"source":source,"title":title,"license":license,"sha256":checksum,"format":"rbc-training/1"}).to_string();
        if json.len() > 1_000_000 || pack.lessons.len() > 200 {
            s.error.set(s.tr("plan.bad_pack").into());
            return;
        }
        receipt.set(format!("{} B · SHA-256 {checksum}", json.len()));
        model::download("training.rbc.json", &json);
    };
    view! {<div class="daily-grid">
    <section class="daily-card">
    <h2>{s.tr("plan.lessons")}</h2>
    <button on:click=move |_|choose(None)>{s.tr("plan.add")}</button>
    {move||s.data.with(|v|v.as_ref().map(|d|d.lessons.iter().cloned().map(|item|{let title=if item.course.is_empty(){item.title.clone()}else{format!("{} · {}",item.course,item.title)};view!{
    <button class="lesson-row" on:click=move |_|choose(Some(item.clone()))>{title}</button>
    }}).collect_view()))}
    <h3>{s.tr("plan.packs")}</h3><p>{s.tr("plan.pack_help")}</p>
    {catalog(s)}
    <button class="daily-download" disabled=move||s.busy.get() on:click=move |_|{
        let ticket=s.latest.ticket();s.busy.set(true);
        let epoch=s.ctx.settings.database_epoch.get_untracked();
        s.tasks.spawn(async move{
            let response=api::daily_puzzle().await;
            if !ticket.current()||s.ctx.settings.database_epoch.get_untracked()!=epoch{return}
            s.busy.set(false);
            match response{
                Ok(pack)=>{
                    let name=pack.lessons[0].title.clone();
                    s.send(Action::Import{pack,metadata:[name,"Lichess".into(),"https://lichess.org/training".into(),"CC0".into()]},Page::Editor);
                }
                Err(e)=>s.error.set(e)
            }
        });
    }>{s.tr("plus.todaydownload")}</button>
    <label>{s.tr("plan.import")}<input type="file" class="pack-file" accept=".json,application/json" on:change=upload/></label>
    {move||s.data.with(|d|d.as_ref().map(|o|o.installed.iter().cloned().map(|pack|{
        let [name,author,source,license]=pack.metadata;
        let confirm=RwSignal::new(false);
        view!{<details class="installed-pack"><summary>{if name.trim().is_empty(){format!("{} #{}",s.tr("plan.pack"),pack.id)}else{name}}</summary>
        <small>{format!("v{} · {} · {} B",pack.version,pack.count,pack.bytes)}</small>
        <span>{author}</span><span>{source}</span><span>{license}</span>
        <button class="pack-remove" disabled=move||s.busy.get() on:click=move |_|{
        if confirm.get_untracked(){s.send(Action::Uninstall{receipt:pack.id},Page::Editor)}else{confirm.set(true)}
        }>{move||s.tr(if confirm.get(){"plan.delete_confirm"}else{"plan.uninstall"})}</button>
        </details>}
    }).collect_view()))}
    <details class="pack-meta"><summary>{s.tr("plan.metadata")}</summary>
    {["plan.title","plan.author","plan.origin","plan.license"].into_iter().enumerate().map(|(index,k)|view!{
    <label>{s.tr(k)}<input prop:value=move||metadata.with(|m|m[index].clone()) on:input=move|e|metadata.update(|m|m[index]=event_target_value(&e))/></label>}).collect_view()}
    </details><small class="pack-receipt">{move||receipt.get()}</small>
    <button class="lesson-print" on:click=move |_|{
        let text=s.data.with_untracked(|o|o.as_ref().map(|o|o.lessons.iter().map(|l|{
            let moves=review::line_text(&l.fen,&l.line,"standard").unwrap_or_default();
            format!("{} · {}\n{}\n{}\n{}\n{}",l.course,l.title,l.fen,l.hint,moves,l.explanation)
        }).collect::<Vec<_>>().join("\n\n")).unwrap_or_default());
        if !text.is_empty(){model::download("lessons.txt",&text);}
    }>{s.tr("plus.print")}</button>
    <button class="pack-export" disabled=move||s.data.with(|o|o.as_ref().is_none_or(|d|d.lessons.is_empty())) on:click=export>{s.tr("plan.export")}</button>
    </section>
    <section class="daily-card">
    <h2>{s.tr("plan.editor")}</h2>
    <div class="lesson-unsaved" hidden=move||!dirty.get()><span>{s.tr("plus.draft")}</span>
    <button on:click=move |_|choose(original.get_untracked())>{s.tr("plus.discard")}</button></div>
    {move||original.get().map(|current|view!{
    <details class="lesson-history"><summary>{s.tr("plus.history")}</summary>
    <p>{current.line.join(" ")}</p>
    {s.data.with(|o|o.as_ref().map(|o|o.revisions.iter().filter(|(k,_)|k==&current.title).map(|(_,l)|{
        let saved=l.clone();
        view!{<p>{l.title.clone()}" · "{l.line.join(" ")}" · "{l.hint.clone()}" · "{l.explanation.clone()}</p>
        <button on:click=move |_|{
            line.set(saved.line.join(" "));branches.set(saved.branches.iter().map(|r|r.join(" ")).collect::<Vec<_>>().join("\n"));draft.set(saved.clone());
        }>{s.tr("plus.restore")}</button>}
    }).collect_view()))}</details>})}
    <label>{s.tr("plan.title")}<input class="lesson-title" prop:value=move||draft.with(|d|d.title.clone()) on:input=move|e|draft.update(|d|d.title=event_target_value(&e))/></label>
    <label>{s.tr("plan.kind")}<select class="lesson-mode" prop:value=move||draft.with(|d|MODES.iter().position(|(m,_)|*m==d.mode).unwrap_or(9).to_string()) on:change=move|e|{if let Ok(i)=event_target_value(&e).parse::<usize>()&&let Some((m,_))=MODES.get(i){draft.update(|d|d.mode = *m)}}>
    {MODES.iter().enumerate().skip(5).map(|(i,(_,k))|view!{<option value=i.to_string() selected=i==9>{s.tr(k)}</option>}).collect_view()}</select></label>
    <label>"FEN"<input class="lesson-fen" prop:value=move||draft.with(|d|d.fen.clone()) on:input=move|e|draft.update(|d|d.fen=event_target_value(&e))/></label>
    <button on:click=move |_|{original.set(None);draft.update(|l|l.title.push_str(" (2)"));}>{s.tr("plan.duplicate")}</button>
    <button class="lesson-chapter" on:click=chapter>{s.tr("plan.from_study")}</button>
    <button class="lesson-current" on:click=move |_|{
    let doc=crate::handoff::Document::analysis(s.ctx);
    draft.update(|d|{d.fen=doc.start;d.title=doc.title;});
    line.set(doc.moves.join(" "));
    }>{s.tr("plan.use_analysis")}</button>
    <label>{s.tr("plan.line")}<input class="lesson-line" prop:value=move||line.get() on:input=move|e|line.set(event_target_value(&e))/></label>
    <label>{s.tr("plus.course")}<input class="lesson-course" prop:value=move||draft.with(|l|l.course.clone()) on:input=move|e|draft.update(|l|l.course=event_target_value(&e))/></label>
    <label hidden=move||draft.with(|l|l.mode!=Mode::Lesson)>{s.tr("plus.branches")}<textarea class="lesson-branches" prop:value=move||branches.get() on:input=move|e|branches.set(event_target_value(&e))></textarea></label>
    <label>{s.tr("plan.alt")}<input class="lesson-alt" prop:value=move||draft.with(|d|d.alternatives.join(" ")) on:change=move|e|draft.update(|d|d.alternatives=event_target_value(&e).split_whitespace().map(String::from).collect())/></label>
    <label>{s.tr("plan.required")}<select class="lesson-required" prop:value=move||draft.with(|d|d.prerequisite.clone()) on:change=move|e|draft.update(|d|d.prerequisite=event_target_value(&e))>
    <option value="">"—"</option>{s.data.with_untracked(|o|o.as_ref().map(|d|d.lessons.iter().map(|l|view!{<option value=l.title.clone()>{l.title.clone()}</option>}).collect_view()))}
    </select></label>
    <label>{s.tr("plan.hint")}<input class="lesson-hint" prop:value=move||draft.with(|d|d.hint.clone()) on:input=move|e|draft.update(|d|d.hint=event_target_value(&e))/></label>
    <label>{s.tr("plan.note")}<textarea class="lesson-note" prop:value=move||draft.with(|d|d.explanation.clone()) on:input=move|e|draft.update(|d|d.explanation=event_target_value(&e))></textarea></label>
    <button class="lesson-preview" on:click=move |_|preview.update(|on|*on= !*on)>{s.tr("plan.preview")}</button>
    {move||preview.get().then(||{
        let l=draft.get();let start=l.fen.clone();
        let moves=line.get().split_whitespace().map(String::from).collect::<Vec<_>>();
        let frames=review::play_line(&start,&moves,"standard").map(|rows|rows.into_iter().map(|(_,f)|f).collect::<Vec<_>>()).unwrap_or_else(||review::replay(&start,&moves,"standard").into_iter().skip(1).map(|st|st.fen).collect());
        let mut positions=vec![start];positions.extend(frames);
        let last=positions.len()-1;let at=RwSignal::new(0usize);let positions=StoredValue::new(positions);
        view!{<div class="lesson-diagram">
            <Board pgn=Signal::derive(String::new) board_only=true read_only=true load_fen=Signal::derive(move||Some((positions.with_value(|p|p[at.get()].clone()),"standard".into())))/>
            <div class="daily-buttons"><button disabled=move||at.get()==0 on:click=move |_|at.update(|n|*n=n.saturating_sub(1))>{s.tr("plan.prev")}</button>
            <span>{move||at.get()}" / "{last}</span>
            <button disabled=move||at.get()==last on:click=move |_|at.update(|n|*n=(*n+1).min(last))>{s.tr("plan.forward")}</button></div>
            {(last!=moves.len()).then(||s.tr("plan.invalid"))}
            <div inner_html=crate::markdown::render(&l.explanation)></div>
        </div>}
    })}
    <button class="primary lesson-save" disabled=move||s.busy.get() on:click=save>{s.tr("common.save")}</button>
    {move||original.get().map(|lesson|view!{<button class="lesson-delete" disabled=move||s.busy.get() on:click=move |_|{
    if removing.get_untracked(){s.send(Action::Remove{lesson:lesson.clone()},Page::Editor);}else{removing.set(true);}
    }>{move||s.tr(if removing.get(){"plan.delete_confirm"}else{"plan.delete"})}</button>})}
    </section></div>}
}
