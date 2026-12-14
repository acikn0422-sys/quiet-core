use crate::models::audio::{TestToneOutput, TestToneStatus};
use cpal::traits::StreamTrait;
use std::f64::consts::TAU;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc::Receiver,
    Arc, Mutex, MutexGuard,
};

use cpal::{FromSample, Sample};

pub const FREQUENCY_HZ: f64 = 440.0;
pub const AMPLITUDE: f64 = 0.1; // -20 dBFS peak; sine RMS is about -23 dBFS.

/// Owned by the data callback. Phase advances once per frame, never per channel.
pub struct TestTone {
    phase: f64,
    phase_increment: f64,
    channels: usize,
}

impl TestTone {
    pub fn new(sample_rate: u32, channels: u16) -> Result<Self, String> {
        if channels == 0 || f64::from(sample_rate) <= 2.0 * FREQUENCY_HZ {
            return Err(format!(
                "Invalid configuration for a 440 Hz test tone: {sample_rate} Hz, {channels} channels"
            ));
        }
        Ok(Self {
            phase: 0.0,
            phase_increment: TAU * FREQUENCY_HZ / f64::from(sample_rate),
            channels: usize::from(channels),
        })
    }

    /// No allocations, locks, logging, IO or IPC in this render path.
    pub fn render<T: Sample + FromSample<f64>>(&mut self, output: &mut [T]) {
        let mut frames = output.chunks_exact_mut(self.channels);
        for frame in &mut frames {
            frame.fill(T::from_sample(self.phase.sin() * AMPLITUDE));
            self.phase += self.phase_increment;
            if self.phase >= TAU {
                self.phase -= TAU;
            }
        }
        // A malformed partial frame is silent and does not consume oscillator phase.
        frames.into_remainder().fill(T::EQUILIBRIUM);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequency_level_and_channel_alignment_at_common_rates() {
        for rate in [44_100, 48_000, 96_000] {
            let mut mono = vec![0.0_f64; rate as usize + 1];
            TestTone::new(rate, 1).unwrap().render(&mut mono);
            let crossings = mono[..rate as usize]
                .windows(2)
                .filter(|p| p[0] <= 0.0 && p[1] > 0.0)
                .count();
            assert_eq!(crossings, 440, "frequency at {rate} Hz");
            assert!(mono.iter().all(|v| v.abs() <= AMPLITUDE));
            let rms =
                (mono[..rate as usize].iter().map(|v| v * v).sum::<f64>() / f64::from(rate)).sqrt();
            assert!((rms - AMPLITUDE / 2.0_f64.sqrt()).abs() < 1e-10);
            for channels in [2, 6] {
                let mut interleaved = vec![0.0_f64; mono.len() * channels as usize];
                TestTone::new(rate, channels)
                    .unwrap()
                    .render(&mut interleaved);
                for (frame, value) in interleaved.chunks_exact(channels as usize).zip(&mono) {
                    assert!(frame.iter().all(|sample| sample == value));
                }
            }
        }
    }

    #[test]
    fn phase_survives_callback_boundaries_and_partial_frames_are_silent() {
        let mut whole = [0.0_f32; 1000];
        TestTone::new(48_000, 2).unwrap().render(&mut whole);
        let mut split = [0.0_f32; 1000];
        let mut tone = TestTone::new(48_000, 2).unwrap();
        for chunk in split.chunks_mut(74) {
            tone.render(chunk);
        }
        assert_eq!(whole, split);
        let mut partial = [1.0_f32; 3];
        TestTone::new(48_000, 2).unwrap().render(&mut partial);
        assert_eq!(partial, [0.0; 3]);
    }

    #[test]
    fn pcm_conversion_keeps_unsigned_silence_centered_and_peak_low() {
        let mut signed = [0_i16; 4800];
        let mut unsigned = [0_u16; 4800];
        TestTone::new(48_000, 1).unwrap().render(&mut signed);
        TestTone::new(48_000, 1).unwrap().render(&mut unsigned);
        assert_eq!(unsigned[0], 32768);
        for (a, b) in signed.into_iter().zip(unsigned) {
            assert_eq!(i32::from(b) - 32768, i32::from(a));
            assert!(i32::from(a).abs() <= 3277);
        }
    }

    #[test]
    fn rejects_zero_channels_and_rates_below_nyquist() {
        assert!(TestTone::new(48_000, 0).is_err());
        assert!(TestTone::new(0, 2).is_err());
        assert!(TestTone::new(880, 2).is_err());
    }
}

/// Tauri owns this state for the entire application lifetime, including the stream.
#[derive(Default)]
pub struct AudioOutputState {
    inner: Mutex<ToneState>,
}

#[derive(Default)]
struct ToneState {
    active: Option<ActiveTone>,
    output: Option<TestToneOutput>,
    error: Option<String>,
}

pub(crate) struct ActiveTone {
    pub stream: cpal::Stream,
    pub signals: Arc<CallbackSignals>,
    pub errors: Receiver<cpal::Error>,
}

#[derive(Default)]
pub(crate) struct CallbackSignals {
    pub failed: AtomicBool,
    pub rendered_frames: AtomicU64,
}

impl AudioOutputState {
    fn lock(&self) -> Result<MutexGuard<'_, ToneState>, String> {
        self.inner
            .lock()
            .map_err(|_| "Test-tone state is unavailable; restart Quiet Core.".to_owned())
    }

