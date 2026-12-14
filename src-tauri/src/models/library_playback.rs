//! Only opaque library identities cross the playback IPC boundary.
use super::library_query::{TrackQuery, TrackSummary};
use serde::Deserialize;
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum LibrarySelection {
    Query {
        query: TrackQuery,
    },
    Tracks {
        #[serde(rename = "trackIds")]
        track_ids: Vec<String>,
    },
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LibraryQueueMode {
    Replace,
    Append,
    Next,
}
// Internal only: neither deserializable nor accepted from JavaScript.
#[derive(Clone, Debug)]
pub struct LibraryQueueTrack {
    pub path: String,
    pub summary: TrackSummary,
    pub file_size: u64,
    pub mtime_ns: i64,
}
pub const MAX_LIBRARY_BATCH: usize = 5000;
