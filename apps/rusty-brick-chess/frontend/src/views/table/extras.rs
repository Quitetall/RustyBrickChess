use super::*;
use wasm_bindgen::JsCast;
const KEY: &str = "rbc.table.extension";
fn valid(spec: &Value) -> bool {
    spec["version"] == 1
        && spec["name"].is_string()
        && spec["actions"].as_array().is_some_and(|rows| {
            (1..=20).contains(&rows.len())
                && rows.iter().all(|row| {
                    row.as_object().is_some_and(|o| o.len() == 2)
                        && row["label"]
                            .as_str()
                            .is_some_and(|s| !s.is_empty() && s.chars().count() <= 60)
                        && (["mark", "count"].iter().any(|k| {
                            row[*k].as_array().is_some_and(|s| {
                                s.len() <= 64
                                    && s.iter().all(|v| {
                                        v.as_str()
                                            .and_then(brick_chess::scene::name_to_index)
                                            .is_some()
                                    })
                            })
                        }) || row["move"]
                            .as_str()
                            .is_some_and(|m| m.parse::<shakmaty::uci::UciMove>().is_ok()))
                })
        })
}
pub(super) fn file(h: Host, op: &'static str, k: &'static str) -> impl IntoView {
    view! {<label>{h.t(k)}<input type="file" accept=".json" data-file=op disabled=move||h.busy.get() on:change=move|ev|{
        let el=event_target::<web_sys::HtmlInputElement>(&ev);
        let Some(file)=el.files().and_then(|fs|fs.get(0))else{return};el.set_value("");
        if file.size()>1000000.{h.error.set(h.t("table.invalid").into());return;}
        let previous=h.game.get_untracked();
        model::read_file_as(&file,model::ReadAs::Text,move |raw|{
            if h.game.try_get_untracked().as_ref()!=Some(&previous){return}
            if let Some(data)=raw.and_then(|s|serde_json::from_str::<Value>(&s).ok()).filter(Value::is_object){
                if op=="restore"||h.confirm("table.syncq"){h.send(op,String::new(),json!({"snapshot":data}));}
            }else{h.error.set(h.t("table.invalid").into());}
        });
    }/></label>}
}
pub(super) fn invite(h: Host) -> impl IntoView {
    view! {<p>{h.t("table.warning")}</p>
    {["invite","watch"].into_iter().map(|key|view!{
        <label>{h.t(if key=="invite"{"table.player"}else{"table.spectator"})}
        <input class="table-url" type="password" readonly prop:value=move||h.game.with(|g|string(g,key)) on:focus=move|e|{event_target::<web_sys::HtmlInputElement>(&e).select();}/></label>
        <button data-copy=key on:click=move |_|{
            let url=h.game.with_untracked(|g|string(g,key));
            h.tasks.spawn(async move{
                if wasm_bindgen_futures::JsFuture::from(window().navigator().clipboard().write_text(&url)).await.is_ok(){h.status("table.linkcopied")}else{h.error.set(h.t("table.copyfailed").into())}
            });
        }>{h.t("table.copy")}</button>
    }).collect_view()}}
}
pub(super) fn study(h: Host) -> impl IntoView {
    let step = move |forward: bool| {
        h.follow.set(false);
        h.cursor.update(|[ch, i]| {
            let n = h
                .chapters
                .with_untracked(|v| v[*ch]["frames"].as_array().map_or(0, Vec::len));
            *i = if forward {
                (*i + 1).min(n.saturating_sub(1))
            } else {
                i.saturating_sub(1)
            };
        });
    };
    view! {
    <label>{h.t("table.select")}<select class="table-study" on:change=move|e|h.study.set(event_target_value(&e))>
    {move||h.studies.get().into_iter().map(|s|view!{<option selected=s.id==h.study.get_untracked() value=s.id>{s.title}</option>}).collect_view()}</select></label>
    <div class="table-row">
    <button class="table-share" disabled=move||h.busy.get()||h.study.with(String::is_empty) on:click=move |_|if h.confirm("table.shareq"){h.library("study")}>{h.t("table.share")}</button>
    <button disabled=move||!h.game.with(|g|g["shared"]==true) on:click=move |_|if h.confirm("table.unshareq"){h.act("share")}>{h.t("table.unshare")}</button></div>
    <small>{h.t("table.studyhint")}</small>
    <div class="table-shared" hidden=move||h.chapters.with(Value::is_null)>
    <select aria-label=h.t("table.chapter") on:change=move|e|{h.follow.set(false);h.cursor.set([event_target_value(&e).parse().unwrap_or_default(),0]);}>
    {move||h.chapters.with(|v|v.as_array().into_iter().flatten().enumerate().map(|(i,c)|view!{<option value=i.to_string() selected=move||h.cursor.get()[0]==i>{string(c,"title")}</option>}).collect_view())}</select>
    <div class="table-row">
    <button class="table-prev" on:click=move |_|step(false)>{h.t("plan.prev")}</button>
    <span>{move||{let [c,i]=h.cursor.get();h.chapters.with(|v|format!("{i} / {} · {}",v[c]["frames"].as_array().map_or(0,|a|a.len().saturating_sub(1)),i.checked_sub(1).and_then(|p|v[c]["moves"][p].as_str()).unwrap_or("")))}}</span>
    <button class="table-next" on:click=move |_|step(true)>{h.t("plan.forward")}</button></div>
    <button class="table-present" on:click=move |_|{h.send("present",String::new(),json!({"cursor":h.cursor.get_untracked()}));h.follow.set(true)}>{h.t("table.present")}</button>
    <button hidden=move||h.follow.get() on:click=move |_|{h.follow.set(true);h.act("read")}>{h.t("table.follow")}</button>
    <ol>{move||h.game.with(|g|g["notes"].as_array().into_iter().flatten().map(|n|view!{<li>{n.as_str().unwrap_or_default().to_string()}</li>}).collect_view())}</ol>
    <textarea class="table-note" maxlength="500" placeholder=h.t("table.note") prop:value=move||h.note.get() on:input=move |e|h.note.set(event_target_value(&e))></textarea>
    <button disabled=move||h.busy.get()||!h.follow.get()||h.note.with(|s|s.trim().is_empty()) on:click=move |_|h.send("note",h.note.get_untracked(),Value::Null)>{h.t("table.post")}</button>
    <div class="table-row"><button on:click=move |_|h.library("copy")>{h.t("table.keep")}</button><button on:click=move |_|h.library("download")>"PGN"</button></div>
    </div>
    }
}
pub(super) fn tools(h: Host) -> impl IntoView {
    let sensor = RwSignal::new(String::new());
    let spec = RwSignal::new(
        store::get_json::<Value>(KEY)
            .filter(valid)
            .unwrap_or_default(),
    );
    let scan = move |text: String| {
        let value = text.trim();
        if !value.is_empty()
            && value.len() <= 512
            && h.legal()
            && !h.busy.get_untracked()
            && h.game.with_untracked(|g| {
                string(g, "fen").split_whitespace().next() != value.split_whitespace().next()
            })
        {
            h.send(
                if value.contains('/') {
                    "sensor"
                } else {
                    "move"
                },
                value.into(),
                Value::Null,
            );
        }
    };
    let serial = window_event_listener(
        leptos::ev::Custom::new("rbc-scan"),
        move |ev: web_sys::Event| {
            if let Some(data) = ev
                .dyn_ref::<web_sys::CustomEvent>()
                .and_then(|e| e.detail().as_string())
            {
                scan(data);
            }
        },
    );
    on_cleanup(move || {
        serial.remove();
        if let Ok(ev) = web_sys::Event::new("rbc-detach") {
            let _ = window().dispatch_event(&ev);
        }
    });
    view! {
    <h3>{h.t("table.board")}</h3>
    <small>{h.t("table.sensorhint")}</small>
    <form class="table-row" on:submit=move|e|{e.prevent_default();scan(sensor.get_untracked());sensor.set(String::new())}>
    <input class="table-scan" aria-label="FEN / UCI" placeholder="FEN / UCI" prop:value=move||sensor.get() on:input=move|e|sensor.set(event_target_value(&e))/>
    <button disabled=move||!h.legal()||h.busy.get()>{h.t("table.scan")}</button></form>
    <button class="table-serial" data-connect=h.t("table.serial") data-disconnect=h.t("table.disconnect") hidden=!js_sys::Reflect::has(&window().navigator(),&"serial".into()).unwrap_or(false)>{h.t("table.serial")}</button>
    <output id="table-device" data-idle=h.t("table.idle")>{h.t("table.idle")}</output>
    <h3>{h.t("table.extensions")}</h3>
    <label>{h.t("table.plugin")}<input type="file" accept=".json" class="table-plugin" on:change=move|ev|{
       let el=event_target::<web_sys::HtmlInputElement>(&ev);
       let Some(file)=el.files().and_then(|fs|fs.get(0))else{return};el.set_value("");
       if file.size()>32768.{h.error.set(h.t("table.invalid").into());return;}
       model::read_file_as(&file,model::ReadAs::Text,move|raw|{
          if spec.try_get_untracked().is_none(){return}
          if let Some(data)=raw.and_then(|s|serde_json::from_str::<Value>(&s).ok()).filter(valid){
              store::set_json(KEY,&data);spec.set(data);h.marks.set(vec![]);h.error.set(String::new());
          }else{h.error.set(h.t("table.invalid").into());}
       });
    }/></label>
    <button on:click=move |_|model::download("centre.rbc-extension.json",&json!({"version":1,"name":"Centre","actions":[{"label":"d4 + e4","mark":["d4","e4"]},{"label":"#","count":["d4","e4"]},{"label":"e4","move":"e2e4"}]}).to_string())>{h.t("table.sample")}</button>
    {move||spec.with(|v|v.as_object().map(|_|view!{<strong>{string(v,"name")}</strong>
    {v["actions"].as_array().into_iter().flatten().cloned().map(|a|{let label=string(&a,"label");view!{
    <button class="table-extension" on:click=move |_|{
       if let Some(m)=a["move"].as_str(){if h.confirm("table.playq"){h.send("move",m.to_string(),Value::Null)}}
       else if let Some(m)=a["mark"].as_array(){h.marks.set(m.iter().filter_map(|s|s.as_str().map(str::to_owned)).collect());}
       else if let Some(m)=a["count"].as_array(){let board=model::pieces_from_fen(&h.game.with_untracked(|g|string(g,"fen")));
       let n=m.iter().filter_map(|s|brick_chess::scene::name_to_index(s.as_str()?)).filter(|i|board[*i].is_some()).count();
       h.notice.set(format!("{} · {n}",string(&a,"label")));}
    }>{label}</button>}}).collect_view()}
    <button on:click=move |_|{store::remove(KEY);spec.set(Value::Null);h.marks.set(vec![])}>{h.t("table.remove")}</button>
    }))}
    }
}
