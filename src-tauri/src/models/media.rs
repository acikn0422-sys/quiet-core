use serde::Serialize;

/// Owned media data; no Symphonia types or artwork bytes cross IPC.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track: Option<u64>,
    pub disc: Option<u64>,
    pub year: Option<u16>,
    pub genre: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioFileInfo {
    pub path: String,
    pub file_name: String,
    pub format: String,
    pub codec: String,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    /// Source precision when supplied by the codec; not the f32 output width.
    pub bits_per_sample: Option<u32>,
    pub duration_seconds: Option<f64>,
    pub duration_source: Option<String>,
    pub declared_frames: Option<u64>,
    /// Only enforce EOF counts for containers with an exact PCM length.
    pub declared_frames_exact: bool,
    pub metadata: MediaTags,
    pub has_embedded_artwork: bool,
    /// Distinct embedded images observed across metadata revisions/attachments.
    pub artwork_count: usize,
}

/// Backend-only interleaved PCM. Intentionally does NOT implement Serialize.
#[derive(Debug)]
pub struct DecodedChunk {
    pub start_frame: u64,
    pub samples: Vec<f32>,
    pub frames: usize,
    pub sample_rate: u32,
    pub channels: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeekDiagnostics {
    pub requested_frame: u64,
    pub actual_frame: u64,
    pub landed_frame: u64,
    pub discarded_frames: u64,
}

#[derive(Clone, Debug, Default)]
pub struct DecoderDiagnostics {
    pub skipped_packets: u64,
    pub warnings: Vec<String>,
    pub verification_ok: Option<bool>,
}

impl DecoderDiagnostics {
    /// Keep diagnostics bounded even for a badly corrupted, long file.
    pub fn warn(&mut self, message: String) {
        if self.warnings.len() < 8 {
            self.warnings.push(message);
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecodeTestResult {
    pub status: String,
    pub file: AudioFileInfo,
    pub decoded_chunks: u64,
    pub decoded_frames: u64,
    pub decoded_samples: u64,
    pub decoded_duration_seconds: f64,
    pub peak: f32,
    pub nan_count: u64,
    pub inf_count: u64,
    pub skipped_packets: u64,
    pub verification_ok: Option<bool>,
    pub warnings: Vec<String>,
    pub elapsed_ms: u128,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecodeError {
    pub code: String,
    pub message: String,
}

impl DecodeError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for DecodeError {}
