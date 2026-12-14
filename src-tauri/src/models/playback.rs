use super::{audio::TestToneOutput, media::AudioFileInfo};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[repr(u8)]
pub enum PlaybackState {
    #[default]
    Stopped,
    Loading,
    Playing,
    Paused,
}
impl PlaybackState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Loading => "loading",
            Self::Playing => "playing",
            Self::Paused => "paused",
        }
    }
}

/// Target values only; gain_db=None means -infinity (zero effective gain).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeStatus {
    pub volume: f32,
    pub muted: bool,
    pub effective_gain: f32,
    pub gain_db: Option<f32>,
    pub revision: u64,
}

/// Owned scalar diagnostics; neither PCM nor stream/thread handles cross IPC.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackStatus {
    pub state: PlaybackState,
    pub session_id: Option<super::queue::SessionId>,
    pub finished_session_id: Option<super::queue::SessionId>,
    pub current_file: Option<String>,
    pub last_error: Option<String>,
    /// Compatibility projection of state; never a separate lifecycle truth.
    pub status: String,
    pub source: Option<AudioFileInfo>,
    pub output: Option<TestToneOutput>,
    pub buffer_capacity_samples: usize,
    pub buffer_duration_ms: u32,
    pub buffered_samples: usize,
    /// Total OUTPUT-device frames submitted across seeks; diagnostics only, never UI position.
    pub rendered_frames: u64,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub position_source: String,
    /// Media frame positions/frontiers below are SOURCE frames, including after conversion.
    pub position_frame: u64,
    pub seek_base_frame: u64,
    pub rendered_frontier_frame: u64,
    pub decoded_frontier_frame: u64,
    pub buffered_frontier_frame: u64,
    pub rendered_position_ms: u64,
    pub decoded_position_ms: u64,
    pub buffered_position_ms: u64,
    pub output_latency_ms: Option<f64>,
    pub seeking: bool,
    pub seek_generation: u64,
    pub seek_ready_generation: u64,
    pub last_seek_target_ms: Option<u64>,
    pub last_seek: Option<super::media::SeekDiagnostics>,
    pub underruns: u64,
    pub missing_frames: u64,
    pub backend_xruns: u64,
    pub eof: bool,
    pub finished: bool,
    pub skipped_packets: u64,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}
