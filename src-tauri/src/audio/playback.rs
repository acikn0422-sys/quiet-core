//! Player owns the control plane. Loading builds outside the mutex and is cancellable.
pub use super::player_state::PlayerError;
use super::{
    buffer::{self, PlaybackSignals},
    clock::{frames_to_ms, ms_to_frames},
    conversion::PcmConverter,
    decoder::{symphonia::SymphoniaDecoder, StreamingDecoder},
    gain::{gain_to_db, SharedGain, VolumeSettings},
    output,
    player_state::SharedPlaybackState,
};
use crate::models::{
    media::{AudioFileInfo, DecodedChunk, DecoderDiagnostics, SeekDiagnostics},
    playback::{PlaybackState, PlaybackStatus, VolumeStatus},
};
use cpal::traits::StreamTrait;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
        Arc, Mutex, MutexGuard,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub struct Player {
    inner: Mutex<PlayerControl>,
    opening: AtomicBool,
}
#[derive(Default)]
struct PlayerControl {
    volume: VolumeSettings,
    shared_gain: SharedGain,
    volume_revision: u64,
    session: Option<PlaybackSession>,
    state: SharedPlaybackState,
    current_file: Option<PathBuf>,
    session_id: Option<String>,
    last_error: Option<String>,
    loading: Option<Arc<PlaybackSignals>>,
    generation: u64,
    last: PlaybackStatus,
}
/// A generation owns its own atomics: a cancelled build cannot stop a newer session.
pub(crate) struct LoadRequest {
    generation: u64,
    path: PathBuf,
    prepared: Option<PreparedFile>,
    signals: Arc<PlaybackSignals>,
}
/// An open reservation keeps the existing session alive throughout file/device validation.
pub(crate) struct OpenPermit<'a> {
    player: &'a Player,
    generation: u64,
}
pub(crate) struct PreparedFile {
    path: PathBuf,
    decoder: SymphoniaDecoder,
    selected: output::FileOutput,
    converter: PcmConverter,
}
impl PreparedFile {
    pub(crate) fn open(path: &Path) -> Result<Self, PlayerError> {
        let decoder = super::local_file::prepare_decoder(path).map_err(PlayerError::Open)?;
        let source = decoder.info();
        let sample_rate = source.sample_rate.filter(|r| *r > 0).ok_or_else(|| {
            PlayerError::Open(crate::models::media::DecodeError::new(
                "decode_failed",
                "No usable source sample rate.",
            ))
        })?;
        let channels = source
            .channels
            .and_then(|n| u16::try_from(n).ok())
            .filter(|n| *n > 0)
            .ok_or_else(|| {
                PlayerError::Open(crate::models::media::DecodeError::new(
                    "decode_failed",
                    "No usable source channel count.",
                ))
            })?;
        let selected =
            output::select_file_output(sample_rate, channels).map_err(PlayerError::Open)?;
        // Allocate/validate before replacing the current session, off the realtime path.
        let converter = PcmConverter::new(selected.negotiated.pcm).map_err(PlayerError::Open)?;
        Ok(Self {
            path: PathBuf::from(&source.path),
            decoder,
            selected,
            converter,
        })
    }
}
impl OpenPermit<'_> {
    pub(crate) fn commit(
        &self,
        prepared: PreparedFile,
        before_replace: impl FnOnce() -> Result<(), PlayerError>,
    ) -> Result<LoadRequest, PlayerError> {
        let mut control = self.player.lock()?;
        if control.generation != self.generation {
            return Err(PlayerError::Cancelled);
        }
        before_replace()?;
        let mut request = Player::begin_load(&mut control, &prepared.path)?;
        request.prepared = Some(prepared);
        Ok(request)
    }
}
impl Drop for OpenPermit<'_> {
    fn drop(&mut self) {
        self.player.opening.store(false, Ordering::Release);
    }
}
pub struct PlaybackSession {
    stream: Option<cpal::Stream>,
    decoder_thread: Option<JoinHandle<()>>,
    signals: Arc<PlaybackSignals>,
    outcome: Arc<Mutex<DecodeOutcome>>,
    initial: PlaybackStatus,
    decoder_control: Sender<DecoderCommand>,
}
#[derive(Default)]
struct DecodeOutcome {
    error: Option<String>,
    diagnostics: DecoderDiagnostics,
    last_seek: Option<SeekDiagnostics>,
}

enum DecoderCommand {
    Seek { target_frame: u64, generation: u64 },
    Stop,
}

