use std::{
    sync::{
        atomic::Ordering,
        mpsc::{sync_channel, SyncSender},
        Arc,
    },
    time::Duration,
};

use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    FromSample, SampleFormat, SizedSample,
};

use super::test_tone::{ActiveTone, CallbackSignals, TestTone};
use crate::models::audio::TestToneOutput;

pub(crate) fn start_default_output() -> Result<(ActiveTone, TestToneOutput), String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or_else(|| "No default output device is available. Connect or select an output device and try again.".to_owned())?;
    let device_id = device
        .id()
        .map_err(|e| format!("Could not identify the default output device: {e}"))?
        .to_string();
    let device_name = device
        .description()
        .map_err(|e| format!("Could not read the default output device name: {e}"))?
        .name()
        .to_owned();
    let supported = device.default_output_config().map_err(|e| {
        format!("Could not read the default output configuration for {device_name}: {e}")
    })?;
    ensure_pcm_format(supported.sample_format())?;
    let output = TestToneOutput {
        device_id,
        device_name,
        sample_rate: supported.sample_rate(),
        channels: supported.channels(),
        sample_format: format!("{:?}", supported.sample_format()),
    };
    let config = supported.config();
    let signals = Arc::new(CallbackSignals::default());
    let (errors_tx, errors_rx) = sync_channel(1);
    macro_rules! build {
        ($sample:ty) => {
            build_stream::<$sample>(&device, config, Arc::clone(&signals), errors_tx)
        };
    }
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build!(f32),
        SampleFormat::F64 => build!(f64),
        SampleFormat::I8 => build!(i8),
        SampleFormat::I16 => build!(i16),
        SampleFormat::I24 => build!(cpal::I24),
        SampleFormat::I32 => build!(i32),
        SampleFormat::I64 => build!(i64),
        SampleFormat::U8 => build!(u8),
        SampleFormat::U16 => build!(u16),
        SampleFormat::U24 => build!(cpal::U24),
        SampleFormat::U32 => build!(u32),
        SampleFormat::U64 => build!(u64),
        format => return Err(format!("Unsupported test-tone sample format: {format:?}")),
    }
    .map_err(|e| {
        format!(
            "Could not build output stream for {}: {e}",
            output.device_name
        )
    })?;
    // CPAL-created streams are stopped until play() succeeds.
    stream.play().map_err(|e| {
        format!(
            "Could not start output stream for {}: {e}",
            output.device_name
        )
    })?;
    Ok((
        ActiveTone {
            stream,
            signals,
            errors: errors_rx,
        },
        output,
    ))
}

fn ensure_pcm_format(format: SampleFormat) -> Result<(), String> {
    if format.is_float() || format.is_int() || format.is_uint() {
        Ok(())
    } else {
        Err(format!("Unsupported test-tone sample format: {format:?}. This 440 Hz generator requires PCM; DSD is not supported."))
    }
}

fn build_stream<T: SizedSample + FromSample<f64>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    signals: Arc<CallbackSignals>,
    errors: SyncSender<cpal::Error>,
) -> Result<cpal::Stream, String> {
    let mut tone = TestTone::new(config.sample_rate, config.channels)?;
    let channels = usize::from(config.channels);
    let error_signals = Arc::clone(&signals);
    let mut reported = false;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                if signals.failed.load(Ordering::Acquire) {
                    data.fill(T::EQUILIBRIUM);
                    return;
                }
                tone.render(data);
                signals
                    .rendered_frames
                    .fetch_add((data.len() / channels) as u64, Ordering::Relaxed);
            },
            move |error| {
                // Bounded, nonblocking handoff. Formatting/logging happens on a worker.
                if !reported {
                    reported = true;
                    let _ = errors.try_send(error);
                    error_signals.failed.store(true, Ordering::Release);
                }
            },
            Some(Duration::from_secs(2)),
        )
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_formats_are_supported_and_dsd_returns_clear_error() {
        for format in [
            SampleFormat::F32,
            SampleFormat::F64,
            SampleFormat::I8,
            SampleFormat::I16,
            SampleFormat::I24,
            SampleFormat::I32,
            SampleFormat::I64,
            SampleFormat::U8,
            SampleFormat::U16,
            SampleFormat::U24,
            SampleFormat::U32,
            SampleFormat::U64,
        ] {
            assert!(ensure_pcm_format(format).is_ok());
        }
        for format in [
            SampleFormat::DsdU8,
            SampleFormat::DsdU16,
            SampleFormat::DsdU32,
        ] {
            assert!(ensure_pcm_format(format)
                .unwrap_err()
                .contains("DSD is not supported"));
        }
    }
}

