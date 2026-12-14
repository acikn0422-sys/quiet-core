//! Fixed-capacity interleaved f32 SPSC transport; each publication is frame aligned.
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};

use super::gain::{GainSmoother, SharedGain};
use cpal::{FromSample, SizedSample};
use rtrb::{Consumer, Producer, RingBuffer};

pub const BUFFER_MS: u32 = 500;

#[derive(Default)]
pub struct PlaybackSignals {
    /// Player-owned target survives session replacement; callback owns the ramp.
    pub gain: SharedGain,
    pub state: super::player_state::SharedPlaybackState,
    /// Control may wait for an in-flight callback to publish its final counters.
    pub rendering: AtomicBool,
    pub stop: AtomicBool,
    pub eof: AtomicBool,
    pub finished: AtomicBool,
    pub output_failed: AtomicBool,
    pub decoder_failed: AtomicBool,
    pub output_error_kind: AtomicU8,
    pub backend_xruns: AtomicU64,
    pub realtime_denied: AtomicBool,
    pub ready: AtomicBool,
    pub rendered_frames: AtomicU64,
    pub clock: super::clock::PlaybackClock,
    pub seek_requested: AtomicU64,
    pub producer_quiesced: AtomicU64,
    pub buffer_flushed: AtomicU64,
    pub seek_ready: AtomicU64,
    pub seek_target_frame: AtomicU64,
    /// Number of callbacks with missing PCM before normal EOF (not silent samples).
    pub underruns: AtomicU64,
    pub missing_frames: AtomicU64,
    pub buffered_samples: AtomicUsize,
}

pub fn create(
    sample_rate: u32,
    channels: u16,
) -> Result<(Producer<f32>, Consumer<f32>, usize), String> {
    if sample_rate == 0 || channels == 0 {
        return Err("Cannot buffer audio with zero sample rate or channels.".to_owned());
    }
    let frames = (u64::from(sample_rate) * u64::from(BUFFER_MS)).div_ceil(1000);
    let capacity = usize::try_from(frames)
        .ok()
        .and_then(|frames| frames.checked_mul(usize::from(channels)))
        .ok_or_else(|| "Audio buffer capacity exceeds this platform's limits.".to_owned())?;
    let (producer, consumer) = RingBuffer::new(capacity);
    Ok((producer, consumer, capacity))
}

