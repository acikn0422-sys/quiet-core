use serde::{Deserialize, Serialize};

/// Nullable source values. UI fallbacks must never be written into this structure.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackMetadata {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track_number: Option<u64>,
    pub track_total: Option<u64>,
    pub disc_number: Option<u64>,
    pub disc_total: Option<u64>,
    pub release_year: Option<u16>,
    pub genre: Option<String>,
    pub container: Option<String>,
    pub codec: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub bit_depth: Option<u32>,
    pub bitrate: Option<u64>,
    pub bitrate_source: Option<String>,
    pub duration_ms: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryTrack {
    pub id: String,
    pub path: String,
    pub file_name: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub track_number: Option<u64>,
    pub disc_number: Option<u64>,
    pub year: Option<u16>,
    pub format: Option<String>,
    pub codec: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub bits_per_sample: Option<u32>,
    pub duration_ms: Option<u64>,
    pub bitrate: Option<u64>,
    pub track_total: Option<u64>,
    pub disc_total: Option<u64>,
    pub bitrate_source: Option<String>,
    pub metadata_version: u32,
    pub metadata_status: String,
    pub metadata_indexed_at: Option<i64>,
    pub metadata_error: Option<String>,
    pub artwork_id: Option<String>,
    pub artwork_version: u32,
    pub artwork_status: String,
    pub artwork_error: Option<String>,
    pub file_size: u64,
    pub mtime_ns: i64,
    pub cover_hash: Option<String>,
    pub missing: bool,
    pub last_error: Option<String>,
    pub added_at: i64,
    pub updated_at: i64,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LibraryQuery {
    pub search: String,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub artist: Option<String>,
    pub recent: bool,
    pub limit: u32,
    pub offset: u32,
}
impl Default for LibraryQuery {
    fn default() -> Self {
        Self {
            search: String::new(),
            album: None,
            album_artist: None,
            artist: None,
            recent: false,
            limit: 50,
            offset: 0,
        }
    }
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPage {
    pub tracks: Vec<LibraryTrack>,
    pub total: u64,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceFolder {
    pub id: i64,
    pub path: String,
    pub added_at: i64,
    pub scan_status: String,
    pub last_scan_at: Option<i64>,
    pub last_error: Option<String>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryGroup {
    pub key: String,
    pub name: String,
    pub artist_key: String,
    pub artist: String,
    pub count: u64,
    pub cover_hash: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStatus {
    pub reindex: bool,
    pub reindex_artwork: bool,
    pub artwork_processed: u64,
    pub artwork_generated: u64,
    pub artwork_errors: u64,
    pub job_id: String,
    pub state: String,
    pub folder_id: Option<i64>,
    pub discovered: u64,
    pub processed: u64,
    pub added: u64,
    pub failed: u64,
    pub traversal_errors: u64,
    /// Compatibility alias for discovered.
    pub visited: u64,
    pub probed: u64,
    pub unchanged: u64,
    pub updated: u64,
    pub errors: u64,
    pub missing: u64,
    pub skipped_symlinks: u64,
    pub current_path: Option<String>,
    pub warnings: Vec<String>,
    pub elapsed_ms: u64,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryOverview {
    pub folders: Vec<SourceFolder>,
    pub tracks: u64,
    pub available: u64,
    pub missing: u64,
    pub failed: u64,
    pub artwork: ArtworkStatus,
    pub metadata_ready: u64,
    pub metadata_pending: u64,
    pub metadata_errors: u64,
    pub metadata_version: u32,
    pub scan: ScanStatus,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackArtwork {
    pub track_id: String,
    pub artwork_id: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub path: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub thumbnail_version: u32,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkStatus {
    pub ready: u64,
    pub none: u64,
    pub pending: u64,
    pub errors: u64,
    pub images: u64,
    pub missing_cache: u64,
    pub extraction_version: u32,
    pub thumbnail_version: u32,
}