/// Device/configuration handles stay in Rust; only `info` crosses IPC.
pub(crate) struct FileOutput {
    device: cpal::Device,
    config: cpal::SupportedStreamConfig,
    pub info: TestToneOutput,
    pub negotiated: NegotiatedOutputConfig,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct NegotiatedOutputConfig {
    pub pcm: super::conversion::PcmFormat,
    pub sample_format: SampleFormat,
}

pub(crate) fn select_file_output(
    sample_rate: u32,
    channels: u16,
) -> Result<FileOutput, crate::models::media::DecodeError> {
    use crate::models::media::DecodeError;
    let device = cpal::default_host().default_output_device().ok_or_else(|| DecodeError::new("device_unavailable", "No default output device is available. Connect or select an output device and try again."))?;
    let device_name = device
        .description()
        .map_err(|e| {
            DecodeError::new(
                "device_unavailable",
                format!("Could not read output device name: {e}"),
            )
        })?
        .name()
        .to_owned();
    let device_id = device
        .id()
        .map_err(|e| {
            DecodeError::new(
                "device_unavailable",
                format!("Could not identify output device: {e}"),
            )
        })?
        .to_string();
    let ranges = device.supported_output_configs().map_err(|e| {
        DecodeError::new(
            "output_config_unavailable",
            format!("Could not enumerate output configurations for {device_name}: {e}"),
        )
    })?;
    let default = device.default_output_config().ok();
    let config = negotiate_config(ranges, default.as_ref(), sample_rate, channels)?;
    let negotiated = NegotiatedOutputConfig {
        pcm: super::conversion::PcmFormat {
            source_rate: sample_rate,
            source_channels: channels,
            output_rate: config.sample_rate(),
            output_channels: config.channels(),
        },
        sample_format: config.sample_format(),
    };
    let info = TestToneOutput {
        device_name,
        device_id,
        sample_rate: config.sample_rate(),
        channels: config.channels(),
        sample_format: format!("{:?}", config.sample_format()),
    };
    Ok(FileOutput {
        device,
        config,
        info,
        negotiated,
    })
}

/// Pure selection over CPAL-reported capabilities. No device-name/rate assumptions.
fn negotiate_config(
    ranges: impl IntoIterator<Item = cpal::SupportedStreamConfigRange>,
    default: Option<&cpal::SupportedStreamConfig>,
    source_rate: u32,
    source_channels: u16,
) -> Result<cpal::SupportedStreamConfig, crate::models::media::DecodeError> {
    use crate::models::media::DecodeError;
    if !matches!(source_channels, 1 | 2) {
        return Err(DecodeError::new("unsupported_channels", format!("Source has {source_channels} channels; only mono/stereo output mapping is supported.")));
    }
    if source_rate == 0 {
        return Err(DecodeError::new(
            "no_compatible_output",
            "Source sample rate is zero.",
        ));
    }
    let mut candidates = Vec::new();
    let mut has_pcm = false;
    let mut has_mono_stereo = false;
    for range in ranges {
        has_pcm |= pcm_format_rank(range.sample_format()).is_some();
        has_mono_stereo |= matches!(range.channels(), 1 | 2);
        if range.min_sample_rate() == 0 || range.max_sample_rate() < range.min_sample_rate() {
            continue;
        }
        // A continuous range permits its nearest rate, as well as a reported default rate.
        let rate = source_rate.clamp(range.min_sample_rate(), range.max_sample_rate());
        if let Some(config) = range.try_with_sample_rate(rate) {
            candidates.push(config);
        }
        if let Some(config) = default.and_then(|d| range.try_with_sample_rate(d.sample_rate())) {
            candidates.push(config);
        }
    }
    if let Some(default) = default {
        // default_output_config is also an actual CPAL capability, useful when a
        // backend reports a default but an empty list of ranges.
        has_pcm |= pcm_format_rank(default.sample_format()).is_some();
        has_mono_stereo |= matches!(default.channels(), 1 | 2);
        candidates.push(*default);
    }
    let selected = candidates
        .into_iter()
        .filter_map(|config| {
            let format_rank = pcm_format_rank(config.sample_format())?;
            super::conversion::PcmFormat {
                source_rate,
                source_channels,
                output_rate: config.sample_rate(),
                output_channels: config.channels(),
            }
            .validate()
            .ok()?;
            let same_rate = config.sample_rate() == source_rate;
            let same_channels = config.channels() == source_channels;
            let default_rate = default.is_some_and(|d| d.sample_rate() == config.sample_rate());
            // Exact passthrough first. Otherwise retain channel count, prefer a native
            // default rate, then nearest rate. Prefer float among equivalent choices.
            let rank = (
                !(same_rate && same_channels),
                !same_channels,
                !same_rate,
                !default_rate,
                config.sample_rate().abs_diff(source_rate),
                format_rank,
                config.sample_rate(),
                config.channels(),
            );
            Some((rank, config))
        })
        .min_by_key(|(rank, _)| *rank);
    selected.map(|(_, config)| config).ok_or_else(|| {
        if has_pcm && !has_mono_stereo {
            DecodeError::new("unsupported_channels", "Device reports no supported mono/stereo channel configuration.")
        } else {
            DecodeError::new("no_compatible_output", format!("No convertible PCM output configuration for source {source_rate} Hz / {source_channels} channels. Device may expose no output, DSD only, or rates beyond the supported conversion ratio."))
        }
    })
}

fn pcm_format_rank(format: SampleFormat) -> Option<u8> {
    Some(match format {
        SampleFormat::F32 => 0,
        SampleFormat::F64 => 1,
        SampleFormat::I32 => 2,
        SampleFormat::I24 => 3,
        SampleFormat::I16 => 4,
        SampleFormat::U32 => 5,
        SampleFormat::U24 => 6,
        SampleFormat::U16 => 7,
        SampleFormat::I64 => 8,
        SampleFormat::U64 => 9,
        SampleFormat::I8 => 10,
        SampleFormat::U8 => 11,
        _ => return None,
    })
}

pub(crate) fn build_file_stream(
    output: &FileOutput,
    consumer: rtrb::Consumer<f32>,
    signals: Arc<super::buffer::PlaybackSignals>,
) -> Result<cpal::Stream, String> {
    macro_rules! build {
        ($sample:ty) => {
            build_file_stream_typed::<$sample>(
                &output.device,
                output.config.config(),
                consumer,
                signals,
            )
        };
    }
    let result = match output.negotiated.sample_format {
        SampleFormat::F32 => build!(f32),
        SampleFormat::F64 => build!(f64),
        SampleFormat::I8 => build!(i8),
        SampleFormat::I16 => build!(i16),
        SampleFormat::I24 => build!(cpal::I24),
        SampleFormat::I32 => build!(i32),
        SampleFormat::I64 => build!(i64),
        SampleFormat::U8 => build!(u8),
        SampleFormat::U16 => build!(u16),
        SampleFormat::U24 => build!(cpal::U24),
        SampleFormat::U32 => build!(u32),
        SampleFormat::U64 => build!(u64),
        format => return Err(format!("Unsupported device sample format: {format:?}")),
    };
    result.map_err(|e| {
        format!(
            "stream_init_failed: Could not build file output stream for {}: {e}",
            output.info.device_name
        )
    })
}

fn build_file_stream_typed<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut consumer: rtrb::Consumer<f32>,
    signals: Arc<super::buffer::PlaybackSignals>,
) -> Result<cpal::Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    let error_signals = Arc::clone(&signals);
    let mut smoother = super::gain::GainSmoother::new(config.sample_rate, signals.gain.target());
    device.build_output_stream(
        config,
        move |data: &mut [T], info| {
            super::buffer::render_timed(
                data,
                &mut consumer,
                channels,
                &signals,
                &mut smoother,
                Some(info.timestamp()),
            )
        },
        move |error| record_file_output_error(&error_signals, error.kind()),
        Some(Duration::from_secs(2)),
    )
}

