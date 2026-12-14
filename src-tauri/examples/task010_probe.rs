//! Explicit opt-in hardware acceptance: original local generated fixtures only.
//! cargo run --example task010_probe -- /absolute/path/to/fixtures/local
use quiet_core_lib::{
    audio::coordinator::{Action, PlaybackCoordinator},
    models::{
        playback::PlaybackState,
        queue::{QueueStatus, RepeatMode},
    },
};
use std::{path::PathBuf, sync::Arc, thread, time::Duration};
fn sleep(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}
fn trace(label: &str, s: &QueueStatus) {
    println!(
        "{label}: {}",
        serde_json::json!({"file":s.player.current_file,"state":s.player.state,"session":s.player.session_id,"positionMs":s.player.position_ms,"durationMs":s.player.duration_ms,"history":s.history,"currentEntry":s.current_entry,"eof":s.player.eof,"drained":s.player.finished,"renderedFrames":s.player.rendered_frames,"underruns":s.player.underruns,"xruns":s.player.backend_xruns,"error":s.last_error,"warnings":s.warnings})
    );
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("Pass the local fixture directory")?,
    );
    let paths: Vec<_> = [
        "generated-stereo.wav",
        "generated-stereo.flac",
        "generated-stereo.mp3",
    ]
    .iter()
    .map(|name| root.join(name).to_string_lossy().into_owned())
    .collect();
    let c = Arc::new(PlaybackCoordinator::new()?);
    c.volume(Action::Volume(0.12))?;
    c.volume(Action::Muted(false))?;
    let a = c.queue(Action::Replace(paths.clone()))?;
    trace("natural-start", &a);
    assert_eq!(a.player.state, PlaybackState::Playing);
    assert!(a.player.session_id.is_some());
    // No status IPC/poll/frontend during all three natural EOF transitions.
    sleep(8500);
    let end = c.queue(Action::Status)?;
    trace("no-poll-natural-A-B-C", &end);
    assert_eq!(
        end.history,
        end.entries.iter().map(|e| e.id.clone()).collect::<Vec<_>>()
    );
    assert_eq!(end.player.current_file.as_deref(), Some(paths[2].as_str()));
    assert_eq!(end.player.state, PlaybackState::Stopped);
    assert!(end.player.eof && end.player.finished);
    assert!(end.last_error.is_none());
    assert!(end.player.rendered_frames > 90_000);
    assert_eq!(c.volume(Action::VolumeStatus)?.volume, 0.12);
    c.volume(Action::Muted(true))?;
    let a = c.queue(Action::Replace(paths.clone()))?;
    let paused = c.queue(Action::Pause)?;
    let position = paused.player.position_ms;
    sleep(150);
    let frozen = c.queue(Action::Status)?;
    assert_eq!(frozen.player.position_ms, position);
    let b = c.queue(Action::Next {
        automatic_revision: None,
    })?;
    trace("paused-next-starts-B", &b);
    assert_eq!(b.player.state, PlaybackState::Playing);
    assert_ne!(b.player.session_id, a.player.session_id);
    assert!(b.player.position_ms < 500);
    let v = c.volume(Action::VolumeStatus)?;
    assert_eq!(v.volume, 0.12);
    assert!(v.muted);
    let previous = c.queue(Action::Previous)?;
    assert_eq!(previous.current_entry, a.current_entry);
    let forward = c.queue(Action::Next {
        automatic_revision: None,
    })?;
    assert_eq!(forward.current_entry, b.current_entry);
    c.queue(Action::Pause)?;
    let before = c.queue(Action::Status)?;
    c.queue(Action::Append(vec![paths[0].clone()]))?;
    let after = c.queue(Action::Status)?;
    assert_eq!(before.player.session_id, after.player.session_id);
    assert_eq!(after.player.state, PlaybackState::Paused);
    c.queue(Action::Resume)?;
    c.queue(Action::Seek(
        after.player.duration_ms.saturating_sub(10) as i64
    ))?;
    sleep(900);
    let near = c.queue(Action::Status)?;
    trace("seek-near-EOF", &near);
    assert_eq!(near.player.current_file.as_deref(), Some(paths[2].as_str()));
    // Concurrent commands submit while one session is current; each manual Next is FIFO.
    c.queue(Action::Repeat(RepeatMode::All))?;
    let mut handles = vec![];
    for _ in 0..12 {
        let c = Arc::clone(&c);
        handles.push(thread::spawn(move || {
            c.queue(Action::Next {
                automatic_revision: None,
            })
        }));
    }
    for handle in handles {
        handle.join().unwrap()?;
    }
    let rapid = c.queue(Action::Status)?;
    trace("12-concurrent-next", &rapid);
    assert!(rapid.last_error.is_none());
    let stopped = c.queue(Action::Stop)?;
    assert_eq!(stopped.entries.len(), 4);
    let selected = stopped.current_entry.clone().unwrap();
    let removed = c.queue(Action::Remove(selected))?;
    assert!(removed.current_entry.is_none() && removed.player.current_file.is_none());
    let clear = c.queue(Action::Clear)?;
    assert!(clear.entries.is_empty());

    // Real authoritative >3s Previous while paused keeps the same session.
    let long = root.join("task006-pause-48k.wav");
    if long.exists() {
        c.queue(Action::Repeat(RepeatMode::Off))?;
        c.queue(Action::Replace(vec![long.to_string_lossy().into_owned()]))?;
        sleep(3400);
        let paused = c.queue(Action::Pause)?;
        assert!(paused.player.position_ms > 3000);
        let restart = c.queue(Action::Previous)?;
        assert_eq!(restart.player.state, PlaybackState::Paused);
        assert_eq!(restart.player.session_id, paused.player.session_id);
        sleep(200);
        let held = c.queue(Action::Status)?;
        trace("paused-previous-after-3s", &held);
        assert_eq!(held.player.position_ms, 0);
        assert!(!held.player.seeking);
    }
    c.queue(Action::Repeat(RepeatMode::One))?;
    let one = c.queue(Action::Replace(vec![paths[0].clone()]))?;
    sleep(2700);
    let repeated = c.queue(Action::Status)?;
    trace("single-repeat-one", &repeated);
    assert_eq!(one.current_entry, repeated.current_entry);
    assert_ne!(one.player.session_id, repeated.player.session_id);
    assert_eq!(repeated.player.state, PlaybackState::Playing);
    assert_eq!(
        c.queue(Action::Next {
            automatic_revision: None
        })?
        .player
        .state,
        PlaybackState::Stopped
    );
    c.queue(Action::Repeat(RepeatMode::Off))?;
    let private =
        std::env::temp_dir().join(format!("quiet-core-task010-probe-{}", std::process::id()));
    std::fs::create_dir_all(&private)?;
    let disappearing = private.join("disappearing-B.flac");
    std::fs::copy(&paths[1], &disappearing)?;
    c.queue(Action::Replace(vec![
        paths[0].clone(),
        disappearing.to_string_lossy().into_owned(),
        paths[2].clone(),
    ]))?;
    std::fs::remove_file(&disappearing)?;
    sleep(2800);
    let skipped = c.queue(Action::Status)?;
    trace("deleted-B-auto-skips-to-C", &skipped);
    assert_eq!(
        skipped.player.current_file.as_deref(),
        Some(paths[2].as_str())
    );
    assert_eq!(skipped.warnings.len(), 1);
    c.queue(Action::Clear)?;
    std::fs::remove_dir(&private)?;
    println!("PASS: real native engine, WAV/FLAC/MP3 EOF without frontend polling, pause/next/history/seek, retained volume/mute, concurrent Next, remove and clear.");
    Ok(())
}
