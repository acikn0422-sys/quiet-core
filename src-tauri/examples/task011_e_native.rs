//! Opt-in muted native artwork/backfill acceptance using generated fixtures only.
use quiet_core_lib::{
    audio::coordinator::{Action, PlaybackCoordinator},
    library::LibraryService,
    models::{library::ScanStatus, playback::PlaybackState, queue::RepeatMode},
};
use std::{
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn wait(
    l: &LibraryService,
    c: Option<&PlaybackCoordinator>,
    expected: PlaybackState,
    controls: Option<&str>,
) -> Result<ScanStatus> {
    let start = Instant::now();
    let mut samples = 0;
    let mut max_frames = 0;
    loop {
        if let Some(c) = c {
            let s = c.queue(Action::Status)?;
            assert_eq!(s.player.state, expected);
            assert!(s.last_error.is_none(), "{:?}", s.last_error);
            assert_eq!(s.player.underruns, 0);
            assert_eq!(s.player.missing_frames, 0);
            assert_eq!(s.player.backend_xruns, 0);
            max_frames = max_frames.max(s.player.rendered_frames);
            if samples == 2 {
                if let Some(song) = controls {
                    assert_eq!(
                        l.scan_status()?.state,
                        "scanning",
                        "Controls must overlap active backfill"
                    );
                    let pause = c.queue(Action::Pause)?;
                    thread::sleep(Duration::from_millis(25));
                    assert_eq!(
                        c.queue(Action::Status)?.player.position_ms,
                        pause.player.position_ms
                    );
                    c.queue(Action::Seek(500))?;
                    c.volume(Action::Volume(0.23))?;
                    c.volume(Action::Muted(true))?;
                    c.queue(Action::Append(vec![song.into()]))?;
                    let next = c.queue(Action::Next {
                        automatic_revision: None,
                    })?;
                    assert_eq!(next.player.state, PlaybackState::Playing); // Existing Next semantics start playback.
                    let v = c.volume(Action::VolumeStatus)?;
                    assert_eq!(v.volume, 0.23);
                    assert!(v.muted);
                    println!("PASS: pause/frozen position, paused seek, volume/mute, append and Next during artwork backfill");
                }
            }
        }
        let s = l.scan_status()?;
        samples += 1;
        if !["scanning", "cancelling"].contains(&s.state.as_str()) {
            println!("native-artwork {} samples={samples} max-rendered-frames={max_frames} observed-underruns=0 observed-xruns=0",serde_json::to_string(&s)?);
            return Ok(s);
        }
        assert!(start.elapsed() < Duration::from_secs(60));
        thread::sleep(Duration::from_millis(2));
    }
}
fn main() -> Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    let music = PathBuf::from(args.get(1).ok_or("generated music directory")?);
    let data = PathBuf::from(args.get(2).ok_or("new private data directory")?);
    assert_eq!(
        fs::read_to_string(music.join(".quiet-core-original-fixtures"))?,
        "Quiet Core Task 011 original generated test tones\n"
    );
    assert!(!data.exists());
    let song = walkdir::WalkDir::new(&music)
        .into_iter()
        .filter_map(|e| e.ok())
        .find(|e| e.path().extension().is_some_and(|e| e == "flac"))
        .ok_or("FLAC fixture")?
        .into_path()
        .to_string_lossy()
        .into_owned();
    let l = LibraryService::open(&data)?;
    l.start_scan(Some(&music))?;
    let first = wait(&l, None, PlaybackState::Stopped, None)?;
    assert_eq!(first.state, "completed");
    assert!(first.added >= 500);
    assert_eq!(first.failed, 0);
    let db = rusqlite::Connection::open(data.join("library.db"))?;
    db.execute(
        "UPDATE tracks SET artwork_version=0,artwork_status='pending'",
        [],
    )?;
    drop(db);
    // Force one real thumbnail regeneration while controls run alongside backfill.
    fs::remove_dir_all(data.join("cache/artwork/v1"))?;
    let c = PlaybackCoordinator::new()?;
    c.volume(Action::Muted(true))?;
    c.queue(Action::Repeat(RepeatMode::All))?;
    c.queue(Action::Replace(vec![song.clone()]))?;
    l.rescan(None)?;
    let backfill = wait(&l, Some(&c), PlaybackState::Playing, Some(&song))?;
    assert_eq!(backfill.state, "completed");
    assert_eq!(backfill.probed, first.added);
    assert_eq!(backfill.failed, 0);
    assert_eq!(backfill.artwork_errors, 0);
    assert_eq!(backfill.artwork_generated, 1);
    let pause = c.queue(Action::Pause)?;
    l.reindex_artwork(None)?;
    let forced = wait(&l, Some(&c), PlaybackState::Paused, None)?;
    assert_eq!(forced.probed, first.added);
    assert_eq!(forced.state, "completed");
    let paused = c.queue(Action::Status)?;
    assert_eq!(pause.player.session_id, paused.player.session_id);
    assert_eq!(pause.player.position_ms, paused.player.position_ms);
    l.rescan(None)?;
    let unchanged = wait(&l, Some(&c), PlaybackState::Paused, None)?;
    assert_eq!(unchanged.probed, 0);
    c.queue(Action::Resume)?;
    let job = l.reindex_artwork(None)?;
    l.cancel_scan(&job.job_id)?;
    let cancel = wait(&l, Some(&c), PlaybackState::Playing, None)?;
    assert_eq!(cancel.state, "cancelled");
    assert_eq!(cancel.missing, 0);
    c.queue(Action::Clear)?;
    println!("PASS: real muted output, v0 artwork backfill with controls, paused force reindex preserves position/session, unchanged zero probe, cancellation while playing");
    Ok(())
}
