use super::*;
use crate::audio::decoder::tests::wav;
use std::{
    fs,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
static NEXT: AtomicU64 = AtomicU64::new(1);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "quiet-core-library-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(path.join("music")).unwrap();
        Self(path)
    }
    fn music(&self) -> PathBuf {
        self.0.join("music")
    }
    fn service(&self) -> LibraryService {
        LibraryService::open(&self.0.join("data")).unwrap()
    }
    fn song(&self, name: &str) -> PathBuf {
        let path = self.music().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, wav(1, 16, 2, &[0; 4000])).unwrap();
        path
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn wait(l: &LibraryService) -> ScanStatus {
    let start = Instant::now();
    loop {
        let s = l.scan_status().unwrap();
        if !["scanning", "cancelling"].contains(&s.state.as_str()) {
            assert_ne!(s.state, "failed", "{s:?}");
            return s;
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn import(f: &Fixture, l: &LibraryService) -> ScanStatus {
    l.start_scan(Some(&f.music())).unwrap();
    wait(l)
}
#[test]
fn persistence_incremental_stable_id_added_modified_missing_and_restored() {
    let f = Fixture::new();
    let a = f.song("中文 music.WAV");
    f.song("b.wav");
    let l = f.service();
    let first = import(&f, &l);
    assert_eq!(first.probed, 2);
    assert_eq!(
        (
            first.discovered,
            first.processed,
            first.added,
            first.updated,
            first.failed
        ),
        (2, 2, 2, 0, 0)
    );
    let page = l.query(LibraryQuery::default()).unwrap();
    assert_eq!(page.total, 2);
    let old = page
        .tracks
        .iter()
        .find(|t| t.path == fs::canonicalize(&a).unwrap().to_str().unwrap())
        .unwrap()
        .clone();
    assert_eq!(old.sample_rate, Some(48000));
    assert_eq!(old.channels, Some(2));
    let next = import(&f, &l);
    assert_eq!(next.probed, 0);
    assert_eq!(next.unchanged, 2);
    drop(l);
    let l = f.service();
    assert_eq!(l.scan_status().unwrap().state, "idle");
    assert_eq!(
        l.query(LibraryQuery::default())
            .unwrap()
            .tracks
            .iter()
            .find(|t| t.path == old.path)
            .unwrap()
            .id,
        old.id
    );
    fs::write(&a, wav(1, 16, 2, &[0; 8000])).unwrap();
    f.song("new.wav");
    fs::remove_file(f.music().join("b.wav")).unwrap();
    let s = import(&f, &l);
    assert_eq!(s.probed, 2);
    assert_eq!((s.added, s.updated, s.failed), (1, 1, 0));
    assert_eq!(s.missing, 1);
    let page = l.query(LibraryQuery::default()).unwrap();
    assert_eq!(page.total, 3);
    let changed = page.tracks.iter().find(|t| t.id == old.id).unwrap();
    assert!(changed.file_size > old.file_size);
    assert_eq!(changed.added_at, old.added_at);
    let b = page.tracks.iter().find(|t| t.file_name == "b.wav").unwrap();
    assert!(b.missing);
    assert_eq!(
        l.paths(std::slice::from_ref(&b.id)).unwrap_err().code,
        "library_unavailable"
    );
    let restored_id = b.id.clone();
    f.song("b.wav");
    import(&f, &l);
    assert_eq!(l.overview().unwrap().missing, 0);
    assert_eq!(
        l.query(LibraryQuery::default())
            .unwrap()
            .tracks
            .iter()
            .find(|t| t.file_name == "b.wav")
            .unwrap()
            .id,
        restored_id
    );
}
#[test]
fn bad_media_and_changed_bad_media_are_isolated_then_retry_recovers() {
    let f = Fixture::new();
    let good = f.song("good.wav");
    fs::write(f.music().join("bad.mp3"), b"not audio").unwrap();
    let l = f.service();
    let s = import(&f, &l);
    assert_eq!(s.errors, 1);
    assert_eq!(l.overview().unwrap().available, 1);
    let id = l
        .query(LibraryQuery::default())
        .unwrap()
        .tracks
        .iter()
        .find(|t| t.file_name == "good.wav")
        .unwrap()
        .id
        .clone();
    fs::write(&good, b"broken header").unwrap();
    import(&f, &l);
    assert!(l.paths(std::slice::from_ref(&id)).is_err());
    f.song("good.wav");
    import(&f, &l);
    assert_eq!(
        l.paths(&[id]).unwrap(),
        vec![fs::canonicalize(&good)
            .unwrap()
            .to_string_lossy()
            .into_owned()]
    );
}
#[test]
fn cancelled_job_never_marks_unseen_tracks_missing_and_stale_cancel_is_ignored() {
    let f = Fixture::new();
    for i in 0..20 {
        f.song(&format!("old-{i}.wav"));
    }
    let l = f.service();
    let old = import(&f, &l);
    fs::remove_file(f.music().join("old-0.wav")).unwrap();
    for i in 0..600 {
        f.song(&format!("new-{i}.wav"));
    }
    let started = l.start_scan(None).unwrap();
    assert_eq!(l.start_scan(None).unwrap_err().code, "library_busy");
    l.cancel_scan(&old.job_id).unwrap();
    assert_ne!(l.scan_status().unwrap().state, "cancelling");
    l.cancel_scan(&started.job_id).unwrap();
    assert_eq!(wait(&l).state, "cancelled");
    assert_eq!(l.overview().unwrap().missing, 0);
    l.start_scan(None).unwrap();
    wait(&l);
    assert_eq!(l.overview().unwrap().missing, 1);
}
#[test]
fn folder_unavailable_preserves_prior_records_and_reports_error() {
    let f = Fixture::new();
    f.song("a.wav");
    let l = f.service();
    import(&f, &l);
    fs::rename(f.music(), f.0.join("offline")).unwrap();
    l.start_scan(None).unwrap();
    let s = wait(&l);
    assert_eq!(s.state, "incomplete");
    assert_eq!(s.errors, 1);
    assert_eq!(l.overview().unwrap().missing, 0);
    assert!(l.overview().unwrap().folders[0].last_error.is_some());
}
#[cfg(unix)]
#[test]
fn symlink_loop_file_links_and_overlapping_sources_never_duplicate_tracks() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let a = f.song("nested/a.wav");
    symlink(f.music(), f.music().join("nested/loop")).unwrap();
    symlink(&a, f.music().join("alias.wav")).unwrap();
    let l = f.service();
    assert_eq!(import(&f, &l).skipped_symlinks, 2);
    l.start_scan(Some(&f.music().join("nested"))).unwrap();
    wait(&l);
    assert_eq!(l.overview().unwrap().tracks, 1);
    assert_eq!(l.overview().unwrap().folders.len(), 2);
    fs::remove_file(&a).unwrap();
    l.start_scan(None).unwrap();
    wait(&l);
    assert_eq!(l.overview().unwrap().missing, 1);
}
#[test]
fn literal_parameterized_search_unicode_groups_pagination_and_selection_bounds() {
    let f = Fixture::new();
    for name in ["alpha%.wav", "中文.wav", "' OR 1=1 --.wav"] {
        f.song(name);
    }
    let l = f.service();
    import(&f, &l);
    for search in ["%", "中文", "' OR 1=1 --"] {
        assert_eq!(
            l.query(LibraryQuery {
                search: search.into(),
                ..Default::default()
            })
            .unwrap()
            .total,
            1
        );
    }
    let q = l
        .query(LibraryQuery {
            limit: 1,
            offset: 1,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(q.tracks.len(), 1);
    assert_eq!(q.total, 3);
    assert_eq!(l.groups(true, "").unwrap()[0].count, 3);
    assert_eq!(l.groups(false, "").unwrap()[0].count, 3);
    assert!(l.paths(&[]).is_err());
    assert!(l.paths(&vec![q.tracks[0].id.clone(); 501]).is_err());
    assert_eq!(l.paths(&vec![q.tracks[0].id.clone(); 2]).unwrap().len(), 2);
}
#[test]
fn migration_is_idempotent_and_future_schema_is_preserved() {
    let f = Fixture::new();
    let l = f.service();
    let c = db::connect(&l.db_path).unwrap();
    assert_eq!(
        c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        5
    );
    c.pragma_update(None, "user_version", 999).unwrap();
    drop(c);
    drop(l);
    assert_eq!(f.service_result().unwrap_err().code, "library_schema");
}
impl Fixture {
    fn service_result(&self) -> Result<()> {
        LibraryService::open(&self.0.join("data")).map(|_| ())
    }
}
#[test]
fn invalid_folder_paths_never_create_a_source() {
    let f = Fixture::new();
    let file = f.song("a.wav");
    let l = f.service();
    assert!(l.start_scan(Some(Path::new("relative"))).is_err());
    assert!(l.start_scan(Some(&file)).is_err());
    assert!(l.start_scan(None).is_err());
    assert!(l.overview().unwrap().folders.is_empty());
}
#[test]
fn queries_remain_available_during_scan_and_shutdown_joins_worker() {
    let f = Fixture::new();
    for i in 0..150 {
        f.song(&format!("{i}.wav"));
    }
    let l = f.service();
    l.start_scan(Some(&f.music())).unwrap();
    for _ in 0..10 {
        let page = l.query(LibraryQuery::default()).unwrap();
        assert!(page.tracks.len() <= 50);
    }
    drop(l);
    let l = f.service();
    assert_eq!(l.scan_status().unwrap().state, "idle");
    assert!(l.overview().unwrap().tracks <= 150);
}

#[test]
fn duplicate_root_targeted_rescan_and_overlap_deletion_are_deterministic() {
    let f = Fixture::new();
    let a = f.song("nested/a.wav");
    let l = f.service();
    import(&f, &l);
    import(&f, &l);
    assert_eq!(l.overview().unwrap().folders.len(), 1);
    l.start_scan(Some(&f.music().join("nested"))).unwrap();
    wait(&l);
    let overview = l.overview().unwrap();
    let nested = overview.folders[1].id;
    assert_eq!(overview.tracks, 1);
    let id = l.query(LibraryQuery::default()).unwrap().tracks[0]
        .id
        .clone();
    fs::remove_file(&a).unwrap();
    l.rescan(Some(nested)).unwrap();
    assert_eq!(wait(&l).missing, 1);
    assert_eq!(
        l.overview().unwrap().missing,
        1,
        "stale parent membership cannot hide deletion"
    );
    f.song("nested/a.wav");
    l.rescan(Some(nested)).unwrap();
    wait(&l);
    assert_eq!(l.paths(&[id]).unwrap().len(), 1);
    assert!(l.rescan(Some(i64::MAX)).is_err());
}

#[test]
fn one_failed_root_prevents_reconciliation_for_the_entire_job() {
    let f = Fixture::new();
    let a = f.song("a.wav");
    let other = f.0.join("other");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("b.wav"), wav(1, 16, 2, &[0; 400])).unwrap();
    let l = f.service();
    import(&f, &l);
    l.start_scan(Some(&other)).unwrap();
    wait(&l);
    fs::remove_file(a).unwrap();
    fs::rename(&other, f.0.join("offline")).unwrap();
    l.rescan(None).unwrap();
    let s = wait(&l);
    assert_eq!(s.state, "incomplete");
    assert_eq!(s.missing, 0);
    assert_eq!(l.overview().unwrap().missing, 0);
    assert!(l
        .overview()
        .unwrap()
        .folders
        .iter()
        .all(|f| f.scan_status == "incomplete"));
}

#[cfg(unix)]
#[test]
fn real_directory_and_file_permission_errors_preserve_unseen_records() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let a = f.song("a.wav");
    let b = f.song("private/b.wav");
    let l = f.service();
    import(&f, &l);
    fs::remove_file(a).unwrap();
    let directory = b.parent().unwrap();
    let original = fs::metadata(directory).unwrap().permissions();
    fs::set_permissions(directory, fs::Permissions::from_mode(0o000)).unwrap();
    let access = fs::read_dir(directory);
    if access.is_ok() {
        fs::set_permissions(directory, original).unwrap();
        panic!("Permission test requires an unprivileged user");
    }
    l.rescan(None).unwrap();
    let s = wait(&l);
    fs::set_permissions(directory, original).unwrap();
    assert_eq!(s.state, "incomplete");
    assert!(s.traversal_errors > 0);
    assert_eq!(l.overview().unwrap().missing, 0);
    let bad = f.song("unreadable.wav");
    let original = fs::metadata(&bad).unwrap().permissions();
    fs::set_permissions(&bad, fs::Permissions::from_mode(0o000)).unwrap();
    l.rescan(None).unwrap();
    let s = wait(&l);
    fs::set_permissions(&bad, original).unwrap();
    assert_eq!(s.state, "incomplete");
    assert_eq!(s.failed, 1);
    assert_eq!(s.processed, s.added + s.updated + s.unchanged + s.failed);
    assert_eq!(l.overview().unwrap().missing, 0);
}

#[cfg(unix)]
#[test]
fn replaced_root_file_or_symlink_never_marks_every_track_missing() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    f.song("a.wav");
    let l = f.service();
    import(&f, &l);
    fs::rename(f.music(), f.0.join("original")).unwrap();
    fs::write(f.music(), b"directory replaced with file").unwrap();
    l.rescan(None).unwrap();
    assert_eq!(wait(&l).state, "incomplete");
    assert_eq!(l.overview().unwrap().missing, 0);
    fs::remove_file(f.music()).unwrap();
    fs::create_dir(f.0.join("empty")).unwrap();
    symlink(f.0.join("empty"), f.music()).unwrap();
    l.rescan(None).unwrap();
    assert_eq!(wait(&l).state, "incomplete");
    assert_eq!(l.overview().unwrap().missing, 0);
}

#[test]
fn nanosecond_mtime_detects_same_size_changes_and_progress_balances() {
    use std::fs::FileTimes;
    let f = Fixture::new();
    let a = f.song("a.wav");
    let l = f.service();
    import(&f, &l);
    let old = l.query(LibraryQuery::default()).unwrap().tracks[0].clone();
    let file = fs::OpenOptions::new().write(true).open(&a).unwrap();
    let stamp = std::time::UNIX_EPOCH + Duration::from_nanos(old.mtime_ns as u64 + 1_000_001);
    file.set_times(FileTimes::new().set_modified(stamp))
        .unwrap();
    l.rescan(None).unwrap();
    let s = wait(&l);
    assert_eq!((s.probed, s.updated, s.added, s.failed), (1, 1, 0, 0));
    assert_eq!(s.processed, s.discovered);
    let next = l.query(LibraryQuery::default()).unwrap().tracks[0].clone();
    assert_eq!(old.id, next.id);
    assert_eq!(old.file_size, next.file_size);
    assert_ne!(old.mtime_ns, next.mtime_ns);
}

#[test]
fn v1_migration_retains_ids_memberships_and_legacy_database_location() {
    let f = Fixture::new();
    let data = f.0.join("data");
    fs::create_dir(&data).unwrap();
    let path = data.join("library.sqlite3");
    let c = db::connect(&path).unwrap();
    c.execute_batch(include_str!("migrations/001_initial.sql"))
        .unwrap();
    c.execute(
        "INSERT INTO source_folders(id,canonical_path,added_at) VALUES(1,'/fixture',1)",
        [],
    )
    .unwrap();
    c.execute("INSERT INTO tracks(id,canonical_path,file_name,file_size,mtime_ns,added_at,updated_at) VALUES('stable','/fixture/a.wav','a.wav',123,456,1,1)",[]).unwrap();
    c.execute("INSERT INTO source_tracks(source_id,track_id,seen_scan) VALUES(1,'stable','old-generation')",[]).unwrap();
    drop(c);
    let l = f.service();
    assert_eq!(l.db_path, path);
    assert!(!data.join("library.db").exists());
    let c = db::connect(&l.db_path).unwrap();
    let row: (String, i64, String, String) = c
        .query_row(
            "SELECT id,folder_id,last_seen_scan_id,availability FROM tracks",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        row,
        (
            "stable".into(),
            1,
            "old-generation".into(),
            "available".into()
        )
    );
    assert_eq!(
        c.pragma_query_value(None, "foreign_keys", |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        5
    );
    assert_eq!(
        c.pragma_query_value(None, "journal_mode", |r| r.get::<_, String>(0))
            .unwrap(),
        "wal"
    );
    let mut stmt = c.prepare("PRAGMA foreign_key_check").unwrap();
    assert!(stmt.query([]).unwrap().next().unwrap().is_none());
    drop(stmt);
    drop(c);
    drop(l);
    assert_eq!(
        f.service().query(LibraryQuery::default()).unwrap().tracks[0].id,
        "stable"
    );
}

#[test]
fn fresh_app_data_uses_library_db_without_scanning_on_reopen() {
    let f = Fixture::new();
    f.song("a.wav");
    let data = f.0.join("fresh-app-data");
    let l = LibraryService::open_app_data(&data, &data.join("cache")).unwrap();
    import(&f, &l);
    assert!(data.join("library.db").is_file());
    let old = l.query(LibraryQuery::default()).unwrap().tracks;
    drop(l);
    fs::rename(f.music(), f.0.join("offline")).unwrap();
    let l = LibraryService::open_app_data(&data, &data.join("cache")).unwrap();
    assert_eq!(l.scan_status().unwrap().state, "idle");
    assert_eq!(
        l.query(LibraryQuery::default()).unwrap().tracks.len(),
        old.len()
    );
}

#[test]
fn adding_parent_after_child_deletion_reconciles_seeded_memberships() {
    let f = Fixture::new();
    let a = f.song("nested/a.wav");
    let l = f.service();
    l.start_scan(Some(&f.music().join("nested"))).unwrap();
    wait(&l);
    fs::remove_file(a).unwrap();
    l.start_scan(Some(&f.music())).unwrap();
    assert_eq!(wait(&l).missing, 1);
    assert_eq!(l.overview().unwrap().tracks, 1);
    assert_eq!(l.overview().unwrap().missing, 1);
}

#[test]
fn observation_in_any_root_this_generation_wins_over_earlier_absence() {
    let f = Fixture::new();
    f.song("nested/a.wav");
    let l = f.service();
    import(&f, &l);
    l.start_scan(Some(&f.music().join("nested"))).unwrap();
    wait(&l);
    let mut c = db::connect(&l.db_path).unwrap();
    let folders = db::folders(&c).unwrap();
    let id = l.query(LibraryQuery::default()).unwrap().tracks[0]
        .id
        .clone();
    let tx = c.transaction().unwrap();
    // File created/restored between the parent and child traversals of one job.
    db::seen(&tx, folders[1].id, &id, "same-job").unwrap();
    assert_eq!(db::reconcile(&tx, folders[0].id, "same-job").unwrap(), 0);
    assert_eq!(db::reconcile(&tx, folders[1].id, "same-job").unwrap(), 0);
    tx.commit().unwrap();
    assert_eq!(l.overview().unwrap().missing, 0);
}

#[test]
fn metadata_backfill_version_upgrade_skip_force_and_restart() {
    let f = Fixture::new();
    f.song("無題.wav");
    let l = f.service();
    import(&f, &l);
    let old = l.query(LibraryQuery::default()).unwrap().tracks[0].clone();
    assert_eq!(old.metadata_status, "ready");
    assert_eq!(old.metadata_version, metadata::METADATA_VERSION);
    assert!(old.title.is_none() && old.artist.is_none() && old.album_artist.is_none());
    assert_eq!(old.bits_per_sample, Some(16));
    let c = db::connect(&l.db_path).unwrap();
    c.execute(
        "UPDATE tracks SET metadata_version=0,metadata_status='pending',metadata_indexed_at=NULL",
        [],
    )
    .unwrap();
    assert_eq!(l.overview().unwrap().metadata_pending, 1);
    assert_eq!(import(&f, &l).probed, 1); // same size and nanosecond mtime, v0 still backfills
    assert_eq!(import(&f, &l).probed, 0);
    c.execute(
        "UPDATE tracks SET metadata_version=?1",
        [metadata::METADATA_VERSION + 1],
    )
    .unwrap();
    assert_eq!(l.overview().unwrap().metadata_pending, 1);
    assert_eq!(import(&f, &l).probed, 1); // any version mismatch reindexes, including an app downgrade
    l.reindex_metadata(None).unwrap();
    assert_eq!(wait(&l).probed, 1);
    assert_eq!(import(&f, &l).probed, 0);
    let next = l.query(LibraryQuery::default()).unwrap().tracks[0].clone();
    assert_eq!(
        (old.id, old.file_size, old.mtime_ns, old.added_at),
        (
            next.id.clone(),
            next.file_size,
            next.mtime_ns,
            next.added_at
        )
    );
    assert!(next.metadata_indexed_at.is_some());
    drop(c);
    drop(l);
    let l = f.service();
    let saved = l.query(LibraryQuery::default()).unwrap().tracks[0].clone();
    assert_eq!(
        (saved.id, saved.metadata_indexed_at, saved.metadata_version),
        (next.id, next.metadata_indexed_at, next.metadata_version)
    );
    assert_eq!(l.scan_status().unwrap().state, "idle");
}

#[test]
fn v2_migration_preserves_success_values_then_backfills_unchanged_file() {
    let f = Fixture::new();
    let song = f.song("old.wav");
    let path = fs::canonicalize(song).unwrap();
    let data = f.0.join("data");
    fs::create_dir_all(&data).unwrap();
    let c = db::connect(&data.join("library.db")).unwrap();
    c.execute_batch(include_str!("migrations/001_initial.sql"))
        .unwrap();
    c.execute_batch(include_str!("migrations/002_scan_safety.sql"))
        .unwrap();
    let (size, mtime) = db::fingerprint(&path).unwrap();
    c.execute(
        "INSERT INTO library_folders(id,canonical_path,added_at) VALUES(1,?1,123)",
        [fs::canonicalize(f.music()).unwrap().to_str().unwrap()],
    )
    .unwrap();
    c.execute("INSERT INTO tracks(id,canonical_path,file_name,file_size,mtime_ns,title,added_at,updated_at) VALUES('original',?1,'old.wav',?2,?3,'legacy value',123,456)",rusqlite::params![path.to_str(),size,mtime]).unwrap();
    c.execute(
        "INSERT INTO source_tracks(source_id,track_id,seen_scan) VALUES(1,'original','old')",
        [],
    )
    .unwrap();
    drop(c);
    let l = f.service();
    let before = l.query(LibraryQuery::default()).unwrap().tracks[0].clone();
    assert_eq!(before.title.as_deref(), Some("legacy value"));
    assert_eq!(before.metadata_version, 0);
    assert_eq!(before.metadata_status, "pending");
    l.rescan(None).unwrap();
    assert_eq!(wait(&l).probed, 1);
    let after = l.query(LibraryQuery::default()).unwrap().tracks[0].clone();
    assert_eq!(after.id, "original");
    assert_eq!(after.added_at, 123);
    assert_eq!((after.file_size, after.mtime_ns), (size, mtime));
    assert!(after.title.is_none());
    assert_eq!(after.metadata_status, "ready");
}

#[test]
fn conditional_metadata_updates_reject_stale_results_and_preserve_success_on_error() {
    let f = Fixture::new();
    let path = fs::canonicalize(f.song("a.wav")).unwrap();
    let l = f.service();
    import(&f, &l);
    let text = path.to_str().unwrap();
    let mut c = db::connect(&l.db_path).unwrap();
    let old = db::existing(&c, text).unwrap().unwrap();
    let folder = l.overview().unwrap().folders[0].id;
    let m = TrackMetadata {
        title: Some("日本語の曲".into()),
        artist: Some("Artist".into()),
        ..Default::default()
    };
    let write = |info, error, file_error, expected| db::IndexedFile {
        path: text,
        size: old.size,
        mtime: old.mtime,
        info,
        error,
        file_error,
        expected,
    };
    db::store(
        &mut c,
        folder,
        "tags",
        write(Some(&m), None, false, Some(&old)),
    )
    .unwrap();
    let empty = TrackMetadata::default();
    // Exact same fingerprint and metadata version, but a later generation wins.
    assert_eq!(
        db::store(
            &mut c,
            folder,
            "stale",
            write(Some(&empty), None, false, Some(&old))
        )
        .unwrap_err()
        .code,
        "library_stale"
    );
    assert_eq!(
        db::store(
            &mut c,
            folder,
            "stale-new",
            write(None, Some("bad"), true, None)
        )
        .unwrap_err()
        .code,
        "library_stale"
    );
    let good = l.query(LibraryQuery::default()).unwrap().tracks[0].clone();
    let current = db::existing(&c, text).unwrap().unwrap();
    db::store(
        &mut c,
        folder,
        "error",
        write(
            None,
            Some("Readable tag parser error"),
            false,
            Some(&current),
        ),
    )
    .unwrap();
    let bad = l.query(LibraryQuery::default()).unwrap().tracks[0].clone();
    assert_eq!(
        (
            bad.id,
            bad.title,
            bad.metadata_version,
            bad.metadata_indexed_at
        ),
        (
            good.id,
            good.title,
            good.metadata_version,
            good.metadata_indexed_at
        )
    );
    assert!(!bad.missing);
    assert!(bad.last_error.is_none());
    assert_eq!(bad.metadata_status, "error");
    assert!(bad.metadata_error.unwrap().contains("parser error"));
    assert_eq!(l.overview().unwrap().available, 1);
    assert_eq!(l.overview().unwrap().metadata_errors, 1);
    assert_eq!(import(&f, &l).probed, 1);
    assert_eq!(l.overview().unwrap().metadata_ready, 1);
}

#[test]
fn metadata_worker_has_no_pcm_decode_and_audio_callback_has_no_library_dependencies() {
    let extractor = include_str!("metadata.rs");
    for forbidden in [
        "prepare_decoder(",
        "make_audio_decoder(",
        "next_packet(",
        "next_chunk(",
        "rusqlite",
        "cpal::",
    ] {
        assert!(!extractor.contains(forbidden), "{forbidden}");
    }
    for module in [
        include_str!("../audio/output.rs"),
        include_str!("../audio/buffer.rs"),
        include_str!("../audio/gain.rs"),
    ] {
        for forbidden in ["rusqlite", "library::", "std::fs", "symphonia::"] {
            assert!(!module.contains(forbidden), "{forbidden}");
        }
    }
}

#[test]
fn changing_file_during_probe_rejects_success_and_error_before_database_write() {
    let f = Fixture::new();
    let path = f.song("a.wav");
    let l = f.service();
    import(&f, &l);
    let before = l.query(LibraryQuery::default()).unwrap().tracks[0].clone();
    let stamp = db::fingerprint(&path).unwrap();
    let result = metadata::stable_read(&path, stamp, || {
        fs::write(&path, b"changed while probing").unwrap();
        Ok(TrackMetadata {
            title: Some("stale".into()),
            ..Default::default()
        })
    });
    assert_eq!(result.unwrap_err().code, "library_changed");
    let stamp = db::fingerprint(&path).unwrap();
    let result: Result<()> = metadata::stable_read(&path, stamp, || {
        fs::remove_file(&path).unwrap();
        Err(DecodeError::new("metadata_probe", "old error"))
    });
    assert_eq!(result.unwrap_err().code, "library_changed");
    let after = l.query(LibraryQuery::default()).unwrap().tracks[0].clone();
    assert_eq!(
        (before.id, before.metadata_indexed_at, before.title),
        (after.id, after.metadata_indexed_at, after.title)
    );
}

#[path = "artwork_tests.rs"]
mod artwork_tests;
