//! Original-fixture acceptance: scan, restart (separate process), mutate, native.
use quiet_core_lib::{
    audio::coordinator::{Action, PlaybackCoordinator},
    library::LibraryService,
    models::{library::LibraryQuery, playback::PlaybackState},
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn rows(l: &LibraryService) -> Result<Vec<quiet_core_lib::models::library::LibraryTrack>> {
    let mut tracks = vec![];
    for offset in [0, 200, 400, 600] {
        tracks.extend(
            l.query(LibraryQuery {
                limit: 200,
                offset,
                ..Default::default()
            })?
            .tracks,
        );
    }
    Ok(tracks)
}
fn scan(
    l: &LibraryService,
    root: Option<&Path>,
) -> Result<quiet_core_lib::models::library::ScanStatus> {
    l.start_scan(root)?;
    let start = Instant::now();
    let mut latencies = vec![];
    loop {
        let q = Instant::now();
        let _ = l.query(LibraryQuery {
            search: "synth".into(),
            ..Default::default()
        })?;
        latencies.push(q.elapsed().as_micros());
        let s = l.scan_status()?;
        if !["scanning", "cancelling"].contains(&s.state.as_str()) {
            assert_eq!(s.state, "completed", "{s:?}");
            latencies.sort();
            println!("scan-result {}", serde_json::to_string(&s)?);
            println!(
                "query-during-scan samples={} p95-us={} max-us={} wall-ms={}",
                latencies.len(),
                latencies[latencies.len() * 95 / 100],
                latencies.last().unwrap(),
                start.elapsed().as_millis()
            );
            return Ok(s);
        }
        assert!(start.elapsed() < Duration::from_secs(120));
        thread::sleep(Duration::from_millis(2));
    }
}
fn main() -> Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    let mode = args.get(1).ok_or("Pass scan/restart/mutate/native")?;
    let music = PathBuf::from(args.get(2).ok_or("Pass the generated music directory")?);
    let data = PathBuf::from(
        args.get(3)
            .ok_or("Pass the private test app-data directory")?,
    );
    let open = Instant::now();
    let l = LibraryService::open(&data)?;
    println!("library-open-ms={}", open.elapsed().as_millis());
    match mode.as_str() {
        "scan" => {
            assert_eq!(
                l.overview()?.tracks,
                0,
                "Use an empty private test database."
            );
            let first = scan(&l, Some(&music))?;
            assert_eq!(first.probed, 500);
            assert_eq!(first.errors, 0);
            let all = rows(&l)?;
            assert_eq!(all.len(), 500);
            assert_eq!(all.iter().map(|t| &t.id).collect::<HashSet<_>>().len(), 500);
            assert_eq!(
                all.iter()
                    .filter(|t| t.codec.as_deref() == Some("flac"))
                    .count(),
                250
            );
            assert_eq!(
                all.iter()
                    .filter(|t| t.codec.as_deref() == Some("mp3"))
                    .count(),
                250
            );
            for t in &all {
                assert!(t.title.as_ref().unwrap().starts_with("Synth track"));
                assert_eq!(t.artist, t.album_artist);
                assert_eq!(t.channels, Some(2));
                assert_eq!(t.sample_rate, Some(48000));
                assert!(t.duration_ms.unwrap() > 1900);
                assert!(!t.missing && t.last_error.is_none());
                assert!(t.cover_hash.is_some());
            }
            let hashes = all
                .iter()
                .map(|t| t.cover_hash.clone().unwrap())
                .collect::<HashSet<_>>();
            assert_eq!(hashes.len(), 1);
            let cover = hashes.iter().next().unwrap();
            assert!(std::path::Path::new(&l.cover(cover)?).is_file());
            assert_eq!(fs::read_dir(data.join("cache/artwork/v1"))?.count(), 1);
            assert_eq!(l.groups(true, "")?.len(), 10);
            assert_eq!(l.groups(false, "")?.len(), 10);
            assert_eq!(
                l.query(LibraryQuery {
                    search: "ARTIST 4".into(),
                    ..Default::default()
                })?
                .total,
                50
            );
            fs::write(data.join("baseline.json"),serde_json::to_vec(&all.iter().map(|t|serde_json::json!({"id":t.id,"path":t.path,"cover":t.cover_hash,"added":t.added_at})).collect::<Vec<_>>())?)?;
            let second = scan(&l, None)?;
            assert_eq!(second.probed, 0);
            assert_eq!(second.unchanged, 500);
            println!("PASS scan: 500 actual FLAC/MP3, tags, technical metadata, 10 albums/artists, one cover hash, search, pagination, zero-probe incremental rescan.");
        }
        "restart" => {
            assert_eq!(l.scan_status()?.state, "idle");
            assert_eq!(l.overview()?.available, 500);
            let baseline: Vec<serde_json::Value> =
                serde_json::from_slice(&fs::read(data.join("baseline.json"))?)?;
            let all = rows(&l)?;
            assert_eq!(all.len(), 500);
            for old in baseline {
                let t = all
                    .iter()
                    .find(|t| t.id == old["id"].as_str().unwrap())
                    .unwrap();
                assert_eq!(t.path, old["path"].as_str().unwrap());
                assert_eq!(t.cover_hash.as_deref(), old["cover"].as_str());
                assert_eq!(t.added_at, old["added"].as_i64().unwrap());
            }
            assert_eq!(l.groups(true, "")?.len(), 10);
            assert_eq!(
                l.query(LibraryQuery {
                    search: "中文".into(),
                    ..Default::default()
                })?
                .total,
                500
            );
            println!("PASS separate-process restart: 500 IDs/tags/covers and source folder persisted; idle, no source file probe or scan.");
        }
        "mutate" => {
            assert_eq!(
                fs::read_to_string(music.join(".quiet-core-original-fixtures"))?,
                "Quiet Core Task 011 original generated test tones\n",
                "Mutation acceptance requires disposable original test fixtures."
            );
            let old = rows(&l)?
                .into_iter()
                .find(|t| t.file_name.starts_with("000 "))
                .unwrap();
            let source = PathBuf::from(&old.path);
            let mut bytes = fs::read(&source)?;
            let before = b"Synth track 000";
            let at = bytes
                .windows(before.len())
                .position(|w| w == before)
                .unwrap();
            bytes[at..at + before.len()].copy_from_slice(b"Edited song 000");
            thread::sleep(Duration::from_millis(2));
            fs::write(&source, bytes)?;
            let all = rows(&l)?;
            let donor = all
                .iter()
                .find(|t| t.file_name.starts_with("002 "))
                .unwrap();
            fs::copy(&donor.path, music.join("new-added.flac"))?;
            let missing = all
                .iter()
                .find(|t| t.file_name.starts_with("001 "))
                .unwrap();
            let hidden = music.parent().unwrap().join("hidden-001.mp3");
            assert!(!hidden.exists());
            fs::rename(&missing.path, &hidden)?;
            fs::write(
                music.join("broken.mp3"),
                b"Not music. Original negative fixture.",
            )?;
            let s = scan(&l, None)?;
            assert_eq!(s.probed, 3);
            assert_eq!(s.unchanged, 498);
            assert_eq!(s.missing, 1);
            assert_eq!(s.errors, 1);
            let all = rows(&l)?;
            assert_eq!(all.len(), 502);
            let changed = all.iter().find(|t| t.id == old.id).unwrap();
            assert_eq!(changed.title.as_deref(), Some("Edited song 000"));
            assert_eq!(changed.added_at, old.added_at);
            assert_eq!(
                l.query(LibraryQuery {
                    search: "edited song".into(),
                    ..Default::default()
                })?
                .total,
                1
            );
            assert_eq!(l.overview()?.available, 500);
            fs::rename(hidden, &missing.path)?;
            fs::remove_file(music.join("broken.mp3"))?;
            let s = scan(&l, None)?;
            assert_eq!(s.probed, 0);
            assert_eq!(s.unchanged, 501);
            assert_eq!(l.overview()?.available, 501);
            println!("PASS mutations: stable ID on modified tags, added file, missing file, isolated bad media, restored file, zero-probe recovery.");
        }
        "native" => {
            let all = rows(&l)?;
            let a = all
                .iter()
                .find(|t| {
                    t.codec.as_deref() == Some("flac") && !t.missing && t.last_error.is_none()
                })
                .unwrap();
            let b = all
                .iter()
                .find(|t| t.codec.as_deref() == Some("mp3") && !t.missing && t.last_error.is_none())
                .unwrap();
            let coordinator = PlaybackCoordinator::new()?;
            coordinator.volume(Action::Volume(0.12))?;
            coordinator.volume(Action::Muted(true))?;
            let paths = l.paths(&[a.id.clone(), b.id.clone(), a.id.clone()])?;
            let start = coordinator.queue(Action::Replace(paths))?;
            assert_ne!(start.entries[0].id, start.entries[2].id);
            let paused = coordinator.queue(Action::Pause)?;
            thread::sleep(Duration::from_millis(150));
            let held = coordinator.queue(Action::Status)?;
            assert_eq!(paused.player.position_ms, held.player.position_ms);
            let appended =
                coordinator.queue(Action::Append(l.paths(std::slice::from_ref(&b.id))?))?;
            assert_eq!(paused.player.session_id, appended.player.session_id);
            assert_eq!(appended.player.state, PlaybackState::Paused);
            coordinator.queue(Action::Resume)?;
            coordinator.queue(Action::Seek(
                start.player.duration_ms.saturating_sub(10) as i64
            ))?;
            thread::sleep(Duration::from_millis(900));
            let next = coordinator.queue(Action::Status)?;
            assert_eq!(next.player.current_file.as_deref(), Some(b.path.as_str()));
            assert_eq!(next.player.state, PlaybackState::Playing);
            assert!(coordinator.volume(Action::VolumeStatus)?.muted);
            coordinator.queue(Action::Clear)?;
            println!("PASS native library→existing Queue/Player: FLAC/MP3, duplicate entry IDs, pause clock, append preserves session, seek-near-EOF advances, mute retained.");
        }
        _ => return Err("Unknown phase".into()),
    }
    Ok(())
}
