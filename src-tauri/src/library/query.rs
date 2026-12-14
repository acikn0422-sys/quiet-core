//! SQLite-only read model. No source/cache filesystem access, probing, repair or audio calls.
use super::{db, db_error, LibraryService, Result};
use crate::models::{library_query::*, media::DecodeError};
use rusqlite::{params, Connection, OptionalExtension, Row};

// Use ASCII case folding and trim only ASCII surrounding whitespace. Raw tags stay untouched.
// Hex component encoding is unambiguous even for separators, NULLs and arbitrary Unicode tags.
pub(super) const BASE: &str = "WITH normalized AS (
 SELECT t.canonical_path,t.file_size,t.mtime_ns,t.id,t.title,t.artist,t.album,t.album_artist,t.file_name,t.duration_ms,t.disc_number,t.track_number,t.availability,t.missing,t.added_at, a.id AS image_id,a.thumbnail_version,a.thumbnail_status,
 nullif(trim(t.title,char(9)||char(10)||char(13)||' '),'') AS nt,
 nullif(trim(t.artist,char(9)||char(10)||char(13)||' '),'') AS nr,
 nullif(trim(t.album,char(9)||char(10)||char(13)||' '),'') AS na,
 nullif(trim(t.album_artist,char(9)||char(10)||char(13)||' '),'') AS naa
 FROM tracks t LEFT JOIN artworks a ON a.id=t.artwork_id
), base AS (
 SELECT *, coalesce(nt,file_name) AS display_title,
 coalesce(nr,'Unknown Artist') AS display_artist,
 coalesce(na,'Unknown Album') AS display_album,
 coalesce(naa,nr,'Unknown Artist') AS display_album_artist,
 CASE WHEN nr IS NULL THEN 'r1:u' ELSE 'r1:t:'||hex(lower(nr)) END AS read_artist_key,
 CASE WHEN na IS NULL THEN 'a1:u:'||hex(id)
 ELSE 'a1:t:'||hex(lower(na))||':'||CASE WHEN coalesce(naa,nr) IS NULL THEN 'u' ELSE 't:'||hex(lower(coalesce(naa,nr))) END END AS read_album_key
 FROM normalized
)";
pub(super) const SUMMARY: &str = "id,display_title,display_artist,display_album,display_album_artist,read_album_key,read_artist_key,duration_ms,disc_number,track_number,image_id,thumbnail_version,thumbnail_status,availability,added_at";

