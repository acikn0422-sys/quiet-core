//! Header/tag probing only, on the library worker. No Player, PCM decoder, CPAL or SQL.
use super::Result;
use crate::models::{library::TrackMetadata, media::DecodeError};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use symphonia::core::{
    common::Limit,
    formats::{probe::Hint, FormatOptions, TrackType},
    io::{MediaSource, MediaSourceStream},
    meta::{MetadataContainer, MetadataOptions, MetadataRevision, RawValue, StandardTag},
};

/// Bump when extraction or normalization semantics change. Independent of SQLite schema version.
pub const METADATA_VERSION: u32 = 1;
const MAX_TEXT: usize = 16 * 1024;
const MAX_TAGS: usize = 4096;
const MAX_COVER: usize = 16 * 1024 * 1024;
// Some 0.6.1 readers do not enforce MetadataOptions. Bound actual source reads too.
const MAX_PROBE_READ: usize = 64 * 1024 * 1024;
struct ProbeSource {
    file: File,
    remaining: usize,
    len: u64,
}
impl Read for ProbeSource {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        if self.remaining == 0 {
            return Err(std::io::Error::other(
                "library_probe_limit: header read budget exceeded",
            ));
        }
        let limit = buffer.len().min(self.remaining);
        let read = self.file.read(&mut buffer[..limit])?;
        self.remaining -= read;
        Ok(read)
    }
}
impl Seek for ProbeSource {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(pos)
    }
}
impl MediaSource for ProbeSource {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

pub(super) struct Extracted {
    pub metadata: TrackMetadata,
    pub artwork: super::artwork::Candidates,
}
fn io_error(e: std::io::Error) -> DecodeError {
    let code = match e.kind() {
        std::io::ErrorKind::PermissionDenied => "permission_denied",
        std::io::ErrorKind::NotFound => "file_not_found",
        _ => "file_io",
    };
    DecodeError::new(code, e.to_string())
}
/// Compare both sides of the probe even when the reader returns an error.
pub(super) fn stable_read<T>(
    path: &Path,
    expected: (u64, i64),
    read: impl FnOnce() -> Result<T>,
) -> Result<T> {
    if super::db::fingerprint(path)? != expected {
        return Err(DecodeError::new(
            "library_changed",
            "File changed before metadata extraction; rescan to retry.",
        ));
    }
    let result = read();
    if super::db::fingerprint(path).ok() != Some(expected) {
        return Err(DecodeError::new(
            "library_changed",
            "File changed or disappeared during metadata extraction; rescan to retry.",
        ));
    }
    result
}

pub(super) fn extract(path: &Path) -> Result<Extracted> {
    if !std::fs::symlink_metadata(path).map_err(io_error)?.is_file() {
        return Err(DecodeError::new(
            "not_a_file",
            "Expected a regular audio file.",
        ));
    }
    let file = File::open(path).map_err(io_error)?;
    let stat = file.metadata().map_err(io_error)?;
    if !stat.is_file() {
        return Err(DecodeError::new(
            "not_a_file",
            "Expected a regular audio file.",
        ));
    }
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|v| v.to_str()) {
        hint.with_extension(ext);
    }
    let options = MetadataOptions::default()
        .limit_tag_bytes(Limit::Maximum(MAX_TEXT))
        .limit_visual_bytes(Limit::Maximum(MAX_COVER));
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            MediaSourceStream::new(
                Box::new(ProbeSource {
                    file,
                    remaining: MAX_PROBE_READ,
                    len: stat.len(),
                }),
                Default::default(),
            ),
            FormatOptions::default(),
            options,
        )
        .map_err(|e| match e {
            symphonia::core::errors::Error::IoError(ref io)
                if io.to_string().contains("library_probe_limit") =>
            {
                DecodeError::new("library_metadata", io.to_string())
            }
            symphonia::core::errors::Error::IoError(ref io)
                if io.kind() != std::io::ErrorKind::UnexpectedEof =>
            {
                DecodeError::new("file_io", format!("Metadata probe: {e}"))
            }
            _ => DecodeError::new("metadata_probe", format!("Metadata probe: {e}")),
        })?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| DecodeError::new("metadata_probe", "No audio track in this file."))?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| {
            DecodeError::new("metadata_probe", "Audio track has no codec parameters.")
        })?;
    // Registry lookup does not instantiate a decoder or decode a sample.
    let codec = symphonia::default::get_codecs()
        .get_audio_decoder(params.codec)
        .ok_or_else(|| {
            DecodeError::new(
                "metadata_probe",
                "Audio codec is not supported by this build.",
            )
        })?
        .codec
        .info
        .short_name
        .to_owned();
    let id = track.id;
    let duration = track
        .time_base
        .zip(track.duration)
        .and_then(|(base, time)| base.calc_duration(time))
        .map(|v| v.as_secs_f64())
        .or_else(|| {
            track
                .num_frames
                .zip(params.sample_rate)
                .filter(|(_, rate)| *rate > 0)
                .map(|(n, rate)| n as f64 / f64::from(rate))
        });
    let duration_ms = duration
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map(|s| (s * 1000.0).round() as u64);
    // Lossy decoder sample representations (often f32) are not source bit depths.
    let bit_depth = if codec.starts_with("pcm") || matches!(codec.as_str(), "flac" | "alac") {
        params
            .bits_per_coded_sample
            .or(params.bits_per_sample)
            .filter(|v| *v > 0)
    } else {
        None
    };
    let channels = params
        .channels
        .as_ref()
        .map(|v| v.count() as u32)
        .filter(|v| *v > 0);
    let sample_rate = params.sample_rate.filter(|v| *v > 0);
    let pcm_rate = if codec.starts_with("pcm") {
        sample_rate
            .zip(channels)
            .zip(bit_depth)
            .map(|((r, c), b)| u64::from(r) * u64::from(c) * u64::from(b))
    } else {
        None
    };
    // A file average includes container/tag bytes; never mislabel it as an audio stream bitrate.
    let file_rate = if format.tracks().len() == 1 {
        duration_ms
            .filter(|ms| *ms > 0)
            .map(|ms| stat.len().saturating_mul(8000) / ms)
    } else {
        None
    };
    let mut out = TrackMetadata {
        container: Some(format.format_info().short_name.into()),
        codec: Some(codec),
        sample_rate,
        channels,
        bit_depth,
        duration_ms,
        bitrate: pcm_rate.or(file_rate),
        bitrate_source: pcm_rate
            .map(|_| "pcm".into())
            .or_else(|| file_rate.map(|_| "file_average".into())),
        ..Default::default()
    };
    let mut layers: [TrackMetadata; 4] = Default::default();
    let mut artwork = super::artwork::Candidates::default();
    let mut log = format.metadata();
    // Initial probe revisions only; no whole-file packet walk to discover late stream tags.
    for _ in 0..64 {
        if let Some(revision) = log.current() {
            read_revision(revision, id, &mut layers);
            artwork.revision(revision, id);
        }
        if log.pop().is_none() {
            break;
        }
    }
    for layer in layers {
        fill(&mut out, &layer);
    }
    Ok(Extracted {
        metadata: out,
        artwork,
    })
}

