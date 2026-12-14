use super::*;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

pub(crate) static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
pub(crate) struct Fixture(pub(crate) PathBuf);
impl Fixture {
    pub(crate) fn new(bytes: &[u8], extension: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "quiet-core-decode-{}-{}.{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed),
            extension
        ));
        fs::write(&path, bytes).unwrap();
        Self(path)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(crate) fn wav(format: u16, bits: u16, channels: u16, data: &[u8]) -> Vec<u8> {
    let align = channels * (bits / 8);
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + data.len() as u32).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend(format.to_le_bytes());
    bytes.extend(channels.to_le_bytes());
    bytes.extend(48_000_u32.to_le_bytes());
    bytes.extend((48_000 * u32::from(align)).to_le_bytes());
    bytes.extend(align.to_le_bytes());
    bytes.extend(bits.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(data);
    bytes
}

#[test]
fn streaming_stereo_preserves_frame_order_and_drops_at_eof() {
    let data: Vec<u8> = (0..6_000)
        .flat_map(|frame| {
            [(frame % 32767) as i16, -((frame % 32767) as i16)]
                .into_iter()
                .flat_map(i16::to_le_bytes)
        })
        .collect();
    let fixture = Fixture::new(&wav(1, 16, 2, &data), "flac"); // Hint is not a format assertion.
    let mut decoder = symphonia::SymphoniaDecoder::open(&fixture.0).unwrap();
    assert_eq!(decoder.info().codec, "pcm_s16le");
    assert_eq!(decoder.info().sample_rate, Some(48_000));
    assert_eq!(decoder.info().channels, Some(2));
    assert_eq!(decoder.info().bits_per_sample, Some(16));
    let mut offset = 0;
    let mut chunks = 0;
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        assert!(chunk.frames < 6_000, "must deliver packet-sized chunks");
        assert_eq!(chunk.samples.len(), chunk.frames * 2);
        for frame in chunk.samples.as_chunks::<2>().0 {
            let expected = offset as f32 / 32768.0;
            assert_eq!(*frame, [expected, -expected]);
            offset += 1;
        }
        chunks += 1;
    }
    assert_eq!(offset, 6_000);
    assert!(chunks > 1);
    assert!(decoder.next_chunk().unwrap().is_none());
    let result = decode_test(&fixture.0).unwrap();
    assert_eq!(result.decoded_frames, 6_000);
    assert_eq!(result.decoded_samples, 12_000);
    assert_eq!(result.decoded_duration_seconds, 0.125);
    assert_eq!(result.file.duration_seconds, Some(0.125));
    assert_eq!(result.status, "completed");
    let json = serde_json::to_value(result).unwrap();
    assert!(json.get("samples").is_none());
    assert_eq!(json["nanCount"], 0);
    assert_eq!(json["file"]["artworkCount"], 0);
}

#[test]
fn non_finite_pcm_is_counted_and_result_remains_serializable() {
    let data: Vec<u8> = [
        0.25_f32,
        f32::NAN,
        f32::INFINITY,
        -0.5,
        f32::NEG_INFINITY,
        0.0,
    ]
    .into_iter()
    .flat_map(f32::to_le_bytes)
    .collect();
    let fixture = Fixture::new(&wav(3, 32, 1, &data), "wav");
    let result = decode_test(&fixture.0).unwrap();
    assert_eq!(result.decoded_frames, 6);
    assert_eq!(result.decoded_samples, 6);
    assert_eq!(result.nan_count, 1);
    assert_eq!(result.inf_count, 2);
    assert_eq!(result.peak, 0.5);
    assert_eq!(result.status, "completedWithWarnings");
    assert!(serde_json::to_string(&result)
        .unwrap()
        .contains("\"peak\":0.5"));
}

#[test]
fn unsigned_8_bit_and_signed_24_bit_normalize_correctly() {
    let fixture = Fixture::new(&wav(1, 8, 1, &[128, 192]), "wav");
    let mut decoder = symphonia::SymphoniaDecoder::open(&fixture.0).unwrap();
    assert_eq!(decoder.next_chunk().unwrap().unwrap().samples, [0.0, 0.5]);
    let fixture = Fixture::new(&wav(1, 24, 1, &[0, 0, 32, 0, 0, 224]), "wav");
    let result = decode_test(&fixture.0).unwrap();
    assert_eq!(result.file.bits_per_sample, Some(24));
    assert_eq!(result.peak, 0.25);
}

