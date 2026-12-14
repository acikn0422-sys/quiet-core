//! Non-realtime actor: the only application owner of queue policy and engine controls.
//! CPAL publishes atomics; this worker observes EOF/drain every 10 ms without React.
use super::{
    playback::{Player, PlayerError, PreparedFile},
    queue::{Candidate, PlaybackQueue},
    test_tone::AudioOutputState,
};
use crate::models::{
    audio::TestToneStatus,
    media::DecodeError,
    playback::{PlaybackState, PlaybackStatus, VolumeStatus},
    queue::{QueueEntryId, QueueStatus, RepeatMode, SessionId},
};
use std::{
    collections::HashSet,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::Duration,
};

#[derive(Clone)]
pub struct LibraryTicket {
    clock: Arc<AtomicU64>,
    revision: u64,
}
impl LibraryTicket {
    pub fn check(&self) -> Result<(), DecodeError> {
        if self.clock.load(Ordering::SeqCst) == self.revision {
            Ok(())
        } else {
            Err(DecodeError::new(
                "cancelled",
                "A newer playback action replaced this request.",
            ))
        }
    }
}
use crate::models::library_playback::{LibraryQueueMode, LibraryQueueTrack, MAX_LIBRARY_BATCH};
pub enum Action {
    LibraryBatch {
        tracks: Vec<LibraryQueueTrack>,
        mode: LibraryQueueMode,
        start: usize,
        ticket: LibraryTicket,
    },
    Replace(Vec<String>),
    Append(Vec<String>),
    PlayEntry(QueueEntryId),
    PlayNext(QueueEntryId),
    Remove(QueueEntryId),
    Move(QueueEntryId, usize),
    Clear,
    Next {
        automatic_revision: Option<u64>,
    },
    Previous,
    Shuffle(bool),
    Repeat(RepeatMode),
    Pause,
    Resume,
    Stop,
    Seek(i64),
    SeekForSession {
        position_ms: i64,
        session_id: String,
    },
    Status,
    Volume(f32),
    Muted(bool),
    VolumeStatus,
    StartTone,
    StopTone,
    ToneStatus,
    Shutdown,
}
pub enum Reply {
    Queue(Box<QueueStatus>),
    Volume(VolumeStatus),
    Tone(TestToneStatus),
}
struct Request {
    action: Action,
    cancel_revision: u64,
    automatic_revision: u64,
    reply: Sender<Result<Reply, DecodeError>>,
}