fn invalid(message: &str) -> DecodeError {
    DecodeError::new("library_query", message)
}
pub(super) fn pagination(limit: i64, offset: i64) -> Result<()> {
    if !(1..=200).contains(&limit) || !(0..=9_007_199_254_740_991).contains(&offset) {
        return Err(invalid(
            "limit must be 1..200; offset must be a nonnegative safe integer.",
        ));
    }
    Ok(())
}
pub(super) fn key(value: &str, prefix: &str) -> Result<()> {
    if !value.starts_with(prefix) || value.len() > 65536 || value.contains('\0') {
        return Err(invalid("Invalid or unsupported group key."));
    }
    Ok(())
}
pub(super) fn pattern(search: &str) -> Result<String> {
    if search.chars().count() > 512 || search.contains('\0') {
        return Err(invalid(
            "Search must contain at most 512 characters and no NUL.",
        ));
    }
    let text = search.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        "%{}%",
        text.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    ))
}
pub(super) fn availability(filter: AvailabilityFilter) -> &'static str {
    match filter {
        AvailabilityFilter::Available => "availability='available'",
        AvailabilityFilter::Present => "missing=0",
        AvailabilityFilter::Missing => "missing=1",
        AvailabilityFilter::Error => "availability='error'",
        AvailabilityFilter::All => "1=1",
    }
}
fn direction(d: SortDirection) -> &'static str {
    match d {
        SortDirection::Asc => "ASC",
        SortDirection::Desc => "DESC",
    }
}
pub(super) fn order(q: &TrackQuery) -> String {
    let field = match q.sort {
        TrackSort::Title => "display_title COLLATE NOCASE",
        TrackSort::Artist => "display_artist COLLATE NOCASE",
        TrackSort::Album => "display_album COLLATE NOCASE",
        TrackSort::Duration => "duration_ms",
        TrackSort::DateAdded => "added_at",
        TrackSort::AlbumOrder => {
            return "disc_number IS NULL,disc_number,track_number IS NULL,track_number,id".into()
        }
    };
    // NULL duration always last. Every order ends in a stable ID tie-break.
    format!(
        "{}{} {},id {}",
        if matches!(q.sort, TrackSort::Duration) {
            "duration_ms IS NULL,"
        } else {
            ""
        },
        field,
        direction(q.direction),
        direction(q.direction)
    )
}
fn revision(c: &Connection) -> Result<u64> {
    c.query_row("SELECT revision FROM library_state WHERE id=1", [], |r| {
        r.get(0)
    })
    .map_err(db_error)
}
fn artwork(
    r: &Row<'_>,
    start: usize,
    track_id: String,
) -> rusqlite::Result<Option<ArtworkReference>> {
    r.get::<_, Option<String>>(start)?
        .map(|id| {
            Ok::<_, rusqlite::Error>(ArtworkReference {
                id,
                track_id,
                thumbnail_version: r.get(start + 1)?,
                thumbnail_status: r.get(start + 2)?,
            })
        })
        .transpose()
}
pub(super) fn summary(r: &Row<'_>) -> rusqlite::Result<TrackSummary> {
    let id: String = r.get(0)?;
    let state: String = r.get(13)?;
    Ok(TrackSummary {
        artwork: artwork(r, 10, id.clone())?,
        id,
        title: r.get(1)?,
        artist: r.get(2)?,
        album: r.get(3)?,
        album_artist: r.get(4)?,
        album_key: r.get(5)?,
        artist_key: r.get(6)?,
        duration_ms: r.get(7)?,
        disc_number: r.get(8)?,
        track_number: r.get(9)?,
        available: state == "available",
        availability: state,
        date_added: r.get(14)?,
    })
}
fn page<T>(c: &Connection, items: Vec<T>, total: u64, limit: i64, offset: i64) -> Result<Page<T>> {
    Ok(Page {
        api_version: API_VERSION,
        library_revision: revision(c)?,
        items,
        total,
        limit,
        offset,
    })
}

