//! Opt-in muted native acceptance, using only explicitly marked generated fixtures.
//! cargo run --example task011_ac_native -- /generated/music /new/private/data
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
    c: &PlaybackCoordinator,
    expected: PlaybackState,
) -> Result<ScanStatus> {
    let start = Instant::now();
    let mut samples = 0;
    loop {
        let state = c.queue(Action::Status)?;
        assert_eq!(state.player.state, expected);
        assert!(state.last_error.is_none(), "{:?}", state.last_error);
        let s = l.scan_status()?;
        assert!(s.processed <= s.discovered);
        assert_eq!(s.processed, s.added + s.updated + s.unchanged + s.failed);
        samples += 1;
        if !["scanning", "cancelling"].contains(&s.state.as_str()) {
            println!(
                "native-scan {} samples={samples} elapsed-ms={}",
                serde_json::to_string(&s)?,
                start.elapsed().as_millis()
            );
            return Ok(s);
        }
        assert!(start.elapsed() < Duration::from_secs(60));
        thread::sleep(Duration::from_millis(5));
    }
}
fn main() -> Result<()> {
    let music = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("Pass marked generated fixture directory")?,
    );
    let data = PathBuf::from(
        std::env::args()
            .nth(2)
            .ok_or("Pass new private test data path")?,
    );
    assert_eq!(
        fs::read_to_string(music.join(".quiet-core-original-fixtures"))?,
        "Quiet Core Task 011 original generated test tones\n"
    );
    assert!(!data.exists(), "Use a new data directory");
    let song = walkdir::WalkDir::new(&music)
        .into_iter()
        .filter_map(|e| e.ok())
        .find(|e| e.path().extension().is_some_and(|e| e == "flac"))
        .ok_or("No FLAC fixture")?
        .into_path();
    let c = PlaybackCoordinator::new()?;
    c.volume(Action::Muted(true))?;
    c.queue(Action::Repeat(RepeatMode::All))?;
    c.queue(Action::Replace(vec![song.to_string_lossy().into_owned()]))?;
    let l = LibraryService::open(&data)?;
    l.start_scan(Some(&music))?;
    let first = wait(&l, &c, PlaybackState::Playing)?;
    assert_eq!(first.state, "completed");
    assert_eq!(first.failed, 0);
    assert!(first.added >= 500);
    let pause = c.queue(Action::Pause)?;
    l.rescan(None)?;
    let second = wait(&l, &c, PlaybackState::Paused)?;
    assert_eq!(second.state, "completed");
    assert_eq!(second.probed, 0);
    assert_eq!(second.unchanged, first.added);
    let paused = c.queue(Action::Status)?;
    assert_eq!(pause.player.session_id, paused.player.session_id);
    assert_eq!(pause.player.position_ms, paused.player.position_ms);
    c.queue(Action::Resume)?;
    let scan = l.rescan(None)?;
    l.cancel_scan(&scan.job_id)?;
    let cancelled = wait(&l, &c, PlaybackState::Playing)?;
    assert_eq!(cancelled.state, "cancelled");
    assert_eq!(cancelled.missing, 0);
    assert!(c.volume(Action::VolumeStatus)?.muted);
    c.queue(Action::Clear)?;
    println!("PASS: original generated audio on real muted output; import while Playing; unchanged rescan while Paused preserves session/position; cancellation while Playing; progress invariants.");
    Ok(())
}
