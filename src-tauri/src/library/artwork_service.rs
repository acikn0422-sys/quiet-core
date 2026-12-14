//! Artwork reads and bounded repair jobs share the scanner's single worker slot.
use super::{artwork, db, db_error, io_error, lock_error, metadata, LibraryService, Result};
use crate::models::{library::*, media::DecodeError};
use rusqlite::{params, OptionalExtension};
use std::{
    path::Path,
    sync::{atomic::Ordering, Arc},
    time::Instant,
};
impl LibraryService {
    pub fn artwork_status(&self) -> Result<ArtworkStatus> {
        let c = db::connect(&self.db_path)?;
        let (ready,none,pending,errors) = c.query_row("SELECT coalesce(sum(artwork_status='ready' AND artwork_version=?1),0),coalesce(sum(artwork_status='none' AND artwork_version=?1),0),coalesce(sum(artwork_status='pending' OR (artwork_status<>'error' AND artwork_version<>?1)),0),coalesce(sum(artwork_status='error'),0) FROM tracks",[artwork::EXTRACTION_VERSION],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(db_error)?;
        let mut stmt = c.prepare("SELECT content_hash,thumbnail_version FROM artworks WHERE EXISTS(SELECT 1 FROM tracks WHERE artwork_id=artworks.id)").map_err(db_error)?;
        let hashes = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))
            .map_err(db_error)?;
        let mut images = 0;
        let mut missing_cache = 0;
        for row in hashes {
            let (hash, version) = row.map_err(db_error)?;
            images += 1;
            if version != artwork::THUMBNAIL_VERSION
                || artwork::cache_path(&self.covers, &hash).is_none()
            {
                missing_cache += 1;
            }
        }
        Ok(ArtworkStatus {
            ready,
            none,
            pending,
            errors,
            images,
            missing_cache,
            extraction_version: artwork::EXTRACTION_VERSION,
            thumbnail_version: artwork::THUMBNAIL_VERSION,
        })
    }
    /// No binary IPC. Missing files schedule a background repair, then return a fallback.
    pub fn track_artwork(&self, id: &str) -> Result<TrackArtwork> {
        let c = db::connect(&self.db_path)?;
        let mut out = c.query_row("SELECT t.id,t.artwork_id,t.artwork_status,t.artwork_error,a.width,a.height,a.thumbnail_version FROM tracks t LEFT JOIN artworks a ON a.id=t.artwork_id WHERE t.id=?1",[id],|r|Ok(TrackArtwork { track_id:r.get(0)?,artwork_id:r.get(1)?,status:r.get(2)?,error:r.get(3)?,path:None,width:r.get(4)?,height:r.get(5)?,thumbnail_version:r.get::<_,Option<u32>>(6)?.unwrap_or(0) })).optional().map_err(db_error)?.ok_or_else(||DecodeError::new("library_selection","Track is no longer in the library."))?;
        if let Some(hash) = &out.artwork_id {
            if out.thumbnail_version == artwork::THUMBNAIL_VERSION {
                out.path = artwork::cache_path(&self.covers, hash)
                    .map(|p| p.to_string_lossy().into_owned());
            }
            if out.path.is_none() {
                c.execute(
                    "UPDATE artworks SET thumbnail_status='missing' WHERE id=?1",
                    [hash],
                )
                .map_err(db_error)?;
                if out.status != "error" {
                    out.status = "cache_missing".into();
                    match self.start_artwork_repair(Some(id.to_owned())) {
                        Ok(_) => out.status = "repairing".into(),
                        Err(e) if e.code == "library_busy" => (),
                        Err(e) => out.error = Some(e.to_string()),
                    }
                }
            }
        }
        Ok(out)
    }
    pub fn repair_artwork_cache(&self) -> Result<ScanStatus> {
        self.start_artwork_repair(None)
    }
    fn start_artwork_repair(&self, selected: Option<String>) -> Result<ScanStatus> {
        let mut handle = self.worker.lock().map_err(lock_error)?;
        if handle.as_ref().is_some_and(|h| !h.is_finished())
            && matches!(
                self.progress.lock().map_err(lock_error)?.state.as_str(),
                "scanning" | "cancelling"
            )
        {
            return Err(DecodeError::new(
                "library_busy",
                "A library job is already running.",
            ));
        }
        if let Some(h) = handle.take() {
            let _ = h.join();
        }
        let c = db::connect(&self.db_path)?;
        let id = c
            .query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
            .map_err(db_error)?;
        let status = ScanStatus {
            job_id: id,
            state: "scanning".into(),
            ..Default::default()
        };
        *self.progress.lock().map_err(lock_error)? = status.clone();
        self.cancel.store(false, Ordering::SeqCst);
        let path = self.db_path.clone();
        let dir = self.covers.clone();
        let p = Arc::clone(&self.progress);
        let cancel = Arc::clone(&self.cancel);
        let spawn = std::thread::Builder::new().name("quiet-core-artwork-repair".into()).spawn(move || {
            let start = Instant::now();
            let result = (|| {
                let mut c = db::connect(&path)?;
                // Only known tracks; no discovery, metadata writes, membership updates or missing sweep.
                let rows = { let mut stmt = c.prepare("SELECT id,canonical_path,file_size,mtime_ns FROM tracks WHERE missing=0 AND (?1 IS NULL OR id=?1)").map_err(db_error)?;
                    let rows = stmt.query_map(params![selected],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,u64>(2)?,r.get::<_,i64>(3)?))).map_err(db_error)?;
                    rows.collect::<std::result::Result<Vec<_>,_>>().map_err(db_error)? };
                for (id,path,size,mtime) in rows {
                    if cancel.load(Ordering::SeqCst) { break; }
                    let old = artwork::snapshot(&c,&id)?;
                    if !artwork::needs_work(&old,(size,mtime),&dir,false) { continue; }
                    { let mut s=p.lock().map_err(lock_error)?; s.discovered+=1; s.current_path=Some(path.clone()); s.probed+=1; }
                    let image = metadata::stable_read(Path::new(&path),(size,mtime),|| metadata::extract(Path::new(&path))?.artwork.process(&c,&dir));
                    if cancel.load(Ordering::SeqCst) { break; }
                    artwork::store(&mut c,&old,(size,mtime),&image,&dir)?;
                    let mut s=p.lock().map_err(lock_error)?;
                    s.processed+=1; s.updated+=1; s.artwork_processed+=1;
                    match image {
                        Ok(Some(v)) => s.artwork_generated+=u64::from(v.generated),
                        Ok(None) => (),
                        Err(e) => { s.artwork_errors+=1; s.errors+=1; if s.warnings.len()<20 { s.warnings.push(e.to_string()); } }
                    }
                }
                Ok::<_,DecodeError>(())
            })();
            if let Ok(mut s) = p.lock() {
                s.state = if cancel.load(Ordering::SeqCst) { "cancelled" } else if result.is_err() { "failed" } else { "completed" }.into();
                s.current_path=None; s.elapsed_ms=start.elapsed().as_millis() as u64;
                if let Err(e)=result { s.errors+=1; if s.warnings.len()<20 {s.warnings.push(e.to_string());} }
            }
        });
        match spawn {
            Ok(h) => *handle = Some(h),
            Err(e) => {
                self.progress.lock().map_err(lock_error)?.state = "failed".into();
                return Err(io_error(e));
            }
        }
        Ok(status)
    }
}