impl LibraryService {
    /// One active read per service; callers fail fast when busy rather than queue unlimited work.
    /// Each independent READ_ONLY connection runs one short deferred snapshot transaction.
    pub(super) fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let _guard = self.query_gate.try_lock().map_err(|_| {
            DecodeError::new(
                "library_query_busy",
                "Another library query is running; retry shortly.",
            )
        })?;
        let mut c = db::connect_read_only(&self.db_path)?;
        let tx = c.transaction().map_err(db_error)?;
        let out = f(&tx)?;
        tx.commit().map_err(db_error)?;
        Ok(out)
    }
    pub fn query_tracks(&self, q: TrackQuery) -> Result<Page<TrackSummary>> {
        pagination(q.limit, q.offset)?;
        let search = pattern(&q.search)?;
        if let Some(k) = &q.album_key {
            key(k, "a1:")?;
        }
        if let Some(k) = &q.artist_key {
            key(k, "r1:")?;
        }
        self.read(|c| {
            let predicate = format!("{} AND (?1='' OR title LIKE ?1 ESCAPE '\\' OR artist LIKE ?1 ESCAPE '\\' OR album LIKE ?1 ESCAPE '\\' OR album_artist LIKE ?1 ESCAPE '\\') AND (?2 IS NULL OR read_album_key=?2) AND (?3 IS NULL OR read_artist_key=?3)",availability(q.availability));
            let total = c.query_row(&format!("{BASE} SELECT count(*) FROM base WHERE {predicate}"),params![search,q.album_key,q.artist_key],|r|r.get(0)).map_err(db_error)?;
            let mut s = c.prepare(&format!("{BASE} SELECT {SUMMARY} FROM base WHERE {predicate} ORDER BY {} LIMIT ?4 OFFSET ?5",order(&q))).map_err(db_error)?;
            let items = s.query_map(params![search,q.album_key,q.artist_key,q.limit,q.offset],summary).map_err(db_error)?.collect::<rusqlite::Result<Vec<_>>>().map_err(db_error)?;
            page(c,items,total,q.limit,q.offset)
        })
    }
    pub fn track_detail(&self, id: &str) -> Result<TrackDetail> {
        if id.is_empty() || id.len() > 256 || id.contains('\0') {
            return Err(invalid("Invalid track ID."));
        }
        self.read(|c| {
            let summary = c
                .query_row(
                    &format!("{BASE} SELECT {SUMMARY} FROM base WHERE id=?1"),
                    [id],
                    summary,
                )
                .optional()
                .map_err(db_error)?
                .ok_or_else(|| {
                    DecodeError::new("library_not_found", "Track is no longer indexed.")
                })?;
            let raw = c
                .query_row(
                    &format!("SELECT {} FROM tracks WHERE id=?1", db::COLUMNS),
                    [id],
                    db::track,
                )
                .map_err(db_error)?;
            Ok(TrackDetail {
                api_version: API_VERSION,
                library_revision: revision(c)?,
                summary,
                raw,
            })
        })
    }
    pub fn query_album_tracks(
        &self,
        album_key: String,
        mut q: TrackQuery,
    ) -> Result<Page<TrackSummary>> {
        key(&album_key, "a1:")?;
        q.album_key = Some(album_key);
        q.sort = TrackSort::AlbumOrder;
        self.query_tracks(q)
    }
    pub fn query_artist_tracks(
        &self,
        artist_key: String,
        mut q: TrackQuery,
    ) -> Result<Page<TrackSummary>> {
        key(&artist_key, "r1:")?;
        q.artist_key = Some(artist_key);
        self.query_tracks(q)
    }
    pub fn recently_added(&self, mut q: TrackQuery) -> Result<Page<TrackSummary>> {
        q.sort = TrackSort::DateAdded;
        q.direction = SortDirection::Desc;
        self.query_tracks(q)
    }
    pub fn query_albums(&self, q: GroupQuery) -> Result<Page<AlbumSummary>> {
        self.albums_for_artist(q, None)
    }
    pub fn query_artist_albums(
        &self,
        artist_key: String,
        q: GroupQuery,
    ) -> Result<Page<AlbumSummary>> {
        key(&artist_key, "r1:")?;
        self.albums_for_artist(q, Some(artist_key))
    }
    fn albums_for_artist(
        &self,
        q: GroupQuery,
        artist_key: Option<String>,
    ) -> Result<Page<AlbumSummary>> {
        pagination(q.limit, q.offset)?;
        self.read(|c| {
            let sql = format!("{BASE}, eligible AS (SELECT * FROM base WHERE {} AND (?3 IS NULL OR read_artist_key=?3)), ranked AS (
              SELECT *,row_number() OVER(PARTITION BY read_album_key ORDER BY image_id IS NULL,CASE WHEN disc_number=1 AND track_number=1 THEN 0 ELSE 1 END,disc_number IS NULL,disc_number,track_number IS NULL,track_number,id) AS cover_rank FROM eligible
            ), grouped AS (SELECT read_album_key AS key,min(display_album) AS name,min(display_album_artist) AS artist,count(*) AS track_count,coalesce(sum(duration_ms),0) AS duration,sum(duration_ms IS NULL) AS unknown_duration FROM eligible GROUP BY read_album_key)",availability(q.availability));
            let total=c.query_row(&format!("{sql} SELECT count(*) FROM grouped"),params![q.limit,q.offset,artist_key],|r|r.get(0)).map_err(db_error)?;
            let field=match q.sort {GroupSort::Name=>"g.name COLLATE NOCASE",GroupSort::TrackCount=>"g.track_count",GroupSort::Duration=>"g.duration"};
            let mut s=c.prepare(&format!("{sql} SELECT g.key,g.name,g.artist,g.track_count,g.duration,g.unknown_duration,r.id,r.image_id,r.thumbnail_version,r.thumbnail_status FROM grouped g JOIN ranked r ON r.read_album_key=g.key AND r.cover_rank=1 ORDER BY {field} {},g.key {} LIMIT ?1 OFFSET ?2",direction(q.direction),direction(q.direction))).map_err(db_error)?;
            let items=s.query_map(params![q.limit,q.offset,artist_key],|r|Ok(AlbumSummary {key:r.get(0)?,name:r.get(1)?,album_artist:r.get(2)?,track_count:r.get(3)?,duration_ms:r.get(4)?,unknown_duration_count:r.get(5)?,artwork:artwork(r,7,r.get(6)?)?})).map_err(db_error)?.collect::<rusqlite::Result<Vec<_>>>().map_err(db_error)?;
            page(c,items,total,q.limit,q.offset)
        })
    }
    pub fn query_artists(&self, q: GroupQuery) -> Result<Page<ArtistSummary>> {
        pagination(q.limit, q.offset)?;
        self.read(|c| {
            let sql=format!("{BASE}, grouped AS (SELECT read_artist_key AS key,min(display_artist) AS name,count(*) AS track_count,count(DISTINCT read_album_key) AS album_count,coalesce(sum(duration_ms),0) AS duration,sum(duration_ms IS NULL) AS unknown_duration FROM base WHERE {} GROUP BY read_artist_key)",availability(q.availability));
            let total=c.query_row(&format!("{sql} SELECT count(*) FROM grouped"),[],|r|r.get(0)).map_err(db_error)?;
            let field=match q.sort {GroupSort::Name=>"name COLLATE NOCASE",GroupSort::TrackCount=>"track_count",GroupSort::Duration=>"duration"};
            let mut s=c.prepare(&format!("{sql} SELECT key,name,track_count,album_count,duration,unknown_duration FROM grouped ORDER BY {field} {},key {} LIMIT ?1 OFFSET ?2",direction(q.direction),direction(q.direction))).map_err(db_error)?;
            let items=s.query_map(params![q.limit,q.offset],|r|Ok(ArtistSummary {key:r.get(0)?,name:r.get(1)?,track_count:r.get(2)?,album_count:r.get(3)?,duration_ms:r.get(4)?,unknown_duration_count:r.get(5)?})).map_err(db_error)?.collect::<rusqlite::Result<Vec<_>>>().map_err(db_error)?;
            page(c,items,total,q.limit,q.offset)
        })
    }
    pub fn library_stats(&self) -> Result<LibraryStats> {
        self.read(|c| {
            c.query_row(&format!("{BASE} SELECT count(*),coalesce(sum(availability='available'),0),coalesce(sum(availability='missing'),0),coalesce(sum(availability='error'),0),count(DISTINCT read_album_key),count(DISTINCT read_artist_key),count(DISTINCT image_id),count(DISTINCT CASE WHEN availability='available' THEN read_album_key END),count(DISTINCT CASE WHEN availability='available' THEN read_artist_key END),count(DISTINCT CASE WHEN availability='available' THEN image_id END),(SELECT count(*) FROM artworks),(SELECT count(*) FROM artworks WHERE thumbnail_status='ready'),coalesce(sum(duration_ms),0),coalesce(sum(duration_ms IS NULL),0),(SELECT revision FROM library_state WHERE id=1) FROM base"),[],|r|Ok(LibraryStats {api_version:API_VERSION,tracks:r.get(0)?,available:r.get(1)?,missing:r.get(2)?,errors:r.get(3)?,albums:r.get(4)?,artists:r.get(5)?,referenced_artworks:r.get(6)?,available_albums:r.get(7)?,available_artists:r.get(8)?,available_artworks:r.get(9)?,artwork_records:r.get(10)?,ready_artwork_records:r.get(11)?,duration_ms:r.get(12)?,unknown_duration_count:r.get(13)?,library_revision:r.get(14)?})).map_err(db_error)
        })
    }
    pub fn library_revision(&self) -> Result<u64> {
        self.read(revision)
    }
}

#[cfg(test)]
mod tests;
