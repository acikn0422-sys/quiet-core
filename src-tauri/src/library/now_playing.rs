//! Read-only presentation cache shared by window snapshots. Call only on an ordinary worker.
//! Reuses the Task 011 query gate/READ_ONLY transactions; never probes media or repairs artwork.
use super::LibraryService;
use crate::models::{library_query::ArtworkReference, queue::QueueStatus};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    /// Changes only when presentation/identity changes, independently of playback position.
    pub revision: u64,
    pub entry_id: Option<String>,
    pub session_id: Option<String>,
    /// The persisted Library Track ID, never synthesized from a filename or queue position.
    pub track_id: Option<String>,
    pub library_revision: Option<u64>,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub artwork: Option<ArtworkReference>,
    pub metadata_status: String,
}

#[derive(Default)]
pub struct Presentation {
    // Only the current path is cached; no second library or playback owner.
    cached: Option<(String, NowPlaying)>,
    last: Option<NowPlaying>,
}
fn tag(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}
fn filename_title(name: &str) -> String {
    std::path::Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Untitled track")
        .to_owned()
}
impl Presentation {
    pub fn read(&mut self, queue: &QueueStatus, library: Option<&LibraryService>) -> NowPlaying {
        let entry = queue
            .entries
            .iter()
            .find(|e| Some(&e.id) == queue.current_entry.as_ref());
        let mut next = NowPlaying {
            revision: 0,
            entry_id: entry.map(|e| e.id.clone()),
            session_id: queue.player.session_id.clone(),
            track_id: entry.and_then(|e| e.library.as_ref().map(|t| t.id.clone())),
            library_revision: None,
            title: entry.map_or_else(
                || "Choose something to play".into(),
                |e| filename_title(&e.path),
            ),
            artist: "Unknown Artist".into(),
            album: None,
            artwork: None,
            metadata_status: if entry.is_some() {
                "unavailable"
            } else {
                "idle"
            }
            .into(),
        };
        if let Some(entry) = entry {
            // Invalidate before querying. A query failure for B can never reuse A's metadata/art.
            if self
                .cached
                .as_ref()
                .is_some_and(|(path, _)| path != &entry.path)
            {
                self.cached = None;
            }
            if let Some(library) = library {
                // Cheap invalidation on the existing 250ms presentation tick. Full lookup runs
                // only for a new path/revision. Query-busy/failure is retried by the next tick.
                if let Ok(revision) = library.library_revision() {
                    let current = self
                        .cached
                        .as_ref()
                        .is_some_and(|(_, v)| v.library_revision == Some(revision));
                    if !current {
                        let resolved =
                            library
                                .queue_track_for_path(&entry.path)
                                .and_then(|summary| {
                                    summary.map(|t| library.track_detail(&t.id)).transpose()
                                });
                        if let Ok(detail) = resolved {
                            let mut value = next.clone();
                            value.library_revision = Some(revision);
                            value.track_id = None;
                            value.metadata_status = "external".into();
                            if let Some(detail) = detail.filter(|d| d.raw.path == entry.path) {
                                value.library_revision = Some(detail.library_revision);
                                value.track_id = Some(detail.summary.id);
                                value.title = tag(detail.raw.title.as_deref())
                                    .unwrap_or_else(|| filename_title(&detail.raw.file_name));
                                value.artist = tag(detail.raw.artist.as_deref())
                                    .unwrap_or_else(|| "Unknown Artist".into());
                                value.album = tag(detail.raw.album.as_deref());
                                value.artwork = detail
                                    .summary
                                    .artwork
                                    .filter(|a| a.thumbnail_status == "ready");
                                value.metadata_status = "library".into();
                            }
                            self.cached = Some((entry.path.clone(), value));
                        }
                    }
                }
            }
            if let Some((_, cached)) = &self.cached {
                let entry_id = next.entry_id;
                let session_id = next.session_id;
                next = cached.clone();
                next.entry_id = entry_id;
                next.session_id = session_id;
            }
        } else {
            self.cached = None;
        }
        if let Some(last) = &self.last {
            next.revision = last.revision;
            if &next != last {
                next.revision += 1;
            }
        } else {
            next.revision = 1;
        }
        self.last = Some(next.clone());
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        playback::PlaybackStatus,
        queue::{QueueEntry, RepeatMode},
    };
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture {
        root: std::path::PathBuf,
        library: LibraryService,
    }
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "qc-now-playing-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let library = LibraryService::open(&root).unwrap();
            let c = super::super::db::connect(&library.db_path).unwrap();
            // Deliberately nonexistent media: display must only read the persisted index.
            c.execute("INSERT INTO tracks(id,canonical_path,file_name,file_size,mtime_ns,added_at,updated_at,title,artist,album) VALUES('stable-A','/offline/A.flac','file.A.flac',1,1,1,1,'  曲名 🎵  ','歌手','  アルバム  '),('stable-B','/offline/B.flac','無標籤.B.flac',1,1,1,1,NULL,'  ',NULL)", []).unwrap();
            Self { root, library }
        }
        fn c(&self) -> rusqlite::Connection {
            super::super::db::connect(&self.library.db_path).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
    fn queue(path: &str, entry: &str, session: &str) -> QueueStatus {
        QueueStatus {
            entries: vec![QueueEntry {
                id: entry.into(),
                path: path.into(),
                display_name: path.rsplit('/').next().unwrap().into(),
                library: None,
            }],
            playback_order: vec![entry.into()],
            current_entry: Some(entry.into()),
            history: vec![],
            history_cursor: None,
            shuffle: false,
            repeat: RepeatMode::Off,
            revision: 1,
            player: PlaybackStatus {
                session_id: Some(session.into()),
                ..Default::default()
            },
            warnings: vec![],
            last_error: None,
            automatic_revision: 0,
        }
    }
    #[test]
    fn persisted_tags_stable_id_and_restart_without_source_io() {
        let f = Fixture::new();
        let q = queue("/offline/A.flac", "eA", "sA");
        let mut p = Presentation::default();
        let first = p.read(&q, Some(&f.library));
        assert_eq!(first.track_id.as_deref(), Some("stable-A"));
        assert_eq!(first.title, "曲名 🎵");
        assert_eq!(first.artist, "歌手");
        assert_eq!(first.album.as_deref(), Some("アルバム"));
        assert_eq!(first, p.read(&q, Some(&f.library))); // Position ticks do not churn artwork identity.
        let restarted = LibraryService::open(&f.root).unwrap();
        let value = Presentation::default().read(&q, Some(&restarted));
        assert_eq!(first, value);
        assert_eq!(
            f.c()
                .query_row("SELECT title FROM tracks WHERE id='stable-A'", [], |r| {
                    r.get::<_, String>(0)
                })
                .unwrap(),
            "  曲名 🎵  "
        );
    }
    #[test]
    fn same_entry_metadata_refresh_is_revisioned_and_read_only() {
        let f = Fixture::new();
        let q = queue("/offline/A.flac", "eA", "sA");
        let mut p = Presentation::default();
        let first = p.read(&q, Some(&f.library));
        f.c()
            .execute(
                "UPDATE tracks SET title='New title',album=NULL WHERE id='stable-A'",
                [],
            )
            .unwrap();
        let revision = f.library.library_revision().unwrap();
        let next = p.read(&q, Some(&f.library));
        assert!(next.revision > first.revision);
        assert_eq!(next.library_revision, Some(revision));
        assert_eq!(next.title, "New title");
        assert_eq!(next.album, None);
        assert_eq!(next.track_id, first.track_id);
        assert_eq!(f.library.library_revision().unwrap(), revision);
    }
    #[test]
    fn untagged_external_unavailable_and_idle_have_safe_fallbacks() {
        let f = Fixture::new();
        let mut p = Presentation::default();
        let b = p.read(&queue("/offline/B.flac", "eB", "sB"), Some(&f.library));
        assert_eq!(b.title, "無標籤.B");
        assert_eq!(b.artist, "Unknown Artist");
        assert_eq!(b.album, None);
        assert_eq!(b.artwork, None);
        let external = p.read(
            &queue("/not-indexed/demo.track.wav", "eX", "sX"),
            Some(&f.library),
        );
        assert_eq!(external.title, "demo.track");
        assert_eq!(external.metadata_status, "external");
        assert_eq!(external.track_id, None);
        let mut unavailable_queue = queue("/offline/A.flac", "eA", "sA");
        // Library queue display_name may already be a tag (coordinator LibraryBatch).
        unavailable_queue.entries[0].display_name = "A tagged.title".into();
        let unavailable = p.read(&unavailable_queue, None);
        assert_eq!(unavailable.title, "A");
        assert_eq!(unavailable.metadata_status, "unavailable");
        assert_eq!(unavailable.artwork, None);
        let mut q = queue("/offline/A.flac", "eA", "sA");
        q.current_entry = None;
        assert_eq!(p.read(&q, Some(&f.library)).metadata_status, "idle");
    }
    #[test]
    fn query_busy_never_leaks_previous_track_and_retries_current() {
        let f = Fixture::new();
        let mut p = Presentation::default();
        let a = p.read(&queue("/offline/A.flac", "eA", "sA"), Some(&f.library));
        let guard = f.library.query_gate.lock().unwrap();
        assert_eq!(
            p.read(&queue("/offline/A.flac", "eA2", "sA2"), Some(&f.library))
                .title,
            a.title
        );
        let b = p.read(&queue("/offline/B.flac", "eB", "sB"), Some(&f.library));
        assert_eq!(b.title, "B");
        assert_eq!(b.artist, "Unknown Artist");
        assert_eq!(b.artwork, None);
        drop(guard);
        let next = p.read(&queue("/offline/B.flac", "eB", "sB"), Some(&f.library));
        assert_eq!(next.track_id.as_deref(), Some("stable-B"));
        assert_eq!(next.title, "無標籤.B");
        assert!(next.revision > b.revision);
    }
    #[test]
    fn artwork_reference_refresh_and_rapid_a_b_a_preserve_identity() {
        let f = Fixture::new();
        let hash = "a".repeat(64);
        f.c().execute("INSERT INTO artworks(id,content_hash,source_mime,width,height,thumbnail_path,thumbnail_version,thumbnail_status,created_at) VALUES(?1,?1,'image/png',8,8,'v1/test.webp',1,'ready',1)", [&hash]).unwrap();
        f.c()
            .execute(
                "UPDATE tracks SET artwork_id=?1 WHERE id='stable-A'",
                [&hash],
            )
            .unwrap();
        let mut p = Presentation::default();
        for i in 0..50 {
            let a = p.read(
                &queue("/offline/A.flac", "eA", &format!("s{i}")),
                Some(&f.library),
            );
            assert_eq!(a.artwork.unwrap().id, hash);
            assert_eq!(a.track_id.as_deref(), Some("stable-A"));
            let b = p.read(&queue("/offline/B.flac", "eB", "sB"), Some(&f.library));
            assert_eq!(b.artwork, None);
        }
        f.c()
            .execute(
                "UPDATE artworks SET thumbnail_status='missing' WHERE id=?1",
                [&hash],
            )
            .unwrap();
        let a = p.read(&queue("/offline/A.flac", "eA", "sA"), Some(&f.library));
        assert_eq!(a.artwork, None);
        assert_eq!(a.track_id.as_deref(), Some("stable-A"));
    }
}
