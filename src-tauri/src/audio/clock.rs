//! Integer media clock. RT publishes bounded, atomic-only timeline segments.
//! A fixed history avoids extrapolating through underrun/pause/seek silence.
use cpal::{OutputStreamTimestamp, StreamInstant};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};

const HISTORY: usize = 256;
const MAX_LATENCY_NS: u64 = 2_000_000_000;
#[derive(Default)]
struct Anchor {
    sequence: AtomicU64,
    epoch: AtomicU64,
    media: AtomicU64,
    frames: AtomicU64,
    playback_ns: AtomicU64,
}

pub struct PlaybackClock {
    pub seek_base_frame: AtomicU64,
    /// Successful OUTPUT frames since seek; excludes all silence.
    pub rendered_output_frames: AtomicU64,
    pub buffered_output_frames: AtomicU64,
    pub output_sample_rate: AtomicU32,
    pub decoded_frontier: AtomicU64,
    pub buffered_frontier: AtomicU64,
    pub duration_frames: AtomicU64,
    pub sample_rate: AtomicU32,
    pub frozen_frame: AtomicU64,
    epoch: AtomicU64,
    sequence: AtomicU64,
    anchors: [Anchor; HISTORY],
    timestamp_valid: AtomicBool,
    timestamp_allowed: AtomicBool,
    last_callback_ns: AtomicU64,
    latency_ns: AtomicU64,
    output_end_ns: AtomicU64,
    monotonic_frame: AtomicU64,
}
impl Default for PlaybackClock {
    fn default() -> Self {
        Self {
            seek_base_frame: AtomicU64::new(0),
            rendered_output_frames: AtomicU64::new(0),
            buffered_output_frames: AtomicU64::new(0),
            output_sample_rate: AtomicU32::new(0),
            decoded_frontier: AtomicU64::new(0),
            buffered_frontier: AtomicU64::new(0),
            duration_frames: AtomicU64::new(0),
            sample_rate: AtomicU32::new(0),
            frozen_frame: AtomicU64::new(0),
            epoch: AtomicU64::new(1),
            sequence: AtomicU64::new(0),
            anchors: std::array::from_fn(|_| Anchor::default()),
            timestamp_valid: AtomicBool::new(false),
            timestamp_allowed: AtomicBool::new(false),
            last_callback_ns: AtomicU64::new(0),
            latency_ns: AtomicU64::new(0),
            output_end_ns: AtomicU64::new(0),
            monotonic_frame: AtomicU64::new(0),
        }
    }
}
#[derive(Debug)]
pub struct Position {
    pub frame: u64,
    pub audible: bool,
    pub latency_ms: Option<f64>,
}
pub fn frames_to_ms(frame: u64, rate: u32) -> u64 {
    if rate == 0 {
        return 0;
    }
    (u128::from(frame) * 1000 / u128::from(rate)).min(u128::from(u64::MAX)) as u64
}
pub fn ms_to_frames(ms: i64, rate: u32, duration: u64) -> u64 {
    (u128::from(ms.max(0) as u64) * u128::from(rate) / 1000).min(u128::from(duration)) as u64
}
fn nanos(instant: StreamInstant) -> Option<u64> {
    u64::try_from(instant.as_nanos()).ok()
}
impl PlaybackClock {
    pub fn configure(&self, rate: u32, duration: u64, timestamp_allowed: bool) {
        self.sample_rate.store(rate, SeqCst);
        self.output_sample_rate.store(rate, SeqCst);
        self.duration_frames.store(duration, SeqCst);
        self.timestamp_allowed.store(timestamp_allowed, SeqCst);
    }
    pub fn clamp(&self, frame: u64) -> u64 {
        let duration = self.duration_frames.load(SeqCst);
        if duration == 0 {
            frame
        } else {
            frame.min(duration)
        }
    }
    /// Convert cumulative output frames, never individually rounded callback sizes.
    /// All public media positions and seek targets retain SOURCE-frame semantics.
    pub fn source_frame(&self, output_frames: u64) -> u64 {
        let source = self.sample_rate.load(SeqCst);
        let output = self.output_sample_rate.load(SeqCst);
        let frames = if output == 0 {
            output_frames
        } else {
            (u128::from(output_frames) * u128::from(source) / u128::from(output))
                .min(u128::from(u64::MAX)) as u64
        };
        self.seek_base_frame.load(SeqCst).saturating_add(frames)
    }
    pub fn rendered_frontier(&self) -> u64 {
        self.clamp(self.source_frame(self.rendered_output_frames.load(SeqCst)))
    }
    pub fn commit_output(&self, frames: u64) {
        let total = self
            .buffered_output_frames
            .fetch_add(frames, SeqCst)
            .saturating_add(frames);
        self.buffered_frontier
            .store(self.source_frame(total), SeqCst);
    }
    /// Decoder-only, after producer quiescence + callback flush acknowledgement.
    pub fn reset_seek(&self, base: u64) {
        self.seek_base_frame.store(base, SeqCst);
        self.rendered_output_frames.store(0, SeqCst);
        self.buffered_output_frames.store(0, SeqCst);
        self.decoded_frontier.store(base, SeqCst);
        self.buffered_frontier.store(base, SeqCst);
        self.frozen_frame.store(base, SeqCst);
        self.monotonic_frame.store(base, SeqCst);
        self.output_end_ns.store(0, SeqCst);
        self.epoch.fetch_add(1, SeqCst);
    }
    /// Control-only while Paused: invalidate pre-pause anchors, keep PCM/session.
    pub fn resume(&self) {
        self.monotonic_frame
            .store(self.frozen_frame.load(SeqCst), SeqCst);
        self.output_end_ns.store(0, SeqCst);
        self.epoch.fetch_add(1, SeqCst);
    }
    /// RT only. Conservative capability policy: CoreAudio is audited; other hosts fallback.
    /// CPAL does not supply a timestamp reliability flag. Reject zero/backward/excessive timestamps.
    pub fn callback_timestamp(&self, timestamp: Option<OutputStreamTimestamp>) -> Option<u64> {
        let Some(ts) = timestamp else {
            self.timestamp_valid.store(false, SeqCst);
            return None;
        };
        let (Some(callback), Some(playback)) = (nanos(ts.callback), nanos(ts.playback)) else {
            self.timestamp_valid.store(false, SeqCst);
            return None;
        };
        let previous = self.last_callback_ns.swap(callback, SeqCst);
        let valid = self.timestamp_allowed.load(SeqCst)
            && callback > 0
            && callback > previous
            && playback >= callback
            && playback - callback <= MAX_LATENCY_NS;
        self.timestamp_valid.store(valid, SeqCst);
        if valid {
            self.latency_ns.store(playback - callback, SeqCst);
            Some(playback)
        } else {
            None
        }
    }
    /// One RT writer; atomic tuple publication uses sequence invalidation and validation.
    // media/frames are output-frame offsets since the current seek base.
    pub fn anchor(&self, media: u64, frames: u64, playback_ns: u64) {
        if frames == 0 {
            return;
        }
        let seq = self.sequence.fetch_add(1, SeqCst) + 1;
        let slot = &self.anchors[(seq as usize) % HISTORY];
        slot.sequence.store(0, SeqCst);
        slot.epoch.store(self.epoch.load(SeqCst), SeqCst);
        slot.media.store(media, SeqCst);
        slot.frames.store(frames, SeqCst);
        slot.playback_ns.store(playback_ns, SeqCst);
        slot.sequence.store(seq, SeqCst);
        self.output_end_ns
            .store(playback_ns.saturating_add(self.frame_ns(frames)), SeqCst);
    }
    pub fn frame_ns(&self, frames: u64) -> u64 {
        let rate = self.output_sample_rate.load(SeqCst).max(1);
        (u128::from(frames) * 1_000_000_000 / u128::from(rate)).min(u128::from(u64::MAX)) as u64
    }
    /// Control plane only: stream.now() uses the same clock as OutputStreamTimestamp.
    pub fn position(&self, now: Option<StreamInstant>, held: bool) -> Position {
        let frontier = self.rendered_frontier();
        let valid_now = now.and_then(nanos).filter(|now| {
            let last = self.last_callback_ns.load(SeqCst);
            *now >= last.saturating_sub(MAX_LATENCY_NS)
                && *now <= last.saturating_add(MAX_LATENCY_NS)
        });
        let audible = self.timestamp_valid.load(SeqCst) && valid_now.is_some();
        let latency_ms = audible.then(|| self.latency_ns.load(SeqCst) as f64 / 1_000_000.);
        if held {
            return Position {
                frame: self.clamp(self.frozen_frame.load(SeqCst)),
                audible,
                latency_ms,
            };
        }
        let mut frame = frontier;
        if let Some(now) = valid_now.filter(|_| audible) {
            let epoch = self.epoch.load(SeqCst);
            let newest = self.sequence.load(SeqCst);
            let mut candidate = self.frozen_frame.load(SeqCst);
            let mut found = false;
            let mut current_epoch_entries = 0;
            // Newest first: choose the last PCM segment whose playback has started.
            for seq in (newest.saturating_sub(HISTORY as u64 - 1).max(1)..=newest).rev() {
                let slot = &self.anchors[(seq as usize) % HISTORY];
                if slot.sequence.load(SeqCst) != seq {
                    continue;
                }
                let e = slot.epoch.load(SeqCst);
                let media = slot.media.load(SeqCst);
                let frames = slot.frames.load(SeqCst);
                let start = slot.playback_ns.load(SeqCst);
                if slot.sequence.load(SeqCst) != seq || e != epoch {
                    continue;
                }
                current_epoch_entries += 1;
                if now >= start {
                    let elapsed = (u128::from(now - start)
                        * u128::from(self.output_sample_rate.load(SeqCst))
                        / 1_000_000_000)
                        .min(u128::from(frames)) as u64;
                    candidate = self.source_frame(media.saturating_add(elapsed));
                    found = true;
                    break;
                }
            }
            // If the useful history was overwritten, report fallback instead of inventing latency.
            if !found && current_epoch_entries == HISTORY {
                return Position {
                    frame: frontier,
                    audible: false,
                    latency_ms: None,
                };
            }
            frame = self.clamp(candidate).min(frontier);
        }
        let frame = self
            .monotonic_frame
            .fetch_max(frame, SeqCst)
            .max(frame)
            .min(frontier);
        Position {
            frame,
            audible,
            latency_ms,
        }
    }
    /// RT can wait for the final DAC deadline using this callback's timestamp, no stream query.
    pub fn tail_delivered(&self, timestamp: Option<OutputStreamTimestamp>) -> bool {
        if !self.timestamp_valid.load(SeqCst) {
            return true;
        }
        timestamp
            .and_then(|ts| nanos(ts.callback))
            .is_some_and(|now| now >= self.output_end_ns.load(SeqCst))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ts(callback: u64, playback: u64) -> OutputStreamTimestamp {
        OutputStreamTimestamp {
            callback: StreamInstant::from_millis(callback),
            playback: StreamInstant::from_millis(playback),
        }
    }
    #[test]
    fn latency_silence_pause_resume_seek_and_integer_limits() {
        let c = PlaybackClock::default();
        c.configure(48_000, 480_000, true);
        c.rendered_output_frames.store(4800, SeqCst);
        c.callback_timestamp(Some(ts(1000, 1020)));
        c.anchor(0, 4800, 1_020_000_000);
        assert_eq!(
            c.position(Some(StreamInstant::from_millis(1010)), false)
                .frame,
            0
        );
        assert_eq!(
            c.position(Some(StreamInstant::from_millis(1070)), false)
                .frame,
            2400
        );
        // PCM interval ends; silence cannot advance the media position.
        assert_eq!(
            c.position(Some(StreamInstant::from_millis(1250)), false)
                .frame,
            4800
        );
        c.frozen_frame.store(2400, SeqCst);
        assert_eq!(
            c.position(Some(StreamInstant::from_millis(1300)), true)
                .frame,
            2400
        );
        c.resume();
        assert_eq!(
            c.position(Some(StreamInstant::from_millis(1300)), false)
                .frame,
            2400
        );
        c.reset_seek(200_000);
        assert_eq!(c.position(None, true).frame, 200_000);
        assert_eq!(ms_to_frames(-1, 48_000, 480_000), 0);
        assert_eq!(ms_to_frames(i64::MAX, 48_000, 480_000), 480_000);
        assert_eq!(frames_to_ms(48_000 * 3600 * 24, 48_000), 86_400_000);
    }
    #[test]
    fn unsupported_invalid_timestamp_and_stale_clock_fallback() {
        let c = PlaybackClock::default();
        c.configure(48_000, 480_000, false);
        c.rendered_output_frames.store(512, SeqCst);
        assert!(c.callback_timestamp(Some(ts(1000, 1010))).is_none());
        assert!(
            !c.position(Some(StreamInstant::from_millis(1000)), false)
                .audible
        );
        c.configure(48_000, 480_000, true);
        assert!(c.callback_timestamp(Some(ts(1010, 1000))).is_none());
        assert!(c.callback_timestamp(Some(ts(1020, 1030))).is_some());
        assert!(
            !c.position(Some(StreamInstant::from_millis(5000)), false)
                .audible
        );
    }
}

#[cfg(test)]
mod conversion_tests {
    use super::*;
    #[test]
    fn cumulative_output_clock_has_no_rounding_drift_and_seek_uses_source_frames() {
        for (source, output) in [(44_100, 48_000), (48_000, 44_100)] {
            let c = PlaybackClock::default();
            c.configure(source, u64::from(source) * 7200, false);
            c.output_sample_rate.store(output, SeqCst);
            let total = u64::from(output) * 3600;
            let mut emitted = 0;
            while emitted < total {
                let frames = (total - emitted).min(137);
                c.rendered_output_frames.fetch_add(frames, SeqCst);
                c.commit_output(frames);
                emitted += frames;
            }
            assert_eq!(c.rendered_frontier(), u64::from(source) * 3600);
            assert_eq!(c.buffered_frontier.load(SeqCst), c.rendered_frontier());
            assert_eq!(c.position(None, false).frame, c.rendered_frontier());
            c.reset_seek(u64::from(source) * 7 + 123);
            c.rendered_output_frames.store(u64::from(output), SeqCst);
            assert_eq!(c.rendered_frontier(), u64::from(source) * 8 + 123);
            assert_eq!(c.buffered_output_frames.load(SeqCst), 0);
        }
    }
    #[test]
    fn output_timestamps_latency_and_eof_deadline_use_device_rate() {
        let c = PlaybackClock::default();
        c.configure(44_100, 441_000, true);
        c.output_sample_rate.store(48_000, SeqCst);
        c.reset_seek(44_100);
        c.rendered_output_frames.store(4800, SeqCst);
        let ts = OutputStreamTimestamp {
            callback: StreamInstant::from_millis(1000),
            playback: StreamInstant::from_millis(1020),
        };
        c.callback_timestamp(Some(ts));
        c.anchor(0, 4800, 1_020_000_000);
        assert_eq!(c.frame_ns(4800), 100_000_000);
        let position = c.position(Some(StreamInstant::from_millis(1070)), false);
        assert!(position.audible);
        assert_eq!(position.frame, 44_100 + 2205);
        assert_eq!(position.latency_ms, Some(20.0));
        assert!(!c.tail_delivered(Some(OutputStreamTimestamp {
            callback: StreamInstant::from_millis(1119),
            playback: StreamInstant::from_millis(1139)
        })));
        assert!(c.tail_delivered(Some(OutputStreamTimestamp {
            callback: StreamInstant::from_millis(1120),
            playback: StreamInstant::from_millis(1140)
        })));
    }
}