#[cfg(test)]
#[path = "output_tests.rs"]
mod file_output_tests;

/// CPAL 0.18 reports nonfatal scheduling/overload notices through the error callback too.
/// Keep these distinct from a disconnected/invalidated stream; no formatting or locks here.
pub(crate) fn record_file_output_error(
    signals: &super::buffer::PlaybackSignals,
    kind: cpal::ErrorKind,
) {
    use cpal::ErrorKind::*;
    match kind {
        Xrun => {
            signals.backend_xruns.fetch_add(1, Ordering::Relaxed);
        }
        RealtimeDenied => {
            signals.realtime_denied.store(true, Ordering::Release);
        }
        _ => {
            let code = match kind {
                DeviceBusy => 1,
                DeviceChanged => 2,
                DeviceNotAvailable => 3,
                HostUnavailable => 4,
                InvalidInput => 5,
                PermissionDenied => 6,
                ResourceExhausted => 7,
                StreamInvalidated => 8,
                UnsupportedConfig => 9,
                UnsupportedOperation => 10,
                BackendError => 11,
                _ => 12,
            };
            let _ = signals.output_error_kind.compare_exchange(
                0,
                code,
                Ordering::Relaxed,
                Ordering::Relaxed,
            );
            signals.output_failed.store(true, Ordering::Release);
            signals.stop.store(true, Ordering::Release);
            signals.state.stop();
        }
    }
}

