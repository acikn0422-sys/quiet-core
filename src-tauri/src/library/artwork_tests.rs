use super::*;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use rusqlite::params;
use std::io::Cursor;

fn picture(format: ImageFormat, color: [u8; 3]) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(RgbImage::from_pixel(600, 300, Rgb(color)))
        .write_to(&mut bytes, format)
        .unwrap();
    bytes.into_inner()
}
// Minimal FLAC STREAMINFO + comments + pictures. No compressed audio is decoded by the indexer.
fn flac(pictures: &[(u32, &[u8])]) -> Vec<u8> {
    let mut stream = vec![0u8; 34];
    stream[..2].copy_from_slice(&4096u16.to_be_bytes());
    stream[2..4].copy_from_slice(&4096u16.to_be_bytes());
    let spec = (48000u64 << 44) | (1 << 41) | (15 << 36) | 48000;
    stream[10..18].copy_from_slice(&spec.to_be_bytes());
    let mut comments = Vec::new();
    comments.extend(4u32.to_le_bytes());
    comments.extend(b"test");
    comments.extend(1u32.to_le_bytes());
    let title = b"TITLE=Original artwork test";
    comments.extend((title.len() as u32).to_le_bytes());
    comments.extend(title);
    let mut blocks = vec![(0u8, stream), (4, comments)];
    for (kind, bytes) in pictures {
        let mut p = Vec::new();
        p.extend(kind.to_be_bytes());
        p.extend(9u32.to_be_bytes());
        p.extend(b"image/png");
        p.extend(0u32.to_be_bytes());
        for n in [600u32, 300, 24, 0, bytes.len() as u32] {
            p.extend(n.to_be_bytes());
        }
        p.extend(*bytes);
        blocks.push((6, p));
    }
    let mut out = b"fLaC".to_vec();
    let len = blocks.len();
    for (i, (kind, b)) in blocks.into_iter().enumerate() {
        out.push(kind | if i == len - 1 { 128 } else { 0 });
        out.extend(&(b.len() as u32).to_be_bytes()[1..]);
        out.extend(b);
    }
    // One generated stereo constant-silence frame, with valid FLAC CRCs.
    let mut frame = vec![0xff, 0xf8, 0x6a, 0x18, 0, 15];
    let mut crc8 = 0u8;
    for b in &frame {
        crc8 ^= b;
        for _ in 0..8 {
            crc8 = if crc8 & 0x80 != 0 {
                (crc8 << 1) ^ 7
            } else {
                crc8 << 1
            };
        }
    }
    frame.push(crc8);
    frame.extend([0, 0, 0, 0, 0, 0]);
    let mut crc16 = 0u16;
    for b in &frame {
        crc16 ^= u16::from(*b) << 8;
        for _ in 0..8 {
            crc16 = if crc16 & 0x8000 != 0 {
                (crc16 << 1) ^ 0x8005
            } else {
                crc16 << 1
            };
        }
    }
    frame.extend(crc16.to_be_bytes());
    out.extend(frame);
    out
}
fn track(l: &LibraryService) -> LibraryTrack {
    l.query(LibraryQuery::default()).unwrap().tracks.remove(0)
}
fn meta(c: &rusqlite::Connection) -> (String, i64, u32, String, String) {
    c.query_row("SELECT id,metadata_indexed_at,metadata_version,tags_json,title FROM tracks ORDER BY canonical_path LIMIT 1",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).unwrap()
}
fn count(c: &rusqlite::Connection, table: &str) -> u64 {
    c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn artwork_migration_v3_preserves_ids_metadata_legacy_cover_and_backfills_only_artwork() {
    let f = Fixture::new();
    let path = f.music().join("a.flac");
    fs::write(&path, flac(&[])).unwrap();
    let data = f.0.join("data");
    fs::create_dir_all(&data).unwrap();
    let dbpath = data.join("library.db");
    let c = rusqlite::Connection::open(&dbpath).unwrap();
    c.execute_batch(include_str!("migrations/001_initial.sql"))
        .unwrap();
    c.execute_batch(include_str!("migrations/002_scan_safety.sql"))
        .unwrap();
    c.execute_batch(include_str!("migrations/003_metadata.sql"))
        .unwrap();
    let (size, mtime) = db::fingerprint(&path).unwrap();
    c.execute("INSERT INTO tracks(id,canonical_path,file_name,file_size,mtime_ns,added_at,updated_at,title,tags_json,metadata_version,metadata_status,metadata_indexed_at,cover_hash) VALUES('stable',?1,'a.flac',?2,?3,42,43,'Preserved title','{}',1,'ready',44,'legacy-png')",params![path.canonicalize().unwrap().to_str().unwrap(),size,mtime]).unwrap();
    let before = meta(&c);
    drop(c);
    let l = f.service();
    let c = db::connect(&l.db_path).unwrap();
    assert_eq!(meta(&c), before);
    assert_eq!(track(&l).artwork_version, 0);
    assert_eq!(track(&l).artwork_status, "pending");
    assert_eq!(
        c.query_row("SELECT cover_hash FROM tracks", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "legacy-png"
    );
    let s = import(&f, &l);
    assert_eq!(s.probed, 1);
    assert_eq!(s.artwork_processed, 1);
    assert_eq!(meta(&c), before);
    assert_eq!(track(&l).artwork_status, "none");
    assert_eq!(import(&f, &l).probed, 0);
}
#[test]
fn artwork_track_id_stable_add_modify_remove_reindex_cache_delete_repair_and_versions() {
    let f = Fixture::new();
    let path = f.music().join("a.flac");
    fs::write(&path, flac(&[])).unwrap();
    let l = f.service();
    import(&f, &l);
    let initial = track(&l);
    let red = picture(ImageFormat::Png, [220, 0, 0]);
    let blue = picture(ImageFormat::Jpeg, [0, 0, 220]);
    let c = db::connect(&l.db_path).unwrap();
    for bytes in [&red, &blue] {
        fs::write(&path, flac(&[(3, bytes)])).unwrap();
        let s = import(&f, &l);
        assert_eq!(s.artwork_generated, 1);
        assert_eq!(track(&l).id, initial.id);
        assert_eq!(track(&l).added_at, initial.added_at);
        assert_eq!(track(&l).artwork_status, "ready");
    }
    let metadata = meta(&c);
    let good = track(&l);
    let image = l.track_artwork(&good.id).unwrap();
    assert_eq!((image.width, image.height), (Some(600), Some(300)));
    let thumb = image::open(image.path.as_ref().unwrap()).unwrap();
    assert_eq!((thumb.width(), thumb.height()), (512, 256));
    l.reindex_artwork(None).unwrap();
    assert_eq!(wait(&l).artwork_generated, 0);
    assert_eq!(meta(&c), metadata);
    fs::remove_dir_all(l.covers.join("v1")).unwrap();
    assert_eq!(l.artwork_status().unwrap().missing_cache, 1);
    let missing = l.track_artwork(&good.id).unwrap();
    assert!(missing.path.is_none());
    assert_eq!(missing.status, "repairing");
    assert_eq!(wait(&l).artwork_generated, 1);
    assert!(Path::new(&l.track_artwork(&good.id).unwrap().path.unwrap()).is_file());
    assert_eq!(meta(&c), metadata);
    assert_eq!(track(&l).id, initial.id);
    c.execute("UPDATE tracks SET artwork_version=0", [])
        .unwrap();
    assert_eq!(import(&f, &l).artwork_generated, 0);
    assert_eq!(meta(&c), metadata);
    c.execute("UPDATE artworks SET thumbnail_version=0", [])
        .unwrap();
    assert_eq!(import(&f, &l).artwork_generated, 1);
    assert_eq!(meta(&c), metadata);
    fs::write(&path, flac(&[])).unwrap();
    import(&f, &l);
    assert_eq!(track(&l).id, initial.id);
    assert!(track(&l).artwork_id.is_none());
    assert_eq!(track(&l).artwork_status, "none");
    drop(c);
    drop(l);
    let l = f.service();
    assert_eq!(import(&f, &l).probed, 0);
    assert_eq!(track(&l).id, initial.id);
}
#[test]
fn artwork_twelve_tracks_deduplicate_original_bytes_and_distinct_covers_stay_distinct() {
    let f = Fixture::new();
    let png = picture(ImageFormat::Png, [14, 50, 200]);
    for i in 0..12 {
        fs::write(f.music().join(format!("{i:02}.flac")), flac(&[(3, &png)])).unwrap();
    }
    let l = f.service();
    let s = import(&f, &l);
    assert_eq!(s.artwork_generated, 1);
    assert_eq!(s.artwork_processed, 12);
    let c = db::connect(&l.db_path).unwrap();
    assert_eq!(count(&c, "artworks"), 1);
    assert_eq!(fs::read_dir(l.covers.join("v1")).unwrap().count(), 1);
    assert_eq!(l.artwork_status().unwrap().ready, 12);
    let jpg = picture(ImageFormat::Jpeg, [14, 50, 200]);
    fs::write(f.music().join("different.flac"), flac(&[(3, &jpg)])).unwrap();
    import(&f, &l);
    assert_eq!(count(&c, "artworks"), 2);
    assert_eq!(import(&f, &l).probed, 0);
    drop(c);
    drop(l);
    let l = f.service();
    assert_eq!(import(&f, &l).probed, 0);
}
#[test]
fn artwork_errors_never_disable_library_paths_or_overwrite_good_metadata_and_reference() {
    let f = Fixture::new();
    let path = f.music().join("a.flac");
    let png = picture(ImageFormat::Png, [0, 200, 0]);
    fs::write(&path, flac(&[(3, &png)])).unwrap();
    let l = f.service();
    import(&f, &l);
    let old = track(&l);
    fs::write(&path, flac(&[(3, b"broken image")])).unwrap();
    let s = import(&f, &l);
    assert_eq!(s.failed, 0);
    assert_eq!(s.artwork_errors, 1);
    let bad = track(&l);
    assert_eq!(bad.artwork_status, "error");
    assert_eq!(bad.artwork_id, old.artwork_id);
    assert_eq!(bad.id, old.id);
    assert_eq!(bad.metadata_status, "ready");
    assert_eq!(bad.title, old.title);
    assert!(bad.last_error.is_none());
    assert!(l.paths(std::slice::from_ref(&old.id)).is_ok());
    // Cache failure on a new image keeps metadata and previous artwork.
    fs::remove_dir_all(&l.covers).unwrap();
    fs::write(&l.covers, b"blocked cache directory").unwrap();
    fs::write(&path, flac(&[(3, &png)])).unwrap();
    import(&f, &l);
    let failed = track(&l);
    assert_eq!(failed.artwork_status, "error");
    assert_eq!(failed.artwork_id, old.artwork_id);
    assert_eq!(failed.metadata_status, "ready");
    assert!(l.paths(&[old.id]).is_ok());
    fs::remove_file(&l.covers).unwrap();
    l.repair_artwork_cache().unwrap();
    assert_eq!(wait(&l).artwork_errors, 0);
    assert_eq!(track(&l).artwork_status, "ready");
}
#[test]
fn artwork_independent_metadata_failure_and_stale_publication_guard() {
    let f = Fixture::new();
    let path = f.music().join("a.flac");
    let png = picture(ImageFormat::Png, [0, 2, 3]);
    fs::write(&path, flac(&[(3, &png)])).unwrap();
    let l = f.service();
    import(&f, &l);
    let t = track(&l);
    let mut c = db::connect(&l.db_path).unwrap();
    c.execute(
        "UPDATE tracks SET metadata_status='error',metadata_error='injected tag failure'",
        [],
    )
    .unwrap();
    let before = meta(&c);
    fs::remove_dir_all(l.covers.join("v1")).unwrap();
    l.repair_artwork_cache().unwrap();
    wait(&l);
    assert_eq!(meta(&c), before);
    assert_eq!(track(&l).metadata_status, "error");
    assert_eq!(track(&l).artwork_status, "ready");
    let old = artwork::snapshot(&c, &t.id).unwrap();
    let signature = db::fingerprint(&path).unwrap();
    c.execute(
        "UPDATE tracks SET artwork_generation=artwork_generation+1",
        [],
    )
    .unwrap();
    assert!(artwork::store(&mut c, &old, signature, &Ok(None), &l.covers).is_err());
    assert_eq!(track(&l).artwork_id, t.artwork_id);
}
#[test]
fn artwork_atomic_failure_no_dangling_reference_or_temporary_file_and_parallel_dedup() {
    let f = Fixture::new();
    let l = f.service();
    let bytes = picture(ImageFormat::Png, [200, 30, 10]);
    let c = db::connect(&l.db_path).unwrap();
    use sha2::{Digest, Sha256};
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let dest = l.covers.join(artwork::relative_path(&hash));
    fs::create_dir_all(&dest).unwrap();
    assert!(artwork::cache(&bytes, &c, &l.covers).is_err());
    assert_eq!(count(&c, "artworks"), 0);
    assert_eq!(fs::read_dir(dest.parent().unwrap()).unwrap().count(), 1);
    fs::remove_dir(&dest).unwrap();
    let mut handles = vec![];
    for _ in 0..6 {
        let bytes = bytes.clone();
        let db = l.db_path.clone();
        let dir = l.covers.clone();
        handles.push(std::thread::spawn(move || {
            artwork::cache(&bytes, &db::connect(&db).unwrap(), &dir).unwrap()
        }));
    }
    let results = handles
        .into_iter()
        .map(|h| h.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(results.iter().filter(|v| v.generated).count(), 1);
    assert_eq!(count(&c, "artworks"), 1);
    assert_eq!(fs::read_dir(dest.parent().unwrap()).unwrap().count(), 1);
    assert!(l.cover("../../outside").is_err());
    assert!(l.cover(&hash).unwrap().ends_with(".webp"));
}
#[test]
fn artwork_jpeg_png_broken_encoded_dimension_and_pixel_limits() {
    let f = Fixture::new();
    let l = f.service();
    let c = db::connect(&l.db_path).unwrap();
    for format in [ImageFormat::Jpeg, ImageFormat::Png] {
        let b = picture(format, [4, 5, 6]);
        assert!(artwork::cache(&b, &c, &l.covers).is_ok());
    }
    assert!(artwork::cache(b"broken", &c, &l.covers).is_err());
    assert!(artwork::cache(&vec![0; artwork::MAX_BYTES + 1], &c, &l.covers).is_err());
    fn crc(bytes: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for b in bytes {
            c ^= u32::from(*b);
            for _ in 0..8 {
                c = (c >> 1) ^ if c & 1 == 1 { 0xedb8_8320 } else { 0 };
            }
        }
        !c
    }
    for (w, h) in [(8193u32, 1u32), (8000, 6000)] {
        let mut b = picture(ImageFormat::Png, [0, 0, 0]);
        b[16..20].copy_from_slice(&w.to_be_bytes());
        b[20..24].copy_from_slice(&h.to_be_bytes());
        let sum = crc(&b[12..29]);
        b[29..33].copy_from_slice(&sum.to_be_bytes());
        let e = artwork::cache(&b, &c, &l.covers).unwrap_err();
        assert!(e.message.contains("dimensions"), "{e}");
    }
}
#[test]
fn artwork_no_front_cover_back_and_portrait_are_none_broken_front_falls_back() {
    let f = Fixture::new();
    let path = f.music().join("a.flac");
    let png = picture(ImageFormat::Png, [1, 99, 42]);
    fs::write(&path, flac(&[(4, &png), (8, &png)])).unwrap();
    let l = f.service();
    import(&f, &l);
    assert_eq!(track(&l).artwork_status, "none");
    fs::write(&path, flac(&[(3, b"bad"), (3, &png)])).unwrap();
    import(&f, &l);
    assert_eq!(track(&l).artwork_status, "ready");
}
#[test]
fn artwork_500_tracks_cancel_restart_and_cache_repair_preserve_identity_and_metadata() {
    let f = Fixture::new();
    let png = picture(ImageFormat::Png, [30, 60, 90]);
    let payload = flac(&[(3, &png)]);
    for i in 0..500 {
        fs::write(f.music().join(format!("{i:03}.flac")), &payload).unwrap();
    }
    let l = f.service();
    let s = import(&f, &l);
    assert_eq!(
        (s.added, s.artwork_processed, s.artwork_generated),
        (500, 500, 1)
    );
    let c = db::connect(&l.db_path).unwrap();
    let before = meta(&c);
    assert_eq!(import(&f, &l).probed, 0);
    fs::remove_file(f.music().join("000.flac")).unwrap();
    let job = l.reindex_artwork(None).unwrap();
    l.cancel_scan(&job.job_id).unwrap();
    assert_eq!(wait(&l).state, "cancelled");
    assert_eq!(l.overview().unwrap().missing, 0);
    assert_eq!(meta(&c), before);
    fs::write(f.music().join("000.flac"), payload).unwrap();
    drop(c);
    drop(l);
    let l = f.service();
    assert_eq!(l.overview().unwrap().tracks, 500);
    fs::remove_dir_all(l.covers.join("v1")).unwrap();
    l.repair_artwork_cache().unwrap();
    let repaired = wait(&l);
    assert_eq!(repaired.artwork_generated, 1);
    assert_eq!(l.artwork_status().unwrap().missing_cache, 0);
    assert_eq!(meta(&db::connect(&l.db_path).unwrap()), before);
}

#[test]
fn playback_preflight_with_artwork_has_no_cover_hash_collection() {
    use crate::audio::decoder::StreamingDecoder;
    let f = Fixture::new();
    let path = f.music().join("a.flac");
    let png = picture(ImageFormat::Png, [1, 2, 3]);
    fs::write(&path, flac(&[(3, &png)])).unwrap();
    let mut playback = crate::audio::local_file::prepare_decoder(&path).unwrap();
    assert_eq!(playback.info().artwork_count, 0);
    assert!(!playback.info().has_embedded_artwork);
    assert!(playback.next_chunk().unwrap().is_some());
    let diagnostics = crate::audio::decoder::symphonia::SymphoniaDecoder::open(&path).unwrap();
    assert_eq!(diagnostics.info().artwork_count, 1);
}

#[test]
fn artwork_sql_failure_preserves_successful_metadata_and_prevents_missing_sweep() {
    let f = Fixture::new();
    let path = f.music().join("a.flac");
    fs::write(&path, flac(&[])).unwrap();
    f.song("unseen.wav");
    let l = f.service();
    import(&f, &l);
    fs::remove_file(f.music().join("unseen.wav")).unwrap();
    let c = db::connect(&l.db_path).unwrap();
    c.execute_batch("CREATE TRIGGER reject_art BEFORE INSERT ON artworks BEGIN SELECT RAISE(ABORT,'injected artwork DB failure'); END;").unwrap();
    let png = picture(ImageFormat::Png, [99, 1, 1]);
    fs::write(&path, flac(&[(3, &png)])).unwrap();
    l.rescan(None).unwrap();
    loop {
        let s = l.scan_status().unwrap();
        if s.state == "failed" {
            assert_eq!(s.missing, 0);
            break;
        }
        assert!(matches!(s.state.as_str(), "scanning" | "cancelling"));
        std::thread::sleep(Duration::from_millis(2));
    }
    let t = l
        .query(LibraryQuery::default())
        .unwrap()
        .tracks
        .into_iter()
        .find(|t| t.file_name == "a.flac")
        .unwrap();
    assert_eq!(t.metadata_status, "ready");
    assert_eq!(t.artwork_status, "error");
    assert!(l.paths(&[t.id]).is_ok());
    assert_eq!(l.overview().unwrap().missing, 0);
    assert_eq!(count(&c, "artworks"), 0);
}
#[test]
fn oversized_embedded_image_is_artwork_error_while_text_metadata_and_playability_remain_ready() {
    let f = Fixture::new();
    let path = f.music().join("oversize.flac");
    let huge = vec![0; artwork::MAX_BYTES + 1];
    fs::write(&path, flac(&[(3, &huge)])).unwrap();
    let l = f.service();
    let s = import(&f, &l);
    let t = track(&l);
    assert_eq!(s.failed, 0);
    assert_eq!(s.artwork_errors, 1);
    assert_eq!(t.metadata_status, "ready");
    assert_eq!(t.title.as_deref(), Some("Original artwork test"));
    assert_eq!(t.artwork_status, "error");
    assert!(l.paths(&[t.id]).is_ok());
}

#[test]
fn cancellation_during_artwork_work_never_publishes_a_new_reference_or_sweeps_missing() {
    let f = Fixture::new();
    let path = f.music().join("a.flac");
    let png = picture(ImageFormat::Png, [11, 22, 33]);
    fs::write(&path, flac(&[(3, &png)])).unwrap();
    f.song("unseen.wav");
    let l = f.service();
    import(&f, &l);
    let c = db::connect(&l.db_path).unwrap();
    let before = meta(&c);
    let generation: i64 = c
        .query_row("SELECT sum(artwork_generation) FROM tracks", [], |r| {
            r.get(0)
        })
        .unwrap();
    fs::remove_file(f.music().join("unseen.wav")).unwrap();
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(l.covers.join("generation.lock"))
        .unwrap();
    lock.lock().unwrap();
    let job = l.reindex_artwork(None).unwrap();
    let start = Instant::now();
    while l.scan_status().unwrap().probed == 0 {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(l.cancel_scan(&job.job_id).unwrap().state, "cancelling");
    drop(lock);
    assert_eq!(wait(&l).state, "cancelled");
    assert_eq!(l.overview().unwrap().missing, 0);
    assert_eq!(meta(&c), before);
    assert_eq!(
        c.query_row("SELECT sum(artwork_generation) FROM tracks", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        generation
    );
}