    pub fn start(&self) -> Result<TestToneStatus, String> {
        let mut state = self.lock()?;
        state.collect_stream_error();
        // A repeated Start replaces the old stream; it can never stack two tones.
        state.active.take();
        state.output = None;
        state.error = None;
        match super::output::start_default_output() {
            Ok((active, output)) => {
                state.output = Some(output);
                state.active = Some(active);
                Ok(state.snapshot())
            }
            Err(error) => {
                eprintln!("Test tone could not start: {error}");
                state.error = Some(error.clone());
                Err(error)
            }
        }
    }

    pub fn stop(&self) -> Result<TestToneStatus, String> {
        let mut state = self.lock()?;
        state.collect_stream_error();
        if let Some(active) = state.active.take() {
            // Always drop, even when the backend cannot pause or the device is gone.
            if let Err(error) = active.stream.pause() {
                let message = format!("Could not pause test tone; stream was released: {error}");
                eprintln!("{message}");
                state.error = Some(message);
            }
            drop(active);
        }
        Ok(state.snapshot())
    }

    pub fn status(&self) -> Result<TestToneStatus, String> {
        let mut state = self.lock()?;
        state.collect_stream_error();
        Ok(state.snapshot())
    }
}

impl ToneState {
    /// Run on a command worker, never on the audio thread. One error per stream.
    fn collect_stream_error(&mut self) {
        if let Some(active) = self.active.as_ref() {
            if active.signals.failed.load(Ordering::Acquire) {
                let detail = active
                    .errors
                    .try_recv()
                    .map(|error| error.to_string())
                    .unwrap_or_else(|_| "The output device stopped responding.".to_owned());
                let message = format!("Test tone stopped after an output-stream error: {detail}. Check the output device and start again.");
                eprintln!("{message}");
                self.error = Some(message);
                self.active.take();
            }
        }
    }

    fn snapshot(&self) -> TestToneStatus {
        TestToneStatus {
            playing: self.active.is_some(),
            output: self.output.clone(),
            frequency_hz: FREQUENCY_HZ,
            amplitude: AMPLITUDE,
            rendered_frames: self.active.as_ref().map_or(0, |active| {
                active.signals.rendered_frames.load(Ordering::Relaxed)
            }),
            error: self.error.clone(),
        }
    }
}

#[cfg(test)]
mod output_state_tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn stop_is_safe_before_start_and_repeatedly() {
        let state = AudioOutputState::default();
        for _ in 0..3 {
            let status = state.stop().unwrap();
            assert!(!status.playing);
            assert!(status.output.is_none());
            assert!(status.error.is_none());
        }
    }

    #[test]
    #[ignore = "plays real 440 Hz audio twice; run explicitly with --ignored --nocapture"]
    fn real_test_tone_smoke() {
        let state = AudioOutputState::default();
        state.stop().unwrap();
        for _ in 0..2 {
            let started = state.start().expect("default output should start");
            println!("{}", serde_json::to_string_pretty(&started).unwrap());
            std::thread::sleep(Duration::from_millis(700));
            let running = state.status().unwrap();
            assert!(running.playing, "{:?}", running.error);
            assert!(
                running.rendered_frames > 0,
                "data callback must run after command returns"
            );
            let stopped = state.stop().unwrap();
            assert!(!stopped.playing);
            assert!(stopped.error.is_none(), "{:?}", stopped.error);
            std::thread::sleep(Duration::from_millis(200));
        }
        assert!(!state.stop().unwrap().playing);
    }
}
