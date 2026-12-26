//! Each install activates one immutable directory. A reader resolves a single
//! marker for both paths, so even a concurrent update cannot mix generations.
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::{Code, Runtime, coded, verify_file};

#[derive(Serialize, Deserialize)]
struct Installed {
    revision: String,
    adapter_sha256: String,
    fake: bool,
    // Older installs kept both directories directly under the runtime root.
    #[serde(default)]
    generation: Option<String>,
}

impl Runtime {
    pub(super) fn install_lock(&self) -> Result<File> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.root().join("install.lock"))?;
        file.try_lock()
            .map_err(|_| coded(Code::Busy, "Another KnightLM install is in progress."))?;
        Ok(file)
    }

    fn version_paths<'a>(
        &'a self,
        dir: &Path,
    ) -> impl Iterator<Item = (PathBuf, &'a super::FileSpec)> + use<'a> {
        let manifest = &self.config.manifest;
        let base = dir.join("base");
        let adapter = dir.join("adapter").join(&manifest.adapter.dir);
        manifest
            .base
            .files
            .iter()
            .map(move |f| (base.join(&f.name), f))
            .chain(
                manifest
                    .adapter
                    .files
                    .iter()
                    .map(move |f| (adapter.join(&f.name), f)),
            )
    }

    fn version_at(&self, marker: &Path) -> Option<PathBuf> {
        let record: Installed = serde_json::from_slice(&fs::read(marker).ok()?).ok()?;
        let manifest = &self.config.manifest;
        if record.revision != manifest.base.revision
            || record.adapter_sha256 != manifest.adapter.sha256
            || record.fake != self.config.fake
        {
            return None;
        }
        let dir = match record.generation {
            Some(id) if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) => {
                self.root().join("versions").join(id)
            }
            Some(_) => return None,
            None => self.root(),
        };
        self.version_paths(&dir)
            .all(|(path, spec)| {
                fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == spec.size)
            })
            .then_some(dir)
    }

    pub(super) fn installed_version(&self) -> Option<PathBuf> {
        self.version_at(&self.marker())
            .or_else(|| self.version_at(&self.root().join("previous.json")))
    }

    /// Only a version matching the running app's trusted manifest may run.
    pub(super) fn verified_version(&self) -> Result<PathBuf> {
        let Some(dir) = self.installed_version() else {
            return Err(coded(
                Code::NotInstalled,
                "The model is not installed yet. Press Get the model first.",
            ));
        };
        if let Err(error) = self.verify_version(&dir) {
            if let Some(previous) = self.version_at(&self.root().join("previous.json"))
                && previous != dir
                && self.verify_version(&previous).is_ok()
            {
                return Ok(previous);
            }
            return Err(error);
        }
        Ok(dir)
    }

    pub fn files_installed(&self) -> bool {
        self.installed_version().is_some()
    }

    pub(super) fn verify_version(&self, dir: &Path) -> Result<()> {
        for (path, spec) in self.version_paths(dir) {
            verify_file(&path, spec.size, &spec.sha256).map_err(|err| {
                coded(
                    Code::HashMismatch,
                    format!("Checkpoint verification failed: {err}. Repair the model."),
                )
            })?;
        }
        Ok(())
    }

    pub(super) fn activate(&self, staging: &Path) -> Result<()> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("generation id: {e}"))?;
        let id = hex::encode(bytes);
        let versions = self.root().join("versions");
        fs::create_dir_all(&versions)?;
        let dir = versions.join(&id);
        fs::rename(staging, &dir)?;
        let result = self.commit_version(&dir, id);
        if result.is_err() {
            let _ = fs::remove_dir_all(dir);
        }
        result
    }

    fn commit_version(&self, dir: &Path, id: String) -> Result<()> {
        // Downloads and extraction already verified every file. Test the
        // actual predictor before making a new real checkpoint visible.
        if !self.config.fake {
            let stops = self.inner().stops;
            drop(self.launch_version(stops, dir)?);
        }
        let record = Installed {
            revision: self.config.manifest.base.revision.clone(),
            adapter_sha256: self.config.manifest.adapter.sha256.clone(),
            fake: self.config.fake,
            generation: Some(id),
        };
        let next = self.root().join("installed.next");
        let mut file = File::create(&next)?;
        file.write_all(&serde_json::to_vec(&record)?)?;
        file.sync_all()?;
        drop(file);
        let active = self.marker();
        if let Some(current) = self.version_at(&active)
            && self.verify_version(&current).is_ok()
        {
            let backup = self.root().join("previous.next");
            fs::copy(&active, &backup)?;
            fs::rename(backup, self.root().join("previous.json"))?;
        }
        let inner = self.inner();
        anyhow::ensure!(!inner.cancel_install, "Installation cancelled");
        fs::rename(next, active).context("activate verified KnightLM checkpoint")?;
        Ok(())
    }
}
