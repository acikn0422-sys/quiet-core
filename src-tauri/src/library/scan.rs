use super::{
    artwork,
    db::{self, IndexedFile},
    db_error, metadata, Progress, Result,
};
use crate::{
    audio::local_file,
    models::{library::SourceFolder, media::DecodeError},
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};
use walkdir::WalkDir;

fn update(p: &Progress, f: impl FnOnce(&mut crate::models::library::ScanStatus)) {
    if let Ok(mut p) = p.lock() {
        f(&mut p);
    }
}
fn warning(p: &Progress, message: String) {
    update(p, |s| {
        s.errors += 1;
        if s.warnings.len() < 20 {
            s.warnings.push(message);
        }
    });
}
fn traversal_warning(p: &Progress, message: String) {
    warning(p, message);
    update(p, |s| s.traversal_errors += 1);
}
fn cancelled(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::SeqCst) {
        Err(DecodeError::new(
            "scan_cancelled",
            "Library scan cancelled.",
        ))
    } else {
        Ok(())
    }
}

/// Opening/readability checks are repeated after traversal and before reconciliation.
/// On Unix the inode/device pair also detects replacement/unmount during the job.
fn root_identity(path: &Path) -> Result<(u64, u64)> {
    let metadata = std::fs::symlink_metadata(path).map_err(super::io_error)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(DecodeError::new(
            "library_path",
            "The saved root is no longer a regular directory.",
        ));
    }
    std::fs::read_dir(path).map_err(super::io_error)?;
    if std::fs::canonicalize(path).map_err(super::io_error)? != path {
        return Err(DecodeError::new(
            "library_path",
            "The saved root now resolves to another directory.",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok((metadata.dev(), metadata.ino()))
    }
    #[cfg(not(unix))]
    {
        Ok((0, 0))
    }
}

pub(super) fn run(
    path: PathBuf,
    covers: PathBuf,
    folders: Vec<SourceFolder>,
    progress: Progress,
    cancel: Arc<AtomicBool>,
) {
    let start = Instant::now();
    let result = (|| {
        let mut c = db::connect(&path)?;
        let id = progress.lock().map_err(super::lock_error)?.job_id.clone();
        let mut incomplete = None;
        let mut roots = Vec::new();
        for folder in &folders {
            cancelled(&cancel)?;
            update(&progress, |s| s.folder_id = Some(folder.id));
            match scan_folder(&mut c, &covers, folder, &id, &progress, &cancel, start) {
                Ok(identity) => roots.push((folder, identity)),
                Err(e) if e.code == "library_incomplete" => incomplete = Some(e),
                Err(e) => return Err(e),
            }
        }
        // No folder may reconcile if any root failed. This also makes cancellation job-wide.
        for (folder, identity) in roots {
            if root_identity(Path::new(&folder.path)).ok() != Some(identity) {
                let message = format!(
                    "{}: root became unavailable or changed before reconciliation",
                    folder.path
                );
                traversal_warning(&progress, message.clone());
                incomplete = Some(DecodeError::new("library_incomplete", message));
            }
        }
        cancelled(&cancel)?;
        if let Some(e) = incomplete {
            return Err(e);
        }
        finish_success(&mut c, &folders, &id, &progress, &cancel, start)
    })();
    if let Err(error) = result {
        let state = match error.code.as_str() {
            "scan_cancelled" => "cancelled",
            "library_incomplete" => "incomplete",
            _ => "failed",
        };
        // These are status-only writes. Unseen memberships are never changed on this path.
        let persisted = (|| {
            let mut c = db::connect(&path)?;
            let tx = c.transaction().map_err(db_error)?;
            for folder in &folders {
                db::folder_outcome(&tx, folder.id, state, Some(&error.to_string()))?;
            }
            tx.commit().map_err(db_error)
        })();
        update(&progress, |s| {
            s.state = state.into();
            s.current_path = None;
            s.folder_id = None;
            s.elapsed_ms = start.elapsed().as_millis() as u64;
            if !["scan_cancelled", "library_incomplete"].contains(&error.code.as_str()) {
                s.errors += 1;
                if s.warnings.len() < 20 {
                    s.warnings.push(error.to_string());
                }
            }
            if let Err(e) = persisted {
                s.errors += 1;
                if s.warnings.len() < 20 {
                    s.warnings
                        .push(format!("Could not persist scan outcome: {e}"));
                }
            }
        });
    }
}

fn finish_success(
    c: &mut rusqlite::Connection,
    folders: &[SourceFolder],
    id: &str,
    p: &Progress,
    cancel: &AtomicBool,
    start: Instant,
) -> Result<()> {
    cancelled(cancel)?;
    let tx = c.transaction().map_err(db_error)?;
    let mut missing = 0;
    for folder in folders {
        cancelled(cancel)?;
        missing += db::reconcile(&tx, folder.id, id)?;
        db::folder_outcome(&tx, folder.id, "completed", None)?;
    }
    // Cancel acknowledgement and commit are serialized by this short state lock.
    // If cancel was acknowledged, dropping tx rolls back ALL missing updates.
    let mut status = p.lock().map_err(super::lock_error)?;
    cancelled(cancel)?;
    tx.commit().map_err(db_error)?;
    status.missing = missing;
    status.state = "completed".into();
    status.current_path = None;
    status.folder_id = None;
    status.elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(())
}

fn scan_folder(
    c: &mut rusqlite::Connection,
    covers: &Path,
    folder: &SourceFolder,
    id: &str,
    p: &Progress,
    cancel: &AtomicBool,
    start: Instant,
) -> Result<(u64, u64)> {
    let root = Path::new(&folder.path);
    let identity = root_identity(root).map_err(|e| {
        let message = format!("{}: {e}", root.display());
        traversal_warning(p, message.clone());
        DecodeError::new("library_incomplete", message)
    })?;
    let mut paths = HashSet::new();
    let mut enumeration_error = None;
    for entry in WalkDir::new(root)
        .follow_links(false)
        .follow_root_links(false)
        .max_open(16)
    {
        cancelled(cancel)?;
        update(p, |s| s.elapsed_ms = start.elapsed().as_millis() as u64);
        let entry = match entry {
            Ok(v) => v,
            Err(e) => {
                let message = e.to_string();
                traversal_warning(p, message.clone());
                enumeration_error = Some(message);
                continue;
            }
        };
        if entry.file_type().is_symlink() {
            update(p, |s| s.skipped_symlinks += 1);
            continue;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !local_file::AUDIO_EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }
        update(p, |s| {
            s.discovered += 1;
            s.visited = s.discovered;
            s.current_path = Some(path.to_string_lossy().into_owned());
        });
        let canonical = match std::fs::canonicalize(path) {
            Ok(v) if v.starts_with(root) && v.to_str().is_some() => v,
            result => {
                let message = format!(
                    "{}: unavailable, outside root, or non-UTF-8 path ({result:?})",
                    path.display()
                );
                traversal_warning(p, message.clone());
                enumeration_error = Some(message);
                update(p, |s| {
                    s.failed += 1;
                    s.processed += 1;
                });
                continue;
            }
        };
        if !paths.insert(canonical.clone()) {
            // A racing alias must not count as a second candidate.
            update(p, |s| {
                s.discovered -= 1;
                s.visited = s.discovered;
            });
            continue;
        }
        match index_file(c, covers, &canonical, folder.id, id, p, cancel) {
            Ok(()) => (),
            Err(e) if e.code == "library_db" || e.code == "scan_cancelled" => return Err(e),
            Err(e) if e.code == "library_incomplete_file" => {
                enumeration_error = Some(e.to_string());
            }
            Err(e) => {
                let message = format!("{}: {e}", canonical.display());
                traversal_warning(p, message.clone());
                enumeration_error = Some(message);
                update(p, |s| {
                    s.failed += 1;
                    s.processed += 1;
                });
            }
        }
    }
    cancelled(cancel)?;
    if root_identity(root).ok() != Some(identity) {
        let message = format!(
            "{}: root changed or became unavailable during traversal",
            root.display()
        );
        traversal_warning(p, message.clone());
        enumeration_error = Some(message);
    }
    if let Some(message) = enumeration_error {
        Err(DecodeError::new("library_incomplete", message))
    } else {
        Ok(identity)
    }
}

fn index_file(
    c: &mut rusqlite::Connection,
    covers: &Path,
    path: &Path,
    source: i64,
    id: &str,
    p: &Progress,
    cancel: &AtomicBool,
) -> Result<()> {
    let text = path
        .to_str()
        .ok_or_else(|| DecodeError::new("library_path", "Path is not UTF-8."))?;
    let signature @ (size, mtime) = db::fingerprint(path)?;
    let existing = db::existing(c, text)?;
    let art_before = existing
        .as_ref()
        .map(|old| artwork::snapshot(c, &old.id))
        .transpose()?;
    let (force_meta, force_art) = {
        let status = p.lock().map_err(super::lock_error)?;
        (status.reindex, status.reindex_artwork)
    };
    let need_meta = force_meta
        || existing.as_ref().is_none_or(|old| {
            old.size != size
                || old.mtime != mtime
                || old.error.is_some()
                || old.metadata_version != metadata::METADATA_VERSION
                || old.metadata_status != "ready"
        });
    let need_art = art_before
        .as_ref()
        .is_none_or(|old| artwork::needs_work(old, signature, covers, force_art));
    if !need_meta && !need_art {
        let tx = c.transaction().map_err(db_error)?;
        db::seen(&tx, source, &existing.as_ref().unwrap().id, id)?;
        tx.commit().map_err(db_error)?;
        update(p, |s| {
            s.unchanged += 1;
            s.processed += 1;
        });
        return Ok(());
    }
    cancelled(cancel)?;
    update(p, |s| s.probed += 1);
    let indexed = metadata::stable_read(path, signature, || {
        let extracted = metadata::extract(path)?;
        // Image/cache failures are values, not metadata failures.
        let art = need_art.then(|| extracted.artwork.process(c, covers));
        Ok((extracted.metadata, art))
    });
    cancelled(cancel)?;
    let mut incomplete = None;
    let mut metadata_failed = false;
    let art_result = match indexed {
        Ok((info, art)) => {
            if need_meta {
                db::store(
                    c,
                    source,
                    id,
                    IndexedFile {
                        path: text,
                        size,
                        mtime,
                        info: Some(&info),
                        error: None,
                        file_error: false,
                        expected: existing.as_ref(),
                    },
                )?;
            } else {
                let tx = c.transaction().map_err(db_error)?;
                db::seen(&tx, source, &existing.as_ref().unwrap().id, id)?;
                tx.commit().map_err(db_error)?;
            }
            art
        }
        Err(e) => {
            metadata_failed = need_meta;
            let error = e.to_string();
            warning(p, format!("{}: {error}", path.display()));
            if need_meta {
                db::store(
                    c,
                    source,
                    id,
                    IndexedFile {
                        path: text,
                        size,
                        mtime,
                        info: None,
                        error: Some(&error),
                        file_error: e.code != "library_changed" && e.code != "library_metadata",
                        expected: existing.as_ref(),
                    },
                )?;
                update(p, |s| s.failed += 1);
            } else {
                db::seen(c, source, &existing.as_ref().unwrap().id, id)?;
            }
            if [
                "permission_denied",
                "file_io",
                "file_not_found",
                "library_path",
                "library_changed",
                "not_a_file",
            ]
            .contains(&e.code.as_str())
            {
                update(p, |s| s.traversal_errors += 1);
                incomplete = Some(DecodeError::new("library_incomplete_file", error));
            }
            need_art.then_some(Err(e))
        }
    };
    if let Some(result) = art_result {
        let current = db::existing(c, text)?.ok_or_else(|| {
            DecodeError::new("library_stale", "Track disappeared during indexing.")
        })?;
        let snapshot = match art_before {
            Some(v) => v,
            None => artwork::snapshot(c, &current.id)?,
        };
        let generated = matches!(&result,Ok(Some(v)) if v.generated);
        let failure = result.as_ref().err().map(ToString::to_string);
        // Even a database failure here must not roll back the successful metadata update.
        // Abort the scan to prevent a missing sweep after any SQLite failure.
        if let Err(e) = artwork::store(c, &snapshot, signature, &result, covers) {
            if e.code == "library_db" {
                return Err(e);
            }
            warning(p, format!("{} artwork: {e}", path.display()));
            update(p, |s| s.artwork_errors += 1);
        }
        if let Some(error) = failure {
            if !metadata_failed {
                warning(p, format!("{} artwork: {error}", path.display()));
            }
            update(p, |s| s.artwork_errors += 1);
        }
        if let Err(e) = &result {
            if e.code == "library_db" {
                return Err(e.clone());
            }
        }
        update(p, |s| {
            s.artwork_processed += 1;
            s.artwork_generated += u64::from(generated);
        });
    }
    update(p, |s| {
        if !metadata_failed {
            if existing.is_some() {
                s.updated += 1;
            } else {
                s.added += 1;
            }
        }
        s.processed += 1;
    });
    if let Some(e) = incomplete {
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::library::ScanStatus;
    use std::sync::Mutex;

    #[test]
    fn reconciliation_failure_rolls_back_every_missing_change_and_cancel_prevents_commit() {
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(include_str!("migrations/001_initial.sql"))
            .unwrap();
        c.execute_batch(include_str!("migrations/002_scan_safety.sql"))
            .unwrap();
        c.execute_batch("INSERT INTO library_folders(id,canonical_path,added_at) VALUES(1,'/a',1),(2,'/b',1);
            INSERT INTO tracks(id,canonical_path,file_name,file_size,mtime_ns,added_at,updated_at) VALUES('a','/a/a.wav','a.wav',1,1,1,1),('b','/b/b.wav','b.wav',1,1,1,1);
            INSERT INTO source_tracks(source_id,track_id,seen_scan) VALUES(1,'a','old'),(2,'b','old');
            CREATE TRIGGER reject_second BEFORE UPDATE ON library_folders WHEN NEW.id=2 BEGIN SELECT RAISE(ABORT,'injected finalization failure'); END;").unwrap();
        let folders = db::folders(&c).unwrap();
        let p = Arc::new(Mutex::new(ScanStatus::default()));
        let cancel = AtomicBool::new(false);
        let e = finish_success(&mut c, &folders, "new", &p, &cancel, Instant::now()).unwrap_err();
        assert_eq!(e.code, "library_db");
        assert_eq!(
            c.query_row("SELECT sum(missing) FROM tracks", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            c.query_row("SELECT sum(present) FROM source_tracks", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            2
        );
        c.execute_batch("DROP TRIGGER reject_second;").unwrap();
        cancel.store(true, Ordering::SeqCst);
        assert_eq!(
            finish_success(&mut c, &folders, "new", &p, &cancel, Instant::now())
                .unwrap_err()
                .code,
            "scan_cancelled"
        );
        assert_eq!(
            c.query_row("SELECT sum(missing) FROM tracks", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        cancel.store(false, Ordering::SeqCst);
        finish_success(&mut c, &folders, "new", &p, &cancel, Instant::now()).unwrap();
        assert_eq!(p.lock().unwrap().missing, 2);
    }
}
