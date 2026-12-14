//! Bounded image work exclusively on library workers. No audio engine dependency.
use super::{db, db_error, io_error, Result};
use crate::models::media::DecodeError;
use image::{ImageFormat, ImageReader, Limits};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use symphonia::core::meta::{MetadataRevision, StandardVisualKey, Visual};

pub const EXTRACTION_VERSION: u32 = 1;
pub const THUMBNAIL_VERSION: u32 = 1;
pub const MAX_BYTES: usize = 12 * 1024 * 1024;
const MAX_CANDIDATES: usize = 32;
const MAX_TOTAL_BYTES: usize = 24 * 1024 * 1024;
static TEMP_ID: AtomicU64 = AtomicU64::new(0);
fn error(message: impl Into<String>) -> DecodeError {
    DecodeError::new("library_artwork", message)
}

#[derive(Default)]
pub(super) struct Candidates {
    items: Vec<(u8, Vec<u8>)>,
    bytes: usize,
    rejected: bool,
}
impl Candidates {
    fn push(&mut self, v: &Visual, track: bool) {
        let rank = match v.usage {
            Some(StandardVisualKey::FrontCover) => {
                if track {
                    0
                } else {
                    1
                }
            }
            None | Some(StandardVisualKey::Other) => {
                if track {
                    2
                } else {
                    3
                }
            }
            // Explicitly classified backs, portraits and icons are not front covers.
            _ => return,
        };
        if v.data.is_empty() || v.data.len() > MAX_BYTES {
            self.rejected = true;
            return;
        }
        // Preserve the best ranked candidates even if an earlier revision filled the budget.
        while self.items.len() >= MAX_CANDIDATES || self.bytes + v.data.len() > MAX_TOTAL_BYTES {
            let worst = self
                .items
                .iter()
                .enumerate()
                .max_by_key(|(_, (r, _))| r)
                .map(|(i, (r, _))| (i, *r));
            if let Some((i, _)) = worst.filter(|(_, r)| *r > rank) {
                self.bytes -= self.items.remove(i).1.len();
            } else {
                self.rejected = true;
                return;
            }
        }
        self.bytes += v.data.len();
        self.items.push((rank, v.data.to_vec()));
    }
    pub fn revision(&mut self, revision: &MetadataRevision, track_id: u32) {
        for container in revision
            .per_track
            .iter()
            .filter(|t| t.track_id == u64::from(track_id))
        {
            for v in &container.metadata.visuals {
                self.push(v, true);
            }
        }
        for v in &revision.media.visuals {
            self.push(v, false);
        }
    }
    pub fn process(mut self, c: &Connection, dir: &Path) -> Result<Option<Cached>> {
        self.items.sort_by_key(|v| v.0);
        let mut failure = self
            .rejected
            .then(|| error("Embedded image candidate exceeds resource limits."));
        for (_, bytes) in self.items {
            match cache(&bytes, c, dir) {
                Ok(v) => return Ok(Some(v)),
                Err(e) => failure = Some(e),
            }
        }
        failure.map_or(Ok(None), Err)
    }
}

pub(super) fn valid_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub(super) fn relative_path(hash: &str) -> String {
    format!("v{THUMBNAIL_VERSION}/{hash}.webp")
}
/// No arbitrary DB paths or symlinks can escape the dedicated cache directory.
pub(super) fn cache_path(dir: &Path, hash: &str) -> Option<PathBuf> {
    if !valid_hash(hash) {
        return None;
    }
    let path = dir.join(relative_path(hash));
    let parent = path.parent()?;
    if std::fs::symlink_metadata(parent)
        .ok()?
        .file_type()
        .is_symlink()
    {
        return None;
    }
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() < 12 || meta.len() > 2 * 1024 * 1024 {
        return None;
    }
    let root = dir.canonicalize().ok()?;
    let canonical = path.canonicalize().ok()?;
    if !canonical.starts_with(root) {
        return None;
    }
    let mut header = [0; 12];
    File::open(&canonical).ok()?.read_exact(&mut header).ok()?;
    if &header[..4] != b"RIFF" || &header[8..] != b"WEBP" {
        return None;
    }
    Some(canonical)
}

