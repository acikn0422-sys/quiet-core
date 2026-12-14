//! G6: DB resolution and source preflight on the blocking library worker, never CPAL.
use super::{db, db_error, query, LibraryService, Result};
use crate::models::{library_playback::*, library_query::TrackSummary, media::DecodeError};
use rusqlite::{params, OptionalExtension};
use std::{collections::HashSet, path::Path};
fn invalid(message: &str) -> DecodeError {
    DecodeError::new("library_selection", message)
}
fn target(row: &rusqlite::Row<'_>) -> rusqlite::Result<LibraryQueueTrack> {
    Ok(LibraryQueueTrack {
        summary: query::summary(row)?,
        path: row.get(15)?,
        file_size: row.get(16)?,
        mtime_ns: row.get(17)?,
    })
}
impl LibraryService {
    pub fn resolve_selection(&self, selection: LibrarySelection) -> Result<Vec<LibraryQueueTrack>> {
        self.read(|c| {
            let columns = format!("{},canonical_path,file_size,mtime_ns",query::SUMMARY);
            let items = match selection {
                LibrarySelection::Query { query: q } => {
                    query::pagination(q.limit, q.offset)?;
                    // Pagination is deliberately ignored: the queue represents the entire context.
                    if let Some(k)=&q.album_key { query::key(k,"a1:")?; }
                    if let Some(k)=&q.artist_key { query::key(k,"r1:")?; }
                    let search=query::pattern(&q.search)?;
                    let sql=format!("{} SELECT {columns} FROM base WHERE {} AND (?1='' OR title LIKE ?1 ESCAPE '\\' OR artist LIKE ?1 ESCAPE '\\' OR album LIKE ?1 ESCAPE '\\' OR album_artist LIKE ?1 ESCAPE '\\') AND (?2 IS NULL OR read_album_key=?2) AND (?3 IS NULL OR read_artist_key=?3) ORDER BY {} LIMIT ?4",query::BASE,query::availability(q.availability),query::order(&q));
                    let mut s=c.prepare(&sql).map_err(db_error)?;
                    let rows=s.query_map(params![search,q.album_key,q.artist_key,MAX_LIBRARY_BATCH as i64+1],target).map_err(db_error)?;
                    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_error)?
                },
                LibrarySelection::Tracks { track_ids } => {
                    if track_ids.is_empty() || track_ids.len()>MAX_LIBRARY_BATCH { return Err(invalid("Choose 1–5000 tracks. Narrow the search for a larger library.")); }
                    let mut seen=HashSet::new();
                    let mut s=c.prepare(&format!("{} SELECT {columns} FROM base WHERE id=?1",query::BASE)).map_err(db_error)?;
                    let mut items=Vec::new();
                    for id in track_ids {
                        if id.is_empty() || id.len()>256 || id.contains('\0') || !seen.insert(id.clone()) { return Err(invalid("Invalid or repeated Track ID.")); }
                        items.push(s.query_row([id],target).optional().map_err(db_error)?.ok_or_else(|| invalid("Track is no longer indexed. Refresh the library."))?);
                    }
                    items
                }
            };
            if items.is_empty() || items.len()>MAX_LIBRARY_BATCH { return Err(invalid("Choose 1–5000 tracks. Narrow the search for a larger library.")); }
            if items.iter().any(|t| !t.summary.available) { return Err(DecodeError::new("library_unavailable","This selection includes unavailable tracks. Reconnect and rescan its source, or filter to Available.")); }
            Ok(items)
        })
    }
    pub fn queue_track_for_path(&self, path: &str) -> Result<Option<TrackSummary>> {
        self.read(|c| {
            c.query_row(
                &format!(
                    "{} SELECT {} FROM base WHERE canonical_path=?1",
                    query::BASE,
                    query::SUMMARY
                ),
                [path],
                query::summary,
            )
            .optional()
            .map_err(db_error)
        })
    }
}
/// Stat/open the whole batch before submitting one atomic queue action. No decoding here.
/// Check cancellation between files; OS-blocked reads themselves cannot be cancelled.
pub fn preflight(items: &[LibraryQueueTrack], check: impl Fn() -> Result<()>) -> Result<()> {
    for item in items {
        check()?;
        let path = Path::new(&item.path);
        let (canonical, _file) = crate::audio::local_file::open_regular_file(path)?;
        if canonical != path || db::fingerprint(path)? != (item.file_size, item.mtime_ns) {
            return Err(DecodeError::new("library_changed","An audio file has changed since indexing. Rescan its source and retry; the previous queue was retained."));
        }
    }
    check()
}
