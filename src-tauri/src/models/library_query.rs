//! Version 1 read contract. IDs are opaque strings; timestamps are Unix milliseconds.
use super::library::LibraryTrack;
use serde::{Deserialize, Serialize};

pub const API_VERSION: u32 = 1;
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AvailabilityFilter {
    #[default]
    Available,
    Present,
    Missing,
    Error,
    All,
}
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TrackSort {
    #[default]
    Title,
    Artist,
    Album,
    Duration,
    DateAdded,
    AlbumOrder,
}
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SortDirection {
    #[default]
    Asc,
    Desc,
}
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupSort {
    #[default]
    Name,
    TrackCount,
    Duration,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct TrackQuery {
    pub limit: i64,
    pub offset: i64,
    pub availability: AvailabilityFilter,
    pub sort: TrackSort,
    pub direction: SortDirection,
    pub search: String,
    pub album_key: Option<String>,
    pub artist_key: Option<String>,
}
impl Default for TrackQuery {
    fn default() -> Self {
        Self {
            limit: 100,
            offset: 0,
            availability: AvailabilityFilter::default(),
            sort: TrackSort::default(),
            direction: SortDirection::default(),
            search: String::new(),
            album_key: None,
            artist_key: None,
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct GroupQuery {
    pub limit: i64,
    pub offset: i64,
    pub availability: AvailabilityFilter,
    pub sort: GroupSort,
    pub direction: SortDirection,
}
impl Default for GroupQuery {
    fn default() -> Self {
        Self {
            limit: 100,
            offset: 0,
            availability: AvailabilityFilter::default(),
            sort: GroupSort::default(),
            direction: SortDirection::default(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkReference {
    pub id: String,
    pub track_id: String,
    pub thumbnail_version: u32,
    pub thumbnail_status: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackSummary {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub album_key: String,
    pub artist_key: String,
    pub duration_ms: Option<u64>,
    pub disc_number: Option<u64>,
    pub track_number: Option<u64>,
    pub artwork: Option<ArtworkReference>,
    pub available: bool,
    pub availability: String,
    pub date_added: i64,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackDetail {
    pub api_version: u32,
    pub library_revision: u64,
    pub summary: TrackSummary,
    /// Existing nullable tags + technical/index diagnostics. No display fallback is written here.
    #[serde(serialize_with = "serialize_raw")]
    pub raw: LibraryTrack,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummary {
    pub key: String,
    pub name: String,
    pub album_artist: String,
    pub track_count: u64,
    pub duration_ms: u64,
    pub unknown_duration_count: u64,
    pub artwork: Option<ArtworkReference>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistSummary {
    pub key: String,
    pub name: String,
    pub track_count: u64,
    pub album_count: u64,
    pub duration_ms: u64,
    pub unknown_duration_count: u64,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub api_version: u32,
    pub library_revision: u64,
    pub items: Vec<T>,
    pub total: u64,
    pub limit: i64,
    pub offset: i64,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStats {
    pub api_version: u32,
    pub library_revision: u64,
    pub tracks: u64,
    pub available: u64,
    pub missing: u64,
    pub errors: u64,
    pub albums: u64,
    pub artists: u64,
    pub referenced_artworks: u64,
    pub available_albums: u64,
    pub available_artists: u64,
    pub available_artworks: u64,
    pub artwork_records: u64,
    pub ready_artwork_records: u64,
    pub duration_ms: u64,
    pub unknown_duration_count: u64,
}

// Nanosecond timestamps exceed JavaScript's safe integer range; preserve exact source fingerprint.
fn serialize_raw<S: serde::Serializer>(
    raw: &LibraryTrack,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    let mut value = serde_json::to_value(raw).map_err(serde::ser::Error::custom)?;
    value["mtimeNs"] = serde_json::Value::String(raw.mtime_ns.to_string());
    value.serialize(serializer)
}
