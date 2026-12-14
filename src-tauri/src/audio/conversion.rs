//! Worker-owned PCM adaptation. No part of this module runs in the CPAL callback.
use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};

use crate::models::media::DecodeError;

const BLOCK: usize = 1024;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PcmFormat {
    pub source_rate: u32,
    pub source_channels: u16,
    pub output_rate: u32,
    pub output_channels: u16,
}
impl PcmFormat {
    pub fn validate(self) -> Result<(), DecodeError> {
        if !matches!(self.source_channels, 1 | 2) || !matches!(self.output_channels, 1 | 2) {
            return Err(DecodeError::new("unsupported_channels", "File output supports mono and stereo only; no unverified surround mapping is performed."));
        }
        let ratio = self.output_rate as f64 / self.source_rate as f64;
        if self.source_rate == 0 || self.output_rate == 0 || !(1.0 / 16.0..=16.0).contains(&ratio) {
            return Err(DecodeError::new(
                "resampling_init_failed",
                "Invalid PCM rate or conversion ratio outside the supported 1/16..16 range.",
            ));
        }
        Ok(())
    }
}

pub(crate) struct PcmConverter {
    pub format: PcmFormat,
    sinc: Option<SincFixedIn<f32>>,
    input: Vec<Vec<f32>>,
    output: Vec<Vec<f32>>,
    pending: usize,
    delay: usize,
    input_frames: u64,
    emitted_frames: u64,
    finished: bool,
}

impl PcmConverter {
    pub fn new(format: PcmFormat) -> Result<Self, DecodeError> {
        format.validate()?;
        let sinc = if format.source_rate == format.output_rate {
            None
        } else {
            Some(
                SincFixedIn::<f32>::new(
                    format.output_rate as f64 / format.source_rate as f64,
                    1.0,
                    SincInterpolationParameters {
                        sinc_len: 256,
                        f_cutoff: 0.95,
                        interpolation: SincInterpolationType::Cubic,
                        oversampling_factor: 256,
                        window: WindowFunction::BlackmanHarris2,
                    },
                    BLOCK,
                    usize::from(format.output_channels),
                )
                .map_err(|e| DecodeError::new("resampling_init_failed", e.to_string()))?,
            )
        };
        let delay = sinc.as_ref().map_or(0, Resampler::output_delay);
        let output = sinc
            .as_ref()
            .map_or_else(Vec::new, |s| s.output_buffer_allocate(true));
        Ok(Self {
            format,
            sinc,
            output,
            input: vec![vec![0.0; BLOCK]; usize::from(format.output_channels)],
            pending: 0,
            delay,
            input_frames: 0,
            emitted_frames: 0,
            finished: false,
        })
    }

    /// Seek runs only after the existing producer-quiesce / consumer-flush handshake.
    pub fn reset(&mut self) {
        if let Some(sinc) = &mut self.sinc {
            sinc.reset();
            self.delay = sinc.output_delay();
        }
        for plane in &mut self.input {
            plane.fill(0.0);
        }
        self.pending = 0;
        self.input_frames = 0;
        self.emitted_frames = 0;
        self.finished = false;
    }

    fn target_frames(&self) -> u64 {
        (u128::from(self.input_frames) * u128::from(self.format.output_rate))
            .div_ceil(u128::from(self.format.source_rate))
            .min(u128::from(u64::MAX)) as u64
    }

    /// Each caller chunk may end anywhere. Only full fixed blocks reach Rubato, so
    /// chunk boundaries never restart the filter or change its fractional phase.
    pub fn process(&mut self, samples: &[f32]) -> Result<Vec<f32>, String> {
        let channels = usize::from(self.format.source_channels);
        if self.finished
            || !samples.len().is_multiple_of(channels)
            || samples.iter().any(|s| !s.is_finite())
        {
            return Err("resampling_failed: Invalid PCM or input after converter EOF.".to_owned());
        }
        let mut result = Vec::new();
        for frame in samples.chunks_exact(channels) {
            let (left, right) = if channels == 1 {
                (frame[0], frame[0])
            } else {
                (frame[0], frame[1])
            };
            // Scale each channel before summing to avoid overflowing finite input.
            let left = if self.format.output_channels == 1 {
                left * 0.5 + right * 0.5
            } else {
                left
            };
            self.input_frames += 1;
            if self.sinc.is_none() {
                result.push(left);
                if self.format.output_channels == 2 {
                    result.push(right);
                }
                self.emitted_frames += 1;
            } else {
                self.input[0][self.pending] = left;
                if self.format.output_channels == 2 {
                    self.input[1][self.pending] = right;
                }
                self.pending += 1;
                if self.pending == BLOCK {
                    self.process_block(&mut result)?;
                }
            }
        }
        Ok(result)
    }

    fn process_block(&mut self, result: &mut Vec<f32>) -> Result<(), String> {
        let Some(sinc) = &mut self.sinc else {
            return Ok(());
        };
        let (_, frames) = sinc
            .process_into_buffer(&self.input, &mut self.output, None)
            .map_err(|e| format!("resampling_failed: {e}"))?;
        self.pending = 0;
        let skip = self.delay.min(frames);
        self.delay -= skip;
        // Zero padding only releases real delayed audio. It never extends media duration.
        let take =
            (frames - skip).min(self.target_frames().saturating_sub(self.emitted_frames) as usize);
        for i in skip..skip + take {
            for plane in &self.output {
                let sample = plane[i];
                if !sample.is_finite() {
                    return Err("resampling_failed: Nonfinite resampler output.".to_owned());
                }
                result.push(sample);
            }
        }
        self.emitted_frames += take as u64;
        Ok(())
    }

    /// Compensate output_delay at the head, then zero-pad the last input block and
    /// flush the filter tail. Emit exactly ceil(source_frames * out/in), including
    /// very short files and EOF on an exact block boundary. Never loop unboundedly.
    pub fn finish(&mut self) -> Result<Vec<f32>, String> {
        if self.finished {
            return Ok(Vec::new());
        }
        let mut result = Vec::new();
        if self.sinc.is_some() {
            for plane in &mut self.input {
                plane[self.pending..].fill(0.0);
            }
            self.process_block(&mut result)?;
            for plane in &mut self.input {
                plane.fill(0.0);
            }
            // The 256-tap filter plus one partial block needs fewer than four
            // 1024-frame blocks for every admitted ratio (1/16..16).
            for _ in 0..4 {
                if self.emitted_frames == self.target_frames() {
                    break;
                }
                self.process_block(&mut result)?;
            }
        }
        if self.emitted_frames != self.target_frames() {
            return Err(
                "resampling_failed: Resampler tail did not reach the expected output length."
                    .to_owned(),
            );
        }
        self.finished = true;
        Ok(result)
    }
}

#[cfg(test)]
#[path = "conversion_tests.rs"]
mod tests;