pub(crate) fn file_output_error_message(code: u8) -> &'static str {
    match code {
        1 => "The output device is busy.",
        2 => "The audio route changed; playback stopped. Play again to renegotiate the current output device and rebuild PCM conversion.",
        3 => "The output device is no longer available or was disconnected.",
        4 => "The audio host is unavailable.",
        5 => "The audio backend rejected an output argument.",
        6 => "The audio subsystem denied output access.",
        7 => "The audio subsystem reached an OS resource limit.",
        8 => "The output stream configuration was invalidated and must be rebuilt.",
        9 => "The audio backend no longer supports this output configuration.",
        10 => "The audio backend does not support the requested output operation.",
        11 => "The audio backend returned an unclassified output error.",
        _ => "The output stream failed or the device stopped responding.",
    }
}

#[cfg(test)]
mod output_error_tests {
    use super::*;
    #[test]
    fn nonfatal_notices_continue_but_device_failure_cancels() {
        let signals = super::super::buffer::PlaybackSignals::default();
        record_file_output_error(&signals, cpal::ErrorKind::Xrun);
        record_file_output_error(&signals, cpal::ErrorKind::RealtimeDenied);
        assert_eq!(signals.backend_xruns.load(Ordering::Relaxed), 1);
        assert!(signals.realtime_denied.load(Ordering::Acquire));
        assert!(!signals.stop.load(Ordering::Acquire));
        record_file_output_error(&signals, cpal::ErrorKind::StreamInvalidated);
        assert!(signals.stop.load(Ordering::Acquire));
        assert!(signals.output_failed.load(Ordering::Acquire));
        assert_eq!(signals.output_error_kind.load(Ordering::Relaxed), 8);
        record_file_output_error(&signals, cpal::ErrorKind::DeviceNotAvailable);
        assert_eq!(signals.output_error_kind.load(Ordering::Relaxed), 8);
    }
}
