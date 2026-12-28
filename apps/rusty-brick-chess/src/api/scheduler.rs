//! One budget per server, shared across databases and all UCI consumers.
use super::{ApiError, AppState, Json, Path, State, lock};
use anyhow::{Result, ensure};
use knightlm_engine::EngineOptions;
use rbc_wire::scheduler::{Job, Limits, Snapshot};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::Notify;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Play,
    Analysis,
    Console,
    Probe,
    Compare,
    Review,
    Tournament,
    Tool,
    Background,
}
struct Entry {
    job: Job,
    kind: Kind,
    since: Instant,
    cancel: Arc<AtomicBool>,
}
struct Queue {
    limits: Limits,
    next: u64,
    jobs: Vec<Entry>,
}
impl Queue {
    fn ready(&self, id: u64) -> bool {
        // Reserve the next opening for one waiter, even if a smaller job would fit.
        // After five seconds all priorities age to FIFO.
        let now = Instant::now();
        let next = self
            .jobs
            .iter()
            .filter(|e| !e.job.running && !e.cancel.load(Ordering::Relaxed))
            .min_by_key(|e| {
                if now.duration_since(e.since) >= Duration::from_secs(5) {
                    None
                } else {
                    Some(e.kind)
                }
            });
        let Some(next) = next.filter(|e| e.job.id == id) else {
            return false;
        };
        let mut total = Limits {
            jobs: 1,
            threads: next.job.threads,
            hash_mb: next.job.hash_mb,
        };
        for e in self.jobs.iter().filter(|e| e.job.running) {
            total.jobs += 1;
            total.threads += e.job.threads;
            total.hash_mb += e.job.hash_mb;
        }
        total.jobs <= self.limits.jobs
            && total.threads <= self.limits.threads
            && total.hash_mb <= self.limits.hash_mb
    }
}
#[derive(Clone)]
pub struct Scheduler {
    queue: Arc<Mutex<Queue>>,
    changed: Arc<Notify>,
}
pub struct Lease {
    scheduler: Scheduler,
    pub id: u64,
    pub cancel: Arc<AtomicBool>,
}
impl Lease {
    // Console commands may increase reservations. Keep the high water mark
    // until shutdown, since a raw engine might reject a decrease.
    pub(super) fn reserve_command(&self, command: &str) -> Result<()> {
        let command = command.to_ascii_lowercase();
        let words: Vec<_> = command.split_whitespace().collect();
        let Some(i) = words
            .windows(2)
            .position(|pair| matches!(pair, ["name", "threads" | "hash"]))
        else {
            return Ok(());
        };
        let ["name", key, "value", value] = &words[i..] else {
            anyhow::bail!("Expected setoption name Threads or Hash value N")
        };
        let value = value.parse::<u32>()?;
        let threads = *key == "threads";
        let mut q = lock(&self.scheduler.queue);
        let cost = |job: &Job| if threads { job.threads } else { job.hash_mb };
        let total: u32 = q
            .jobs
            .iter()
            .filter(|e| e.job.running && e.job.id != self.id)
            .map(|e| cost(&e.job))
            .sum();
        let max = if threads {
            q.limits.threads
        } else {
            q.limits.hash_mb
        };
        ensure!(
            value > 0 && value <= max - total,
            "Console option exceeds engine limits"
        );
        let job = &mut q.jobs.iter_mut().find(|e| e.job.id == self.id).unwrap().job;
        if threads {
            job.threads = job.threads.max(value)
        } else {
            job.hash_mb = job.hash_mb.max(value)
        }
        Ok(())
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        lock(&self.scheduler.queue)
            .jobs
            .retain(|e| e.job.id != self.id);
        self.scheduler.changed.notify_waiters();
    }
}
struct CancelOnDrop(Arc<AtomicBool>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

// Normalize profile overrides before admission. Never forward a second setting
// that can silently override the value charged to the budget.
pub(super) fn normalize(options: &mut EngineOptions) -> Result<(u32, u32)> {
    let mut threads = options.threads.unwrap_or_default();
    let mut hash = options.hash_mb.unwrap_or_default();
    let mut rest = Vec::new();
    for (key, value) in options.extra.drain(..) {
        ensure!(
            !key.to_ascii_lowercase()
                .split_whitespace()
                .any(|token| token == "value"),
            "Ambiguous engine option name"
        );
        match key.trim().to_ascii_lowercase().as_str() {
            "threads" => threads = value.trim().parse()?,
            "hash" => hash = value.trim().parse()?,
            _ => rest.push((key, value)),
        }
    }
    options.extra = rest;
    threads = threads.max(1);
    if hash == 0 {
        hash = 16;
    }
    options.threads = Some(threads);
    options.hash_mb = Some(hash);
    Ok((threads, hash))
}
impl Scheduler {
    pub fn load(dir: &std::path::Path) -> Self {
        let saved = crate::app_config::load(dir)
            .ok()
            .and_then(|c| serde_json::from_str::<Limits>(c.settings.get("engine_limits")?).ok());
        Self::new(saved.filter(|l| l.valid()).unwrap_or(Limits {
            jobs: 4,
            threads:
                std::thread::available_parallelism().map_or(4, |n| n.get().clamp(4, 16) as u32),
            hash_mb: 1024,
        }))
    }
    pub(super) fn new(limits: Limits) -> Self {
        Self {
            queue: Arc::new(Mutex::new(Queue {
                limits,
                next: 0,
                jobs: vec![],
            })),
            changed: Default::default(),
        }
    }
    pub(super) fn snapshot(&self) -> Snapshot {
        let q = lock(&self.queue);
        Snapshot {
            limits: q.limits,
            jobs: q
                .jobs
                .iter()
                .map(|e| Job {
                    cancelling: e.cancel.load(Ordering::Relaxed),
                    ..e.job.clone()
                })
                .collect(),
        }
    }
    fn cancel(&self, id: u64) -> Option<Kind> {
        let q = lock(&self.queue);
        let entry = q.jobs.iter().find(|e| e.job.id == id)?;
        entry.cancel.store(true, Ordering::Relaxed);
        self.changed.notify_waiters();
        Some(entry.kind)
    }
    pub(crate) async fn admit(&self, kind: Kind, options: &mut EngineOptions) -> Result<Lease> {
        let (threads, hash_mb) = normalize(options)?;
        let cancel = Arc::new(AtomicBool::new(false));
        let id = {
            let mut q = lock(&self.queue);
            ensure!(
                threads <= q.limits.threads && hash_mb <= q.limits.hash_mb,
                "Engine needs {threads} threads and {hash_mb} MB hash. Adjust the profile or engine limits."
            );
            ensure!(q.jobs.len() < 64, "Engine queue is full");
            q.next += 1;
            let id = q.next;
            let job = Job {
                id,
                kind: format!("{kind:?}"),
                threads,
                hash_mb,
                running: false,
                cancelling: false,
            };
            q.jobs.push(Entry {
                job,
                kind,
                since: Instant::now(),
                cancel: cancel.clone(),
            });
            id
        };
        let lease = Lease {
            scheduler: self.clone(),
            id,
            cancel,
        };
        loop {
            let changed = self.changed.notified();
            {
                let mut q = lock(&self.queue);
                ensure!(
                    !lease.cancel.load(Ordering::Relaxed),
                    "Engine search cancelled"
                );
                if q.ready(id) {
                    q.jobs
                        .iter_mut()
                        .find(|e| e.job.id == id)
                        .unwrap()
                        .job
                        .running = true;
                    self.changed.notify_waiters();
                    return Ok(lease);
                }
            }
            changed.await;
        }
    }
    pub(super) async fn run<T: Send + 'static>(
        &self,
        kind: Kind,
        mut options: EngineOptions,
        work: impl FnOnce(EngineOptions, Arc<AtomicBool>) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let lease = self.admit(kind, &mut options).await?;
        let _cancel = CancelOnDrop(lease.cancel.clone());
        tokio::task::spawn_blocking(move || {
            let running = lease;
            ensure!(
                !running.cancel.load(Ordering::Relaxed),
                "Engine search cancelled"
            );
            let result = work(options, running.cancel.clone());
            ensure!(
                !running.cancel.load(Ordering::Relaxed),
                "Engine search cancelled"
            );
            result
        })
        .await?
    }
}
pub async fn status(State(state): State<AppState>) -> Json<Snapshot> {
    Json(state.scheduler.snapshot())
}
pub async fn update(
    State(state): State<AppState>,
    Json(limits): Json<Limits>,
) -> Result<Json<Snapshot>, ApiError> {
    if !limits.valid() {
        return Err(ApiError::BadRequest("Invalid engine limits".into()));
    }
    tokio::task::spawn_blocking(move || {
        let mut q = lock(&state.scheduler.queue);
        if !q.jobs.is_empty() {
            return Err(ApiError::Conflict(
                "Stop engine jobs before changing limits".into(),
            ));
        }
        let value = serde_json::to_string(&limits).map_err(anyhow::Error::from)?;
        crate::app_config::update(&state.data_dir, |config| {
            config.settings.insert("engine_limits".into(), value);
        })?;
        q.limits = limits;
        Ok(Json(Snapshot {
            limits,
            jobs: vec![],
        }))
    })
    .await?
}
pub async fn cancel(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<Json<Snapshot>, ApiError> {
    if state.scheduler.cancel(id) == Some(Kind::Console) {
        let slot = state.console.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = lock(&slot);
            if guard.as_ref().is_some_and(|(_, lease)| lease.id == id) {
                guard.take();
            }
        })
        .await?;
    }
    Ok(Json(state.scheduler.snapshot()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn repeated_worker_failures_do_not_starve_play() {
        let scheduler = Scheduler::new(Limits {
            jobs: 1,
            threads: 1,
            hash_mb: 32,
        });
        for _ in 0..8 {
            let result: Result<()> = scheduler
                .run(Kind::Analysis, EngineOptions::default(), |_, _| {
                    anyhow::bail!("engine exited")
                })
                .await;
            assert!(result.is_err());
            let mut options = EngineOptions::default();
            let lease = tokio::time::timeout(
                Duration::from_secs(2),
                scheduler.admit(Kind::Play, &mut options),
            )
            .await
            .unwrap()
            .unwrap();
            assert!(scheduler.cancel(lease.id).is_some());
            assert!(lease.cancel.load(Ordering::Relaxed));
            drop(lease);
            assert!(scheduler.snapshot().jobs.is_empty());
        }
    }
    #[tokio::test]
    async fn reservations_apply_overrides_and_release_on_abandon() {
        let limits = Limits {
            jobs: 2,
            threads: 2,
            hash_mb: 32,
        };
        let s = Scheduler::new(limits);
        let mut opts = EngineOptions {
            threads: Some(8),
            hash_mb: Some(64),
            extra: vec![
                ("threads".into(), "2".into()),
                (" Hash ".into(), "24".into()),
            ],
            ..Default::default()
        };
        let lease = s.admit(Kind::Analysis, &mut opts).await.unwrap();
        assert_eq!(
            opts.commands(),
            [
                "setoption name Threads value 2",
                "setoption name Hash value 24"
            ]
        );
        let mut next = EngineOptions::default();
        assert!(
            tokio::time::timeout(Duration::from_millis(10), s.admit(Kind::Play, &mut next))
                .await
                .is_err()
        );
        assert_eq!(s.snapshot().jobs.len(), 1);
        drop(lease);
        let console = s.admit(Kind::Console, &mut next).await.unwrap();
        console
            .reserve_command("setoption name Threads value 2")
            .unwrap();
        assert!(
            console
                .reserve_command("setoption name HASH value 33")
                .is_err()
        );
        assert_eq!(s.snapshot().jobs[0].threads, 2);
        drop(console);
        assert!(s.snapshot().jobs.is_empty());
    }
    #[test]
    fn stored_limits_survive_reopening_the_installation() {
        let dir = tempfile::tempdir().unwrap();
        let limits = Limits {
            jobs: 2,
            threads: 5,
            hash_mb: 96,
        };
        crate::app_config::update(dir.path(), |config| {
            config.settings.insert(
                "engine_limits".into(),
                serde_json::to_string(&limits).unwrap(),
            );
        })
        .unwrap();
        assert_eq!(Scheduler::load(dir.path()).snapshot().limits, limits);
    }
}
