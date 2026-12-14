use super::playback::PlaybackStatus;
use serde::{Deserialize, Serialize};

/// Opaque identity, independent of path and display position. Safe in JavaScript.
pub type QueueEntryId = String;
pub type SessionId = String;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    Off,
    One,
    All,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueEntry {
    pub id: QueueEntryId,
    pub path: String,
    pub display_name: String,
    pub library: Option<super::library_query::TrackSummary>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueStatus {
    pub entries: Vec<QueueEntry>,
    pub playback_order: Vec<QueueEntryId>,
    pub current_entry: Option<QueueEntryId>,
    /// Successful visits only; the cursor allows backward/forward navigation.
    pub history: Vec<QueueEntryId>,
    pub history_cursor: Option<usize>,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub revision: u64,
    /// One serial control-plane snapshot keeps queue/file/session consistent.
    pub player: PlaybackStatus,
    pub warnings: Vec<String>,
    pub last_error: Option<String>,
    /// Suppresses a Next submitted against a session that EOF already advanced.
    pub automatic_revision: u64,
}
