use super::{db_error, io_error, Result};
use crate::models::{library::*, media::DecodeError};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(super) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
pub(super) fn connect(path: &Path) -> Result<Connection> {
    let c = Connection::open(path).map_err(db_error)?;
    c.busy_timeout(Duration::from_secs(2)).map_err(db_error)?;
    c.pragma_update(None, "foreign_keys", "ON")
        .map_err(db_error)?;
    Ok(c)
}
pub(super) fn initialize(path: &Path) -> Result<()> {
    let mut c = connect(path)?;
    let version: i64 = c
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(db_error)?;
    if version > 5 {
        return Err(crate::models::media::DecodeError::new(
            "library_schema",
            "This library was created by a newer application. It has been preserved.",
        ));
    }
    c.pragma_update(None, "journal_mode", "WAL")
        .map_err(db_error)?;
    c.pragma_update(None, "synchronous", "NORMAL")
        .map_err(db_error)?;
    if version == 0 {
        let tx = c.transaction().map_err(db_error)?;
        tx.execute_batch(include_str!("migrations/001_initial.sql"))
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
    }
    if version < 2 {
        let tx = c.transaction().map_err(db_error)?;
        tx.execute_batch(include_str!("migrations/002_scan_safety.sql"))
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
    }
    if version < 3 {
        let tx = c.transaction().map_err(db_error)?;
        tx.execute_batch(include_str!("migrations/003_metadata.sql"))
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
    }
    if version < 4 {
        let tx = c.transaction().map_err(db_error)?;
        tx.execute_batch(include_str!("migrations/004_artwork.sql"))
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
    }
    if version < 5 {
        let tx = c.transaction().map_err(db_error)?;
        tx.execute_batch(include_str!("migrations/005_read_model.sql"))
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
    }
    Ok(())
}
pub(super) fn connect_read_only(path: &Path) -> Result<Connection> {
    let c = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(db_error)?;
    c.busy_timeout(Duration::from_millis(250))
        .map_err(db_error)?;
    c.pragma_update(None, "query_only", true)
        .map_err(db_error)?;
    Ok(c)
}
pub(super) fn folders(c: &Connection) -> Result<Vec<SourceFolder>> {
    let mut s = c
        .prepare(
            "SELECT id, canonical_path, last_scan_at, last_error, added_at, scan_status FROM library_folders ORDER BY id",
        )
        .map_err(db_error)?;
    let rows = s
        .query_map([], |r| {
            Ok(SourceFolder {
                id: r.get(0)?,
                path: r.get(1)?,
                last_scan_at: r.get(2)?,
                last_error: r.get(3)?,
                added_at: r.get(4)?,
                scan_status: r.get(5)?,
            })
        })
        .map_err(db_error)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_error)
}
pub(super) fn register(c: &Connection, path: &str) -> Result<()> {
    let tx = c.unchecked_transaction().map_err(db_error)?;
    tx.execute("INSERT INTO library_folders(canonical_path, added_at) VALUES (?1,?2) ON CONFLICT(canonical_path) DO NOTHING", params![path, now()]).map_err(db_error)?;
    // Seed memberships for already-indexed paths, including currently missing files.
    // A newly added parent/child can then reconcile stale overlapping memberships safely.
    let prefix = format!(
        "{}{}",
        path.trim_end_matches(std::path::MAIN_SEPARATOR),
        std::path::MAIN_SEPARATOR
    );
    tx.execute("INSERT INTO source_tracks(source_id,track_id,seen_scan,present) SELECT f.id,t.id,'',1-t.missing FROM tracks t JOIN library_folders f ON f.canonical_path=?1 WHERE substr(t.canonical_path,1,length(?2))=?2 ON CONFLICT(source_id,track_id) DO NOTHING", params![path,prefix]).map_err(db_error)?;
    tx.commit().map_err(db_error)
}
pub(super) fn fingerprint(path: &Path) -> Result<(u64, i64)> {
    let m = std::fs::metadata(path).map_err(io_error)?;
    let stamp = m
        .modified()
        .map_err(io_error)?
        .duration_since(UNIX_EPOCH)
        .map_err(|e| crate::models::media::DecodeError::new("library_path", e.to_string()))?;
    let ns = i64::try_from(stamp.as_nanos()).map_err(|_| {
        crate::models::media::DecodeError::new("library_path", "Modification time is out of range.")
    })?;
    Ok((m.len(), ns))
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Existing {
    pub id: String,
    pub size: u64,
    pub mtime: i64,
    pub error: Option<String>,
    pub metadata_version: u32,
    pub metadata_status: String,
    pub generation: i64,
}
pub(super) fn existing(c: &Connection, path: &str) -> Result<Option<Existing>> {
    c.query_row(
        "SELECT id,file_size,mtime_ns,last_error,metadata_version,metadata_status,metadata_generation FROM tracks WHERE canonical_path=?1",
        [path],
        |r| {
            Ok(Existing {
                id: r.get(0)?,
                size: r.get(1)?,
                mtime: r.get(2)?,
                error: r.get(3)?,
                metadata_version: r.get(4)?,
                metadata_status: r.get(5)?,
                generation: r.get(6)?,
            })
        },
    )
    .optional()
    .map_err(db_error)
}
pub(super) fn seen(c: &Connection, source: i64, id: &str, scan: &str) -> Result<()> {
    c.execute("INSERT INTO source_tracks(source_id,track_id,seen_scan,present) VALUES (?1,?2,?3,1) ON CONFLICT(source_id,track_id) DO UPDATE SET seen_scan=excluded.seen_scan,present=1", params![source,id,scan]).map_err(db_error)?;
    c.execute(
        "UPDATE tracks SET missing=0,updated_at=CASE WHEN missing=1 THEN ?4 ELSE updated_at END,
        folder_id=CASE WHEN folder_id IS NULL OR ?2<folder_id THEN ?2 ELSE folder_id END,
        last_seen_scan_id=?3 WHERE id=?1",
        params![id, source, scan, now()],
    )
    .map_err(db_error)?;
    Ok(())
}
pub(super) struct IndexedFile<'a> {
    pub path: &'a str,
    pub size: u64,
    pub mtime: i64,
    pub info: Option<&'a TrackMetadata>,
    pub error: Option<&'a str>,
    pub file_error: bool,
    pub expected: Option<&'a Existing>,
}
/// Conditional writes reject stale probes, including another service instance's reindex.
/// The transaction holds no filesystem or metadata work.
pub(super) fn store(c: &mut Connection, source: i64, scan: &str, f: IndexedFile<'_>) -> Result<()> {
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(db_error)?;
    let time = now();
    let changed = if let Some(old) = f.expected {
        tx.execute("UPDATE tracks SET file_size=?2,mtime_ns=?3,updated_at=?4,metadata_generation=metadata_generation+1 WHERE id=?1 AND canonical_path=?5 AND file_size=?6 AND mtime_ns=?7 AND metadata_generation=?8 AND metadata_version=?9 AND metadata_status=?10",
            params![old.id,f.size,f.mtime,time,f.path,old.size,old.mtime,old.generation,old.metadata_version,old.metadata_status]).map_err(db_error)?
    } else {
        let name = Path::new(f.path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        tx.execute("INSERT INTO tracks(canonical_path,file_name,file_size,mtime_ns,added_at,updated_at,search_text,metadata_generation) VALUES (?1,?2,?3,?4,?5,?5,?6,1) ON CONFLICT(canonical_path) DO NOTHING",
            params![f.path,name,f.size,f.mtime,time,f.path.to_lowercase()]).map_err(db_error)?
    };
    if changed != 1 {
        return Err(DecodeError::new(
            "library_stale",
            "A newer index update superseded this metadata result; rescan to retry.",
        ));
    }
    if let Some(tags) = f.info {
        let artist = tags.artist.as_deref().unwrap_or("");
        let album = tags.album.as_deref().unwrap_or("");
        // Group/search keys are derived. Nullable source tags themselves remain untouched.
        let album_artist = tags.album_artist.as_deref().unwrap_or(artist);
        let search = format!(
            "{} {} {} {} {} {}",
            f.path,
            tags.title.as_deref().unwrap_or(""),
            artist,
            album,
            album_artist,
            tags.genre.as_deref().unwrap_or("")
        )
        .to_lowercase();
        let json = serde_json::to_string(tags)
            .map_err(|e| DecodeError::new("library_metadata", e.to_string()))?;
        tx.execute("UPDATE tracks SET title=?2,artist=?3,album=?4,album_artist=?5,genre=?6,track_number=?7,disc_number=?8,year=?9,tags_json=?10,format=?11,codec=?12,sample_rate=?13,channels=?14,bits_per_sample=?15,duration_ms=?16,bitrate=?17,artist_key=?19,album_key=?20,album_artist_key=?21,search_text=?22,last_error=NULL,track_total=?23,disc_total=?24,bitrate_source=?25,metadata_version=?26,metadata_status='ready',metadata_indexed_at=?27,metadata_error=NULL WHERE canonical_path=?1",
            params![f.path,tags.title,tags.artist,tags.album,tags.album_artist,tags.genre,tags.track_number,tags.disc_number,tags.release_year,json,tags.container,tags.codec,tags.sample_rate,tags.channels,tags.bit_depth,tags.duration_ms,tags.bitrate,Option::<String>::None,artist.to_lowercase(),album.to_lowercase(),album_artist.to_lowercase(),search,tags.track_total,tags.disc_total,tags.bitrate_source,super::metadata::METADATA_VERSION,time]).map_err(db_error)?;
    } else {
        // Preserve every successful metadata value, version and indexed timestamp on failure.
        // Presence is reconciled independently; a tag failure never means the file is missing.
        tx.execute("UPDATE tracks SET metadata_status='error',metadata_error=?2,last_error=CASE WHEN ?3 THEN ?2 ELSE last_error END WHERE canonical_path=?1", params![f.path, f.error, f.file_error]).map_err(db_error)?;
    }
    let id: String = tx
        .query_row(
            "SELECT id FROM tracks WHERE canonical_path=?1",
            [f.path],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    seen(&tx, source, &id, scan)?;
    tx.commit().map_err(db_error)
}
/// Called inside the job's final transaction only after every root completed.
/// A successful traversal is authoritative for all memberships of paths unseen in that root.
/// This avoids stale overlapping memberships masking a deletion on a single-folder rescan.
pub(super) fn reconcile(c: &Connection, source: i64, scan: &str) -> Result<u64> {
    c.execute("UPDATE source_tracks SET present=0 WHERE track_id IN (SELECT s.track_id FROM source_tracks s WHERE s.source_id=?1 AND s.seen_scan<>?2 AND NOT EXISTS(SELECT 1 FROM source_tracks current WHERE current.track_id=s.track_id AND current.seen_scan=?2))", params![source,scan]).map_err(db_error)?;
    let missing = c.execute("UPDATE tracks SET missing=1,updated_at=?1 WHERE missing=0 AND NOT EXISTS(SELECT 1 FROM source_tracks s WHERE s.track_id=tracks.id AND s.present=1)", [now()]).map_err(db_error)?;
    Ok(missing as u64)
}
pub(super) fn folder_outcome(
    c: &Connection,
    source: i64,
    state: &str,
    error: Option<&str>,
) -> Result<()> {
    c.execute(
        "UPDATE library_folders SET last_scan_at=?2,last_error=?3,scan_status=?4 WHERE id=?1",
        params![source, now(), error, state],
    )
    .map_err(db_error)?;
    Ok(())
}
pub(super) const COLUMNS: &str = "id,canonical_path,file_name,title,artist,album,album_artist,genre,track_number,disc_number,year,format,codec,sample_rate,channels,bits_per_sample,duration_ms,bitrate,file_size,mtime_ns,(SELECT content_hash FROM artworks WHERE id=tracks.artwork_id),missing,last_error,added_at,updated_at,track_total,disc_total,bitrate_source,metadata_version,metadata_status,metadata_indexed_at,metadata_error,artwork_id,artwork_version,artwork_status,artwork_error";
pub(super) fn track(r: &Row<'_>) -> rusqlite::Result<LibraryTrack> {
    Ok(LibraryTrack {
        id: r.get(0)?,
        path: r.get(1)?,
        file_name: r.get(2)?,
        title: r.get(3)?,
        artist: r.get(4)?,
        album: r.get(5)?,
        album_artist: r.get(6)?,
        genre: r.get(7)?,
        track_number: r.get(8)?,
        disc_number: r.get(9)?,
        year: r.get(10)?,
        format: r.get(11)?,
        codec: r.get(12)?,
        sample_rate: r.get(13)?,
        channels: r.get(14)?,
        bits_per_sample: r.get(15)?,
        duration_ms: r.get(16)?,
        bitrate: r.get(17)?,
        file_size: r.get(18)?,
        mtime_ns: r.get(19)?,
        cover_hash: r.get(20)?,
        missing: r.get(21)?,
        last_error: r.get(22)?,
        added_at: r.get(23)?,
        updated_at: r.get(24)?,
        track_total: r.get(25)?,
        disc_total: r.get(26)?,
        bitrate_source: r.get(27)?,
        metadata_version: r.get(28)?,
        metadata_status: r.get(29)?,
        metadata_indexed_at: r.get(30)?,
        metadata_error: r.get(31)?,
        artwork_id: r.get(32)?,
        artwork_version: r.get(33)?,
        artwork_status: r.get(34)?,
        artwork_error: r.get(35)?,
    })
}
pub(super) fn query(c: &mut Connection, q: LibraryQuery) -> Result<LibraryPage> {
    // A read transaction makes count and rows one snapshot during an active scan.
    let tx = c.transaction().map_err(db_error)?;
    let search = q.search.to_lowercase();
    let album = q.album.map(|s| s.to_lowercase());
    let artist = q.artist.map(|s| s.to_lowercase());
    let album_artist = q.album_artist.map(|s| s.to_lowercase());
    let predicate="WHERE (?1='' OR instr(search_text,?1)>0) AND (?2 IS NULL OR album_key=?2) AND (?3 IS NULL OR artist_key=?3) AND (?4 IS NULL OR album_artist_key=?4)";
    let total = tx
        .query_row(
            &format!("SELECT count(*) FROM tracks {predicate}"),
            params![search, album, artist, album_artist],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    let order = if q.recent {
        "added_at DESC,id"
    } else {
        "album_key,album_artist_key,disc_number,track_number,coalesce(title,file_name) COLLATE NOCASE,id"
    };
    let sql =
        format!("SELECT {COLUMNS} FROM tracks {predicate} ORDER BY {order} LIMIT ?5 OFFSET ?6");
    let tracks = {
        let mut s = tx.prepare(&sql).map_err(db_error)?;
        let rows = s
            .query_map(
                params![
                    search,
                    album,
                    artist,
                    album_artist,
                    q.limit.clamp(1, 200),
                    q.offset
                ],
                track,
            )
            .map_err(db_error)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(db_error)?
    };
    tx.commit().map_err(db_error)?;
    Ok(LibraryPage { tracks, total })
}
pub(super) fn groups(c: &Connection, albums: bool, search: &str) -> Result<Vec<LibraryGroup>> {
    // Only these two static statements may select the grouping; no user SQL interpolation.
    let sql = if albums {
        "SELECT album_key,coalesce(album,''),album_artist_key,coalesce(album_artist,artist,''),count(*),min((SELECT content_hash FROM artworks WHERE id=tracks.artwork_id)) FROM tracks WHERE missing=0 AND last_error IS NULL AND (?1='' OR instr(search_text,?1)>0) GROUP BY album_key,album_artist_key ORDER BY album_key,album_artist_key LIMIT 200"
    } else {
        "SELECT artist_key,coalesce(artist,''),'', '',count(*),min((SELECT content_hash FROM artworks WHERE id=tracks.artwork_id)) FROM tracks WHERE missing=0 AND last_error IS NULL AND (?1='' OR instr(search_text,?1)>0) GROUP BY artist_key ORDER BY artist_key LIMIT 200"
    };
    let mut s = c.prepare(sql).map_err(db_error)?;
    let rows = s
        .query_map([search.to_lowercase()], |r| {
            Ok(LibraryGroup {
                key: r.get(0)?,
                name: r.get(1)?,
                artist_key: r.get(2)?,
                artist: r.get(3)?,
                count: r.get(4)?,
                cover_hash: r.get(5)?,
            })
        })
        .map_err(db_error)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_error)
}
pub(super) fn paths(c: &Connection, ids: &[String]) -> Result<Vec<String>> {
    if ids.is_empty() || ids.len() > 500 {
        return Err(crate::models::media::DecodeError::new(
            "library_selection",
            "Choose between 1 and 500 tracks.",
        ));
    }
    let mut s = c
        .prepare(
            "SELECT canonical_path FROM tracks WHERE id=?1 AND missing=0 AND last_error IS NULL",
        )
        .map_err(db_error)?;
    ids.iter().map(|id| s.query_row([id],|r|r.get(0)).optional().map_err(db_error)?.ok_or_else(|| crate::models::media::DecodeError::new("library_unavailable", "A selected track is missing, damaged, or no longer indexed. Rescan its folder."))).collect()
}