pub struct PlaybackCoordinator {
    sender: Sender<Request>,
    worker: Mutex<Option<JoinHandle<()>>>,
    cancellation: Arc<AtomicU64>,
    automatic_revision: Arc<AtomicU64>,
    player: Arc<Player>,
    library_intent: Arc<AtomicU64>,
}
impl PlaybackCoordinator {
    pub fn new() -> Result<Self, String> {
        let player = Arc::new(Player::default());
        let (sender, receiver) = mpsc::channel();
        let cancellation = Arc::new(AtomicU64::new(0));
        let automatic_revision = Arc::new(AtomicU64::new(0));
        let mut worker = Worker::new(
            NativeEngine {
                player: Arc::clone(&player),
                tone: AudioOutputState::default(),
            },
            Arc::clone(&cancellation),
            Arc::clone(&automatic_revision),
        );
        let handle = std::thread::Builder::new()
            .name("quiet-core-coordinator".into())
            .spawn(move || worker.run(receiver))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            sender,
            worker: Mutex::new(Some(handle)),
            cancellation,
            automatic_revision,
            player,
            library_intent: Arc::new(AtomicU64::new(0)),
        })
    }
    pub fn library_ticket(&self, replace: bool) -> LibraryTicket {
        let revision = if replace {
            self.library_intent.fetch_add(1, Ordering::SeqCst) + 1
        } else {
            self.library_intent.load(Ordering::SeqCst)
        };
        LibraryTicket {
            clock: Arc::clone(&self.library_intent),
            revision,
        }
    }
    pub fn request(&self, action: Action) -> Result<Reply, DecodeError> {
        if matches!(
            action,
            Action::Replace(_)
                | Action::PlayEntry(_)
                | Action::Next { .. }
                | Action::Previous
                | Action::Stop
                | Action::Clear
                | Action::Shutdown
                | Action::StartTone
        ) {
            self.library_intent.fetch_add(1, Ordering::SeqCst);
        }
        if matches!(action, Action::Stop | Action::Clear | Action::Shutdown) {
            self.cancellation.fetch_add(1, Ordering::SeqCst);
            self.player.cancel_pending_load();
        }
        let (reply, response) = mpsc::channel();
        self.sender
            .send(Request {
                action,
                reply,
                cancel_revision: self.cancellation.load(Ordering::SeqCst),
                automatic_revision: self.automatic_revision.load(Ordering::SeqCst),
            })
            .map_err(|_| {
                DecodeError::new("player_unavailable", "Playback coordinator has stopped.")
            })?;
        response.recv().map_err(|_| {
            DecodeError::new(
                "worker_failed",
                "Playback coordinator did not return a result.",
            )
        })?
    }
    pub fn queue(&self, action: Action) -> Result<QueueStatus, DecodeError> {
        match self.request(action)? {
            Reply::Queue(s) => Ok(*s),
            _ => Err(DecodeError::new(
                "worker_failed",
                "Unexpected coordinator result.",
            )),
        }
    }
    pub fn volume(&self, action: Action) -> Result<VolumeStatus, DecodeError> {
        match self.request(action)? {
            Reply::Volume(s) => Ok(s),
            _ => Err(DecodeError::new(
                "worker_failed",
                "Unexpected coordinator result.",
            )),
        }
    }
    pub fn tone(&self, action: Action) -> Result<TestToneStatus, DecodeError> {
        match self.request(action)? {
            Reply::Tone(s) => Ok(s),
            _ => Err(DecodeError::new(
                "worker_failed",
                "Unexpected coordinator result.",
            )),
        }
    }
}
impl Drop for PlaybackCoordinator {
    fn drop(&mut self) {
        let _ = self.request(Action::Shutdown);
        if let Ok(mut handle) = self.worker.lock() {
            if let Some(worker) = handle.take() {
                let _ = worker.join();
            }
        }
    }
}

// A small engine boundary permits deterministic coordinator race tests. NativeEngine
// always delegates to the existing Player/PlaybackSession/decoder/ring/CPAL chain.
trait Engine: Send {
    type Prepared;
    fn canonical(&mut self, path: &str) -> Result<String, PlayerError>;
    fn prepare(&mut self, path: &str) -> Result<Self::Prepared, PlayerError>;
    fn play(&mut self, prepared: Self::Prepared) -> Result<PlaybackStatus, PlayerError>;
    fn status(&mut self) -> Result<PlaybackStatus, PlayerError>;
    fn stop(&mut self) -> Result<(), PlayerError>;
    fn select_stopped(&mut self, path: Option<&str>) -> Result<(), PlayerError>;
    fn pause(&mut self) -> Result<(), PlayerError>;
    fn resume(&mut self) -> Result<(), PlayerError>;
    fn seek(&mut self, ms: i64) -> Result<(), PlayerError>;
    fn volume(&mut self, action: &Action) -> Result<VolumeStatus, PlayerError>;
    fn tone(&mut self, action: &Action) -> Result<TestToneStatus, PlayerError>;
}
struct NativeEngine {
    player: Arc<Player>,
    tone: AudioOutputState,
}
impl Engine for NativeEngine {
    type Prepared = PreparedFile;
    fn canonical(&mut self, path: &str) -> Result<String, PlayerError> {
        let decoder =
            super::local_file::prepare_decoder(Path::new(path)).map_err(PlayerError::Open)?;
        Ok(super::decoder::StreamingDecoder::info(&decoder)
            .path
            .clone())
    }
    fn prepare(&mut self, path: &str) -> Result<PreparedFile, PlayerError> {
        PreparedFile::open(Path::new(path))
    }
    fn play(&mut self, prepared: PreparedFile) -> Result<PlaybackStatus, PlayerError> {
        self.tone.stop().map_err(PlayerError::Backend)?;
        self.player.play_prepared(prepared)
    }
    fn status(&mut self) -> Result<PlaybackStatus, PlayerError> {
        self.player.status()
    }
    fn stop(&mut self) -> Result<(), PlayerError> {
        self.player.stop().map(|_| ())
    }
    fn select_stopped(&mut self, path: Option<&str>) -> Result<(), PlayerError> {
        self.player.select_stopped(path)
    }
    fn pause(&mut self) -> Result<(), PlayerError> {
        self.player.pause().map(|_| ())
    }
    fn resume(&mut self) -> Result<(), PlayerError> {
        self.player.resume().map(|_| ())
    }
    fn seek(&mut self, ms: i64) -> Result<(), PlayerError> {
        self.player.seek(ms).map(|_| ())
    }
    fn volume(&mut self, action: &Action) -> Result<VolumeStatus, PlayerError> {
        match action {
            Action::Volume(v) => self.player.set_volume(*v),
            Action::Muted(m) => self.player.set_muted(*m),
            _ => self.player.volume_status(),
        }
    }
    fn tone(&mut self, action: &Action) -> Result<TestToneStatus, PlayerError> {
        match action {
            Action::StartTone => self.tone.start(),
            Action::StopTone => self.tone.stop(),
            _ => self.tone.status(),
        }
        .map_err(PlayerError::Backend)
    }
}

