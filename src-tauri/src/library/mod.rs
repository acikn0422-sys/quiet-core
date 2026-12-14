//! Persistent local index. Database work and scanning never run on the audio coordinator/callback.
mod artwork;
mod artwork_service;
mod db;
pub mod metadata;
pub mod now_playing;
pub mod playback;
mod query;
mod scan;

use crate::models::{library::*, media::DecodeError};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::JoinHandle,
};
pub type Result<T> = std::result::Result<T, DecodeError>;
fn db_error(e: rusqlite::Error) -> DecodeError {
    DecodeError::new("library_db", e.to_string())
}
fn io_error(e: std::io::Error) -> DecodeError {
    DecodeError::new("library_path", e.to_string())
}
fn lock_error<T>(_: std::sync::PoisonError<T>) -> DecodeError {
    DecodeError::new("library_worker", "Library worker state is unavailable.")
}
pub(super) type Progress = Arc<Mutex<ScanStatus>>;

pub struct LibraryService {
    db_path: PathBuf,
    query_gate: Mutex<()>,
    covers: PathBuf,
    progress: Progress,
    cancel: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}
impl LibraryService {
    /// Startup opens the persisted index; it does not scan or probe any source music.
    pub fn open(data: &Path) -> Result<Self> {
        Self::open_with_cache(data, &data.join("cache"))
    }
    pub fn open_with_cache(data: &Path, cache: &Path) -> Result<Self> {
        std::fs::create_dir_all(data).map_err(io_error)?;
        // Never fork an existing v1 index. Fresh installations use the requested library.db.
        let legacy = data.join("library.sqlite3");
        let db_path = if legacy.exists() {
            legacy
        } else {
            data.join("library.db")
        };
        db::initialize(&db_path)?;
        let covers = cache.join("artwork");
        // Cache creation failure must not disable the library or playback. Generation reports it.
        Ok(Self {
            db_path,
            query_gate: Mutex::new(()),
            covers,
            progress: Arc::new(Mutex::new(ScanStatus {
                state: "idle".into(),
                ..Default::default()
            })),
            cancel: Arc::new(AtomicBool::new(false)),
            worker: Mutex::new(None),
        })
    }
    /// Resolve from Tauri's identifier-derived app_data_dir, retaining an existing v1 install.
    pub fn open_app_data(data: &Path, cache: &Path) -> Result<Self> {
        let legacy = data.join("library");
        if legacy.join("library.sqlite3").exists() {
            Self::open_with_cache(&legacy, cache)
        } else {
            Self::open_with_cache(data, cache)
        }
    }
    pub fn query(&self, query: LibraryQuery) -> Result<LibraryPage> {
        db::query(&mut db::connect_read_only(&self.db_path)?, query)
    }
    pub fn groups(&self, albums: bool, search: &str) -> Result<Vec<LibraryGroup>> {
        db::groups(&db::connect_read_only(&self.db_path)?, albums, search)
    }
    pub fn paths(&self, ids: &[String]) -> Result<Vec<String>> {
        db::paths(&db::connect_read_only(&self.db_path)?, ids)
    }
    pub fn scan_status(&self) -> Result<ScanStatus> {
        Ok(self.progress.lock().map_err(lock_error)?.clone())
    }
    pub fn overview(&self) -> Result<LibraryOverview> {
        let c = db::connect(&self.db_path)?;
        let (tracks,available,missing,failed)=c.query_row("SELECT count(*),coalesce(sum(missing=0 AND last_error IS NULL),0),coalesce(sum(missing=1),0),coalesce(sum(last_error IS NOT NULL),0) FROM tracks",[],|r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(db_error)?;
        let (metadata_ready, metadata_pending, metadata_errors) = c.query_row(
            "SELECT coalesce(sum(metadata_status='ready' AND metadata_version=?1),0),coalesce(sum(metadata_status='pending' OR (metadata_status='ready' AND metadata_version<>?1)),0),coalesce(sum(metadata_status='error'),0) FROM tracks", [metadata::METADATA_VERSION],
            |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(db_error)?;
        Ok(LibraryOverview {
            artwork: self.artwork_status()?,
            metadata_ready,
            metadata_pending,
            metadata_errors,
            metadata_version: metadata::METADATA_VERSION,
            folders: db::folders(&c)?,
            tracks,
            available,
            missing,
            failed,
            scan: self.scan_status()?,
        })
    }
    /// Add a folder or rescan all saved folders. Only one scan runs; reads use independent WAL connections.
    pub fn start_scan(&self, folder: Option<&Path>) -> Result<ScanStatus> {
        self.start_selected_scan(folder, None, false, false)
    }
    pub fn rescan(&self, folder_id: Option<i64>) -> Result<ScanStatus> {
        self.start_selected_scan(None, folder_id, false, false)
    }
    /// Force a metadata retry on the same bounded library worker; no audio state changes.
    pub fn reindex_metadata(&self, folder_id: Option<i64>) -> Result<ScanStatus> {
        self.start_selected_scan(None, folder_id, true, false)
    }
    pub fn reindex_artwork(&self, folder_id: Option<i64>) -> Result<ScanStatus> {
        self.start_selected_scan(None, folder_id, false, true)
    }
    fn start_selected_scan(
        &self,
        folder: Option<&Path>,
        folder_id: Option<i64>,
        reindex: bool,
        reindex_artwork: bool,
    ) -> Result<ScanStatus> {
        let mut handle = self.worker.lock().map_err(lock_error)?;
        // Terminal progress may be published just before the OS thread finishes dropping
        // its connection. Join that completed job instead of returning a spurious busy error.
        if handle.as_ref().is_some_and(|h| !h.is_finished())
            && matches!(
                self.progress.lock().map_err(lock_error)?.state.as_str(),
                "scanning" | "cancelling"
            )
        {
            return Err(DecodeError::new(
                "library_busy",
                "A library scan is already running.",
            ));
        }
        if let Some(h) = handle.take() {
            let _ = h.join();
        }
        let c = db::connect(&self.db_path)?;
        let selected = if let Some(folder) = folder {
            if !folder.is_absolute() {
                return Err(DecodeError::new(
                    "library_path",
                    "Choose an absolute local folder path.",
                ));
            }
            // Validate existence, type and access before resolving identity.
            let metadata = std::fs::metadata(folder).map_err(io_error)?;
            if !metadata.is_dir() {
                return Err(DecodeError::new(
                    "library_path",
                    "Choose a folder containing local audio files.",
                ));
            }
            std::fs::read_dir(folder).map_err(io_error)?;
            let canonical = std::fs::canonicalize(folder).map_err(io_error)?;
            let path = canonical.to_str().ok_or_else(|| {
                DecodeError::new("library_path", "This folder path is not valid UTF-8.")
            })?;
            db::register(&c, path)?;
            Some(path.to_owned())
        } else {
            None
        };
        let folders = db::folders(&c)?
            .into_iter()
            .filter(|f| {
                selected.as_ref().is_none_or(|p| *p == f.path)
                    && folder_id.is_none_or(|id| id == f.id)
            })
            .collect::<Vec<_>>();
        if folders.is_empty() {
            return Err(DecodeError::new(
                "library_empty",
                "No matching source folder. Add a folder or choose an existing folder ID.",
            ));
        }
        let id: String = c
            .query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
            .map_err(db_error)?;
        let status = ScanStatus {
            reindex,
            reindex_artwork,
            job_id: id,
            state: "scanning".into(),
            folder_id: (folders.len() == 1).then(|| folders[0].id),
            ..Default::default()
        };
        *self.progress.lock().map_err(lock_error)? = status.clone();
        self.cancel.store(false, Ordering::SeqCst);
        let progress = Arc::clone(&self.progress);
        let cancel = Arc::clone(&self.cancel);
        let path = self.db_path.clone();
        let covers = self.covers.clone();
        match std::thread::Builder::new()
            .name("quiet-core-library-scan".into())
            .spawn(move || scan::run(path, covers, folders, progress, cancel))
        {
            Ok(h) => *handle = Some(h),
            Err(e) => {
                self.progress.lock().map_err(lock_error)?.state = "failed".into();
                return Err(io_error(e));
            }
        }
        Ok(status)
    }
    pub fn cancel_scan(&self, job_id: &str) -> Result<ScanStatus> {
        let mut p = self.progress.lock().map_err(lock_error)?;
        if p.job_id == job_id && p.state == "scanning" {
            self.cancel.store(true, Ordering::SeqCst);
            p.state = "cancelling".into();
        }
        Ok(p.clone())
    }
    /// Compatibility endpoint now returns a validated local path, never image bytes.
    pub fn cover(&self, hash: &str) -> Result<String> {
        artwork::cache_path(&self.covers, hash)
            .map(|p| p.to_string_lossy().into_owned())
            .ok_or_else(|| {
                DecodeError::new(
                    "library_artwork",
                    "Thumbnail unavailable; repair the artwork cache.",
                )
            })
    }
}
impl Drop for LibraryService {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Ok(handle) = self.worker.get_mut() {
            if let Some(h) = handle.take() {
                let _ = h.join();
            }
        }
    }
}
#[cfg(test)]
mod tests;