impl Player {
    fn lock(&self) -> Result<MutexGuard<'_, PlayerControl>, PlayerError> {
        self.inner.lock().map_err(|_| PlayerError::Unavailable)
    }
    pub fn play(&self, path: &Path) -> Result<PlaybackStatus, PlayerError> {
        let permit = self.begin_open()?;
        let prepared = PreparedFile::open(path)?;
        let request = permit.commit(prepared, || Ok(()))?;
        self.complete_play(request)
    }
    pub(crate) fn play_prepared(
        &self,
        prepared: PreparedFile,
    ) -> Result<PlaybackStatus, PlayerError> {
        let permit = self.begin_open()?;
        let request = permit.commit(prepared, || Ok(()))?;
        self.complete_play(request)
    }
    /// Cancellation publishes only to Loading, never waits or joins. The coordinator
    /// still serializes the actual Stop/queue mutation on its worker.
    pub(crate) fn cancel_pending_load(&self) {
        if let Ok(mut control) = self.lock() {
            control.generation = control.generation.wrapping_add(1);
            if let Some(signals) = &control.loading {
                signals.stop.store(true, Ordering::Release);
            }
        }
    }
    pub(crate) fn select_stopped(&self, path: Option<&str>) -> Result<(), PlayerError> {
        self.stop()?;
        let mut control = self.lock()?;
        control.current_file = path.map(PathBuf::from);
        control.last = PlaybackStatus::default();
        control.last_error = None;
        Ok(())
    }
    /// Old diagnostic entrypoint; formal control is play().
    pub fn start(&self, path: &Path) -> Result<PlaybackStatus, String> {
        self.play(path).map_err(|e| e.to_string())
    }
    pub(crate) fn begin_open(&self) -> Result<OpenPermit<'_>, PlayerError> {
        self.opening
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| PlayerError::Busy)?;
        match self.lock() {
            Ok(mut control) => {
                control.reconcile();
                if control.loading.is_some() {
                    self.opening.store(false, Ordering::Release);
                    return Err(PlayerError::Busy);
                }
                Ok(OpenPermit {
                    player: self,
                    generation: control.generation,
                })
            }
            Err(error) => {
                self.opening.store(false, Ordering::Release);
                Err(error)
            }
        }
    }
    #[cfg(test)]
    fn prepare_play(&self, path: &Path) -> Result<LoadRequest, PlayerError> {
        Self::begin_load(&mut *self.lock()?, path)
    }
    fn begin_load(control: &mut PlayerControl, path: &Path) -> Result<LoadRequest, PlayerError> {
        control.reconcile();
        control.stop();
        control.generation = control.generation.wrapping_add(1);
        let signals = Arc::new(PlaybackSignals {
            gain: control.shared_gain.clone(),
            ..Default::default()
        });
        signals.state.begin_loading()?;
        control.state = signals.state.clone();
        control.current_file = Some(path.to_owned());
        control.session_id = Some(format!(
            "s-{:016x}",
            NEXT_SESSION.fetch_add(1, Ordering::Relaxed)
        ));
        control.last_error = None;
        control.last = PlaybackStatus::default();
        control.loading = Some(Arc::clone(&signals));
        Ok(LoadRequest {
            generation: control.generation,
            path: path.to_owned(),
            prepared: None,
            signals,
        })
    }
    pub(crate) fn complete_play(
        &self,
        request: LoadRequest,
    ) -> Result<PlaybackStatus, PlayerError> {
        let built = PlaybackSession::build(
            &request.path,
            request.prepared,
            Arc::clone(&request.signals),
        );
        let mut control = self.lock()?;
        let current = control.generation == request.generation
            && control
                .loading
                .as_ref()
                .is_some_and(|signals| Arc::ptr_eq(signals, &request.signals));
        if !current {
            // Release the control lock before potentially joining this obsolete build.
            drop(control);
            drop(built);
            return Err(PlayerError::Cancelled);
        }
        control.loading = None;
        match built {
            Ok(mut session) => {
                session.initial.session_id = control.session_id.clone();
                let result = session.start_output().and_then(|_| {
                    session.check_failure()?;
                    control.state.start_playing()
                });
                if let Err(error) = result {
                    let cleanup = session.shutdown();
                    control.last = session.snapshot();
                    control.state.stop();
                    control.session_id = None;
                    control.last_error = Some(cleanup.unwrap_or_else(|| error.to_string()));
                    return Err(error);
                }
                control.session = Some(session);
                Ok(control.status())
            }
            Err(error) => {
                control.state.stop();
                control.session_id = None;
                control.last_error = Some(error.to_string());
                Err(error)
            }
        }
    }
    pub fn pause(&self) -> Result<PlaybackStatus, PlayerError> {
        let mut control = self.lock()?;
        control.reconcile();
        control.state.pause()?;
        if let Some(session) = &control.session {
            // Wait only on the control thread, never in RT. After this acknowledgement,
            // all consumed-frame counters are frozen until resume.
            let deadline = Instant::now() + Duration::from_secs(2);
            while session.signals.rendering.load(Ordering::SeqCst) {
                if Instant::now() >= deadline {
                    control.last_error = Some(
                        "Audio callback did not acknowledge pause within two seconds.".to_owned(),
                    );
                    control.stop();
                    return Err(PlayerError::Backend(
                        control.last_error.clone().unwrap_or_default(),
                    ));
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        if let Some(session) = &control.session {
            let position = session
                .signals
                .clock
                .position(session.stream.as_ref().map(|s| s.now()), false);
            session
                .signals
                .clock
                .frozen_frame
                .store(position.frame, Ordering::SeqCst);
        }
        Ok(control.status())
    }
    pub fn resume(&self) -> Result<PlaybackStatus, PlayerError> {
        let mut control = self.lock()?;
        control.reconcile();
        if control.state.load() != PlaybackState::Paused {
            return Err(PlayerError::InvalidTransition {
                operation: "resume",
                state: control.state.load(),
            });
        }
        if let Some(session) = &control.session {
            session.signals.clock.resume();
        }
        control.state.resume()?;
        Ok(control.status())
    }
    /// Asynchronous generation handshake: newest accepted request wins, including prefill.
    /// Status stays Playing/Paused while seeking; Stop never waits for a seek handshake.
    pub fn seek(&self, position_ms: i64) -> Result<PlaybackStatus, PlayerError> {
        let mut control = self.lock()?;
        control.reconcile();
        let state = control.state.load();
        if !matches!(state, PlaybackState::Playing | PlaybackState::Paused) {
            return Err(PlayerError::InvalidTransition {
                operation: "seek",
                state,
            });
        }
        let session = control.session.as_ref().ok_or(PlayerError::Unavailable)?;
        let signals = &session.signals;
        let duration = signals.clock.duration_frames.load(Ordering::SeqCst);
        if duration == 0 {
            return Err(PlayerError::Backend(
                "Cannot seek until the source duration is known.".to_owned(),
            ));
        }
        let target_frame = ms_to_frames(
            position_ms,
            signals.clock.sample_rate.load(Ordering::SeqCst),
            duration,
        );
        let generation = signals
            .seek_requested
            .load(Ordering::SeqCst)
            .checked_add(1)
            .ok_or_else(|| {
                PlayerError::Backend(
                    "Seek generation limit reached; play the file again.".to_owned(),
                )
            })?;
        signals
            .seek_target_frame
            .store(target_frame, Ordering::SeqCst);
        signals.seek_requested.store(generation, Ordering::SeqCst);
        // Publish the silence gate, then let a pre-existing terminal callback finish.
        // Future callbacks see the gate and cannot race EOF against seek acceptance.
        let deadline = Instant::now() + Duration::from_secs(2);
        while signals.rendering.load(Ordering::SeqCst) {
            if Instant::now() >= deadline {
                control.last_error = Some("Audio callback did not acknowledge seek admission within two seconds; playback stopped safely.".to_owned());
                control.stop();
                return Err(PlayerError::Backend(
                    control.last_error.clone().unwrap_or_default(),
                ));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        if !matches!(
            signals.state.load(),
            PlaybackState::Playing | PlaybackState::Paused
        ) {
            control.reconcile();
            return Err(PlayerError::InvalidTransition {
                operation: "seek",
                state: control.state.load(),
            });
        }
        if session
            .decoder_control
            .send(DecoderCommand::Seek {
                target_frame,
                generation,
            })
            .is_err()
        {
            control.last_error = Some(
                "Decoder control channel closed during seek; playback stopped safely.".to_owned(),
            );
            control.stop();
            return Err(PlayerError::Backend(
                control.last_error.clone().unwrap_or_default(),
            ));
        }
        Ok(control.status())
    }
    pub fn stop(&self) -> Result<PlaybackStatus, PlayerError> {
        let mut control = self.lock()?;
        control.generation = control.generation.wrapping_add(1); // Also cancels preflight.
        control.reconcile();
        control.stop();
        Ok(control.status())
    }
    pub fn set_volume(&self, volume: f32) -> Result<VolumeStatus, PlayerError> {
        let mut control = self.lock()?;
        control
            .volume
            .set_volume(volume)
            .map_err(|e| PlayerError::Backend(e.to_owned()))?;
        control.publish_volume();
        Ok(control.volume_status())
    }
    pub fn set_muted(&self, muted: bool) -> Result<VolumeStatus, PlayerError> {
        let mut control = self.lock()?;
        control.volume.muted = muted;
        control.publish_volume();
        Ok(control.volume_status())
    }
    pub fn volume_status(&self) -> Result<VolumeStatus, PlayerError> {
        Ok(self.lock()?.volume_status())
    }
    pub fn status(&self) -> Result<PlaybackStatus, PlayerError> {
        Ok(self.lock()?.status())
    }
}
impl PlayerControl {
    fn publish_volume(&mut self) {
        self.shared_gain.publish(self.volume);
        self.volume_revision = self.volume_revision.saturating_add(1);
    }
    fn volume_status(&self) -> VolumeStatus {
        let effective_gain = self.volume.effective_gain();
        VolumeStatus {
            volume: self.volume.volume,
            muted: self.volume.muted,
            effective_gain,
            gain_db: gain_to_db(effective_gain),
            revision: self.volume_revision,
        }
    }
    fn stop(&mut self) {
        if let Some(session) = &self.session {
            let held = self.state.load() != PlaybackState::Playing;
            let pos = session
                .signals
                .clock
                .position(session.stream.as_ref().map(|s| s.now()), held);
            session
                .signals
                .clock
                .frozen_frame
                .store(pos.frame, Ordering::SeqCst);
        }
        self.state.stop();
        self.session_id = None;
        if let Some(signals) = self.loading.take() {
            signals.stop.store(true, Ordering::Release);
        }
        if let Some(mut session) = self.session.take() {
            let cleanup_error = session.shutdown();
            self.last = session.snapshot();
            if let Some(error) = cleanup_error.or_else(|| self.last.last_error.clone()) {
                self.last_error = Some(error);
            }
            self.last.buffered_samples = 0;
        }
    }
    fn reconcile(&mut self) {
        if let Some(session) = &self.session {
            if session.signals.finished.load(Ordering::Acquire)
                || session.signals.decoder_failed.load(Ordering::Acquire)
                || session.signals.output_failed.load(Ordering::Acquire)
            {
                self.state.stop();
            }
        }
        if self.session.is_some() && self.state.load() == PlaybackState::Stopped {
            self.stop();
        }
    }
    fn status(&mut self) -> PlaybackStatus {
        self.reconcile();
        if let Some(session) = &self.session {
            self.last = session.snapshot();
        }
        self.last.session_id = self.session_id.clone();
        self.last.state = self.state.load();
        self.last.status = self.last.state.as_str().to_owned();
        self.last.current_file = self
            .current_file
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned());
        self.last.last_error = self
            .last_error
            .clone()
            .or_else(|| self.last.last_error.clone());
        self.last.error = self.last.last_error.clone();
        self.last.clone()
    }
}
impl Drop for PlayerControl {
    fn drop(&mut self) {
        self.stop();
    }
}

fn check_cancelled(signals: &PlaybackSignals) -> Result<(), PlayerError> {
    if signals.output_failed.load(Ordering::Acquire) {
        Err(PlayerError::Backend(
            output::file_output_error_message(signals.output_error_kind.load(Ordering::Relaxed))
                .to_owned(),
        ))
    } else if signals.stop.load(Ordering::Acquire) {
        Err(PlayerError::Cancelled)
    } else {
        Ok(())
    }
}
impl PlaybackSession {
    fn build(
        path: &Path,
        prepared: Option<PreparedFile>,
        signals: Arc<PlaybackSignals>,
    ) -> Result<Self, PlayerError> {
        check_cancelled(&signals)?;
        let prepared = match prepared {
            Some(file) => file,
            None => PreparedFile::open(path)?,
        };
        let PreparedFile {
            decoder,
            selected,
            converter,
            ..
        } = prepared;
        let outcome = Arc::new(Mutex::new(DecodeOutcome::default()));
        let worker_signals = Arc::clone(&signals);
        let worker_outcome = Arc::clone(&outcome);
        let (decoder_control, commands) = mpsc::channel();
        let (setup_tx, setup_rx) = mpsc::channel();
        let decoder_thread = std::thread::Builder::new()
            .name("quiet-core-decoder".to_owned())
            .spawn(move || {
                let result = decoder_worker(
                    decoder,
                    converter,
                    &worker_signals,
                    &commands,
                    &worker_outcome,
                    &setup_tx,
                );
                if let Err(error) = &result {
                    let _ = setup_tx.send(Err(error.clone()));
                }
                if let Ok(mut outcome) = worker_outcome.lock() {
                    if let Err(error) = result {
                        outcome.error = Some(error);
                    }
                    if outcome.error.is_some() {
                        worker_signals.decoder_failed.store(true, Ordering::Release);
                        worker_signals.state.stop();
                    }
                } else {
                    worker_signals.decoder_failed.store(true, Ordering::Release);
                    worker_signals.state.stop();
                }
                worker_signals.ready.store(true, Ordering::Release);
            })
            .map_err(|e| format!("Could not start the decoder thread: {e}"))?;
        let mut session = Self {
            stream: None,
            decoder_thread: Some(decoder_thread),
            signals,
            outcome,
            decoder_control,
            initial: PlaybackStatus::default(),
        };
        let setup = loop {
            check_cancelled(&session.signals)?;
            match setup_rx.recv_timeout(Duration::from_millis(10)) {
                Ok(result) => break result.map_err(PlayerError::Backend)?,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(PlayerError::Backend(
                        "Decoder initialization channel closed.".to_owned(),
                    ))
                }
            }
        };
        check_cancelled(&session.signals)?;
        session.initial = PlaybackStatus {
            source: Some(setup.source),
            output: Some(selected.info.clone()),
            buffer_capacity_samples: setup.capacity,
            buffer_duration_ms: buffer::BUFFER_MS,
            ..Default::default()
        };
        let consumer = setup.consumer;
        let deadline = Instant::now() + Duration::from_secs(2);
        while !session.signals.ready.load(Ordering::Acquire) {
            check_cancelled(&session.signals)?;
            if Instant::now() >= deadline {
                return Err(PlayerError::Backend(
                    "Decoder did not prefill the playback buffer within two seconds.".to_owned(),
                ));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        check_cancelled(&session.signals)?;
        session.check_failure()?;
        session.stream = Some(output::build_file_stream(
            &selected,
            consumer,
            Arc::clone(&session.signals),
        )?);
        check_cancelled(&session.signals)?;
        session.check_failure()?;
        Ok(session)
    }
    fn start_output(&self) -> Result<(), PlayerError> {
        self.stream
            .as_ref()
            .ok_or_else(|| PlayerError::Backend("No output stream was built.".to_owned()))?
            .play()
            .map_err(|e| {
                PlayerError::Backend(format!(
                    "stream_init_failed: Could not start file output stream: {e}"
                ))
            })
    }
    fn check_failure(&self) -> Result<(), PlayerError> {
        if let Some(error) = self.snapshot().last_error {
            Err(PlayerError::Backend(error))
        } else {
            Ok(())
        }
    }
    fn snapshot(&self) -> PlaybackStatus {
        let mut status = self.initial.clone();
        status.state = self.signals.state.load();
        status.status = status.state.as_str().to_owned();
        status.finished = self.signals.finished.load(Ordering::Acquire);
        status.finished_session_id = status.finished.then(|| status.session_id.clone()).flatten();
        status.rendered_frames = self.signals.rendered_frames.load(Ordering::Relaxed);
        let clock = &self.signals.clock;
        let rate = clock.sample_rate.load(Ordering::SeqCst);
        status.duration_ms = frames_to_ms(clock.duration_frames.load(Ordering::SeqCst), rate);
        status.seek_generation = self.signals.seek_requested.load(Ordering::SeqCst);
        status.seek_ready_generation = self.signals.seek_ready.load(Ordering::Acquire);
        status.seeking = matches!(status.state, PlaybackState::Playing | PlaybackState::Paused)
            && status.seek_generation != status.seek_ready_generation;
        status.last_seek_target_ms = (status.seek_generation > 0)
            .then(|| frames_to_ms(self.signals.seek_target_frame.load(Ordering::SeqCst), rate));
        let position = clock.position(
            self.stream.as_ref().map(|s| s.now()),
            status.seeking || status.state != PlaybackState::Playing,
        );
        status.position_frame = if status.seeking {
            self.signals.seek_target_frame.load(Ordering::SeqCst)
        } else {
            position.frame
        };
        status.position_ms = frames_to_ms(clock.clamp(status.position_frame), rate);
        status.position_source = if position.audible {
            "audible"
        } else {
            "renderedFallback"
        }
        .to_owned();
        status.output_latency_ms = position.latency_ms;
        status.seek_base_frame = clock.seek_base_frame.load(Ordering::SeqCst);
        status.rendered_frontier_frame = clock.rendered_frontier();
        status.decoded_frontier_frame = clock.clamp(clock.decoded_frontier.load(Ordering::SeqCst));
        status.buffered_frontier_frame =
            clock.clamp(clock.buffered_frontier.load(Ordering::SeqCst));
        status.rendered_position_ms = frames_to_ms(status.rendered_frontier_frame, rate);
        status.decoded_position_ms = frames_to_ms(status.decoded_frontier_frame, rate);
        status.buffered_position_ms = frames_to_ms(status.buffered_frontier_frame, rate);
        status.underruns = self.signals.underruns.load(Ordering::Relaxed);
        status.missing_frames = self.signals.missing_frames.load(Ordering::Relaxed);
        status.backend_xruns = self.signals.backend_xruns.load(Ordering::Relaxed);
        status.buffered_samples = self.signals.buffered_samples.load(Ordering::Relaxed);
        status.eof = self.signals.eof.load(Ordering::Acquire);
        if let Ok(outcome) = self.outcome.lock() {
            status.last_error = outcome.error.clone();
            status.last_seek = outcome.last_seek.clone();
            status.skipped_packets = outcome.diagnostics.skipped_packets;
            status.warnings = outcome.diagnostics.warnings.clone();
        } else {
            status.last_error = Some("Decoder diagnostics are unavailable.".to_owned());
        }
        if self.signals.output_failed.load(Ordering::Acquire) {
            status.last_error = Some(format!(
                "{} Check the output device and play again.",
                output::file_output_error_message(
                    self.signals.output_error_kind.load(Ordering::Relaxed)
                )
            ));
        }
        if self.signals.realtime_denied.load(Ordering::Acquire) {
            status.warnings.push("OS realtime scheduling was refused; audio is continuing, but overload/glitches are possible.".to_owned());
        }
        status.error = status.last_error.clone();
        status
    }
    fn shutdown(&mut self) -> Option<String> {
        self.signals.stop.store(true, Ordering::Release);
        let _ = self.decoder_control.send(DecoderCommand::Stop);
        // Dropping stops CPAL; correctness never depends on hardware pause support.
        self.stream.take();
        if let Some(worker) = self.decoder_thread.take() {
            if worker.join().is_err() {
                return Some(
                    "The decoder thread exited unexpectedly; its output was released.".to_owned(),
                );
            }
        }
        None
    }
}
impl Drop for PlaybackSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn validate_chunk(chunk: &DecodedChunk, sample_rate: u32, channels: u16) -> Result<(), String> {
    if chunk.sample_rate != sample_rate || chunk.channels != u32::from(channels) {
        return Err(format!("Source format changed to {} Hz / {} channels during playback. Mid-stream source format changes require reopening the track.", chunk.sample_rate, chunk.channels));
    }
    if chunk.frames.checked_mul(usize::from(channels)) != Some(chunk.samples.len()) {
        return Err("Decoder returned an invalid interleaved PCM frame layout.".to_owned());
    }
    if chunk.samples.iter().any(|sample| !sample.is_finite()) {
        return Err("Decoder returned NaN or infinite PCM samples; playback stopped.".to_owned());
    }
    Ok(())
}

struct DecoderSetup {
    source: AudioFileInfo,
    consumer: rtrb::Consumer<f32>,
    capacity: usize,
}
/// Prepared decoder/file handle moves once to its worker; never reopened or decoded concurrently.
fn decoder_worker(
    mut decoder: SymphoniaDecoder,
    mut converter: PcmConverter,
    signals: &PlaybackSignals,
    commands: &Receiver<DecoderCommand>,
    outcome: &Mutex<DecodeOutcome>,
    setup_tx: &Sender<Result<DecoderSetup, String>>,
) -> Result<(), String> {
    if signals.stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let source = decoder.info().clone();
    let sample_rate = source
        .sample_rate
        .filter(|r| *r > 0)
        .ok_or_else(|| "The source does not declare a usable sample rate.".to_owned())?;
    let channels = source
        .channels
        .and_then(|n| u16::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or_else(|| "The source does not declare a usable channel count.".to_owned())?;
    if sample_rate != converter.format.source_rate || channels != converter.format.source_channels {
        return Err("resampling_init_failed: Prepared source format changed.".to_owned());
    }
    let duration = source
        .declared_frames
        .or_else(|| {
            source
                .duration_seconds
                .map(|s| (s * f64::from(sample_rate)).round() as u64)
        })
        .unwrap_or(0);
    // CoreAudio timestamps use mach time + buffer/safety/device latency. Other hosts
    // explicitly fallback until audited; runtime sanity/freshness guards still apply.
    signals
        .clock
        .configure(sample_rate, duration, cfg!(target_os = "macos"));
    signals
        .clock
        .output_sample_rate
        .store(converter.format.output_rate, Ordering::SeqCst);
    let (mut producer, consumer, capacity) = buffer::create(
        converter.format.output_rate,
        converter.format.output_channels,
    )?;
    setup_tx
        .send(Ok(DecoderSetup {
            source,
            consumer,
            capacity,
        }))
        .map_err(|_| "Player stopped before decoder initialization completed.".to_owned())?;
    let result = decode_to_buffer(
        &mut decoder,
        &mut producer,
        &mut converter,
        signals,
        commands,
        outcome,
    );
    if let Ok(mut outcome) = outcome.lock() {
        outcome.diagnostics = decoder.diagnostics().clone();
    }
    result
}

fn decode_to_buffer(
    decoder: &mut dyn StreamingDecoder,
    producer: &mut rtrb::Producer<f32>,
    converter: &mut PcmConverter,
    signals: &PlaybackSignals,
    commands: &Receiver<DecoderCommand>,
    outcome: &Mutex<DecodeOutcome>,
) -> Result<(), String> {
    let sample_rate = converter.format.source_rate;
    let channels = converter.format.source_channels;
    let output_channels = usize::from(converter.format.output_channels);
    let mut generation = 0;
    let mut eof = false;
    let mut segment_frames = 0_u64;
    loop {
        if signals.stop.load(Ordering::Acquire) {
            return Ok(());
        }
        let mut newest = None;
        loop {
            match commands.try_recv() {
                Ok(DecoderCommand::Stop) => return Ok(()),
                Ok(command @ DecoderCommand::Seek { .. }) => newest = Some(command),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    return if signals.stop.load(Ordering::Acquire) {
                        Ok(())
                    } else {
                        Err(
                            "Decoder control channel closed unexpectedly; playback stopped."
                                .to_owned(),
                        )
                    }
                }
            }
        }
        if let Some(DecoderCommand::Seek {
            target_frame,
            generation: requested,
        }) = newest
        {
            generation = requested;
            signals
                .producer_quiesced
                .store(generation, Ordering::Release);
            let deadline = Instant::now() + Duration::from_secs(2);
            while signals.buffer_flushed.load(Ordering::Acquire) != generation {
                if signals.stop.load(Ordering::Acquire) {
                    return Ok(());
                }
                if signals.seek_requested.load(Ordering::SeqCst) != generation {
                    break;
                }
                if Instant::now() >= deadline {
                    return Err("Seek flush was not acknowledged by the output callback within two seconds; playback stopped safely.".to_owned());
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            if signals.seek_requested.load(Ordering::SeqCst) != generation {
                continue;
            }
            let report = decoder.seek_to_frame(target_frame).map_err(|e| format!("{e} Old PCM was flushed; decoder continuity cannot be guaranteed, so playback stopped safely."))?;
            if signals.stop.load(Ordering::Acquire) {
                return Ok(());
            }
            if signals.seek_requested.load(Ordering::SeqCst) != generation {
                continue;
            }
            converter.reset();
            signals.clock.reset_seek(report.landed_frame);
            signals.eof.store(false, Ordering::Release);
            signals.finished.store(false, Ordering::Release);
            eof = false;
            segment_frames = 0;
            if let Ok(mut outcome) = outcome.lock() {
                outcome.last_seek = Some(report);
                outcome.diagnostics = decoder.diagnostics().clone();
            }
        }
        if signals.seek_requested.load(Ordering::SeqCst) != generation {
            // Request publication may precede channel send by a few instructions.
            std::thread::sleep(Duration::from_millis(1));
            continue;
        }
        if eof {
            // Retain decoder ownership at EOF until audible drain/Stop, so Paused seek can recover.
            std::thread::sleep(Duration::from_millis(1));
            continue;
        }
        match decoder.next_chunk().map_err(|e| e.to_string())? {
            Some(chunk) => {
                validate_chunk(&chunk, sample_rate, channels)?;
                let expected = signals.clock.decoded_frontier.load(Ordering::SeqCst);
                if chunk.start_frame != expected {
                    return Err(format!("PCM timeline discontinuity: expected frame {expected}, received {}. Playback stopped to preserve clock accuracy.", chunk.start_frame));
                }
                signals.clock.decoded_frontier.store(
                    chunk.start_frame.saturating_add(chunk.frames as u64),
                    Ordering::SeqCst,
                );
                let converted = converter.process(&chunk.samples)?;
                if !buffer::push_pcm_generation(
                    producer,
                    &converted,
                    output_channels,
                    signals,
                    generation,
                ) {
                    continue;
                }
                segment_frames += chunk.frames as u64;
            }
            None => {
                if generation == 0 && segment_frames == 0 {
                    return Err("The audio track produced no decodable PCM frames.".to_owned());
                }
                let frontier = signals.clock.decoded_frontier.load(Ordering::SeqCst);
                if decoder.info().declared_frames_exact
                    && decoder.diagnostics().skipped_packets == 0
                {
                    if let Some(expected) = decoder.info().declared_frames {
                        if frontier < expected {
                            return Err(format!("Audio ended before its declared length: decoded frontier {frontier} of {expected} frames. The file may be truncated."));
                        }
                    }
                }
                let tail = converter.finish()?;
                if !buffer::push_pcm_generation(
                    producer,
                    &tail,
                    output_channels,
                    signals,
                    generation,
                ) || signals.stop.load(Ordering::Acquire)
                    || signals.seek_requested.load(Ordering::SeqCst) != generation
                {
                    continue;
                }
                // Only publish EOF after the compensated filter tail is committed.
                // Final decode resolves estimates/unknown metadata duration to the actual PCM frontier.
                signals
                    .clock
                    .duration_frames
                    .store(frontier, Ordering::SeqCst);
                signals.eof.store(true, Ordering::Release);
                signals.ready.store(true, Ordering::Release);
                if signals.seek_requested.load(Ordering::SeqCst) == generation {
                    signals.seek_ready.store(generation, Ordering::Release);
                }
                if let Ok(mut outcome) = outcome.lock() {
                    outcome.diagnostics = decoder.diagnostics().clone();
                }
                eof = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // No hardware required: actual Player controls + buffer callback + a cancellable producer.
    fn attach_session(player: &Player) -> (rtrb::Consumer<f32>, Arc<PlaybackSignals>) {
        let request = player.prepare_play(Path::new("/test/source.wav")).unwrap();
        let (mut producer, consumer) = rtrb::RingBuffer::new(8);
        let signals = request.signals;
        let worker_signals = Arc::clone(&signals);
        let worker = std::thread::spawn(move || {
            let pcm: Vec<f32> = (1..=1000).flat_map(|i| [i as f32, -(i as f32)]).collect();
            buffer::push_pcm(&mut producer, &pcm, 2, &worker_signals);
        });
        let mut control = player.lock().unwrap();
        control.loading = None;
        signals.state.start_playing().unwrap();
        control.session = Some(PlaybackSession {
            stream: None,
            decoder_thread: Some(worker),
            signals: Arc::clone(&signals),
            outcome: Arc::new(Mutex::new(DecodeOutcome::default())),
            initial: PlaybackStatus::default(),
            decoder_control: mpsc::channel().0,
        });
        (consumer, signals)
    }
    #[test]
    fn invalid_replacement_keeps_playing_or_paused_session_and_volume() {
        use super::super::decoder::tests::{wav, Fixture};
        let player = Player::default();
        player.set_volume(0.72).unwrap();
        player.set_muted(true).unwrap();
        let (_consumer, signals) = attach_session(&player);
        let original = player.status().unwrap();
        let volume = player.volume_status().unwrap();
        let bad = Fixture::new(b"bad header", "mp3");
        let unsupported = Fixture::new(&wav(1, 16, 2, &[0; 40]), "txt");
        for paused in [false, true] {
            if paused {
                player.pause().unwrap();
            }
            for path in [
                Path::new("/no-such-task009-file.wav"),
                std::env::temp_dir().as_path(),
                &bad.0,
                &unsupported.0,
            ] {
                assert!(player.play(path).is_err());
                let status = player.status().unwrap();
                assert_eq!(status.current_file, original.current_file);
                assert_eq!(
                    status.state,
                    if paused {
                        PlaybackState::Paused
                    } else {
                        PlaybackState::Playing
                    }
                );
                assert_eq!(player.volume_status().unwrap(), volume);
                assert!(!signals.stop.load(Ordering::Acquire));
                assert!(player.lock().unwrap().session.is_some());
            }
        }
        player.stop().unwrap();
    }
    #[test]
    fn open_reservation_is_single_flight_and_stop_invalidates_preflight() {
        let player = Player::default();
        let (_consumer, signals) = attach_session(&player);
        let permit = player.begin_open().unwrap();
        assert!(matches!(player.begin_open(), Err(PlayerError::Busy)));
        assert_eq!(player.status().unwrap().state, PlaybackState::Playing);
        assert!(!signals.stop.load(Ordering::Acquire));
        player.stop().unwrap();
        assert_ne!(player.lock().unwrap().generation, permit.generation);
        assert!(matches!(player.begin_open(), Err(PlayerError::Busy)));
        drop(permit);
        for _ in 0..10 {
            drop(player.begin_open().unwrap());
        }
        assert!(!player.opening.load(Ordering::Acquire));
    }
    #[test]
    fn volume_is_player_owned_across_states_stop_loading_and_replacement() {
        let player = Player::default();
        assert_eq!(player.volume_status().unwrap().effective_gain, 1.0);
        let half = player.set_volume(0.5).unwrap();
        assert_eq!(half.effective_gain, 0.25);
        assert!((half.gain_db.unwrap() + 12.0412).abs() < 0.0001);
        let muted = player.set_muted(true).unwrap();
        assert_eq!(muted.volume, 0.5);
        assert_eq!(muted.gain_db, None);
        assert_eq!(
            serde_json::to_value(muted).unwrap()["gainDb"],
            serde_json::Value::Null
        );
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.1, 1.1] {
            assert!(player.set_volume(invalid).is_err());
            assert_eq!(player.volume_status().unwrap(), muted);
        }
        let (_consumer, signals) = attach_session(&player);
        assert_eq!(signals.gain.target(), 0.0);
        assert_eq!(player.set_muted(false).unwrap().effective_gain, 0.25);
        assert_eq!(signals.gain.target(), 0.25);
        player.pause().unwrap();
        let paused = player.set_volume(0.72).unwrap();
        assert!(!paused.muted);
        player.set_muted(true).unwrap();
        player.resume().unwrap();
        assert!(player.volume_status().unwrap().muted);
        player.stop().unwrap();
        assert_eq!(player.volume_status().unwrap().volume, 0.72);
        let old = player.prepare_play(Path::new("/test/next.wav")).unwrap();
        assert_eq!(old.signals.gain.target(), 0.0);
        player.set_volume(0.4).unwrap(); // Loading must share the current target too.
        assert_eq!(old.signals.gain.target(), 0.4 * 0.4);
        player.stop().unwrap();
        let new = player
            .prepare_play(Path::new("/test/replacement.wav"))
            .unwrap();
        assert_eq!(new.signals.gain.target(), 0.4 * 0.4);
        assert_eq!(player.volume_status().unwrap().volume, 0.4);
        player.stop().unwrap();
    }

    #[test]
    fn pause_resume_reuses_session_and_stop_joins_a_full_producer() {
        let player = Player::default();
        for _ in 0..5 {
            let (mut consumer, signals) = attach_session(&player);
            let mut smoother = super::super::gain::GainSmoother::new(48_000, 1.0);
            let deadline = Instant::now() + Duration::from_secs(2);
            while consumer.slots() < 8 {
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            let mut frame = [0_f32; 2];
            buffer::render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
            assert_eq!(frame, [1., -1.]);
            let decoder_id = player
                .lock()
                .unwrap()
                .session
                .as_ref()
                .unwrap()
                .decoder_thread
                .as_ref()
                .unwrap()
                .thread()
                .id();
            for i in 2..=4 {
                let paused = player.pause().unwrap();
                assert_eq!(paused.state, PlaybackState::Paused);
                std::thread::sleep(Duration::from_millis(10));
                assert_eq!(
                    player.status().unwrap().rendered_frames,
                    paused.rendered_frames
                );
                buffer::render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
                assert_eq!(frame, [0., 0.]);
                player.resume().unwrap();
                assert_eq!(
                    player
                        .lock()
                        .unwrap()
                        .session
                        .as_ref()
                        .unwrap()
                        .decoder_thread
                        .as_ref()
                        .unwrap()
                        .thread()
                        .id(),
                    decoder_id
                );
                buffer::render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
                assert_eq!(frame, [i as f32, -(i as f32)]);
            }
            player.pause().unwrap();
            let start = Instant::now();
            let stopped = player.stop().unwrap();
            assert!(start.elapsed() < Duration::from_secs(1));
            assert_eq!(stopped.state, PlaybackState::Stopped);
            assert_eq!(stopped.buffered_samples, 0);
            assert!(player.lock().unwrap().session.is_none());
        }
    }
    #[test]
    fn loading_stop_and_obsolete_completion_cannot_overwrite_new_source() {
        let player = Player::default();
        let old = player.prepare_play(Path::new("/test/old.wav")).unwrap();
        assert_eq!(player.status().unwrap().state, PlaybackState::Loading);
        assert!(player.pause().is_err());
        assert!(player.resume().is_err());
        assert_eq!(player.stop().unwrap().state, PlaybackState::Stopped);
        let new = player.prepare_play(Path::new("/test/new.wav")).unwrap();
        assert!(matches!(
            player.complete_play(old),
            Err(PlayerError::Cancelled)
        ));
        let status = player.status().unwrap();
        assert_eq!(status.state, PlaybackState::Loading);
        assert_eq!(status.current_file.as_deref(), Some("/test/new.wav"));
        assert!(status.last_error.is_none());
        player.stop().unwrap();
        assert!(matches!(
            player.complete_play(new),
            Err(PlayerError::Cancelled)
        ));
    }
    #[test]
    fn eof_and_device_failure_reconcile_without_leaving_sessions() {
        let player = Player::default();
        let (_consumer, signals) = attach_session(&player);
        signals.eof.store(true, Ordering::Release);
        signals.finished.store(true, Ordering::Release);
        signals.state.stop();
        let status = player.status().unwrap();
        assert_eq!(status.state, PlaybackState::Stopped);
        assert!(status.finished);
        assert!(player.lock().unwrap().session.is_none());
        let (_consumer, signals) = attach_session(&player);
        output::record_file_output_error(&signals, cpal::ErrorKind::DeviceNotAvailable);
        let status = player.status().unwrap();
        assert_eq!(status.state, PlaybackState::Stopped);
        assert!(status.last_error.unwrap().contains("disconnected"));
        assert!(player.lock().unwrap().session.is_none());
    }
    #[test]
    fn stopped_invalid_controls_and_loading_failure_are_readable() {
        let player = Player::default();
        assert!(player.pause().unwrap_err().to_string().contains("stopped"));
        assert!(player.resume().is_err());
        assert!(player
            .play(Path::new("/quiet-core/no-such-file.wav"))
            .unwrap_err()
            .to_string()
            .contains("file_not_found"));
        let status = player.status().unwrap();
        assert_eq!(status.state, PlaybackState::Stopped);
        assert!(status.last_error.is_none()); // Rejected preflight is returned to its caller only.
        assert!(status.output.is_none());
        for _ in 0..3 {
            assert_eq!(player.stop().unwrap().state, PlaybackState::Stopped);
        }
    }
    #[test]
    fn changed_format_invalid_layout_and_nonfinite_pcm_are_rejected() {
        let mut chunk = DecodedChunk {
            start_frame: 0,
            samples: vec![0.5, -0.5],
            frames: 1,
            sample_rate: 48_000,
            channels: 2,
        };
        assert!(validate_chunk(&chunk, 48_000, 2).is_ok());
        assert!(validate_chunk(&chunk, 44_100, 2).is_err());
        assert!(validate_chunk(&chunk, 48_000, 1).is_err());
        chunk.samples[0] = f32::NAN;
        assert!(validate_chunk(&chunk, 48_000, 2).is_err());
        chunk.samples[0] = 0.;
        chunk.samples.pop();
        assert!(validate_chunk(&chunk, 48_000, 2).is_err());
    }

    #[test]
    fn real_decoder_latest_seek_paused_flush_pcm_and_eof() {
        let frames = 96_000_u32;
        let path =
            std::env::temp_dir().join(format!("quiet-core-handshake-{}.wav", std::process::id()));
        let data: Vec<u8> = (0..frames)
            .flat_map(|i| {
                [(i % 32767) as i16, -((i % 32767) as i16)]
                    .into_iter()
                    .flat_map(i16::to_le_bytes)
            })
            .collect();
        let mut bytes = b"RIFF".to_vec();
        bytes.extend((36 + data.len() as u32).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16_u32.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(2_u16.to_le_bytes());
        bytes.extend(48_000_u32.to_le_bytes());
        bytes.extend(192_000_u32.to_le_bytes());
        bytes.extend(4_u16.to_le_bytes());
        bytes.extend(16_u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend((data.len() as u32).to_le_bytes());
        bytes.extend(data);
        std::fs::write(&path, bytes).unwrap();
        let player = Player::default();
        player.set_volume(0.5).unwrap();
        let request = player.prepare_play(&path).unwrap();
        let signals = request.signals;
        signals.clock.configure(48_000, u64::from(frames), false);
        let (mut producer, mut consumer) = rtrb::RingBuffer::new(480);
        let outcome = Arc::new(Mutex::new(DecodeOutcome::default()));
        let (sender, receiver) = mpsc::channel();
        let ws = signals.clone();
        let wo = outcome.clone();
        let wp = path.clone();
        let worker = std::thread::spawn(move || {
            let mut decoder = SymphoniaDecoder::open(&wp).unwrap();
            if let Err(error) = decode_to_buffer(
                &mut decoder,
                &mut producer,
                &mut PcmConverter::new(super::super::conversion::PcmFormat {
                    source_rate: 48_000,
                    source_channels: 2,
                    output_rate: 48_000,
                    output_channels: 2,
                })
                .unwrap(),
                &ws,
                &receiver,
                &wo,
            ) {
                wo.lock().unwrap().error = Some(error);
                ws.decoder_failed.store(true, Ordering::Release);
                ws.state.stop();
            }
        });
        {
            let mut control = player.lock().unwrap();
            control.loading = None;
            signals.state.start_playing().unwrap();
            control.session = Some(PlaybackSession {
                stream: None,
                decoder_thread: Some(worker),
                signals: signals.clone(),
                outcome,
                initial: PlaybackStatus::default(),
                decoder_control: sender,
            });
        }
        player.pause().unwrap();
        let mut output = [1_f32; 2];
        let mut smoother = super::super::gain::GainSmoother::new(48_000, signals.gain.target());
        for target in [1000, 0, 1900, 500, -10, 2000, 999, 1500] {
            // Intermediate requests are superseded; final accepted generation is deterministic.
            player.seek(10).unwrap();
            player.seek(20).unwrap();
            let requested = player.seek(target).unwrap();
            assert_eq!(requested.state, PlaybackState::Paused);
            assert!(requested.seeking);
            let deadline = Instant::now() + Duration::from_secs(2);
            while signals.seek_ready.load(Ordering::Acquire) != requested.seek_generation {
                assert!(Instant::now() < deadline, "seek handshake timed out");
                buffer::render(&mut output, &mut consumer, 2, &signals, &mut smoother);
                assert_eq!(output, [0., 0.]);
                std::thread::sleep(Duration::from_millis(1));
            }
            let paused = player.status().unwrap();
            assert_eq!(paused.state, PlaybackState::Paused);
            assert_eq!(paused.position_ms, target.clamp(0, 2000) as u64);
            let frozen = paused.position_frame;
            for _ in 0..10 {
                buffer::render(&mut output, &mut consumer, 2, &signals, &mut smoother);
            }
            assert_eq!(player.status().unwrap().position_frame, frozen);
            player.resume().unwrap();
            buffer::render(&mut output, &mut consumer, 2, &signals, &mut smoother);
            if target == 2000 {
                assert_eq!(player.status().unwrap().state, PlaybackState::Stopped);
                // EOF drops resources: break; end boundary recovery was covered above in decoder test.
                break;
            }
            assert_eq!(player.volume_status().unwrap().volume, 0.5);
            assert_eq!(signals.gain.target(), 0.25);
            let expected = (target.max(0) as u64 * 48 % 32767) as f32 / 32768. * 0.25;
            assert_eq!(
                output,
                [expected, -expected],
                "old PCM leaked at seek {target}"
            );
            player.pause().unwrap();
        }
        player.stop().unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn seek_invalid_states_and_closed_channel_stop_readably() {
        let player = Player::default();
        assert!(player.seek(0).unwrap_err().to_string().contains("stopped"));
        let request = player.prepare_play(Path::new("/test.wav")).unwrap();
        assert!(player.seek(0).unwrap_err().to_string().contains("loading"));
        player.stop().unwrap();
        drop(request);
        let (_consumer, signals) = attach_session(&player);
        signals.clock.configure(48_000, 48_000, false);
        assert!(player
            .seek(500)
            .unwrap_err()
            .to_string()
            .contains("channel closed"));
        assert_eq!(player.status().unwrap().state, PlaybackState::Stopped);
    }
    #[test]
    fn eof_callback_racing_seek_is_rejected_before_command_acceptance() {
        let player = Player::default();
        let (_consumer, signals) = attach_session(&player);
        signals.clock.configure(48_000, 48_000, false);
        signals.rendering.store(true, Ordering::SeqCst);
        let callback_signals = signals.clone();
        let callback = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            callback_signals.finished.store(true, Ordering::Release);
            callback_signals.state.stop();
            callback_signals.rendering.store(false, Ordering::SeqCst);
        });
        let error = player.seek(500).unwrap_err().to_string();
        assert!(error.contains("stopped"), "{error}");
        callback.join().unwrap();
        let status = player.status().unwrap();
        assert_eq!(status.state, PlaybackState::Stopped);
        assert!(!status.seeking);
    }
}

#[cfg(test)]
#[path = "playback_conversion_tests.rs"]
mod conversion_tests;
