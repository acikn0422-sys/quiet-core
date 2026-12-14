use super::*;
use crate::models::playback::VolumeStatus;
use std::time::Instant;

#[derive(Clone)]
struct Observation {
    status: Arc<Mutex<PlaybackStatus>>,
    attempts: Arc<Mutex<Vec<String>>>,
    bad: Arc<Mutex<HashSet<String>>>,
    global_failure: Arc<AtomicU64>,
}
struct MockEngine {
    observed: Observation,
    next: u64,
    volume: VolumeStatus,
}
impl MockEngine {
    fn new() -> Self {
        Self {
            observed: Observation {
                status: Arc::new(Mutex::new(PlaybackStatus::default())),
                attempts: Arc::new(Mutex::new(vec![])),
                bad: Arc::new(Mutex::new(HashSet::new())),
                global_failure: Arc::new(AtomicU64::new(0)),
            },
            next: 0,
            volume: VolumeStatus {
                volume: 0.72,
                muted: true,
                effective_gain: 0.0,
                gain_db: None,
                revision: 0,
            },
        }
    }
}
impl Observation {
    fn finished(&self, id: &str) {
        let mut s = self.status.lock().unwrap();
        s.finished = true;
        s.eof = true;
        s.state = PlaybackState::Stopped;
        s.finished_session_id = Some(id.into());
        s.session_id = None;
        s.buffered_samples = 0;
    }
}
impl Engine for MockEngine {
    type Prepared = String;
    fn canonical(&mut self, path: &str) -> Result<String, PlayerError> {
        if path == "folder" {
            return Err(PlayerError::Open(DecodeError::new(
                "not_a_file",
                "Folders are not supported.",
            )));
        }
        Ok(path.into())
    }
    fn prepare(&mut self, path: &str) -> Result<String, PlayerError> {
        self.observed.attempts.lock().unwrap().push(path.into());
        if self.observed.global_failure.load(Ordering::SeqCst) != 0 {
            return Err(PlayerError::Open(DecodeError::new(
                "no_compatible_output",
                "Device unavailable",
            )));
        }
        if self.observed.bad.lock().unwrap().contains(path) {
            return Err(PlayerError::Open(DecodeError::new(
                "file_not_found",
                "Source disappeared",
            )));
        }
        Ok(path.into())
    }
    fn play(&mut self, path: String) -> Result<PlaybackStatus, PlayerError> {
        self.next += 1;
        let s = PlaybackStatus {
            state: PlaybackState::Playing,
            current_file: Some(path),
            session_id: Some(format!("s-{}", self.next)),
            duration_ms: 10_000,
            ..Default::default()
        };
        *self.observed.status.lock().unwrap() = s.clone();
        Ok(s)
    }
    fn status(&mut self) -> Result<PlaybackStatus, PlayerError> {
        Ok(self.observed.status.lock().unwrap().clone())
    }
    fn stop(&mut self) -> Result<(), PlayerError> {
        let mut s = self.observed.status.lock().unwrap();
        s.state = PlaybackState::Stopped;
        s.session_id = None;
        Ok(())
    }
    fn select_stopped(&mut self, path: Option<&str>) -> Result<(), PlayerError> {
        self.stop()?;
        *self.observed.status.lock().unwrap() = PlaybackStatus {
            current_file: path.map(str::to_owned),
            ..Default::default()
        };
        Ok(())
    }
    fn pause(&mut self) -> Result<(), PlayerError> {
        self.observed.status.lock().unwrap().state = PlaybackState::Paused;
        Ok(())
    }
    fn resume(&mut self) -> Result<(), PlayerError> {
        self.observed.status.lock().unwrap().state = PlaybackState::Playing;
        Ok(())
    }
    fn seek(&mut self, ms: i64) -> Result<(), PlayerError> {
        self.observed.status.lock().unwrap().position_ms = ms.max(0) as u64;
        Ok(())
    }
    fn volume(&mut self, action: &Action) -> Result<VolumeStatus, PlayerError> {
        match action {
            Action::Volume(v) => self.volume.volume = *v,
            Action::Muted(m) => self.volume.muted = *m,
            _ => (),
        }
        Ok(self.volume)
    }
    fn tone(&mut self, _: &Action) -> Result<TestToneStatus, PlayerError> {
        Err(PlayerError::Unavailable)
    }
}
fn worker() -> Worker<MockEngine> {
    Worker::new(
        MockEngine::new(),
        Arc::new(AtomicU64::new(0)),
        Arc::new(AtomicU64::new(0)),
    )
}
fn run(w: &mut Worker<MockEngine>, action: Action) -> QueueStatus {
    let revision = w.automatic_revision.load(Ordering::SeqCst);
    match w.execute(action, 0, revision).unwrap() {
        Reply::Queue(s) => *s,
        _ => panic!("expected queue"),
    }
}
fn replace(w: &mut Worker<MockEngine>, n: usize) -> QueueStatus {
    run(
        w,
        Action::Replace((0..n).map(|i| format!("/{i}.wav")).collect()),
    )
}
fn next(w: &mut Worker<MockEngine>) -> QueueStatus {
    run(
        w,
        Action::Next {
            automatic_revision: None,
        },
    )
}