fn text(value: &str) -> Option<String> {
    if value.len() > MAX_TEXT {
        return None;
    }
    let value = value.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!value.is_empty() && !value.contains('\0')).then(|| value.to_owned())
}
fn number(value: &str) -> Option<u64> {
    let s = value.trim();
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|v| *v > 0 && *v <= i64::MAX as u64)
}
fn pair(value: &str) -> (Option<u64>, Option<u64>) {
    let mut parts = value.split('/');
    let n = parts.next().and_then(number);
    let total = parts.next().and_then(number);
    if parts.next().is_some() {
        return (None, None);
    }
    (n, total)
}
fn year(value: &str) -> Option<u16> {
    let s = value.trim();
    if s.len() > 4 && !matches!(s.as_bytes()[4], b'-' | b'/' | b' ' | b'T') {
        return None;
    }
    s.get(..4)
        .and_then(|s| s.parse().ok())
        .filter(|y| (1..=9999).contains(y))
}
fn put_text(slot: &mut Option<String>, value: &str) {
    if slot.is_none() {
        *slot = text(value);
    }
}
fn put_number(slot: &mut Option<u64>, value: u64) {
    if slot.is_none() && value > 0 && value <= i64::MAX as u64 {
        *slot = Some(value);
    }
}
fn fill(out: &mut TrackMetadata, low: &TrackMetadata) {
    macro_rules! field { ($($name:ident),*) => { $(if out.$name.is_none() { out.$name = low.$name.clone(); })* }; }
    field!(title, artist, album, album_artist, genre);
    macro_rules! scalar { ($($name:ident),*) => { $(if out.$name.is_none() { out.$name = low.$name; })* }; }
    scalar!(
        track_number,
        track_total,
        disc_number,
        disc_total,
        release_year
    );
}
fn standard(container: &MetadataContainer, out: &mut TrackMetadata) {
    // First valid duplicate wins. Release dates take precedence over recording-date fallback.
    for tag in container.tags.iter().take(MAX_TAGS) {
        match &tag.std {
            Some(StandardTag::TrackTitle(v)) => put_text(&mut out.title, v),
            Some(StandardTag::Artist(v)) => put_text(&mut out.artist, v),
            Some(StandardTag::Album(v)) => put_text(&mut out.album, v),
            Some(StandardTag::AlbumArtist(v)) => put_text(&mut out.album_artist, v),
            Some(StandardTag::Genre(v)) => put_text(&mut out.genre, v),
            Some(StandardTag::TrackNumber(v)) => put_number(&mut out.track_number, *v),
            Some(StandardTag::TrackTotal(v)) => put_number(&mut out.track_total, *v),
            Some(StandardTag::DiscNumber(v)) => put_number(&mut out.disc_number, *v),
            Some(StandardTag::DiscTotal(v)) => put_number(&mut out.disc_total, *v),
            Some(StandardTag::ReleaseYear(v))
                if out.release_year.is_none() && (1..=9999).contains(v) =>
            {
                out.release_year = Some(*v)
            }
            Some(StandardTag::ReleaseDate(v)) if out.release_year.is_none() => {
                out.release_year = year(v)
            }
            _ => (),
        }
    }
    for tag in container.tags.iter().take(MAX_TAGS) {
        if out.release_year.is_none() {
            match &tag.std {
                Some(StandardTag::RecordingYear(v)) if (1..=9999).contains(v) => {
                    out.release_year = Some(*v)
                }
                Some(StandardTag::RecordingDate(v)) => out.release_year = year(v),
                _ => (),
            }
        }
    }
}
fn raw(container: &MetadataContainer, out: &mut TrackMetadata) {
    for tag in container.tags.iter().take(MAX_TAGS) {
        if tag.raw.key.len() > 64 {
            continue;
        }
        let value = match &tag.raw.value {
            RawValue::String(s) => text(s),
            RawValue::UnsignedInt(v) => Some(v.to_string()),
            RawValue::SignedInt(v) if *v >= 0 => Some(v.to_string()),
            _ => None,
        };
        let Some(value) = value else {
            continue;
        };
        match tag.raw.key.to_ascii_uppercase().as_str() {
            "TITLE" | "TIT2" => put_text(&mut out.title, &value),
            "ARTIST" | "TPE1" => put_text(&mut out.artist, &value),
            "ALBUM" | "TALB" => put_text(&mut out.album, &value),
            "ALBUMARTIST" | "ALBUM_ARTIST" | "TPE2" => put_text(&mut out.album_artist, &value),
            "GENRE" | "TCON" => put_text(&mut out.genre, &value),
            "TRACKNUMBER" | "TRACK" | "TRCK" => {
                let (n, t) = pair(&value);
                out.track_number = out.track_number.or(n);
                out.track_total = out.track_total.or(t);
            }
            "DISCNUMBER" | "DISC" | "TPOS" => {
                let (n, t) = pair(&value);
                out.disc_number = out.disc_number.or(n);
                out.disc_total = out.disc_total.or(t);
            }
            "TRACKTOTAL" | "TOTALTRACKS" => {
                out.track_total = out.track_total.or_else(|| number(&value))
            }
            "DISCTOTAL" | "TOTALDISCS" => {
                out.disc_total = out.disc_total.or_else(|| number(&value))
            }
            "DATE" | "YEAR" | "TDRC" | "TDRL" | "TYER" => {
                out.release_year = out.release_year.or_else(|| year(&value))
            }
            _ => (),
        }
    }
}
fn read_revision(revision: &MetadataRevision, id: u32, layers: &mut [TrackMetadata; 4]) {
    for track in revision
        .per_track
        .iter()
        .filter(|t| t.track_id == u64::from(id))
    {
        standard(&track.metadata, &mut layers[0]);
        raw(&track.metadata, &mut layers[2]);
    }
    standard(&revision.media, &mut layers[1]);
    raw(&revision.media, &mut layers[3]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use symphonia::core::meta::{PerTrackMetadataBuilder, Tag};
    #[test]
    fn precedence_duplicates_raw_pairs_dates_unicode_and_nulls() {
        let mut r = MetadataRevision {
            info: symphonia::core::meta::MetadataInfo {
                metadata: symphonia::core::meta::METADATA_ID_NULL,
                short_name: "test",
                long_name: "Test tags",
            },
            media: Default::default(),
            per_track: vec![],
        };
        r.media.tags = vec![
            Tag::new_from_parts(
                "TITLE",
                "media",
                Some(StandardTag::TrackTitle("media".to_owned().into())),
            ),
            Tag::new_from_parts(
                "ARTIST",
                "standard",
                Some(StandardTag::Artist("standard".to_owned().into())),
            ),
        ];
        let mut t = PerTrackMetadataBuilder::new(7);
        for tag in [
            Tag::new_from_parts(
                "TITLE",
                "first",
                Some(StandardTag::TrackTitle("  初音ミク  ".to_owned().into())),
            ),
            Tag::new_from_parts(
                "TITLE",
                "later",
                Some(StandardTag::TrackTitle("later".to_owned().into())),
            ),
            Tag::new_from_parts("ARTIST", "raw loses", None),
            Tag::new_from_parts("TRACKNUMBER", "03/12", None),
            Tag::new_from_parts("DISCNUMBER", "01/02", None),
            Tag::new_from_parts("DATE", "2011-03-09", None),
        ] {
            t.add_tag(tag);
        }
        r.per_track.push(t.build());
        let mut wrong = PerTrackMetadataBuilder::new(99);
        wrong.add_tag(Tag::new_from_parts(
            "ALBUM",
            "wrong track",
            Some(StandardTag::Album("wrong track".to_owned().into())),
        ));
        r.per_track.push(wrong.build());
        let mut layers = Default::default();
        read_revision(&r, 7, &mut layers);
        let mut m = TrackMetadata::default();
        for layer in layers {
            fill(&mut m, &layer);
        }
        assert_eq!(m.title.as_deref(), Some("初音ミク"));
        assert_eq!(m.artist.as_deref(), Some("standard"));
        assert_eq!(
            (
                m.track_number,
                m.track_total,
                m.disc_number,
                m.disc_total,
                m.release_year
            ),
            (Some(3), Some(12), Some(1), Some(2), Some(2011))
        );
        assert!(m.album.is_none() && m.album_artist.is_none());
        assert_eq!(pair("03/12/4"), (None, None));
        assert_eq!(pair("-1"), (None, None));
        assert_eq!(year("20110"), None);
        assert_eq!(year("0000"), None);
        assert_eq!(text(" \0 "), None);
        assert_eq!(text(&"x".repeat(MAX_TEXT + 1)), None);
    }
}
