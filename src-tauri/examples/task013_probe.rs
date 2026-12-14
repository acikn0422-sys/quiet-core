//! Opt-in native CoreAudio/CPAL engine evidence; does not assert human listening.
//! cargo run --example task013_probe -- /absolute/task013-a-fixtures
use cpal::traits::{DeviceTrait, HostTrait};
use quiet_core_lib::{
    audio::coordinator::{Action, PlaybackCoordinator},
    models::{
        playback::PlaybackState,
        queue::{QueueStatus, RepeatMode},
    },
};
use std::{
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};
fn snapshot(label: &str, s: &QueueStatus) {
    println!(
        "{label}: {}",
        serde_json::json!({"source":s.player.source.as_ref().map(|s|(s.sample_rate,s.channels)),"output":s.player.output,"state":s.player.state,"session":s.player.session_id,"positionMs":s.player.position_ms,"durationMs":s.player.duration_ms,"positionFrame":s.player.position_frame,"renderedFrames":s.player.rendered_frames,"eof":s.player.eof,"finished":s.player.finished,"underruns":s.player.underruns,"xruns":s.player.backend_xruns,"bufferedSamples":s.player.buffered_samples,"error":s.player.last_error,"history":s.history})
    );
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let host = cpal::default_host();
    for device in host.output_devices()? {
        println!(
            "device={} default={:?} supported={:?}",
            device.description()?.name(),
            device.default_output_config(),
            device.supported_output_configs()?.collect::<Vec<_>>()
        );
    }
    let Some(root) = std::env::args().nth(1).map(PathBuf::from) else {
        return Ok(());
    };
    let fallback = std::env::args().any(|s| s == "--fallback");
    let first = if fallback {
        "sine-32000.flac"
    } else {
        "sine-44100.flac"
    };
    let paths: Vec<_> = [first, "sine-48000.flac", first]
        .iter()
        .map(|p| root.join(p).to_string_lossy().into_owned())
        .collect();
    let c = PlaybackCoordinator::new()?;
    c.volume(Action::Volume(0.12))?;
    c.queue(Action::Replace(paths.clone()))?;
    thread::sleep(Duration::from_millis(200));
    let paused = c.queue(Action::Pause)?;
    snapshot("paused", &paused);
    thread::sleep(Duration::from_millis(150));
    let frozen = c.queue(Action::Status)?;
    assert_eq!(paused.player.position_frame, frozen.player.position_frame);
    assert_eq!(paused.player.rendered_frames, frozen.player.rendered_frames);
    c.queue(Action::Seek(1234))?;
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let s = c.queue(Action::Status)?;
        assert!(s.player.last_error.is_none(), "{:?}", s.player.last_error);
        if !s.player.seeking {
            assert_eq!(s.player.state, PlaybackState::Paused);
            assert!(s.player.position_ms.abs_diff(1234) <= 1);
            snapshot("paused-seek", &s);
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    c.queue(Action::Resume)?;
    c.queue(Action::Seek(500))?;
    thread::sleep(Duration::from_millis(200));
    snapshot("playing-seek", &c.queue(Action::Status)?);
    let stopped = c.queue(Action::Stop)?;
    assert_eq!(stopped.player.buffered_samples, 0);
    c.queue(Action::Replace(paths.clone()))?;
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut seen = None;
    loop {
        let s = c.queue(Action::Status)?;
        assert!(s.player.last_error.is_none(), "{:?}", s.player.last_error);
        if seen != s.player.session_id {
            snapshot("queue-transition", &s);
            seen = s.player.session_id.clone();
        }
        if s.player.state == PlaybackState::Stopped {
            snapshot("queue-final-eof", &s);
            assert!(s.player.finished && s.player.eof);
            assert_eq!(s.history.len(), 3);
            assert_eq!(s.player.position_ms, 2000);
            assert_eq!(
                s.player.rendered_frames,
                u64::from(s.player.output.as_ref().unwrap().sample_rate) * 2
            );
            break;
        }
        assert!(Instant::now() < deadline, "native EOF timed out");
        thread::sleep(Duration::from_millis(20));
    }
    c.queue(Action::Repeat(RepeatMode::All))?;
    c.queue(Action::Replace(paths))?;
    let mut previous = None;
    for _ in 0..12 {
        let s = c.queue(Action::Next {
            automatic_revision: None,
        })?;
        assert!(s.player.last_error.is_none());
        assert_eq!(s.player.state, PlaybackState::Playing);
        assert_ne!(previous, s.player.session_id);
        previous = s.player.session_id.clone();
    }
    let stopped = c.queue(Action::Stop)?;
    snapshot("rapid-next-stop", &stopped);
    assert_eq!(stopped.player.buffered_samples, 0);
    println!("NATIVE_ENGINE_PASS: actual reported device/config only; Bluetooth route switching and listening NOT VERIFIED.");
    Ok(())
}
