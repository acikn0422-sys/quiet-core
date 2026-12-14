//! File -> metadata + streaming PCM. This module never opens an audio device.

pub mod symphonia;

use std::{path::Path, time::Instant};

use crate::models::media::{
    AudioFileInfo, DecodeError, DecodeTestResult, DecodedChunk, DecoderDiagnostics,
};

/// The future audio engine can consume this interface without knowing Symphonia.
pub trait StreamingDecoder: Send {
    fn info(&self) -> &AudioFileInfo;
    fn diagnostics(&self) -> &DecoderDiagnostics;
    fn next_chunk(&mut self) -> Result<Option<DecodedChunk>, DecodeError>;
    fn seek_to_frame(
        &mut self,
        frame: u64,
    ) -> Result<crate::models::media::SeekDiagnostics, DecodeError>;
}

pub fn decode_test(path: &Path) -> Result<DecodeTestResult, DecodeError> {
    let start = Instant::now();
    let mut decoder = symphonia::SymphoniaDecoder::open(path)?;
    let mut result = inspect_decoder(&mut decoder)?;
    result.elapsed_ms = start.elapsed().as_millis();
    Ok(result)
}

/// Fully drain a decoder, retaining just one chunk and scalar statistics.
fn inspect_decoder(decoder: &mut dyn StreamingDecoder) -> Result<DecodeTestResult, DecodeError> {
    let mut chunks = 0;
    let mut frames = 0;
    let mut samples = 0;
    let mut duration = 0.0;
    let mut peak = 0.0_f32;
    let mut nan = 0;
    let mut inf = 0;
    while let Some(chunk) = decoder.next_chunk()? {
        if chunk.channels == 0
            || chunk.sample_rate == 0
            || chunk.frames.checked_mul(chunk.channels as usize) != Some(chunk.samples.len())
        {
            return Err(DecodeError::new(
                "invalid_pcm",
                "Decoder returned an invalid PCM frame layout.",
            ));
        }
        chunks += 1;
        frames += chunk.frames as u64;
        samples += chunk.samples.len() as u64;
        duration += chunk.frames as f64 / f64::from(chunk.sample_rate);
        for sample in &chunk.samples {
            if sample.is_nan() {
                nan += 1;
            } else if sample.is_infinite() {
                inf += 1;
            } else {
                peak = peak.max(sample.abs());
            }
        }
        // `chunk` drops here; PCM is never accumulated or returned to React.
    }
    if frames == 0 {
        return Err(DecodeError::new(
            "no_samples",
            "The audio track produced no decodable PCM frames.",
        ));
    }
    let mut file = decoder.info().clone();
    let mut diagnostics = decoder.diagnostics().clone();
    if let Some(expected) = file.declared_frames {
        if expected != frames {
            if frames < expected && file.declared_frames_exact && diagnostics.skipped_packets == 0 {
                return Err(DecodeError::new("unexpected_eof", format!(
                    "Audio ended before its declared length: decoded {frames} of {expected} frames. The file may be truncated."
                )));
            }
            diagnostics.warn(format!("Declared {expected} frames; decoded {frames}. The declared length may be an estimate, or packets may be missing/skipped; file integrity is not confirmed."));
        }
    }
    if nan + inf > 0 {
        diagnostics.warn(format!(
            "PCM contains {nan} NaN and {inf} infinite samples; peak includes only finite samples."
        ));
    }
    if file.duration_seconds.is_none() {
        file.duration_seconds = Some(duration);
        file.duration_source = Some("decoded".to_owned());
    }
    Ok(DecodeTestResult {
        status: if diagnostics.warnings.is_empty() {
            "completed"
        } else {
            "completedWithWarnings"
        }
        .to_owned(),
        file,
        decoded_chunks: chunks,
        decoded_frames: frames,
        decoded_samples: samples,
        decoded_duration_seconds: duration,
        peak,
        nan_count: nan,
        inf_count: inf,
        skipped_packets: diagnostics.skipped_packets,
        verification_ok: diagnostics.verification_ok,
        warnings: diagnostics.warnings,
        elapsed_ms: 0,
    })
}

#[cfg(test)]
pub(crate) mod tests;