struct Worker<E: Engine> {
    engine: E,
    queue: PlaybackQueue,
    active_session: Option<SessionId>,
    cancellation: Arc<AtomicU64>,
    automatic_revision: Arc<AtomicU64>,
    warnings: Vec<String>,
    failed_round: HashSet<QueueEntryId>,
    last_error: Option<String>,
}
impl<E: Engine> Worker<E> {
    fn new(engine: E, cancellation: Arc<AtomicU64>, automatic_revision: Arc<AtomicU64>) -> Self {
        Self {
            engine,
            queue: PlaybackQueue::default(),
            active_session: None,
            cancellation,
            automatic_revision,
            warnings: vec![],
            failed_round: HashSet::new(),
            last_error: None,
        }
    }
    fn run(&mut self, receiver: Receiver<Request>) {
        loop {
            match receiver.recv_timeout(Duration::from_millis(10)) {
                Ok(request) => {
                    if matches!(request.action, Action::Shutdown) {
                        self.active_session = None;
                        let _ = self.engine.stop();
                        let _ = self.engine.tone(&Action::StopTone);
                        let _ = request
                            .reply
                            .send(self.snapshot().map(|s| Reply::Queue(Box::new(s))));
                        break;
                    }
                    let result = self.execute(
                        request.action,
                        request.cancel_revision,
                        request.automatic_revision,
                    );
                    let _ = request.reply.send(result);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => (),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let _ = self.engine.stop();
                    break;
                }
            }
            self.tick();
        }
    }
    fn snapshot(&mut self) -> Result<QueueStatus, DecodeError> {
        let mut s = self
            .queue
            .snapshot(self.engine.status().map_err(PlayerError::into_open_error)?);
        s.warnings = self.warnings.clone();
        s.last_error = self.last_error.clone();
        s.automatic_revision = self.automatic_revision.load(Ordering::SeqCst);
        Ok(s)
    }
    fn cancelled(&self, revision: u64) -> Result<(), PlayerError> {
        if self.cancellation.load(Ordering::SeqCst) != revision {
            Err(PlayerError::Cancelled)
        } else {
            Ok(())
        }
    }
    fn validate_batch(
        &mut self,
        paths: Vec<String>,
        revision: u64,
    ) -> Result<Vec<String>, PlayerError> {
        if paths.is_empty() {
            return Err(PlayerError::Open(DecodeError::new(
                "empty_queue",
                "Choose at least one audio file.",
            )));
        }
        let mut canonical = vec![];
        for path in paths {
            self.cancelled(revision)?;
            canonical.push(self.engine.canonical(&path)?);
        }
        self.cancelled(revision)?;
        Ok(canonical)
    }
    fn execute(
        &mut self,
        action: Action,
        revision: u64,
        automatic_revision: u64,
    ) -> Result<Reply, DecodeError> {
        let result = self.apply(action, revision, automatic_revision);
        result.map_err(PlayerError::into_open_error)
    }
    fn apply(
        &mut self,
        action: Action,
        revision: u64,
        automatic_revision: u64,
    ) -> Result<Reply, PlayerError> {
        match action {
            Action::LibraryBatch {
                tracks,
                mode,
                start,
                ticket,
            } => {
                ticket.check().map_err(PlayerError::Open)?;
                self.cancelled(revision)?;
                if tracks.is_empty()
                    || tracks.len() > MAX_LIBRARY_BATCH
                    || start >= tracks.len()
                    || (mode == LibraryQueueMode::Next && tracks.len() != 1)
                    || (mode != LibraryQueueMode::Replace
                        && self.queue.entries.len() + tracks.len() > MAX_LIBRARY_BATCH)
                {
                    return Err(PlayerError::Open(DecodeError::new(
                        "library_selection",
                        "Queue limit is 5000 tracks; Play Next accepts one track.",
                    )));
                }
                // The library worker already checked every canonical path and fingerprint.
                // Only the chosen track's decoder/output is prepared here, using the original engine.
                let mut plan = self.queue.clone();
                if mode == LibraryQueueMode::Replace {
                    plan.clear();
                }
                let offset = plan.entries.len();
                plan.append(tracks.iter().map(|t| t.path.clone()).collect());
                for (entry, track) in plan.entries[offset..].iter_mut().zip(tracks) {
                    entry.display_name = track.summary.title.clone();
                    entry.library = Some(track.summary);
                }
                let id = plan.entries[offset + start].id.clone();
                match mode {
                    LibraryQueueMode::Replace => {
                        let candidate = plan.select(&id)?;
                        let prepared = self.engine.prepare(&plan.entry(&id)?.path)?;
                        ticket.check().map_err(PlayerError::Open)?;
                        self.start(plan, candidate, Some(prepared), revision)?;
                        self.failed_round.clear();
                    }
                    LibraryQueueMode::Next => {
                        plan.play_next(&id)?;
                        self.queue = plan;
                    }
                    LibraryQueueMode::Append => {
                        self.queue = plan;
                    }
                }
            }
            Action::Replace(paths) => {
                // Preflight the entire batch and first output before altering A or its queue.
                let paths = self.validate_batch(paths, revision)?;
                let mut plan = self.queue.clone();
                plan.replace(paths);
                let first = plan.next_candidate(false).ok_or(PlayerError::Unavailable)?;
                let prepared = self.engine.prepare(&plan.entry(&first.id)?.path)?;
                self.cancelled(revision)?;
                self.start(plan, first, Some(prepared), revision)?;
                self.failed_round.clear();
            }
            Action::Append(paths) => {
                let paths = self.validate_batch(paths, revision)?;
                self.queue.append(paths);
            }
            Action::PlayEntry(id) => {
                let mut plan = self.queue.clone();
                let c = plan.select(&id)?;
                self.start(plan, c, None, revision)?;
                self.failed_round.clear();
            }
            Action::PlayNext(id) => self.queue.play_next(&id)?,
            Action::Move(id, index) => self.queue.move_entry(&id, index)?,
            Action::Remove(id) => {
                let is_current = self.queue.current_entry.as_deref() == Some(&id);
                self.queue.entry(&id)?;
                if is_current {
                    self.active_session = None;
                    self.engine.select_stopped(None)?;
                }
                self.queue.remove(&id)?;
            }
            Action::Clear => {
                self.active_session = None;
                self.engine.select_stopped(None)?;
                self.queue.clear();
                self.failed_round.clear();
                self.last_error = None;
                self.warnings.clear();
            }
            Action::Stop => {
                self.active_session = None;
                self.engine.stop()?;
            }
            Action::Pause => self.engine.pause()?,
            Action::Resume => self.engine.resume()?,
            Action::Seek(ms) => self.engine.seek(ms)?,
            Action::SeekForSession {
                position_ms,
                session_id,
            } => {
                // Check inside the existing FIFO, atomically with respect to Next/EOF.
                // A stale UI gesture is a no-op, not an error on the replacement track.
                if self.active_session.as_deref() == Some(session_id.as_str())
                    && self.engine.status()?.session_id.as_deref() == Some(session_id.as_str())
                {
                    self.engine.seek(position_ms)?;
                }
            }
            Action::Next {
                automatic_revision: expected,
            } => {
                // FIFO manual Next commands each advance. Only an intervening automatic
                // transition invalidates their intent, preventing Next+EOF from skipping B.
                let expected = expected.unwrap_or(automatic_revision);
                if expected == self.automatic_revision.load(Ordering::SeqCst) {
                    self.failed_round.clear();
                    self.advance(false, revision)?;
                }
            }
            Action::Previous => {
                let status = self.engine.status()?;
                if self.active_session.is_some() && status.position_ms > 3000 {
                    self.engine.seek(0)?; // Same session, including Paused.
                } else if let Some(c) = self.queue.previous_candidate() {
                    self.start(self.queue.clone(), c, None, revision)?;
                } else if self.active_session.is_some() {
                    self.engine.seek(0)?;
                } else if let Some(id) = self.queue.current_entry.clone() {
                    let mut plan = self.queue.clone();
                    let c = plan.select(&id)?;
                    self.start(plan, c, None, revision)?;
                }
            }
            Action::Shuffle(enabled) => self.queue.set_shuffle(enabled),
            Action::Repeat(mode) => self.queue.set_repeat(mode),
            action @ (Action::Volume(_) | Action::Muted(_) | Action::VolumeStatus) => {
                return self.engine.volume(&action).map(Reply::Volume)
            }
            action @ (Action::StartTone | Action::StopTone | Action::ToneStatus) => {
                if matches!(action, Action::StartTone) {
                    self.active_session = None;
                    self.engine.stop()?;
                }
                return self.engine.tone(&action).map(Reply::Tone);
            }
            Action::Status | Action::Shutdown => (),
        }
        self.snapshot()
            .map(|s| Reply::Queue(Box::new(s)))
            .map_err(PlayerError::Open)
    }
    fn start(
        &mut self,
        mut plan: PlaybackQueue,
        c: Candidate,
        prepared: Option<E::Prepared>,
        revision: u64,
    ) -> Result<(), PlayerError> {
        let prepared = match prepared {
            Some(p) => p,
            None => self.engine.prepare(&plan.entry(&c.id)?.path)?,
        };
        self.cancelled(revision)?;
        self.active_session = None;
        match self.engine.play(prepared) {
            Ok(status) => {
                if let Some(path) = &status.current_file {
                    if let Some(entry) = plan.entries.iter_mut().find(|entry| entry.id == c.id) {
                        entry.path = path.clone();
                    }
                }
                plan.started(c);
                self.queue = plan;
                self.active_session = status.session_id;
                self.last_error = None;
                self.warnings.clear();
                Ok(())
            }
            Err(error) => {
                // The engine may have released A before stream startup failed. Restore
                // the stopped selection to the last successfully selected queue entry.
                let path = self
                    .queue
                    .current_entry
                    .as_ref()
                    .and_then(|id| self.queue.entry(id).ok())
                    .map(|e| e.path.clone());
                self.engine.select_stopped(path.as_deref())?;
                self.last_error = Some(error.to_string());
                Err(error)
            }
        }
    }
    fn advance(&mut self, natural: bool, revision: u64) -> Result<(), PlayerError> {
        let mut plan = self.queue.clone();
        let mut candidate = plan.next_candidate(natural);
        let mut tried = self.failed_round.clone();
        let mut warnings = if tried.is_empty() {
            vec![]
        } else {
            self.warnings.clone()
        };
        while let Some(c) = candidate {
            if !tried.insert(c.id.clone()) {
                break;
            }
            let name = plan.entry(&c.id)?.display_name.clone();
            match self.start(plan.clone(), c.clone(), None, revision) {
                Ok(()) => {
                    self.warnings = warnings;
                    return Ok(());
                }
                Err(e) if is_track_error(&e) => {
                    self.failed_round.insert(c.id.clone());
                    warnings.push(format!("Skipped {name}: {e}"));
                    plan.rejected(&c);
                    candidate = plan.next_candidate(false); // Repeat One cannot trap a failed file.
                }
                Err(e) => {
                    self.active_session = None;
                    self.engine.stop()?;
                    self.last_error = Some(e.to_string());
                    self.warnings = warnings;
                    return Err(e);
                }
            }
            if tried.len() >= plan.entries.len() {
                break;
            }
        }
        self.active_session = None;
        self.engine.stop()?;
        self.warnings = warnings;
        if !tried.is_empty() {
            let e = PlayerError::Open(DecodeError::new(
                "queue_exhausted",
                "No playable entry remains in this queue round.",
            ));
            self.last_error = Some(e.to_string());
            return Err(e);
        }
        Ok(())
    }
    fn track_finished(&mut self, session_id: &str, revision: u64) {
        if self.active_session.as_deref() != Some(session_id) {
            return;
        }
        self.failed_round.clear();
        self.warnings.clear();
        self.active_session = None; // Consume once before any I/O, including failed advance.
        self.automatic_revision.fetch_add(1, Ordering::SeqCst);
        let _ = self.advance(true, revision);
    }
    fn tick(&mut self) {
        let Some(active) = self.active_session.clone() else {
            return;
        };
        match self.engine.status() {
            Ok(s) if s.last_error.is_some() => {
                self.active_session = None;
                let error = s.last_error.unwrap();
                if is_track_error(&PlayerError::Backend(error.clone())) {
                    if let Some(id) = self.queue.current_entry.clone() {
                        self.failed_round.insert(id);
                    }
                    self.warnings
                        .push(format!("Skipped failed playback: {error}"));
                    self.automatic_revision.fetch_add(1, Ordering::SeqCst);
                    let _ = self.advance(false, self.cancellation.load(Ordering::SeqCst));
                } else {
                    self.last_error = Some(error);
                    let _ = self.engine.stop(); // Global output failures stop, without traversal.
                }
            }
            Ok(s)
                if s.finished
                    && s.eof
                    && s.buffered_samples == 0
                    && s.finished_session_id.as_deref() == Some(&active) =>
            {
                self.track_finished(&active, self.cancellation.load(Ordering::SeqCst));
            }
            Ok(s) if s.state == PlaybackState::Stopped => {
                self.active_session = None;
            }
            Err(e) => {
                self.active_session = None;
                self.last_error = Some(e.to_string());
                let _ = self.engine.stop();
            }
            _ => (),
        }
    }
}
fn is_track_error(error: &PlayerError) -> bool {
    match error {
        PlayerError::Open(e) => !matches!(
            e.code.as_str(),
            "no_compatible_output"
                | "output_config_unavailable"
                | "device_unavailable"
                | "stream_init_failed"
                | "resampling_init_failed"
                | "resampling_failed"
                | "unsupported_channels"
                | "cancelled"
                | "busy"
                | "player_unavailable"
        ),
        PlayerError::Backend(e) => [
            "decode_failed:",
            "unexpected_eof:",
            "corrupt_media:",
            "file_io:",
            "permission_denied:",
            "verification_failed:",
        ]
        .iter()
        .any(|prefix| e.starts_with(prefix)),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