#[test]
fn missing_relative_and_unsupported_paths_have_readable_errors() {
    assert_eq!(
        decode_test(Path::new("relative.wav")).unwrap_err().code,
        "invalid_path"
    );
    let path = std::env::temp_dir().join("quiet-core-deliberately-missing/audio.wav");
    assert_eq!(decode_test(&path).unwrap_err().code, "file_not_found");
    let fixture = Fixture::new(b"This is not a supported audio format", "wav");
    let error = decode_test(&fixture.0).unwrap_err();
    assert!(
        matches!(error.code.as_str(), "unsupported_format"),
        "{error}"
    );
    assert!(!error.message.is_empty());
}

#[test]
fn truncated_wav_is_not_reported_as_success() {
    let mut bytes = wav(1, 16, 2, &[0; 40_000]);
    bytes.truncate(3_000);
    let fixture = Fixture::new(&bytes, "wav");
    let error = decode_test(&fixture.0).unwrap_err();
    assert!(
        matches!(error.code.as_str(), "unexpected_eof" | "corrupt_media"),
        "{error}"
    );
}

#[test]
fn diagnostics_are_bounded() {
    let mut diagnostics = DecoderDiagnostics::default();
    for n in 0..100 {
        diagnostics.warn(format!("packet {n}"));
    }
    assert_eq!(diagnostics.warnings.len(), 8);
}

#[test]
fn accurate_seek_matches_linear_pcm_and_can_seek_after_eof() {
    let data: Vec<u8> = (0..96_000)
        .flat_map(|frame| {
            [(frame % 32767) as i16, -((frame % 32767) as i16)]
                .into_iter()
                .flat_map(i16::to_le_bytes)
        })
        .collect();
    let fixture = Fixture::new(&wav(1, 16, 2, &data), "wav");
    let mut decoder = symphonia::SymphoniaDecoder::open(&fixture.0).unwrap();
    for target in [45_123, 0, 95_999, 96_000, 1000, 50_000, 1] {
        let report = decoder.seek_to_frame(target).unwrap();
        assert!(report.actual_frame <= target);
        assert_eq!(report.landed_frame, target);
        if target == 96_000 {
            assert!(decoder.next_chunk().unwrap().is_none());
            continue;
        }
        let chunk = decoder.next_chunk().unwrap().unwrap();
        assert_eq!(chunk.start_frame, target);
        assert_eq!(chunk.samples[0], (target % 32767) as f32 / 32768.);
        assert_eq!(chunk.samples[1], -chunk.samples[0]);
    }
}

#[test]
fn generated_flac_and_mp3_seek_match_linear_decode_timeline() {
    for name in ["generated-stereo.flac", "generated-stereo.mp3"] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../fixtures/local")
            .join(name);
        if !path.exists() {
            continue;
        } // Optional local generated media, never user music.
        let mut decoder = symphonia::SymphoniaDecoder::open(&path).unwrap();
        let mut baseline = Vec::new();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            assert_eq!(
                chunk.start_frame,
                (baseline.len() / chunk.channels as usize) as u64,
                "{name} packet timeline"
            );
            baseline.extend(chunk.samples);
        }
        let channels = decoder.info().channels.unwrap() as usize;
        let total = baseline.len() / channels;
        for target in [0, 123, total / 2, total - 1, 0, total / 3] {
            let report = decoder.seek_to_frame(target as u64).unwrap();
            assert_eq!(report.landed_frame, target as u64, "{name} {report:?}");
            let chunk = decoder.next_chunk().unwrap().unwrap();
            assert_eq!(chunk.start_frame, target as u64);
            let length = chunk.samples.len().min(baseline.len() - target * channels);
            let max_delta = chunk.samples[..length]
                .iter()
                .zip(&baseline[target * channels..target * channels + length])
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f32, f32::max);
            assert!(
                max_delta < 0.001,
                "{name} seek PCM mismatch {max_delta} at {target}"
            );
        }
    }
}
