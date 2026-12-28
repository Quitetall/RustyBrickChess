//! A bounded installation-local cache and durable queue. Only the request
//! handler resolves an executable. Persisted data can never launch a process.
use super::*;
use anyhow::Result;
use rbc_wire::backlog::{Item, Overview, Provenance};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, path::PathBuf, sync::atomic::AtomicU64};
use tokio::sync::oneshot;

#[derive(Clone)]
pub struct Store(Arc<Inner>);
struct Inner {
    file: PathBuf,
    db: Mutex<Option<Connection>>,
    generation: AtomicU64,
    running: Mutex<HashMap<i64, oneshot::Sender<()>>>,
}
#[derive(Clone)]
pub(super) struct Input {
    pub fen: String,
    pub variant: String,
    pub limit: SearchLimit,
    pub lines: u32,
}
struct Key {
    digest: String,
    binary: String,
    options: Vec<String>,
}
impl Input {
    fn key(&self, engine: &Chosen) -> Result<Key> {
        let mut options = engine.options.clone();
        scheduler::normalize(&mut options)?;
        let options = options.commands();
        let mut file = std::fs::File::open(&engine.path)?;
        anyhow::ensure!(file.metadata()?.is_file(), "Engine must be a file");
        let mut hasher = Sha256::new();
        use std::io::Read;
        let mut buffer = [0u8; 65536];
        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hasher.update(&buffer[..n]);
        }
        let binary = hex::encode(hasher.finalize());
        let bytes = serde_json::to_vec(&(
            1,
            &self.fen,
            &self.variant,
            &engine.path,
            &binary,
            &options,
            self.limit,
            self.lines,
        ))?;
        Ok(Key {
            digest: hex::encode(Sha256::digest(bytes)),
            binary,
            options,
        })
    }
}
impl Store {
    pub fn new(dir: &std::path::Path) -> Self {
        Self(Arc::new(Inner {
            file: dir.join("analysis-v1.sqlite"),
            db: Mutex::new(None),
            generation: AtomicU64::new(0),
            running: Default::default(),
        }))
    }
    async fn sql<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let inner = self.0.clone();
        tokio::task::spawn_blocking(move || {
            let mut slot=lock(&inner.db);
            if slot.is_none(){
                let db=Connection::open(&inner.file)?;
                db.execute_batch(
                    "CREATE TABLE IF NOT EXISTS cache(k TEXT PRIMARY KEY, data TEXT NOT NULL);
                     CREATE TABLE IF NOT EXISTS queue(
                       id INTEGER PRIMARY KEY AUTOINCREMENT,k TEXT NOT NULL,request TEXT NOT NULL,
                       engine TEXT NOT NULL,status TEXT NOT NULL,error TEXT,results TEXT NOT NULL DEFAULT '[]'
                     );
                     UPDATE queue SET status='interrupted' WHERE status='pending';"
                )?;
                *slot=Some(db);
            }
            work(slot.as_mut().unwrap())
        }).await?
    }
    async fn identify(engine: &Chosen, input: &Input) -> Result<Key> {
        let input = input.clone();
        let chosen = Chosen {
            name: engine.name.clone(),
            path: engine.path.clone(),
            options: engine.options.clone(),
        };
        tokio::task::spawn_blocking(move || input.key(&chosen)).await?
    }
    pub(super) async fn resolve(
        &self,
        scheduler: &Scheduler,
        kind: Kind,
        engine: &Chosen,
        input: &Input,
        refresh: bool,
    ) -> Result<Vec<EngineLine>> {
        if kind == Kind::Play {
            return Ok(search(
                scheduler,
                kind,
                engine,
                input.fen.clone(),
                input.limit,
                input.lines,
            )
            .await?
            .into_iter()
            .map(wire_line)
            .collect());
        }
        let key = Self::identify(engine, input).await.ok();
        self.lookup(scheduler, kind, engine, input, refresh, key)
            .await
    }
    async fn lookup(
        &self,
        scheduler: &Scheduler,
        kind: Kind,
        engine: &Chosen,
        input: &Input,
        refresh: bool,
        key: Option<Key>,
    ) -> Result<Vec<EngineLine>> {
        let generation = self.0.generation.load(Ordering::Acquire);
        if !refresh && let Some(k) = key.as_ref() {
            let id = k.digest.clone();
            let data = self
                .sql(move |db| {
                    Ok(db
                        .query_row("SELECT data FROM cache WHERE k=?", [id], |r| {
                            r.get::<_, String>(0)
                        })
                        .optional()?)
                })
                .await;
            if let Ok(Some(data)) = data
                && let Ok(mut lines) = serde_json::from_str::<Vec<EngineLine>>(&data)
                && !lines.is_empty()
                && lines.iter().all(|line| {
                    line.source
                        .as_ref()
                        .is_some_and(|s| s.binary == k.binary && s.options == k.options)
                })
            {
                for line in &mut lines {
                    if let Some(source) = &mut line.source {
                        source.cached = true;
                    }
                }
                return Ok(lines);
            }
        }
        let mut lines: Vec<_> = search(
            scheduler,
            kind,
            engine,
            input.fen.clone(),
            input.limit,
            input.lines,
        )
        .await?
        .into_iter()
        .map(wire_line)
        .collect();
        if let Some(k) = key
            && !lines.is_empty()
        {
            let saved_at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64;
            let source = Provenance {
                cached: false,
                binary: k.binary,
                options: k.options,
                saved_at,
            };
            for line in &mut lines {
                line.source = Some(source.clone());
            }
            let data = serde_json::to_string(&lines)?;
            let owner = self.0.clone();
            if data.len() <= 131_072 {
                let write = self
                    .sql(move |db| {
                        if owner.generation.load(Ordering::Acquire) == generation {
                            let tx = db.transaction()?;
                            tx.execute(
                                "INSERT OR REPLACE INTO cache(k,data) VALUES (?,?)",
                                params![k.digest, data],
                            )?;
                            tx.execute(
                                "DELETE FROM cache WHERE rowid IN (
                                SELECT rowid FROM cache ORDER BY rowid DESC LIMIT -1 OFFSET 1024
                            )",
                                [],
                            )?;
                            tx.commit()?;
                        }
                        Ok(())
                    })
                    .await;
                if let Err(error) = write {
                    eprintln!("rbc: cache write: {error}")
                }
            }
        }
        Ok(lines)
    }
    async fn overview(&self) -> Result<Overview> {
        self.sql(|db| {
            let entries = db.query_row("SELECT COUNT(*) FROM cache", [], |r| r.get(0))?;
            let mut stmt = db.prepare(
                "SELECT id,request,engine,status,error,results FROM queue ORDER BY id DESC",
            )?;
            let mut rows = stmt.query([])?;
            let mut items = Vec::new();
            while let Some(row) = rows.next()? {
                items.push(Item {
                    id: row.get(0)?,
                    request: serde_json::from_str(&row.get::<_, String>(1)?)?,
                    engine: row.get(2)?,
                    status: row.get(3)?,
                    error: row.get(4)?,
                    results: serde_json::from_str(&row.get::<_, String>(5)?)?,
                });
            }
            Ok(Overview { entries, items })
        })
        .await
    }
    async fn submit(
        &self,
        scheduler: Scheduler,
        engine: Chosen,
        input: Input,
        request: AnalyzeBody,
        key: Key,
    ) -> Result<i64> {
        let k = key.digest.clone();
        let label = engine.name.clone();
        let body = serde_json::to_string(&request)?;
        let (tx, rx) = oneshot::channel();
        let owner = self.0.clone();
        // Registration, worker launch and the insert share one critical section:
        // even a client disconnect during submission cannot orphan a pending row.
        let store = self.clone();
        self.sql(move |db| {
            let duplicate = db.query_row(
                "SELECT id FROM queue WHERE k=? AND status='pending'",
                [&k], |r| r.get(0),
            ).optional()?;
            if let Some(id) = duplicate {return Ok(id)}
            let pending:i64 = db.query_row(
                "SELECT count(*) FROM queue WHERE status='pending'", [], |r|r.get(0),
            )?;
            anyhow::ensure!(pending < 16, "Analysis queue full");
            let transaction = db.transaction()?;
            transaction.execute(
                "INSERT INTO queue(k,request,engine,status) VALUES(?,?,?,'pending')",
                params![k,body,label],
            )?;
            let id = transaction.last_insert_rowid();
            transaction.execute(
                "DELETE FROM queue WHERE id IN (
                    SELECT id FROM queue WHERE status!='pending' ORDER BY id DESC LIMIT -1 OFFSET 49
                )", [],
            )?;
            transaction.commit()?;
            lock(&owner.running).insert(id, tx);
            tokio::spawn(async move {
                let outcome = tokio::select! {
                    biased;
                    _ = rx => return,
                    result = store.lookup(&scheduler, Kind::Background, &engine, &input, false, Some(key)) => result,
                };
                if let Err(error) = store.finish(id, outcome).await {
                    eprintln!("rbc: queue result: {error}");
                }
                lock(&owner.running).remove(&id);
            });
            Ok(id)
        }).await
    }

    async fn finish(&self, id: i64, outcome: Result<Vec<EngineLine>>) -> Result<()> {
        let (status, error, results) = match outcome {
            Ok(lines) => ("done", None, lines),
            Err(e) => {
                let reason = e.to_string();
                let status = if reason.contains("cancelled") {
                    "cancelled"
                } else {
                    "failed"
                };
                (status, Some(reason), Vec::new())
            }
        };
        self.sql(move |db| {
            db.execute(
                "UPDATE queue SET status=?,error=?,results=? WHERE id=? AND status='pending'",
                params![status, error, serde_json::to_string(&results)?, id],
            )?;
            Ok(())
        })
        .await
    }
}
pub async fn list(State(state): State<AppState>) -> Result<Json<Overview>, ApiError> {
    Ok(Json(state.backlog.overview().await?))
}
pub async fn enqueue(
    State(state): State<AppState>,
    Json(mut body): Json<AnalyzeBody>,
) -> Result<Json<i64>, ApiError> {
    let settings = effective(&state).await?;
    let variant = rbc_db::normalize_variant(body.variant.as_deref());
    let entry = match &body.engines {
        Engines::Default => None,
        Engines::Named(name) if variant_uci(&variant).is_none() => {
            Some(configured(&settings, name)?)
        }
        _ => {
            return Err(ApiError::BadRequest(
                "Queue one compatible engine at a time".into(),
            ));
        }
    };
    let engine = choose(
        &settings,
        &body.fen,
        &variant,
        entry.as_ref().map(|(e, _)| e),
    )?;
    let depth = depth(&settings, body.depth.or_else(|| entry.as_ref()?.1));
    let input = Input {
        fen: body.fen.clone(),
        variant,
        limit: SearchLimit::Depth(depth),
        lines: body.lines.unwrap_or(1).clamp(1, MAX_LINES),
    };
    let key = Store::identify(&engine, &input)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Cannot identify engine: {e}")))?;
    body.depth = Some(depth);
    body.lines = Some(input.lines);
    body.variant = Some(input.variant.clone());
    if matches!(body.engines, Engines::Default)
        && variant_uci(&input.variant).is_none()
        && let Some(e) = settings.engines.iter().find(|e| e.path == engine.path)
    {
        body.engines = Engines::Named(e.active().map_or_else(|| engine.path.clone(), |p| p.key()));
    }
    Ok(Json(
        state
            .backlog
            .submit(state.scheduler, engine, input, body, key)
            .await?,
    ))
}
pub async fn cancel(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Overview>, ApiError> {
    let owner = state.backlog.0.clone();
    state
        .backlog
        .sql(move |db| {
            if db.execute(
                "UPDATE queue SET status='cancelled' WHERE id=? AND status='pending'",
                [id],
            )? == 1
                && let Some(send) = lock(&owner.running).remove(&id)
            {
                let _ = send.send(());
            }
            Ok(())
        })
        .await?;
    list(State(state)).await
}
pub async fn remove(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Overview>, ApiError> {
    state
        .backlog
        .sql(move |db| {
            db.execute("DELETE FROM queue WHERE id=? AND status!='pending'", [id])?;
            Ok(())
        })
        .await?;
    list(State(state)).await
}
pub async fn clear(State(state): State<AppState>) -> Result<Json<Overview>, ApiError> {
    let owner = state.backlog.0.clone();
    state
        .backlog
        .sql(move |db| {
            owner.generation.fetch_add(1, Ordering::AcqRel);
            db.execute("DELETE FROM cache", [])?;
            Ok(())
        })
        .await?;
    list(State(state)).await
}

#[cfg(test)]
mod tests {
    #[test]
    fn replacing_a_binary_at_the_same_path_invalidates_its_evaluation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("engine");
        let engine = Chosen {
            name: "Local".into(),
            path: path.display().to_string(),
            options: Default::default(),
        };
        let input = Input {
            fen: "position".into(),
            variant: "standard".into(),
            limit: SearchLimit::Depth(9),
            lines: 1,
        };
        std::fs::write(&path, b"v1").unwrap();
        let before = input.key(&engine).unwrap();
        assert_eq!(before.digest, input.key(&engine).unwrap().digest);
        std::fs::write(&path, b"v2").unwrap();
        let after = input.key(&engine).unwrap();
        assert_ne!(before.binary, after.binary);
        assert_ne!(before.digest, after.digest);
    }

    use super::*;

    #[tokio::test]
    async fn reopening_keeps_results_and_marks_incomplete_jobs_without_launching_them() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        store
            .sql(|db| {
                for status in ["done", "pending"] {
                    db.execute(
                        "INSERT INTO queue(k,request,engine,status) VALUES('key',?,'test',?)",
                        params![r#"{"fen":"start"}"#, status],
                    )?;
                }
                db.execute("INSERT INTO cache(k,data) VALUES('key','[]')", [])?;
                Ok(())
            })
            .await
            .unwrap();
        drop(store);
        let state = Store::new(dir.path()).overview().await.unwrap();
        assert_eq!(state.entries, 1);
        assert_eq!(state.items[0].status, "interrupted");
        assert_eq!(state.items[1].status, "done");
    }
}
