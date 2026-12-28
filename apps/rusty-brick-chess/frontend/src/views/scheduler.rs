//! The engine manager's installation-wide budget and live queue.
use crate::{
    api, i18n,
    latest::{Latest, Tasks},
};
use leptos::prelude::*;

pub(super) fn panel(ctx: super::AppState) -> impl IntoView {
    let language = ctx.settings.language;
    let tasks = Tasks::new();
    let latest = Latest::new();
    let jobs = RwSignal::new(None::<api::Snapshot>);
    let fields = [
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    ];
    let message = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let tr = move |key: &'static str| i18n::t(&language.get(), key);
    let refresh = move |snapshot: api::Snapshot| {
        if jobs.with_untracked(|old| old.as_ref().map(|s| s.limits)) != Some(snapshot.limits) {
            let l = snapshot.limits;
            for (field, value) in fields.into_iter().zip([l.jobs, l.threads, l.hash_mb]) {
                field.set(value.to_string());
            }
        }
        jobs.set(Some(snapshot));
    };
    tasks.spawn(async move {
        loop {
            if !busy.get_untracked() {
                let ticket = latest.ticket();
                let result = api::engine_jobs().await;
                if ticket.current() {
                    match result {
                        Ok(s) => refresh(s),
                        Err(e) => message.set(e),
                    }
                }
            }
            gloo_timers::future::TimeoutFuture::new(1200).await;
        }
    });
    let change = move |id: Option<u64>| {
        latest.cancel();
        busy.set(true);
        message.set(String::new());
        tasks.spawn(async move {
            let result = if let Some(id) = id {
                api::cancel_job(id).await
            } else {
                let [jobs, threads, hash_mb] =
                    fields.map(|field| field.get_untracked().parse().unwrap_or_default());
                let limits = api::Limits {
                    jobs,
                    threads,
                    hash_mb,
                };
                if limits.valid() {
                    api::set_limits(limits).await
                } else {
                    Err(i18n::t(&language.get_untracked(), "jobs.invalid").to_owned())
                }
            };
            match result {
                Ok(s) => {
                    refresh(s);
                    if id.is_none() {
                        message.set(i18n::t(&language.get_untracked(), "jobs.saved").to_owned());
                    }
                }
                Err(e) => message.set(e),
            }
            busy.set(false);
        });
    };
    view! {
    <details class="engine-budget">
    <summary><strong>{move ||tr("jobs.title")}</strong>
    <span class="muted">{move ||jobs.with(|s|s.as_ref().map(|s|{
    let running=s.jobs.iter().filter(|j|j.running).count();
    i18n::tf(&language.get(),"jobs.summary",&[("running",running.to_string()),("max",s.limits.jobs.to_string()),("queued",(s.jobs.len()-running).to_string())])
    }))}</span></summary>
    <div class="budget-controls">
    {fields.into_iter().zip([("jobs.count",1,16),("jobs.threads",1,256),("jobs.hash",16,65536)]).map(|(field,(key,min,max))|view!{
    <label>{move||tr(key)}<input type="number" min=min max=max prop:value=move||field.get() on:input=move|ev|{field.set(event_target_value(&ev));message.set(String::new());}/></label>
    }).collect_view()}
    <button class="btn primary" disabled=move||busy.get()||jobs.with(|s|s.as_ref().is_none_or(|s|!s.jobs.is_empty())) on:click=move |_|change(None)>{move||tr("common.save")}</button>
    </div>
    <small class="muted">{move||tr("jobs.help")}</small>
    {super::feedback::status("job-message",message)}
    <For each=move||jobs.with(|s|s.as_ref().map(|s|s.jobs.clone()).unwrap_or_default()) key=|j|(j.id,j.running,j.cancelling) children=move|job|{
    let kind=match job.kind.as_str(){
    "Background"=>"cache.background","Play"=>"jobs.play","Console"=>"jobs.console","Probe"=>"jobs.probe","Compare"=>"jobs.compare","Review"=>"jobs.review","Tournament"=>"jobs.tournament","Tool"=>"jobs.tool",_=>"jobs.analysis"
    };
    view!{
    <div class="engine-job" data-job=job.id>
    <strong>{move||tr(kind)}" #"{job.id}</strong>
    <span>{move||tr(if job.cancelling{"jobs.stopping"}else if job.running{"jobs.running"}else{"jobs.queued"})}</span>
    <small>{move||i18n::tf(&language.get(),"jobs.cost",&[("n",job.threads.to_string()),("mb",job.hash_mb.to_string())])}</small>
    <button class="btn sm" disabled=move||busy.get()||job.cancelling on:click=move |_|change(Some(job.id))>{move||tr("play.stop")}</button>
    </div>
    }
    }/>
    </details>{super::backlog::panel(ctx,tasks,false)}
    }
}