#[test]
fn eof_manual_next_both_orders_duplicate_and_stale_events_advance_once() {
    for eof_first in [false, true] {
        let mut w = worker();
        let a = replace(&mut w, 3);
        let session = a.player.session_id.unwrap();
        let expected = a.automatic_revision;
        w.engine.observed.finished(&session);
        if eof_first {
            w.tick();
        }
        let s = run(
            &mut w,
            Action::Next {
                automatic_revision: Some(expected),
            },
        );
        w.track_finished(&session, 0);
        w.track_finished(&session, 0);
        w.tick();
        assert_eq!(s.player.current_file.as_deref(), Some("/1.wav"));
        assert_eq!(w.queue.current_entry, Some(a.entries[1].id.clone()));
        assert_eq!(w.queue.history.len(), 2);
    }
}
#[test]
fn rapid_manual_next_is_fifo_and_sessions_are_unique() {
    let mut w = worker();
    replace(&mut w, 5);
    run(&mut w, Action::Repeat(RepeatMode::All));
    let mut sessions = HashSet::new();
    for i in 1..=100 {
        let s = next(&mut w);
        assert_eq!(s.player.current_file, Some(format!("/{}.wav", i % 5)));
        assert!(sessions.insert(s.player.session_id.unwrap()));
    }
    assert_eq!(w.queue.history.len(), 101);
}
#[test]
fn previous_threshold_uses_engine_clock_pause_restart_and_history_forward() {
    let mut w = worker();
    replace(&mut w, 3);
    let b = next(&mut w);
    run(&mut w, Action::Pause);
    w.engine.observed.status.lock().unwrap().position_ms = 3001;
    let restarted = run(&mut w, Action::Previous);
    assert_eq!(restarted.player.state, PlaybackState::Paused);
    assert_eq!(restarted.player.position_ms, 0);
    assert_eq!(restarted.player.session_id, b.player.session_id);
    w.engine.observed.status.lock().unwrap().position_ms = 3000;
    let a = run(&mut w, Action::Previous);
    assert_eq!(a.player.current_file.as_deref(), Some("/0.wav"));
    assert_eq!(a.player.state, PlaybackState::Playing);
    assert_ne!(a.player.session_id, b.player.session_id);
    assert_eq!(next(&mut w).current_entry, b.current_entry);
    assert_eq!(w.engine.volume.volume, 0.72);
    assert!(w.engine.volume.muted);
}
#[test]
fn stop_keeps_queue_remove_current_and_clear_retire_session_and_selection() {
    let mut w = worker();
    let a = replace(&mut w, 3);
    let old = a.player.session_id.unwrap();
    let stopped = run(&mut w, Action::Stop);
    assert_eq!(stopped.entries.len(), 3);
    assert_eq!(stopped.current_entry, a.current_entry);
    assert!(stopped.player.session_id.is_none());
    w.track_finished(&old, 0);
    let removed = run(&mut w, Action::Remove(a.current_entry.unwrap()));
    assert_eq!(removed.entries.len(), 2);
    assert!(removed.current_entry.is_none() && removed.player.current_file.is_none());
    let b = next(&mut w);
    assert_eq!(b.player.current_file.as_deref(), Some("/1.wav"));
    let old = b.player.session_id.unwrap();
    let cleared = run(&mut w, Action::Clear);
    w.track_finished(&old, 0);
    assert!(
        cleared.entries.is_empty()
            && cleared.current_entry.is_none()
            && cleared.player.current_file.is_none()
    );
}
#[test]
fn append_modes_reorder_shuffle_and_legacy_replace_keep_state_consistent() {
    let mut w = worker();
    let a = replace(&mut w, 3);
    run(&mut w, Action::Pause);
    let appended = run(&mut w, Action::Append(vec!["/0.wav".into()]));
    assert_eq!(appended.player.session_id, a.player.session_id);
    assert_eq!(appended.player.state, PlaybackState::Paused);
    assert_ne!(appended.entries[0].id, appended.entries[3].id);
    run(&mut w, Action::Shuffle(true));
    run(&mut w, Action::Repeat(RepeatMode::One));
    let moved = run(&mut w, Action::Move(appended.entries[3].id.clone(), 1));
    assert_eq!(moved.player.session_id, a.player.session_id);
    let b = run(&mut w, Action::Replace(vec!["/legacy-B.mp3".into()]));
    assert_eq!(b.entries.len(), 1);
    assert_eq!(b.current_entry, Some(b.entries[0].id.clone()));
    assert_eq!(b.player.current_file, Some(b.entries[0].path.clone()));
    assert!(b.shuffle);
    assert_eq!(b.repeat, RepeatMode::One);
}
#[test]
fn invalid_replace_batch_preserves_a_and_stop_cancels_queued_load() {
    let mut w = worker();
    let a = replace(&mut w, 2);
    assert!(w
        .execute(
            Action::Replace(vec!["/B.wav".into(), "folder".into()]),
            0,
            0
        )
        .is_err());
    assert_eq!(w.snapshot().unwrap().player.session_id, a.player.session_id);
    w.cancellation.store(1, Ordering::SeqCst);
    assert_eq!(
        w.execute(Action::Replace(vec!["/B.wav".into()]), 0, 0)
            .err()
            .unwrap()
            .code,
        "cancelled"
    );
    assert_eq!(w.queue.entries.len(), 2);
}
#[test]
fn failed_entries_are_skipped_bounded_once_and_global_errors_stop_immediately() {
    let mut w = worker();
    let a = replace(&mut w, 4);
    w.engine
        .observed
        .bad
        .lock()
        .unwrap()
        .extend(["/1.wav".into(), "/2.wav".into()]);
    w.engine
        .observed
        .finished(a.player.session_id.as_ref().unwrap());
    w.tick();
    let s = w.snapshot().unwrap();
    assert_eq!(s.player.current_file.as_deref(), Some("/3.wav"));
    assert_eq!(s.warnings.len(), 2);
    assert_eq!(s.history.len(), 2);
    run(&mut w, Action::Repeat(RepeatMode::All));
    w.engine
        .observed
        .bad
        .lock()
        .unwrap()
        .extend(["/0.wav".into(), "/3.wav".into()]);
    let before = w.engine.observed.attempts.lock().unwrap().len();
    assert_eq!(
        w.execute(
            Action::Next {
                automatic_revision: None
            },
            0,
            s.automatic_revision
        )
        .err()
        .unwrap()
        .code,
        "queue_exhausted"
    );
    let attempts = w.engine.observed.attempts.lock().unwrap()[before..].to_vec();
    assert_eq!(attempts.len(), 4);
    assert_eq!(attempts.iter().collect::<HashSet<_>>().len(), 4);
    assert!(w.active_session.is_none());
    drop(w);
    let mut w = worker();
    replace(&mut w, 10);
    w.engine.observed.global_failure.store(1, Ordering::SeqCst);
    let before = w.engine.observed.attempts.lock().unwrap().len();
    assert_eq!(
        w.execute(
            Action::Next {
                automatic_revision: None
            },
            0,
            0
        )
        .err()
        .unwrap()
        .code,
        "no_compatible_output"
    );
    assert_eq!(w.engine.observed.attempts.lock().unwrap().len(), before + 1);
    assert!(w.active_session.is_none());
}
#[test]
fn eof_requires_ring_drain_and_seek_to_eof_advances_with_new_session() {
    let mut w = worker();
    let a = replace(&mut w, 3);
    {
        let mut s = w.engine.observed.status.lock().unwrap();
        s.eof = true;
        s.buffered_samples = 20;
    }
    w.tick();
    assert_eq!(w.queue.current_entry, a.current_entry);
    run(&mut w, Action::Seek(9999));
    w.engine
        .observed
        .finished(a.player.session_id.as_ref().unwrap());
    w.tick();
    let b = w.snapshot().unwrap();
    assert_eq!(b.player.current_file.as_deref(), Some("/1.wav"));
    assert_eq!(b.player.position_ms, 0);
    assert_ne!(b.player.session_id, a.player.session_id);
}
#[test]
fn actor_automatically_plays_a_b_c_without_any_frontend_status_requests() {
    let mut w = worker();
    let observed = w.engine.observed.clone();
    let (sender, receiver) = mpsc::channel();
    let handle = std::thread::spawn(move || w.run(receiver));
    let (reply, response) = mpsc::channel();
    sender
        .send(Request {
            action: Action::Replace(vec!["/A.wav".into(), "/B.flac".into(), "/C.mp3".into()]),
            cancel_revision: 0,
            automatic_revision: 0,
            reply,
        })
        .unwrap();
    response
        .recv_timeout(Duration::from_secs(1))
        .unwrap()
        .unwrap();
    for (from, to) in [("/A.wav", "/B.flac"), ("/B.flac", "/C.mp3")] {
        let s = observed.status.lock().unwrap().clone();
        assert_eq!(s.current_file.as_deref(), Some(from));
        observed.finished(s.session_id.as_ref().unwrap());
        let deadline = Instant::now() + Duration::from_secs(1);
        while observed.status.lock().unwrap().current_file.as_deref() != Some(to) {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let s = observed.status.lock().unwrap().clone();
    observed.finished(s.session_id.as_ref().unwrap());
    drop(sender);
    handle.join().unwrap();
    assert_eq!(
        observed.status.lock().unwrap().state,
        PlaybackState::Stopped
    );
}

#[test]
fn runtime_file_failures_skip_but_one_failed_round_stops_and_device_failure_does_not_traverse() {
    let mut w = worker();
    replace(&mut w, 3);
    run(&mut w, Action::Repeat(RepeatMode::All));
    for i in 0..3 {
        let s = w.snapshot().unwrap();
        assert_eq!(s.player.current_file, Some(format!("/{i}.wav")));
        w.engine.observed.status.lock().unwrap().last_error =
            Some("corrupt_media: later packet damaged".into());
        w.tick();
    }
    assert!(w.active_session.is_none());
    assert!(w.last_error.as_ref().unwrap().contains("queue_exhausted"));
    assert_eq!(w.engine.observed.attempts.lock().unwrap().len(), 3);
    let mut w = worker();
    let a = replace(&mut w, 3);
    w.engine.observed.status.lock().unwrap().last_error = Some("Audio device disconnected".into());
    w.tick();
    assert_eq!(w.queue.current_entry, a.current_entry);
    assert!(w.active_session.is_none());
    assert_eq!(w.engine.observed.attempts.lock().unwrap().len(), 1);
}

fn library_batch(n: usize, start: usize, mode: LibraryQueueMode) -> Action {
    use crate::models::library_query::TrackSummary;
    Action::LibraryBatch {
        tracks: (0..n)
            .map(|i| LibraryQueueTrack {
                path: format!("/{i}.wav"),
                file_size: 0,
                mtime_ns: 0,
                summary: TrackSummary {
                    id: format!("t-{i}"),
                    title: format!("Song {i}"),
                    artist: "日本語".into(),
                    album: "Album".into(),
                    album_artist: "Artist".into(),
                    album_key: "a1:test".into(),
                    artist_key: "r1:test".into(),
                    duration_ms: Some(10000),
                    disc_number: Some(1),
                    track_number: Some(i as u64 + 1),
                    artwork: None,
                    available: true,
                    availability: "available".into(),
                    date_added: 1234,
                },
            })
            .collect(),
        mode,
        start,
        ticket: LibraryTicket {
            clock: Arc::new(AtomicU64::new(1)),
            revision: 1,
        },
    }
}
#[test]
fn g6_start_in_full_context_then_eof_and_stale_eof_is_ignored() {
    let mut w = worker();
    let status = run(&mut w, library_batch(250, 150, LibraryQueueMode::Replace));
    assert_eq!(status.entries.len(), 250);
    assert_eq!(status.current_entry, Some(status.entries[150].id.clone()));
    assert_eq!(status.entries[150].library.as_ref().unwrap().id, "t-150");
    let old = status.player.session_id.unwrap();
    w.engine.observed.finished(&old);
    w.tick();
    let next = w.snapshot().unwrap();
    assert_eq!(next.current_entry, Some(next.entries[151].id.clone()));
    w.track_finished(&old, 0);
    assert_eq!(w.snapshot().unwrap().current_entry, next.current_entry);
}
#[test]
fn g6_append_next_duplicate_path_identity_and_failure_protect_session() {
    let mut w = worker();
    let original = run(&mut w, library_batch(3, 0, LibraryQueueMode::Replace));
    let appended = run(&mut w, library_batch(1, 0, LibraryQueueMode::Append));
    assert_eq!(appended.player.session_id, original.player.session_id);
    assert_ne!(appended.entries[0].id, appended.entries[3].id);
    let priority = run(&mut w, library_batch(1, 0, LibraryQueueMode::Next));
    assert_eq!(priority.player.session_id, original.player.session_id);
    assert_eq!(
        next(&mut w).current_entry,
        Some(priority.entries[4].id.clone())
    );
    let before = w.snapshot().unwrap();
    w.engine
        .observed
        .bad
        .lock()
        .unwrap()
        .insert("/2.wav".into());
    assert!(w
        .execute(library_batch(3, 2, LibraryQueueMode::Replace), 0, 0)
        .is_err());
    let after = w.snapshot().unwrap();
    assert_eq!(after.entries, before.entries);
    assert_eq!(after.player.session_id, before.player.session_id);
}
#[test]
fn g6_newer_intent_and_stop_invalidate_slow_resolution() {
    let mut w = worker();
    replace(&mut w, 2);
    let before = w.snapshot().unwrap();
    let mut action = library_batch(250, 150, LibraryQueueMode::Replace);
    if let Action::LibraryBatch { ref mut ticket, .. } = action {
        ticket.clock.store(2, Ordering::SeqCst);
    }
    assert_eq!(w.execute(action, 0, 0).err().unwrap().code, "cancelled");
    assert_eq!(
        w.snapshot().unwrap().player.session_id,
        before.player.session_id
    );
    for i in [5, 20, 150] {
        run(&mut w, library_batch(250, i, LibraryQueueMode::Replace));
    }
    let after = w.snapshot().unwrap();
    assert_eq!(after.player.current_file.as_deref(), Some("/150.wav"));
    assert_eq!(after.history.len(), 1);
    w.cancellation.store(1, Ordering::SeqCst);
    assert!(w
        .execute(library_batch(250, 100, LibraryQueueMode::Replace), 0, 0)
        .is_err());
    assert_eq!(w.snapshot().unwrap().current_entry, after.current_entry);
}

#[test]
fn session_bound_seek_accepts_same_session_and_preserves_paused_state() {
    let mut w = worker();
    let q = replace(&mut w, 2);
    let session_id = q.player.session_id.unwrap();
    run(&mut w, Action::Pause);
    let s = run(
        &mut w,
        Action::SeekForSession {
            position_ms: 4200,
            session_id: session_id.clone(),
        },
    );
    assert_eq!(s.player.position_ms, 4200);
    assert_eq!(s.player.state, PlaybackState::Paused);
    assert_eq!(s.player.session_id.as_deref(), Some(session_id.as_str()));
    assert_eq!(s.current_entry, q.current_entry);
}

#[test]
fn session_bound_seek_never_moves_next_previous_stop_or_eof_replacement() {
    for transition in 0..4 {
        let mut w = worker();
        let q = replace(&mut w, 3);
        let old = q.player.session_id.unwrap();
        match transition {
            0 => {
                next(&mut w);
            }
            1 => {
                next(&mut w);
                run(&mut w, Action::Previous);
            }
            2 => {
                run(&mut w, Action::Stop);
            }
            _ => {
                w.engine.observed.finished(&old);
                w.tick();
            }
        }
        let before = w.snapshot().unwrap();
        let after = run(
            &mut w,
            Action::SeekForSession {
                position_ms: 9000,
                session_id: old,
            },
        );
        assert_eq!(after.player.position_ms, before.player.position_ms);
        assert_eq!(after.player.session_id, before.player.session_id);
        assert_eq!(after.current_entry, before.current_entry);
        assert_eq!(after.history, before.history);
        assert_eq!(after.last_error, before.last_error);
    }
}

#[test]
fn output_adaptation_failures_do_not_trigger_bad_track_queue_skips() {
    for code in [
        "no_compatible_output",
        "output_config_unavailable",
        "device_unavailable",
        "stream_init_failed",
        "resampling_init_failed",
        "resampling_failed",
        "unsupported_channels",
    ] {
        assert!(!super::is_track_error(&PlayerError::Open(
            crate::models::media::DecodeError::new(code, "output failed")
        )));
        assert!(!super::is_track_error(&PlayerError::Backend(format!(
            "{code}: output failed"
        ))));
    }
}
