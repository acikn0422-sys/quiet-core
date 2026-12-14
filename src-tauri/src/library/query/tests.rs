use super::*;
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    path: PathBuf,
    library: LibraryService,
}
impl Fixture {
    fn new(n: usize) -> Self {
        let path = std::env::temp_dir().join(format!(
            "quiet-query-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let library = LibraryService::open(&path).unwrap();
        let mut c = db::connect(&library.db_path).unwrap();
        let tx = c.transaction().unwrap();
        for i in 0..n {
            tx.execute("INSERT INTO tracks(id,canonical_path,file_name,file_size,mtime_ns,added_at,updated_at,title,artist,album,duration_ms,disc_number,track_number) VALUES(?1,?2,?3,100,9999,?4,99999,'Same title',?5,?6,1000,1,?7)",params![format!("{i:06}"),format!("/unmounted/no-media/{i}.flac"),format!("{i}.flac"),i as i64/10,format!("Artist {}",i%20),format!("Album {}",i/10),i as i64%10+1]).unwrap();
        }
        tx.commit().unwrap();
        Self { path, library }
    }
    fn c(&self) -> Connection {
        db::connect(&self.library.db_path).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
fn all() -> TrackQuery {
    TrackQuery {
        availability: AvailabilityFilter::All,
        ..Default::default()
    }
}
fn groups() -> GroupQuery {
    GroupQuery {
        availability: AvailabilityFilter::All,
        ..Default::default()
    }
}

#[test]
fn five_hundred_stable_pages_all_sorts_restart_and_no_media() {
    let f = Fixture::new(500);
    let l = &f.library;
    for sort in [
        TrackSort::Title,
        TrackSort::Artist,
        TrackSort::Album,
        TrackSort::Duration,
        TrackSort::DateAdded,
        TrackSort::AlbumOrder,
    ] {
        for direction in [SortDirection::Asc, SortDirection::Desc] {
            let mut ids = Vec::new();
            for offset in (0..500).step_by(73) {
                let q = TrackQuery {
                    sort,
                    direction,
                    limit: 73,
                    offset,
                    ..all()
                };
                let a = l.query_tracks(q.clone()).unwrap();
                let b = l.query_tracks(q).unwrap();
                assert_eq!(a.total, 500);
                assert_eq!(
                    serde_json::to_value(&a).unwrap(),
                    serde_json::to_value(&b).unwrap()
                );
                ids.extend(a.items.into_iter().map(|x| x.id));
            }
            assert_eq!(ids.len(), 500);
            assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 500);
            if matches!(sort, TrackSort::Title) {
                let expected: Vec<_> = (0..500).map(|i| format!("{i:06}")).collect();
                assert_eq!(
                    ids,
                    if matches!(direction, SortDirection::Asc) {
                        expected
                    } else {
                        expected.into_iter().rev().collect()
                    }
                );
            }
        }
    }
    let first = l.query_tracks(all()).unwrap();
    assert_eq!(first.limit, 100);
    let reopened = LibraryService::open(&f.path).unwrap();
    assert_eq!(
        serde_json::to_value(first).unwrap(),
        serde_json::to_value(reopened.query_tracks(all()).unwrap()).unwrap()
    );
}
#[test]
fn raw_null_fallback_search_escapes_unicode_injection_and_validation() {
    let f = Fixture::new(8);
    let c = f.c();
    c.execute(
        "UPDATE tracks SET title=NULL,artist=NULL,album=NULL,album_artist=NULL WHERE id='000000'",
        [],
    )
    .unwrap();
    for (id, title) in [
        (1, "日本語の歌"),
        (2, "DECO*27"),
        (3, "100%_\\"),
        (4, "100ABx"),
        (5, "' OR 1=1 --"),
    ] {
        c.execute(
            "UPDATE tracks SET title=?1 WHERE id=?2",
            params![title, format!("{id:06}")],
        )
        .unwrap();
    }
    c.execute(
        "UPDATE tracks SET album_artist='CompilationOnly' WHERE id='000007'",
        [],
    )
    .unwrap();
    let d = f.library.track_detail("000000").unwrap();
    assert!(d.raw.title.is_none());
    assert_eq!(d.summary.title, "0.flac");
    assert_eq!(d.summary.artist, "Unknown Artist");
    assert_eq!(d.summary.album, "Unknown Album");
    for term in [
        "日本語",
        "deco*27",
        "%_\\",
        "' OR 1=1 --",
        "CompilationOnly",
    ] {
        let p = f
            .library
            .query_tracks(TrackQuery {
                search: term.into(),
                ..all()
            })
            .unwrap();
        assert_eq!(p.total, 1, "{term}");
    }
    assert_eq!(
        f.library
            .query_tracks(TrackQuery {
                search: "nihongo".into(),
                ..all()
            })
            .unwrap()
            .total,
        0
    );
    for term in ["", "   "] {
        assert_eq!(
            f.library
                .query_tracks(TrackQuery {
                    search: term.into(),
                    ..all()
                })
                .unwrap()
                .total,
            8
        );
    }
    for q in [
        TrackQuery {
            limit: 201,
            ..all()
        },
        TrackQuery { limit: 0, ..all() },
        TrackQuery {
            offset: -1,
            ..all()
        },
        TrackQuery {
            search: "あ".repeat(513),
            ..all()
        },
        TrackQuery {
            search: "\0".into(),
            ..all()
        },
    ] {
        assert_eq!(f.library.query_tracks(q).unwrap_err().code, "library_query");
    }
    assert!(serde_json::from_value::<TrackQuery>(
        serde_json::json!({"sort":"title; DROP TABLE tracks"})
    )
    .is_err());
    assert!(serde_json::from_value::<TrackQuery>(serde_json::json!({"unknown":1})).is_err());
    assert_eq!(
        f.library
            .query_tracks(TrackQuery {
                limit: 200,
                ..all()
            })
            .unwrap()
            .total,
        8
    );
}
#[test]
fn deterministic_album_artist_compilation_unknown_keys_and_cover_order() {
    let f = Fixture::new(12);
    let c = f.c();
    c.execute("UPDATE tracks SET album='Same',artist=CASE WHEN id<'000003' THEN 'A' ELSE 'B' END,album_artist=NULL",[]).unwrap();
    c.execute(
        "UPDATE tracks SET album=NULL,artist=NULL WHERE id IN ('000008','000009')",
        [],
    )
    .unwrap();
    c.execute("UPDATE tracks SET album='Mix',album_artist='Various Artists',artist=CASE WHEN id='000010' THEN 'A feat. Z' ELSE 'B' END WHERE id>='000010'",[]).unwrap();
    c.execute("UPDATE tracks SET artist=' a ' WHERE id='000001'", [])
        .unwrap();
    for (i, id) in [(0, "000000"), (1, "000001"), (2, "000004")] {
        let hash = format!("{i:064x}");
        c.execute(
            "INSERT INTO artworks VALUES(?1,?1,'image/png',1,1,?2,'ready',1,0)",
            params![hash, format!("v1/{hash}.webp")],
        )
        .unwrap();
        c.execute(
            "UPDATE tracks SET artwork_id=?1 WHERE id=?2",
            params![hash, id],
        )
        .unwrap();
    }
    c.execute(
        "UPDATE tracks SET disc_number=1,track_number=1 WHERE id='000001'",
        [],
    )
    .unwrap();
    c.execute(
        "UPDATE tracks SET disc_number=2,track_number=1 WHERE id='000000'",
        [],
    )
    .unwrap();
    let albums = f.library.query_albums(groups()).unwrap();
    assert_eq!(albums.total, 5);
    let a = albums
        .items
        .iter()
        .find(|a| a.name == "Same" && a.track_count == 3)
        .unwrap();
    assert_eq!(a.artwork.as_ref().unwrap().track_id, "000001");
    let b = albums
        .items
        .iter()
        .find(|a| a.name == "Same" && a.track_count == 5)
        .unwrap();
    assert_eq!(b.artwork.as_ref().unwrap().track_id, "000004");
    assert_ne!(a.key, b.key);
    let mix = albums.items.iter().find(|a| a.name == "Mix").unwrap();
    assert_eq!(mix.track_count, 2);
    assert_eq!(mix.album_artist, "Various Artists");
    assert_eq!(
        albums
            .items
            .iter()
            .filter(|a| a.name == "Unknown Album")
            .count(),
        2
    );
    assert_eq!(
        f.library
            .query_album_tracks(a.key.clone(), all())
            .unwrap()
            .items
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        vec!["000001", "000002", "000000"]
    );
    let artists = f.library.query_artists(groups()).unwrap();
    assert_eq!(artists.total, 4);
    let unknown = artists.items.iter().find(|a| a.key == "r1:u").unwrap();
    assert_eq!(unknown.track_count, 2);
    let feat = artists
        .items
        .iter()
        .find(|a| a.name == "A feat. Z")
        .unwrap();
    assert_eq!(
        f.library
            .query_artist_tracks(feat.key.clone(), all())
            .unwrap()
            .total,
        1
    );
    // Encoded keys cannot collide on delimiters; real fallback-like labels are distinct from NULL.
    c.execute(
        "UPDATE tracks SET album='x:y',album_artist='z' WHERE id='000006'",
        [],
    )
    .unwrap();
    c.execute(
        "UPDATE tracks SET album='x',album_artist='y:z' WHERE id='000007'",
        [],
    )
    .unwrap();
    c.execute(
        "UPDATE tracks SET artist='Unknown Artist' WHERE id='000009'",
        [],
    )
    .unwrap();
    assert_ne!(
        f.library.track_detail("000006").unwrap().summary.album_key,
        f.library.track_detail("000007").unwrap().summary.album_key
    );
    assert_ne!(
        f.library.track_detail("000008").unwrap().summary.artist_key,
        f.library.track_detail("000009").unwrap().summary.artist_key
    );
    for albums in [true, false] {
        let mut keys = Vec::new();
        for offset in 0..10 {
            let q = GroupQuery {
                limit: 1,
                offset,
                ..groups()
            };
            let page = if albums {
                f.library
                    .query_albums(q)
                    .unwrap()
                    .items
                    .into_iter()
                    .map(|a| a.key)
                    .collect::<Vec<_>>()
            } else {
                f.library
                    .query_artists(q)
                    .unwrap()
                    .items
                    .into_iter()
                    .map(|a| a.key)
                    .collect()
            };
            keys.extend(page);
        }
        assert_eq!(keys.len(), keys.iter().collect::<HashSet<_>>().len());
    }
}
#[test]
fn recently_added_availability_stats_revision_commit_rollback_and_readonly_failure() {
    let f = Fixture::new(4);
    let mut c = f.c();
    c.execute(
        "UPDATE tracks SET missing=1,last_error='offline' WHERE id='000000'",
        [],
    )
    .unwrap();
    c.execute(
        "UPDATE tracks SET last_error='broken' WHERE id='000001'",
        [],
    )
    .unwrap();
    let before = f.library.library_revision().unwrap();
    let tx = c.transaction().unwrap();
    tx.execute("UPDATE tracks SET title='rollback'", [])
        .unwrap();
    drop(tx);
    assert_eq!(f.library.library_revision().unwrap(), before);
    c.execute("UPDATE tracks SET last_seen_scan_id='bookkeeping'", [])
        .unwrap();
    assert_eq!(f.library.library_revision().unwrap(), before);
    c.execute(
        "UPDATE tracks SET title='Changed',updated_at=999999 WHERE id='000000'",
        [],
    )
    .unwrap();
    assert_eq!(f.library.library_revision().unwrap(), before + 1);
    let p = f.library.recently_added(all()).unwrap();
    assert_eq!(
        p.items.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(),
        vec!["000003", "000002", "000001", "000000"]
    );
    assert_eq!(p.items[3].date_added, 0);
    for (availability, count) in [
        (AvailabilityFilter::Available, 2),
        (AvailabilityFilter::Present, 3),
        (AvailabilityFilter::Missing, 1),
        (AvailabilityFilter::Error, 1),
        (AvailabilityFilter::All, 4),
    ] {
        assert_eq!(
            f.library
                .query_tracks(TrackQuery {
                    availability,
                    ..Default::default()
                })
                .unwrap()
                .total,
            count
        );
    }
    let stats = f.library.library_stats().unwrap();
    assert_eq!(
        (stats.tracks, stats.available, stats.missing, stats.errors),
        (4, 2, 1, 1)
    );
    assert_eq!(stats.duration_ms, 4000);
    let ro = db::connect_read_only(&f.library.db_path).unwrap();
    assert!(ro.execute("DELETE FROM tracks", []).is_err());
    let busy = f.library.query_gate.lock().unwrap();
    assert_eq!(
        f.library.query_tracks(all()).unwrap_err().code,
        "library_query_busy"
    );
    drop(busy);
    let tx = c.transaction().unwrap();
    tx.execute_batch("DROP TABLE artworks").unwrap();
    drop(tx);
    let stable = f.library.library_revision().unwrap();
    assert!(f.library.track_detail("absent").is_err());
    assert_eq!(f.library.library_revision().unwrap(), stable);
    // A genuinely failed SELECT cannot create a replacement DB or mutate an incompatible schema.
    c.execute_batch("ALTER TABLE artworks RENAME TO saved_artworks")
        .unwrap();
    assert!(f.library.query_tracks(all()).is_err());
    assert_eq!(
        c.query_row("SELECT revision FROM library_state", [], |r| r
            .get::<_, u64>(0))
            .unwrap(),
        stable
    );
    assert_eq!(
        c.query_row("SELECT count(*) FROM tracks", [], |r| r.get::<_, u64>(0))
            .unwrap(),
        4
    );
}
#[test]
fn wal_snapshot_count_items_and_revision_remain_consistent_during_writes() {
    let f = Fixture::new(100);
    let mut ro = db::connect_read_only(&f.library.db_path).unwrap();
    let tx = ro.transaction().unwrap();
    let before = revision(&tx).unwrap();
    let mut c = f.c();
    let write = c.transaction().unwrap();
    write.execute("DELETE FROM tracks", []).unwrap();
    write.commit().unwrap();
    assert_eq!(
        tx.query_row("SELECT count(*) FROM tracks", [], |r| r.get::<_, u64>(0))
            .unwrap(),
        100
    );
    assert_eq!(revision(&tx).unwrap(), before);
    tx.commit().unwrap();
    assert_eq!(f.library.query_tracks(all()).unwrap().total, 0);
    // Atomic writer alternates all titles: a search page must never mix total/items snapshots.
    let f = Fixture::new(100);
    let path = f.library.db_path.clone();
    let writer = std::thread::spawn(move || {
        let mut c = db::connect(&path).unwrap();
        for i in 0..80 {
            let tx = c.transaction().unwrap();
            tx.execute(
                "UPDATE tracks SET title=?1",
                [if i % 2 == 0 { "Match" } else { "Other" }],
            )
            .unwrap();
            tx.commit().unwrap();
        }
    });
    for _ in 0..80 {
        let p = f
            .library
            .query_tracks(TrackQuery {
                search: "Match".into(),
                ..all()
            })
            .unwrap();
        assert_eq!(p.total, p.items.len() as u64);
        assert!(p.total == 0 || p.total == 100);
    }
    writer.join().unwrap();
}
#[test]
fn scanner_queries_rescan_date_added_revision_and_restart() {
    let f = Fixture::new(0);
    let music = f.path.join("music");
    std::fs::create_dir(&music).unwrap();
    let wav = crate::audio::decoder::tests::wav(1, 16, 2, &[0; 4000]);
    for i in 0..100 {
        std::fs::write(music.join(format!("{i}.wav")), &wav).unwrap();
    }
    f.library.start_scan(Some(&music)).unwrap();
    let start = Instant::now();
    let mut reads = 0;
    while matches!(
        f.library.scan_status().unwrap().state.as_str(),
        "scanning" | "cancelling"
    ) {
        let p = f.library.query_tracks(all()).unwrap();
        assert_eq!(p.items.len() as u64, p.total);
        reads += 1;
        assert!(start.elapsed().as_secs() < 20);
    }
    assert!(reads > 0);
    assert_eq!(f.library.scan_status().unwrap().state, "completed");
    let before = f.library.query_tracks(all()).unwrap();
    let ids: Vec<_> = before.items.iter().map(|t| (&t.id, t.date_added)).collect();
    f.library.reindex_metadata(None).unwrap();
    while f.library.scan_status().unwrap().state == "scanning" {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let after = f.library.query_tracks(all()).unwrap();
    assert_eq!(
        ids,
        after
            .items
            .iter()
            .map(|t| (&t.id, t.date_added))
            .collect::<Vec<_>>()
    );
    assert!(after.library_revision > before.library_revision);
    f.library.rescan(None).unwrap();
    while f.library.scan_status().unwrap().state == "scanning" {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(
        f.library.library_revision().unwrap(),
        after.library_revision
    );
    let reopened = LibraryService::open(&f.path).unwrap();
    assert_eq!(reopened.library_revision().unwrap(), after.library_revision);
}
#[test]
fn query_performance_500_and_5000() {
    for n in [500, 5000] {
        let f = Fixture::new(n);
        for name in ["tracks", "albums", "artists", "search", "stats"] {
            let mut times = Vec::new();
            for _ in 0..21 {
                let start = Instant::now();
                match name {
                    "tracks" => {
                        f.library.query_tracks(all()).unwrap();
                    }
                    "albums" => {
                        f.library.query_albums(groups()).unwrap();
                    }
                    "artists" => {
                        f.library.query_artists(groups()).unwrap();
                    }
                    "search" => {
                        f.library
                            .query_tracks(TrackQuery {
                                search: "Artist 1".into(),
                                ..all()
                            })
                            .unwrap();
                    }
                    _ => {
                        f.library.library_stats().unwrap();
                    }
                }
                times.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            times.sort_by(f64::total_cmp);
            println!(
                "PERF {n} {name} median_ms={:.3} p95_ms={:.3} max_ms={:.3}",
                times[10], times[19], times[20]
            );
        }
    }
}

#[test]
fn v4_migration_preserves_tags_ids_dates_and_serialized_contract() {
    let f = Fixture::new(1);
    let c = f.c();
    let original = f.library.track_detail("000000").unwrap();
    for table in ["tracks", "artworks"] {
        for event in ["insert", "update", "delete"] {
            c.execute_batch(&format!("DROP TRIGGER {table}_revision_{event}"))
                .unwrap();
        }
    }
    c.execute_batch(
        "DROP TABLE library_state; DROP INDEX tracks_recent_v1; PRAGMA user_version=4;",
    )
    .unwrap();
    db::initialize(&f.library.db_path).unwrap();
    db::initialize(&f.library.db_path).unwrap();
    let after = f.library.track_detail("000000").unwrap();
    assert_eq!(
        serde_json::to_value(&original.raw).unwrap(),
        serde_json::to_value(&after.raw).unwrap()
    );
    let value = serde_json::to_value(&after).unwrap();
    assert_eq!(value["raw"]["mtimeNs"], "9999");
    assert_eq!(after.library_revision, 0);
    if let Ok(path) = std::env::var("QUIET_QUERY_CONTRACT_PATH") {
        let page = f.library.query_tracks(all()).unwrap();
        let albums = f.library.query_albums(groups()).unwrap();
        let artists = f.library.query_artists(groups()).unwrap();
        let mut detail = serde_json::to_value(after).unwrap();
        // Exercise non-null resource fields too, without creating any media or cache file.
        detail["summary"]["artwork"] = serde_json::to_value(ArtworkReference {
            id: "0".repeat(64),
            track_id: "000000".into(),
            thumbnail_version: 1,
            thumbnail_status: "ready".into(),
        })
        .unwrap();
        std::fs::write(path,serde_json::to_vec_pretty(&serde_json::json!({"detail":detail,"tracks":page,"albums":albums,"artists":artists,"stats":f.library.library_stats().unwrap(),"query":TrackQuery::default(),"groupQuery":GroupQuery::default()})).unwrap()).unwrap();
    }
}

#[test]
fn stats_artwork_scope_nullable_durations_and_group_sort_orders() {
    let f = Fixture::new(3);
    let c = f.c();
    for i in 0..3 {
        let h = format!("{i:064x}");
        c.execute(
            "INSERT INTO artworks VALUES(?1,?1,'image/png',1,1,'unused','ready',1,0)",
            [h],
        )
        .unwrap();
    }
    c.execute("UPDATE tracks SET artwork_id=?1,album='Together',album_artist='Band',artist='Band',duration_ms=NULL WHERE id IN ('000000','000001')",[format!("{:064x}",0)]).unwrap();
    c.execute(
        "UPDATE tracks SET missing=1,artwork_id=?1 WHERE id='000002'",
        [format!("{:064x}", 1)],
    )
    .unwrap();
    c.execute(
        "UPDATE artworks SET thumbnail_status='missing' WHERE id=?1",
        [format!("{:064x}", 1)],
    )
    .unwrap();
    let s = f.library.library_stats().unwrap();
    assert_eq!(
        (
            s.referenced_artworks,
            s.available_artworks,
            s.artwork_records,
            s.ready_artwork_records
        ),
        (2, 1, 3, 2)
    );
    assert_eq!(
        (s.albums, s.available_albums, s.artists, s.available_artists),
        (2, 1, 2, 1)
    );
    assert_eq!((s.duration_ms, s.unknown_duration_count), (1000, 2));
    for sort in [GroupSort::Name, GroupSort::TrackCount, GroupSort::Duration] {
        for direction in [SortDirection::Asc, SortDirection::Desc] {
            let q = GroupQuery {
                sort,
                direction,
                ..groups()
            };
            let a = f.library.query_albums(q.clone()).unwrap();
            let b = f.library.query_artists(q).unwrap();
            assert_eq!(a.total, 2);
            assert_eq!(b.total, 2);
            if matches!(sort, GroupSort::TrackCount) {
                assert_eq!(
                    a.items[0].track_count,
                    if matches!(direction, SortDirection::Asc) {
                        1
                    } else {
                        2
                    }
                );
            }
        }
    }
    for direction in [SortDirection::Asc, SortDirection::Desc] {
        let p = f
            .library
            .query_tracks(TrackQuery {
                sort: TrackSort::Duration,
                direction,
                ..all()
            })
            .unwrap();
        assert_eq!(p.items[0].duration_ms, Some(1000));
        assert!(p.items[2].duration_ms.is_none());
    }
    let before = f.library.library_revision().unwrap();
    c.execute(
        "UPDATE tracks SET artwork_generation=artwork_generation+1 WHERE id='000000'",
        [],
    )
    .unwrap();
    assert_eq!(f.library.library_revision().unwrap(), before + 1);
    let empty = Fixture::new(0);
    let s = empty.library.library_stats().unwrap();
    assert_eq!(
        (s.tracks, s.duration_ms, s.unknown_duration_count),
        (0, 0, 0)
    );
}

#[test]
fn g6_full_query_resolution_not_page_and_artist_albums() {
    use crate::models::library_playback::LibrarySelection;
    let f = Fixture::new(500);
    let items = f
        .library
        .resolve_selection(LibrarySelection::Query {
            query: TrackQuery {
                limit: 100,
                offset: 100,
                ..all()
            },
        })
        .unwrap();
    assert_eq!(items.len(), 500);
    assert_eq!(items[150].summary.id, "000150");
    let artist = f.library.query_artists(groups()).unwrap().items.remove(0);
    let albums = f
        .library
        .query_artist_albums(artist.key.clone(), groups())
        .unwrap();
    assert_eq!(albums.total, artist.album_count);
    assert_eq!(
        albums.items.iter().map(|a| a.track_count).sum::<u64>(),
        artist.track_count
    );
    let subset = f
        .library
        .resolve_selection(LibrarySelection::Query {
            query: TrackQuery {
                artist_key: Some(artist.key),
                sort: TrackSort::AlbumOrder,
                ..all()
            },
        })
        .unwrap();
    assert_eq!(subset.len() as u64, artist.track_count);
    assert!(subset.windows(2).all(|p| (
        p[0].summary.disc_number,
        p[0].summary.track_number,
        &p[0].summary.id
    ) <= (
        p[1].summary.disc_number,
        p[1].summary.track_number,
        &p[1].summary.id
    )));
    let recent = f
        .library
        .resolve_selection(LibrarySelection::Query {
            query: TrackQuery {
                sort: TrackSort::DateAdded,
                direction: SortDirection::Desc,
                ..all()
            },
        })
        .unwrap();
    assert_eq!(recent[0].summary.id, "000499");
}
#[test]
fn g6_selection_limits_invalid_missing_changed_and_readonly() {
    use crate::{library::playback::preflight, models::library_playback::LibrarySelection};
    let f = Fixture::new(2);
    let selection = || LibrarySelection::Tracks {
        track_ids: vec!["000000".into()],
    };
    assert!(f
        .library
        .resolve_selection(LibrarySelection::Tracks {
            track_ids: vec!["000000".into(); 2]
        })
        .is_err());
    assert!(f
        .library
        .resolve_selection(LibrarySelection::Tracks {
            track_ids: vec!["absent".into()]
        })
        .is_err());
    assert!(f
        .library
        .resolve_selection(LibrarySelection::Tracks { track_ids: vec![] })
        .is_err());
    assert!(preflight(
        &f.library.resolve_selection(selection()).unwrap(),
        || Ok(())
    )
    .is_err());
    let path = f.path.join("generated.wav");
    std::fs::write(&path, b"synthetic preflight fixture").unwrap();
    let path = path.canonicalize().unwrap();
    let (size, mtime) = db::fingerprint(&path).unwrap();
    f.c()
        .execute(
            "UPDATE tracks SET canonical_path=?1,file_size=?2,mtime_ns=?3 WHERE id='000000'",
            params![path.to_str().unwrap(), size, mtime],
        )
        .unwrap();
    let items = f.library.resolve_selection(selection()).unwrap();
    let rev = f.library.library_revision().unwrap();
    preflight(&items, || Ok(())).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert!(preflight(&items, || Ok(())).is_err());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    std::fs::write(&path, b"changed").unwrap();
    assert_eq!(
        preflight(&items, || Ok(())).unwrap_err().code,
        "library_changed"
    );
    std::fs::remove_file(&path).unwrap();
    assert!(preflight(&items, || Ok(())).is_err());
    assert_eq!(f.library.library_revision().unwrap(), rev);
    f.c()
        .execute("UPDATE tracks SET missing=1 WHERE id='000000'", [])
        .unwrap();
    assert_eq!(
        f.library.resolve_selection(selection()).unwrap_err().code,
        "library_unavailable"
    );
    assert_eq!(f.library.query_tracks(all()).unwrap().total, 2);
    let large = Fixture::new(5001);
    assert!(large
        .library
        .resolve_selection(LibrarySelection::Query { query: all() })
        .is_err());
}