#[derive(Debug, Clone)]
pub(super) struct Cached {
    pub hash: String,
    pub generated: bool,
}
pub(super) fn cache(bytes: &[u8], c: &Connection, dir: &Path) -> Result<Cached> {
    if bytes.len() > MAX_BYTES {
        return Err(error("Embedded cover exceeds 12 MiB."));
    }
    let hash = format!("{:x}", Sha256::digest(bytes));
    // Advisory OS lock serializes generators across service instances/processes. It is
    // never acquired by playback, UI queries, or while holding a SQLite transaction.
    std::fs::create_dir_all(dir).map_err(io_error)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("generation.lock"))
        .map_err(io_error)?;
    lock.lock().map_err(io_error)?;
    let prior = c.query_row("SELECT source_mime,width,height FROM artworks WHERE content_hash=?1 AND thumbnail_version=?2 AND thumbnail_status='ready'", params![hash, THUMBNAIL_VERSION], |r| Ok((r.get::<_,String>(0)?,r.get::<_,u32>(1)?,r.get::<_,u32>(2)?))).optional().map_err(db_error)?;
    if let Some((_mime, _width, _height)) = prior.filter(|_| cache_path(dir, &hash).is_some()) {
        return Ok(Cached {
            hash,
            generated: false,
        });
    }
    let format = image::guess_format(bytes).map_err(|e| error(e.to_string()))?;
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return Err(error("Unsupported embedded image format."));
    }
    let (width, height) = ImageReader::with_format(Cursor::new(bytes), format)
        .into_dimensions()
        .map_err(|e| error(e.to_string()))?;
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > 40_000_000
    {
        return Err(error(
            "Cover dimensions exceed 8192 per side or 40 million pixels.",
        ));
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(192 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode().map_err(|e| error(e.to_string()))?;
    let thumbnail = if width > 512 || height > 512 {
        decoded.thumbnail(512, 512)
    } else {
        decoded
    };
    let mut webp = Cursor::new(Vec::new());
    thumbnail
        .write_to(&mut webp, ImageFormat::WebP)
        .map_err(|e| error(e.to_string()))?;
    let destination = dir.join(relative_path(&hash));
    let parent = destination.parent().unwrap();
    std::fs::create_dir_all(parent).map_err(io_error)?;
    if std::fs::symlink_metadata(parent)
        .map_err(io_error)?
        .file_type()
        .is_symlink()
    {
        return Err(error("Cache directory cannot be a symbolic link."));
    }
    atomic_write(&destination, webp.get_ref())?;
    // Publish the reusable image row under the generator lock, only after a complete rename.
    // Track references are a separate conditional transaction after source stability/cancel checks.
    let mime = format.to_mime_type().to_string();
    c.execute("INSERT INTO artworks(id,content_hash,source_mime,width,height,thumbnail_path,thumbnail_status,thumbnail_version,created_at) VALUES(?1,?1,?2,?3,?4,?5,'ready',?6,?7) ON CONFLICT(content_hash) DO UPDATE SET thumbnail_path=excluded.thumbnail_path,thumbnail_status='ready',thumbnail_version=excluded.thumbnail_version", params![hash,mime,width,height,relative_path(&hash),THUMBNAIL_VERSION,db::now()]).map_err(db_error)?;
    Ok(Cached {
        hash,
        generated: true,
    })
}
fn atomic_write(destination: &Path, bytes: &[u8]) -> Result<()> {
    let temporary = destination.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        TEMP_ID.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(io_error)?;
        file.write_all(bytes).map_err(io_error)?;
        file.sync_all().map_err(io_error)?;
        drop(file);
        std::fs::rename(&temporary, destination).map_err(io_error)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    result
}

#[derive(Debug)]
pub(super) struct Snapshot {
    pub id: String,
    pub hash: Option<String>,
    pub version: u32,
    pub status: String,
    pub generation: i64,
    pub size: Option<u64>,
    pub mtime: Option<i64>,
    pub thumbnail_version: Option<u32>,
    pub thumbnail_status: Option<String>,
}
pub(super) fn snapshot(c: &Connection, id: &str) -> Result<Snapshot> {
    c.query_row("SELECT t.id,a.content_hash,t.artwork_version,t.artwork_status,t.artwork_generation,t.artwork_file_size,t.artwork_mtime_ns,a.thumbnail_version,a.thumbnail_status FROM tracks t LEFT JOIN artworks a ON a.id=t.artwork_id WHERE t.id=?1", [id], |r| Ok(Snapshot { id:r.get(0)?,hash:r.get(1)?,version:r.get(2)?,status:r.get(3)?,generation:r.get(4)?,size:r.get(5)?,mtime:r.get(6)?,thumbnail_version:r.get(7)?,thumbnail_status:r.get(8)? })).map_err(db_error)
}
pub(super) fn needs_work(s: &Snapshot, signature: (u64, i64), dir: &Path, force: bool) -> bool {
    force
        || s.size != Some(signature.0)
        || s.mtime != Some(signature.1)
        || s.version != EXTRACTION_VERSION
        || !matches!(s.status.as_str(), "ready" | "none")
        || (s.status == "ready"
            && (s.thumbnail_version != Some(THUMBNAIL_VERSION)
                || s.thumbnail_status.as_deref() != Some("ready")
                || s.hash.as_ref().is_none_or(|h| cache_path(dir, h).is_none())))
}
/// Art failures update only art diagnostics. Old good references and all metadata survive.
pub(super) fn store(
    c: &mut Connection,
    old: &Snapshot,
    signature: (u64, i64),
    result: &Result<Option<Cached>>,
    dir: &Path,
) -> Result<()> {
    // Re-check immediately before the SQL write. External cache deletion can still race;
    // readers detect that and schedule recovery instead of returning a broken asset path.
    if let Ok(Some(v)) = result {
        if cache_path(dir, &v.hash).is_none() {
            return Err(error("Generated thumbnail disappeared before publication."));
        }
    }
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(db_error)?;
    let changed = tx.execute("UPDATE tracks SET artwork_generation=artwork_generation+1 WHERE id=?1 AND artwork_generation=?2 AND file_size=?3 AND mtime_ns=?4",params![old.id,old.generation,signature.0,signature.1]).map_err(db_error)?;
    if changed != 1 {
        return Err(error("A newer file/artwork update superseded this result."));
    }
    match result {
        Ok(image) => {
            let hash = image.as_ref().map(|v| v.hash.as_str());
            tx.execute("UPDATE tracks SET artwork_id=?2,cover_hash=?2,artwork_status=?3,artwork_version=?4,artwork_error=NULL,artwork_file_size=?5,artwork_mtime_ns=?6 WHERE id=?1",params![old.id,hash,if image.is_some(){"ready"}else{"none"},EXTRACTION_VERSION,signature.0,signature.1]).map_err(db_error)?;
        }
        Err(e) => {
            tx.execute(
                "UPDATE tracks SET artwork_status='error',artwork_error=?2 WHERE id=?1",
                params![old.id, e.to_string()],
            )
            .map_err(db_error)?;
        }
    }
    tx.commit().map_err(db_error)
}

#[cfg(test)]
mod selection_tests {
    use super::*;
    fn visual(usage: Option<StandardVisualKey>, value: u8) -> Visual {
        Visual {
            media_type: None,
            dimensions: None,
            color_mode: None,
            usage,
            tags: vec![],
            data: vec![value].into_boxed_slice(),
        }
    }
    #[test]
    fn track_front_media_front_unmarked_priority_across_revisions_and_bounded_candidates() {
        let mut c = Candidates::default();
        c.push(&visual(None, 4), false);
        c.push(&visual(Some(StandardVisualKey::BackCover), 9), true);
        c.push(&visual(Some(StandardVisualKey::ArtistPerformer), 8), false);
        c.push(&visual(None, 3), true);
        c.push(&visual(Some(StandardVisualKey::FrontCover), 2), false);
        c.push(&visual(Some(StandardVisualKey::FrontCover), 1), true);
        c.items.sort_by_key(|v| v.0);
        assert_eq!(
            c.items.iter().map(|v| v.1[0]).collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        let mut bounded = Candidates::default();
        for _ in 0..100 {
            bounded.push(&visual(None, 3), false);
        }
        bounded.push(&visual(Some(StandardVisualKey::FrontCover), 1), true);
        assert_eq!(bounded.items.len(), MAX_CANDIDATES);
        assert!(bounded.items.iter().any(|v| v.0 == 0));
    }
    #[test]
    fn selected_track_only_and_later_track_front_wins_over_earlier_media_front() {
        use symphonia::core::meta::{
            well_known::METADATA_ID_FLAC, MetadataContainer, MetadataInfo, PerTrackMetadata,
        };
        let mut revision = MetadataRevision {
            info: MetadataInfo {
                metadata: METADATA_ID_FLAC,
                short_name: "flac",
                long_name: "fixture",
            },
            media: MetadataContainer {
                tags: vec![],
                visuals: vec![visual(Some(StandardVisualKey::FrontCover), 2)],
            },
            per_track: vec![PerTrackMetadata {
                track_id: 99,
                metadata: MetadataContainer {
                    tags: vec![],
                    visuals: vec![visual(Some(StandardVisualKey::FrontCover), 99)],
                },
            }],
        };
        let mut c = Candidates::default();
        c.revision(&revision, 7);
        revision.media.visuals.clear();
        revision.per_track.push(PerTrackMetadata {
            track_id: 7,
            metadata: MetadataContainer {
                tags: vec![],
                visuals: vec![visual(Some(StandardVisualKey::FrontCover), 1)],
            },
        });
        c.revision(&revision, 7);
        c.items.sort_by_key(|v| v.0);
        assert_eq!(
            c.items.iter().map(|v| v.1[0]).collect::<Vec<_>>(),
            vec![1, 2]
        );
    }
}