/// Called only by the decoder thread. Full-buffer waits check cancellation every 1 ms.
/// Chunk commits publish complete frames together, so a temporary underrun never
/// consumes half a stereo frame and then shifts the channel order.
pub fn push_pcm(
    producer: &mut Producer<f32>,
    samples: &[f32],
    channels: usize,
    signals: &PlaybackSignals,
) -> bool {
    push_pcm_generation(producer, samples, channels, signals, 0)
}
pub fn push_pcm_generation(
    producer: &mut Producer<f32>,
    samples: &[f32],
    channels: usize,
    signals: &PlaybackSignals,
    generation: u64,
) -> bool {
    let mut offset = 0;
    while offset < samples.len() {
        if signals.stop.load(Ordering::Acquire)
            || signals.seek_requested.load(Ordering::SeqCst) != generation
        {
            return false;
        }
        let available = producer.slots() / channels * channels;
        let count = available.min(samples.len() - offset);
        if count == 0 {
            signals.ready.store(true, Ordering::Release);
            if generation > 0 && signals.seek_requested.load(Ordering::SeqCst) == generation {
                signals.seek_ready.store(generation, Ordering::Release);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            continue;
        }
        // Only the producer can reduce free slots; the reservation cannot race another writer.
        if let Ok(mut chunk) = producer.write_chunk(count) {
            let (first, second) = chunk.as_mut_slices();
            let split = offset + first.len();
            first.copy_from_slice(&samples[offset..split]);
            second.copy_from_slice(&samples[split..offset + count]);
            // Account before publication; the consumer can never subtract unaccounted PCM.
            signals.buffered_samples.fetch_add(count, Ordering::Relaxed);
            signals.clock.commit_output((count / channels) as u64);
            chunk.commit_all();
            offset += count;
        }
        if producer.slots() < channels {
            signals.ready.store(true, Ordering::Release);
            if generation > 0 && signals.seek_requested.load(Ordering::SeqCst) == generation {
                signals.seek_ready.store(generation, Ordering::Release);
            }
        }
    }
    true
}

/// Realtime path: bounded pop/convert/write and a few atomics per callback.
/// No allocation, IO, mutex, IPC, logging, sleeping or decoding.
pub fn render<T: SizedSample + FromSample<f32>>(
    output: &mut [T],
    consumer: &mut Consumer<f32>,
    channels: usize,
    signals: &PlaybackSignals,
    smoother: &mut GainSmoother,
) {
    render_timed(output, consumer, channels, signals, smoother, None);
}

pub fn render_timed<T: SizedSample + FromSample<f32>>(
    output: &mut [T],
    consumer: &mut Consumer<f32>,
    channels: usize,
    signals: &PlaybackSignals,
    smoother: &mut GainSmoother,
    timestamp: Option<cpal::OutputStreamTimestamp>,
) {
    signals.rendering.store(true, Ordering::SeqCst);
    let _render_guard = RenderGuard(&signals.rendering);
    let playback_ns = signals.clock.callback_timestamp(timestamp);
    let generation = signals.seek_requested.load(Ordering::SeqCst);
    // Consumer alone discards, and only after producer has stopped committing old PCM.
    if generation != signals.seek_ready.load(Ordering::Acquire) {
        if signals.producer_quiesced.load(Ordering::Acquire) == generation
            && signals.buffer_flushed.load(Ordering::Relaxed) != generation
        {
            let count = consumer.slots();
            if count > 0 {
                if let Ok(chunk) = consumer.read_chunk(count) {
                    chunk.commit_all();
                }
            }
            signals.buffered_samples.store(0, Ordering::Relaxed);
            signals.buffer_flushed.store(generation, Ordering::Release);
        }
        output.fill(T::EQUILIBRIUM);
        return;
    }
    if signals.state.load() != crate::models::playback::PlaybackState::Playing
        || signals.stop.load(Ordering::Acquire)
        || signals.output_failed.load(Ordering::Acquire)
        || signals.decoder_failed.load(Ordering::Acquire)
    {
        output.fill(T::EQUILIBRIUM);
        return;
    }
    let frontier = signals.clock.rendered_output_frames.load(Ordering::SeqCst);
    let mut rendered = 0_u64;
    let mut missing = 0_u64;
    let mut segment_start = 0_u64;
    let mut segment_media = frontier;
    let mut segment_frames = 0_u64;
    let mut frames = output.chunks_exact_mut(channels);
    for (index, frame) in frames.by_ref().enumerate() {
        let gated = signals.state.load() != crate::models::playback::PlaybackState::Playing
            || signals.stop.load(Ordering::Acquire)
            || signals.seek_requested.load(Ordering::SeqCst) != generation;
        // Ramp advances in device frames, including underrun silence, but never
        // consumes PCM or advances media time while paused/seeking/stopped.
        let gain = if gated {
            0.0
        } else {
            smoother.next_frame(signals.gain.target())
        };
        let available = !gated && consumer.slots() >= channels;
        if !available {
            if segment_frames > 0 {
                if let Some(start) = playback_ns {
                    signals.clock.anchor(
                        segment_media,
                        segment_frames,
                        start.saturating_add(signals.clock.frame_ns(segment_start)),
                    );
                }
                segment_frames = 0;
            }
            frame.fill(T::EQUILIBRIUM);
            // EOF Acquire precedes the second availability query to observe final commit.
            if !gated && !signals.eof.load(Ordering::Acquire) {
                missing += 1;
            }
            continue;
        }
        if segment_frames == 0 {
            segment_start = index as u64;
            segment_media = frontier.saturating_add(rendered);
        }
        // Reservation/commit is a whole frame, even when a frame wraps the ring.
        // Only this consumer reduces readable slots; the reservation cannot race.
        if let Ok(chunk) = consumer.read_chunk(channels) {
            let (first, second) = chunk.as_slices();
            for (sample, input) in frame.iter_mut().zip(first.iter().chain(second)) {
                *sample = convert_sample(*input * gain);
            }
            chunk.commit_all();
        } else {
            frame.fill(T::EQUILIBRIUM);
            continue;
        }
        rendered += 1;
        segment_frames += 1;
    }
    frames.into_remainder().fill(T::EQUILIBRIUM);
    if segment_frames > 0 {
        if let Some(start) = playback_ns {
            signals.clock.anchor(
                segment_media,
                segment_frames,
                start.saturating_add(signals.clock.frame_ns(segment_start)),
            );
        }
    }
    if rendered != 0 {
        signals
            .rendered_frames
            .fetch_add(rendered, Ordering::Relaxed);
        signals
            .clock
            .rendered_output_frames
            .fetch_add(rendered, Ordering::SeqCst);
        signals
            .buffered_samples
            .fetch_sub(rendered as usize * channels, Ordering::Relaxed);
    }
    if missing != 0 {
        signals.underruns.fetch_add(1, Ordering::Relaxed);
        signals.missing_frames.fetch_add(missing, Ordering::Relaxed);
    }
    // Keep stream alive through the final predicted DAC deadline, including a short last callback.
    if signals.eof.load(Ordering::Acquire)
        && consumer.slots() == 0
        && signals.seek_requested.load(Ordering::SeqCst) == generation
        && signals.state.load() == crate::models::playback::PlaybackState::Playing
        && signals.clock.tail_delivered(timestamp)
    {
        signals
            .clock
            .frozen_frame
            .store(signals.clock.rendered_frontier(), Ordering::SeqCst);
        signals.finished.store(true, Ordering::Release);
        signals.state.stop();
    }
}

/// Floating output preserves finite PCM (no limiter). Integer conversion must
/// satisfy dasp_sample's -1 <= x < 1 contract, including packed I24/U24.
fn convert_sample<T: SizedSample + FromSample<f32>>(sample: f32) -> T {
    let sample = if sample.is_finite() { sample } else { 0.0 };
    let sample = if T::FORMAT.is_float() {
        sample
    } else {
        sample.clamp(-1.0, f32::from_bits(1.0_f32.to_bits() - 1))
    };
    T::from_sample(sample)
}

struct RenderGuard<'a>(&'a AtomicBool);
impl Drop for RenderGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpal::Sample;
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    #[test]
    fn gain_is_shared_per_frame_across_channels_and_callback_boundaries() {
        for channels in [1, 2, 6, 8] {
            let (mut producer, mut consumer) = RingBuffer::new(channels * 10);
            let signals = PlaybackSignals::default();
            signals.clock.configure(1000, 10, false);
            signals.state.begin_loading().unwrap();
            signals.state.start_playing().unwrap();
            let pcm = vec![0.8_f32; channels * 10];
            assert!(push_pcm(&mut producer, &pcm, channels, &signals));
            signals.gain.publish(super::super::gain::VolumeSettings {
                volume: 0.5,
                muted: false,
            });
            let mut smoother = GainSmoother::new(1000, 1.0);
            let mut output = vec![0_f32; channels * 10];
            // A callback boundary must not restart the ramp.
            let (first, second) = output.split_at_mut(channels * 3);
            render(first, &mut consumer, channels, &signals, &mut smoother);
            render(second, &mut consumer, channels, &signals, &mut smoother);
            for (i, frame) in output.chunks_exact(channels).enumerate() {
                let expected = 0.8 * (1.0 - 0.75 * (i + 1) as f32 / 10.0);
                for sample in frame {
                    assert!((*sample - expected).abs() < 0.000001);
                }
            }
            assert_eq!(output[channels * 9], 0.2);
            assert_eq!(signals.rendered_frames.load(Ordering::Relaxed), 10);
            assert_eq!(signals.clock.rendered_frontier(), 10);
        }
    }

    #[test]
    fn partial_frame_is_not_consumed_and_wrap_keeps_gain_alignment() {
        let (mut producer, mut consumer) = RingBuffer::new(3);
        let signals = PlaybackSignals::default();
        signals.state.begin_loading().unwrap();
        signals.state.start_playing().unwrap();
        let mut smoother = GainSmoother::new(1000, 0.25);
        signals.gain.publish(super::super::gain::VolumeSettings {
            volume: 0.5,
            muted: false,
        });
        producer.push(0.4).unwrap();
        signals.buffered_samples.store(1, Ordering::Relaxed);
        let mut frame = [1.0_f32; 2];
        render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
        assert_eq!(frame, [0.0, 0.0]);
        assert_eq!(consumer.slots(), 1);
        assert_eq!(signals.rendered_frames.load(Ordering::Relaxed), 0);
        producer.push(-0.4).unwrap();
        signals.buffered_samples.fetch_add(1, Ordering::Relaxed);
        render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
        assert_eq!(frame, [0.1, -0.1]);
        // The next stereo frame crosses the ring's two slices.
        assert!(push_pcm(&mut producer, &[0.8, -0.8], 2, &signals));
        render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
        assert_eq!(frame, [0.2, -0.2]);
        assert_eq!(signals.missing_frames.load(Ordering::Relaxed), 1);
        assert_eq!(signals.buffered_samples.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn mute_advances_media_clock_pause_freezes_pcm_and_muted_eof_drains() {
        let (mut producer, mut consumer) = RingBuffer::new(40);
        let signals = PlaybackSignals::default();
        signals.clock.configure(1000, 20, false);
        signals.state.begin_loading().unwrap();
        signals.state.start_playing().unwrap();
        assert!(push_pcm(&mut producer, &[0.8; 40], 2, &signals));
        signals.gain.publish(super::super::gain::VolumeSettings {
            volume: 0.5,
            muted: true,
        });
        let mut smoother = GainSmoother::new(1000, 0.0);
        let mut frame = [1.0_f32; 2];
        render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
        assert_eq!(frame, [0.0; 2]);
        assert_eq!(signals.clock.rendered_frontier(), 1);
        signals.state.pause().unwrap();
        let slots = consumer.slots();
        for _ in 0..100 {
            render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
        }
        assert_eq!(consumer.slots(), slots);
        assert_eq!(signals.clock.rendered_frontier(), 1);
        assert_eq!(signals.underruns.load(Ordering::Relaxed), 0);
        signals.state.resume().unwrap();
        signals.eof.store(true, Ordering::Release);
        let mut tail = [1_f32; 40];
        render(&mut tail, &mut consumer, 2, &signals, &mut smoother);
        assert_eq!(tail, [0.0; 40]);
        assert_eq!(signals.clock.rendered_frontier(), 20);
        assert!(signals.finished.load(Ordering::Acquire));
        assert_eq!(signals.buffered_samples.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn finite_float_and_safe_integer_conversion_including_packed_formats() {
        assert_eq!(convert_sample::<f32>(2.0), 2.0);
        assert_eq!(convert_sample::<f32>(f32::NAN), 0.0);
        assert_eq!(convert_sample::<f64>(f32::INFINITY), 0.0);
        macro_rules! check {
            ($t:ty) => {
                for value in [-f32::MAX, -1.0, 0.0, 1.0, f32::MAX, f32::NAN, f32::INFINITY] {
                    let sample = convert_sample::<$t>(value).to_sample::<f32>();
                    assert!(sample.is_finite() && (-1.0..=1.0).contains(&sample));
                    if !value.is_finite() {
                        assert_eq!(sample, 0.0);
                    } else if value < 0.0 {
                        assert_eq!(sample, -1.0);
                    } else if value > 0.0 {
                        assert!(sample > 0.99);
                    }
                }
            };
        }
        check!(i8);
        check!(i16);
        check!(cpal::I24);
        check!(i32);
        check!(i64);
        check!(u8);
        check!(u16);
        check!(cpal::U24);
        check!(u32);
        check!(u64);
    }

    #[test]
    fn capacity_is_half_second_and_frame_aligned() {
        for rate in [44_100, 48_000, 96_000] {
            let (_, _, capacity) = create(rate, 2).unwrap();
            assert_eq!(capacity, rate as usize);
        }
        assert!(create(0, 2).is_err());
        assert!(create(48_000, 0).is_err());
    }

    #[test]
    fn underrun_silence_conversion_and_eof_drain() {
        let (mut producer, mut consumer) = RingBuffer::new(8);
        let signals = PlaybackSignals::default();
        let mut smoother = super::super::gain::GainSmoother::new(48_000, 1.0);
        signals.state.begin_loading().unwrap();
        signals.state.start_playing().unwrap();
        assert!(push_pcm(
            &mut producer,
            &[0.25, -0.25, 0.5, -0.5],
            2,
            &signals
        ));
        let mut output = [1.0_f32; 6];
        render(&mut output, &mut consumer, 2, &signals, &mut smoother);
        assert_eq!(output, [0.25, -0.25, 0.5, -0.5, 0.0, 0.0]);
        assert_eq!(signals.rendered_frames.load(Ordering::Relaxed), 2);
        assert_eq!(signals.underruns.load(Ordering::Relaxed), 1);
        assert!(!signals.finished.load(Ordering::Acquire));
        assert!(push_pcm(&mut producer, &[0.5, -0.5], 2, &signals));
        signals.eof.store(true, Ordering::Release);
        assert!(!signals.finished.load(Ordering::Acquire));
        let mut unsigned = [0_u16; 5];
        render(&mut unsigned, &mut consumer, 2, &signals, &mut smoother);
        assert_eq!(unsigned, [49152, 16384, 32768, 32768, 32768]);
        assert_eq!(signals.rendered_frames.load(Ordering::Relaxed), 3);
        assert_eq!(signals.underruns.load(Ordering::Relaxed), 1);
        assert_eq!(signals.buffered_samples.load(Ordering::Relaxed), 0);
        assert!(signals.finished.load(Ordering::Acquire));
        let mut signed = [1_i16; 4];
        render(&mut signed, &mut consumer, 2, &signals, &mut smoother);
        assert_eq!(signed, [0; 4]);
        assert_eq!(signals.underruns.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn pause_freezes_exact_next_pcm_frame_and_eof_is_not_premature() {
        let (mut producer, mut consumer) = RingBuffer::new(8);
        let signals = PlaybackSignals::default();
        let mut smoother = super::super::gain::GainSmoother::new(48_000, 1.0);
        signals.state.begin_loading().unwrap();
        signals.state.start_playing().unwrap();
        assert!(push_pcm(
            &mut producer,
            &[1., -1., 2., -2., 3., -3., 4., -4.],
            2,
            &signals
        ));
        signals.eof.store(true, Ordering::Release);
        let mut frame = [0_f32; 2];
        render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
        assert_eq!(frame, [1., -1.]);
        signals.state.pause().unwrap();
        let slots = consumer.slots();
        for _ in 0..1000 {
            let mut silent = [0_u16; 32];
            render(&mut silent, &mut consumer, 2, &signals, &mut smoother);
            assert_eq!(silent, [32768; 32]);
            assert_eq!(consumer.slots(), slots);
        }
        assert_eq!(signals.rendered_frames.load(Ordering::Relaxed), 1);
        assert_eq!(signals.underruns.load(Ordering::Relaxed), 0);
        assert!(!signals.finished.load(Ordering::Acquire));
        signals.state.resume().unwrap();
        render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
        assert_eq!(frame, [2., -2.]);
        signals.state.pause().unwrap();
        signals.state.resume().unwrap();
        let mut tail = [0_f32; 8];
        render(&mut tail, &mut consumer, 2, &signals, &mut smoother);
        assert_eq!(tail, [3., -3., 4., -4., 0., 0., 0., 0.]);
        assert!(signals.finished.load(Ordering::Acquire));
        assert_eq!(
            signals.state.load(),
            crate::models::playback::PlaybackState::Stopped
        );
    }

    #[test]
    fn full_producer_wait_is_cancellable_after_consumer_is_dropped() {
        let (mut producer, consumer) = RingBuffer::new(2);
        let signals = Arc::new(PlaybackSignals::default());
        signals.state.begin_loading().unwrap();
        signals.state.start_playing().unwrap();
        assert!(push_pcm(&mut producer, &[1.0, 2.0], 2, &signals));
        drop(consumer);
        let worker_signals = Arc::clone(&signals);
        let worker =
            std::thread::spawn(move || push_pcm(&mut producer, &[3.0, 4.0], 2, &worker_signals));
        std::thread::sleep(Duration::from_millis(10));
        let start = Instant::now();
        signals.stop.store(true, Ordering::Release);
        assert!(!worker.join().unwrap());
        assert!(start.elapsed() < Duration::from_millis(200));
    }

    #[test]
    fn concurrent_frame_publication_keeps_channel_order_through_underruns() {
        let (mut producer, mut consumer) = RingBuffer::new(6);
        let signals = Arc::new(PlaybackSignals::default());
        let mut smoother = GainSmoother::new(48_000, 1.0);
        signals.state.begin_loading().unwrap();
        signals.state.start_playing().unwrap();
        let worker_signals = Arc::clone(&signals);
        let worker = std::thread::spawn(move || {
            for i in 1..=1000 {
                assert!(push_pcm(
                    &mut producer,
                    &[i as f32, -(i as f32)],
                    2,
                    &worker_signals
                ));
            }
            worker_signals.eof.store(true, Ordering::Release);
        });
        let mut received = 0;
        let deadline = Instant::now() + Duration::from_secs(5);
        while !signals.finished.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline);
            let mut output = [0.0_f32; 14];
            render(&mut output, &mut consumer, 2, &signals, &mut smoother);
            for frame in output.as_chunks::<2>().0 {
                if frame[0] != 0.0 {
                    received += 1;
                    assert_eq!(*frame, [received as f32, -(received as f32)]);
                } else {
                    assert_eq!(frame[1], 0.0);
                }
            }
            std::thread::yield_now();
        }
        worker.join().unwrap();
        assert_eq!(received, 1000);
        assert_eq!(signals.rendered_frames.load(Ordering::Relaxed), 1000);
    }
}
