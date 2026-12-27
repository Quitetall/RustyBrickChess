use super::profiles::confirm;
use super::*;
use rbc_wire::storage::{Command, Storage};

fn bytes(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1048576 {
        format!("{:.1} KiB", n as f64 / 1024.)
    } else {
        format!("{:.1} MiB", n as f64 / 1048576.)
    }
}

fn message(key: &str) -> &'static str {
    match key {
        "storage.healthy" => "storage.healthy",
        "storage.created" => "storage.created",
        "storage.verified" => "storage.verified",
        "storage.restored" => "storage.restored",
        "storage.cleared" => "storage.cleared",
        "storage.network_saved" => "storage.network_saved",
        _ => "",
    }
}

pub(super) fn panel(ctx: AppState, tasks: Tasks) -> impl IntoView {
    let language = ctx.settings.language;
    let t = move |k| i18n::t(&language.get(), k);
    let epoch = ctx.settings.database_epoch;
    let list = ctx.library.db_list;
    let data = RwSignal::new(None::<Storage>);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let status = RwSignal::new("");
    let entries = RwSignal::new(None::<u32>);
    let selected = RwSignal::new(String::new());
    let name = RwSignal::new(String::new());
    let latest = Latest::new();
    let run = move |cmd: Command| {
        let ticket = latest.ticket();
        let generation = epoch.get_untracked();
        let restored = matches!(cmd, Command::Restore { .. });
        busy.set(true);
        error.set(String::new());
        status.set("");
        tasks.spawn(async move {
            let result = api::storage_action(&cmd).await;
            if !ticket.current() || generation != epoch.get_untracked() {
                return;
            }
            busy.set(false);
            match result {
                Ok(report) => {
                    status.set(message(&report.result));
                    data.set(Some(report));
                    if restored {
                        selected.set(String::new());
                        name.set(String::new());
                        if let Ok(rows) = api::databases().await
                            && generation == epoch.get_untracked()
                        {
                            list.set(rows);
                        }
                    }
                    if let Ok(q) = api::queue_overview().await
                        && ticket.current()
                    {
                        entries.set(Some(q.entries));
                    }
                }
                Err(e) => error.set(e),
            }
        });
    };
    Effect::new(move |_| {
        epoch.track();
        data.set(None);
        selected.set(String::new());
        name.set(String::new());
        run(Command::Inspect);
    });
    let clear = move |_| {
        if !confirm(t("storage.confirm_analysis")) {
            return;
        }
        let ticket = latest.ticket();
        busy.set(true);
        error.set(String::new());
        status.set("");
        tasks.spawn(async move {
            let answer = api::change_queue(api::QueueAction::Clear).await;
            if !ticket.current() {
                return;
            }
            busy.set(false);
            match answer {
                Ok(q) => {
                    entries.set(Some(q.entries));
                    status.set("storage.cleared");
                }
                Err(e) => error.set(e),
            }
        });
    };
    view!{
        <details class="storage-settings">
            <summary><h3>{move ||t("storage.title")}</h3></summary>
            <div class="storage-head">
                <button class="storage-refresh" disabled=move ||busy.get() on:click=move |_|run(Command::Inspect)>{move ||t("storage.refresh")}</button>
                <span class="storage-result" role="status">{move ||if busy.get(){t("storage.busy")}else{t(status.get())}}</span>
                <span class="storage-error" role="alert">{move ||error.get()}</span>
            </div>
            {move ||data.get().map(|r|{
                let offline=r.offline;
                let diag=format!("RustyBrickChess {}\nSQLite {}\n{} + {} WAL\n{}\n{}\n{}",
                    env!("CARGO_PKG_VERSION"),r.schema,bytes(r.database_bytes),bytes(r.wal_bytes),r.database,r.data,r.backup_dir);
                let records=r.backups;
                view!{
                    <fieldset disabled=move ||busy.get()>
                        <div class="storage-block">
                            <label class="checkline"><input type="checkbox" class="offline-toggle" prop:checked=offline
                                on:change=move |ev|{
                                    let el=event_target::<web_sys::HtmlInputElement>(&ev);
                                    el.set_checked(offline);
                                    run(Command::Offline{enabled:!offline});
                                }/>{t("storage.offline")}</label>
                            <span class="muted">{t("storage.offline_hint")}</span>
                        </div>
                        <div class="storage-block">
                            <h4>{t("storage.current")}</h4>
                            <code class="storage-db">{r.database}</code>
                            <span class="muted">{format!("{} + {} WAL · {} {}",bytes(r.database_bytes),bytes(r.wal_bytes),t("storage.schema"),r.schema)}</span>
                            <div class="row-btns">
                                <button class="make-backup primary" on:click=move |_|run(Command::Backup)>{t("storage.backup")}</button>
                                <button class="check-db" on:click=move |_|run(Command::Check)>{t("storage.check")}</button>
                            </div>
                            <p class="muted">{t("storage.scope")}</p>
                            <code>{r.backup_dir}</code>
                            <details class="recovery-help"><summary>{t("storage.rescue")}</summary>
                            <p>{t("storage.rescue_hint")}</p>
                            <code>{concat!("rusty-brick-chess", " backups")}</code>
                            <code>{concat!("rusty-brick-chess", " recover ID NAME")}</code>
                            </details>
                            <span hidden=r.skipped.eq(&0)>{t("storage.skipped")}" "{r.skipped}</span>
                            <span hidden=!records.is_empty()>{t("storage.empty")}</span>
                            {records.into_iter().map(|item|{
                                let id=StoredValue::new(item.id.clone());
                                let date=js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(item.created as f64*1000.)).to_iso_string().as_string().unwrap_or_default();
                                let label=format!("{} · {} · {} · {}",
                                    date.replace('T'," ").replace(".000Z"," UTC"),bytes(item.bytes),
                                    i18n::tn(&language.get(),item.games,"storage.game","storage.games",&[]),
                                    i18n::tn(&language.get(),item.studies,"storage.study","storage.studies",&[]));
                                view!{
                                    <div class="backup-row" data-backup=id.get_value()>
                                        <strong>{item.source}</strong>
                                        <span class="muted">{label}</span>
                                        <details><summary>{t("storage.files")}</summary><code>{format!("{}.sqlite · SHA-256 ",item.id)}{item.sha256}</code></details>
                                        <div class="row-btns">
                                            <button class="verify-backup" on:click=move |_|run(Command::Verify{id:id.get_value()})>{t("storage.verify")}</button>
                                            <button class="restore-backup" on:click=move |_|{name.set(String::new());selected.set(id.get_value());}>{t("storage.restore")}</button>
                                        </div>
                                        {move ||(selected.get()==id.get_value()).then(||view!{
                                            <p>{t("storage.restore_hint")}</p>
                                            <div class="row-btns">
                                                <input class="restore-name" placeholder=t("storage.name") aria-label=t("storage.name") maxlength="96"
                                                    prop:value=move ||name.get() on:input=move |ev|name.set(event_target_value(&ev))/>
                                                <button class="restore-confirm" disabled=move ||name.get().trim().is_empty()
                                                    on:click=move |_|run(Command::Restore{id:id.get_value(),name:name.get_untracked()})>{t("storage.recover")}</button>
                                                <button on:click=move |_|selected.set(String::new())>{t("common.cancel")}</button>
                                            </div>
                                        })}
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                        <div class="storage-block">
                            <h4>{t("storage.cache")}</h4>
                            <code>{r.data}</code>
                            <div class="row-btns">
                                <span>{format!("{} · {} {}",t("storage.explorer"),r.explorer_entries,t("storage.entries"))}</span>
                                <button class="clear-explorer" disabled=r.explorer_entries.eq(&0) on:click=move |_|if confirm(t("storage.confirm_explorer")){run(Command::ClearExplorer)}>{t("storage.clear")}</button>
                            </div>
                            <div class="row-btns">
                                <span>{format!("analysis-v1.sqlite · {} · ",bytes(r.analysis_bytes))}{move ||entries.get().map(|n|format!("{n} {}",t("storage.entries")))}</span>
                                <button class="clear-analysis" disabled=move ||entries.get().unwrap_or(0)==0 on:click=clear>{t("storage.clear")}</button>
                            </div>
                            <button class="storage-diagnostic" on:click=move |_|crate::model::download("rbc-storage.txt",&diag)>{t("storage.diagnostic")}</button>
                        </div>
                    </fieldset>
                }.into_any()
            })}
        </details>
    }.into_any()
}
