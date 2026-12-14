use std::{
    collections::{hash_map::DefaultHasher, HashSet},
    fs::File,
    hash::{Hash, Hasher},
    io::ErrorKind,
    path::Path,
};

use symphonia::core::{
    codecs::audio::{AudioDecoder, AudioDecoderOptions},
    errors::Error,
    formats::{probe::Hint, Attachment, FormatOptions, FormatReader, SeekMode, SeekTo, TrackType},
    io::MediaSourceStream,
    meta::{MetadataContainer, MetadataOptions, MetadataRevision, StandardTag},
    units::{TimeBase, Timestamp},
};

use super::StreamingDecoder;
use crate::models::media::{
    AudioFileInfo, DecodeError, DecodedChunk, DecoderDiagnostics, MediaTags, SeekDiagnostics,
};

pub struct SymphoniaDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    info: AudioFileInfo,
    diagnostics: DecoderDiagnostics,
    artwork: Option<HashSet<(usize, u64)>>,
    finished: bool,
    metadata_seen: bool,
    time_base: TimeBase,
    pending: Option<DecodedChunk>,
    sought: bool,
}

impl SymphoniaDecoder {
    pub fn open(path: &Path) -> Result<Self, DecodeError> {
        let (canonical, source) = crate::audio::local_file::open_regular_file(path)?;
        Self::from_file_with_artwork(&canonical, source, true)
    }

    pub(crate) fn from_file(path: &Path, source: File) -> Result<Self, DecodeError> {
        // Playback preflight must never hash cover bytes. Standalone decode diagnostics
        // opt in via open(); library artwork belongs exclusively to its own worker.
        Self::from_file_with_artwork(path, source, false)
    }

    fn from_file_with_artwork(
        path: &Path,
        source: File,
        collect_artwork: bool,
    ) -> Result<Self, DecodeError> {
        let mss = MediaSourceStream::new(Box::new(source), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
            hint.with_extension(ext);
        }
        let format = symphonia::default::get_probe()
            .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
            .map_err(|error| match error {
                Error::Unsupported(_) => DecodeError::new("unsupported_format", format!("Unsupported audio format: {error}")),
                Error::IoError(ref io) if io.kind() == ErrorKind::UnexpectedEof =>
                    DecodeError::new("unsupported_format", "Could not recognize a complete media header. The file may be unsupported, empty, or truncated."),
                other => media_error("File probe", other),
            })?;
        let track = format.default_track(TrackType::Audio).ok_or_else(|| {
            DecodeError::new(
                "no_audio_track",
                "The media file has no default decodable audio track.",
            )
        })?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|params| params.audio())
            .ok_or_else(|| {
                DecodeError::new(
                    "unsupported_codec",
                    "The default audio track has no usable audio codec parameters.",
                )
            })?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default().verify(true))
            .map_err(|error| match error {
                Error::Unsupported(_) => DecodeError::new(
                    "unsupported_codec",
                    format!("Unsupported audio codec: {error}"),
                ),
                other => media_error("Decoder initialization", other),
            })?;
        let duration = track
            .time_base
            .zip(track.duration)
            .and_then(|(base, duration)| base.calc_duration(duration))
            .map(|time| time.as_secs_f64())
            .or_else(|| {
                track
                    .num_frames
                    .zip(params.sample_rate)
                    .filter(|(_, rate)| *rate > 0)
                    .map(|(frames, rate)| frames as f64 / f64::from(rate))
            });
        let info = AudioFileInfo {
            path: path.to_string_lossy().into_owned(),
            file_name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            format: format.format_info().short_name.to_owned(),
            codec: decoder.codec_info().short_name.to_owned(),
            sample_rate: params.sample_rate,
            channels: params
                .channels
                .as_ref()
                .map(|channels| channels.count() as u32),
            bits_per_sample: params.bits_per_sample,
            duration_seconds: duration,
            duration_source: duration.map(|_| "metadata".to_owned()),
            declared_frames: track.num_frames,
            // MPEG audio can estimate num_frames from bitrate. It is not an exact EOF contract.
            declared_frames_exact: track.num_frames.is_some()
                && matches!(format.format_info().short_name, "wave" | "aiff" | "flac"),
            metadata: MediaTags::default(),
            has_embedded_artwork: false,
            artwork_count: 0,
        };
        let track_id = track.id;
        let time_base = track
            .time_base
            .or_else(|| params.sample_rate.and_then(TimeBase::try_from_recip))
            .ok_or_else(|| {
                DecodeError::new("missing_time_base", "Track has no usable media time base.")
            })?;
        let mut result = Self {
            format,
            decoder,
            track_id,
            info,
            diagnostics: DecoderDiagnostics::default(),
            artwork: collect_artwork.then(HashSet::new),
            finished: false,
            metadata_seen: false,
            time_base,
            pending: None,
            sought: false,
        };
        for attachment in result.format.attachments() {
            if let Attachment::File(file) = attachment {
                if file
                    .media_type
                    .as_deref()
                    .is_some_and(|mime| mime.starts_with("image/"))
                {
                    if let Some(artwork) = result.artwork.as_mut() {
                        remember_artwork(&file.data, artwork);
                    }
                }
            }
        }
        result.consume_metadata();
        Ok(result)
    }

    /// Scanner-only extraction: no cover bytes are cloned during normal playback.
    #[allow(dead_code)] // Legacy helper; library now probes metadata independently.
    pub(crate) fn library_artwork_bytes(&mut self) -> Option<Vec<u8>> {
        let metadata = self.format.metadata();
        if let Some(revision) = metadata.current() {
            for container in std::iter::once(&revision.media).chain(
                revision
                    .per_track
                    .iter()
                    .filter(|t| t.track_id == u64::from(self.track_id))
                    .map(|t| &t.metadata),
            ) {
                if let Some(visual) = container
                    .visuals
                    .iter()
                    .find(|v| v.data.len() <= 16 * 1024 * 1024)
                {
                    return Some(visual.data.to_vec());
                }
            }
        }
        for attachment in self.format.attachments() {
            if let Attachment::File(file) = attachment {
                if file
                    .media_type
                    .as_deref()
                    .is_some_and(|m| m.starts_with("image/"))
                    && file.data.len() <= 16 * 1024 * 1024
                {
                    return Some(file.data.to_vec());
                }
            }
        }
        None
    }

    /// Decode once during preparation; retain that packet so playback still begins at zero.
    pub(crate) fn prepare_first_chunk(&mut self) -> Result<(), DecodeError> {
        let chunk = self.next_chunk()?.ok_or_else(|| {
            DecodeError::new(
                "decode_failed",
                "The audio track produced no decodable PCM frames.",
            )
        })?;
        if chunk.frames == 0
            || chunk.sample_rate == 0
            || chunk.channels == 0
            || chunk.frames.checked_mul(chunk.channels as usize) != Some(chunk.samples.len())
            || chunk.samples.iter().any(|s| !s.is_finite())
        {
            return Err(DecodeError::new(
                "decode_failed",
                "The first audio packet has an invalid PCM layout or nonfinite samples.",
            ));
        }
        self.pending = Some(chunk);
        Ok(())
    }

    fn consume_metadata(&mut self) {
        // In 0.6, probe metadata (including leading/trailing ID3) is attached to the format.
        let mut metadata = self.format.metadata();
        if !self.metadata_seen {
            if let Some(revision) = metadata.current() {
                read_revision(
                    revision,
                    self.track_id,
                    &mut self.info.metadata,
                    self.artwork.as_mut(),
                );
                self.metadata_seen = true;
            }
        }
        // Read each new revision once; avoid re-hashing large covers for every audio packet.
        while metadata.pop().is_some() {
            if let Some(revision) = metadata.current() {
                read_revision(
                    revision,
                    self.track_id,
                    &mut self.info.metadata,
                    self.artwork.as_mut(),
                );
                self.metadata_seen = true;
            }
        }
        self.info.artwork_count = self.artwork.as_ref().map_or(0, HashSet::len);
        self.info.has_embedded_artwork = self.info.artwork_count > 0;
    }
}

impl SymphoniaDecoder {
    fn timestamp_frame(&self, ts: Timestamp) -> u64 {
        let rate = self.info.sample_rate.unwrap_or(0);
        let value =
            i128::from(ts.get()) * i128::from(self.time_base.numer.get()) * i128::from(rate)
                / i128::from(self.time_base.denom.get());
        value.clamp(0, i128::from(u64::MAX)) as u64
    }
}
impl StreamingDecoder for SymphoniaDecoder {
    fn seek_to_frame(&mut self, target: u64) -> Result<SeekDiagnostics, DecodeError> {
        let rate = self
            .info
            .sample_rate
            .filter(|r| *r > 0)
            .ok_or_else(|| DecodeError::new("seek_failed", "Source sample rate is unknown."))?;
        // Demuxers may reject the exclusive duration boundary: land one frame before it,
        // then decode-discard to the requested end. Timestamp arithmetic stays integer.
        let boundary_target = if self.info.declared_frames == Some(target) {
            target.saturating_sub(1)
        } else {
            target
        };
        // MPEG forward seeks can start at the reader's current packet with no reservoir
        // history. Seek earlier and decode warm-up packets after reset (also warms synthesis).
        let preroll = if matches!(self.info.codec.as_str(), "mp3" | "mp2" | "mp1") {
            4608
        } else {
            0
        };
        let demux_target = boundary_target.saturating_sub(preroll);
        let ticks = u128::from(demux_target) * u128::from(self.time_base.denom.get())
            / (u128::from(rate) * u128::from(self.time_base.numer.get()));
        let ts = i64::try_from(ticks)
            .map_err(|_| DecodeError::new("seek_range", "Seek exceeds track timestamp range."))?;
        let result = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Timestamp {
                    ts: Timestamp::new(ts),
                    track_id: self.track_id,
                },
            )
            .map_err(|e| media_error("Accurate seek", e))?;
        self.decoder.reset();
        self.finished = false;
        self.pending = None;
        self.sought = true;
        self.diagnostics.verification_ok = None;
        let mut report = SeekDiagnostics {
            requested_frame: target,
            actual_frame: self.timestamp_frame(result.actual_ts),
            landed_frame: target,
            discarded_frames: 0,
        };
        let mut reached = report.actual_frame;
        loop {
            let Some(mut chunk) = self.next_chunk()? else {
                report.landed_frame = reached;
                return Ok(report);
            };
            let end = chunk.start_frame.saturating_add(chunk.frames as u64);
            if end <= target {
                reached = end;
                report.discarded_frames += chunk.frames as u64;
                continue;
            }
            let discard = target
                .saturating_sub(chunk.start_frame)
                .min(chunk.frames as u64) as usize;
            if discard > 0 {
                chunk.samples.drain(..discard * chunk.channels as usize);
                chunk.frames -= discard;
                chunk.start_frame += discard as u64;
                report.discarded_frames += discard as u64;
            }
            report.landed_frame = chunk.start_frame;
            self.pending = Some(chunk);
            return Ok(report);
        }
    }

    fn info(&self) -> &AudioFileInfo {
        &self.info
    }
    fn diagnostics(&self) -> &DecoderDiagnostics {
        &self.diagnostics
    }

    fn next_chunk(&mut self) -> Result<Option<DecodedChunk>, DecodeError> {
        if let Some(chunk) = self.pending.take() {
            return Ok(Some(chunk));
        }
        if self.finished {
            return Ok(None);
        }
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    self.consume_metadata();
                    self.finished = true;
                    let verification = self.decoder.finalize().verify_ok;
                    // A partial stream after seek cannot validate a whole-file checksum.
                    self.diagnostics.verification_ok =
                        if self.sought { None } else { verification };
                    if self.diagnostics.verification_ok == Some(false) {
                        return Err(DecodeError::new("verification_failed", "Decoded audio failed the codec's integrity check. The file may be corrupt."));
                    }
                    return Ok(None);
                }
                Err(error) => {
                    self.finished = true;
                    return Err(media_error("Reading media packets", error));
                }
            };
            self.consume_metadata();
            if packet.track_id != self.track_id {
                continue;
            }
            let start_frame = self.timestamp_frame(packet.pts);
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                // Symphonia explicitly allows discarding DecodeError/IoError packets.
                Err(error @ (Error::DecodeError(_) | Error::IoError(_))) => {
                    self.diagnostics.skipped_packets += 1;
                    self.diagnostics.warn(format!(
                        "Skipped undecodable packet {}: {error}",
                        self.diagnostics.skipped_packets
                    ));
                    continue;
                }
                Err(error) => {
                    self.finished = true;
                    return Err(media_error("Decoding audio packet", error));
                }
            };
            let rate = decoded.spec().rate();
            let channels = decoded.spec().channels().count() as u32;
            let frames = decoded.frames();
            if rate == 0 || channels == 0 {
                self.finished = true;
                return Err(DecodeError::new(
                    "invalid_pcm",
                    "Decoded audio has zero sample rate or channels.",
                ));
            }
            if frames == 0 {
                continue;
            }
            if self
                .info
                .sample_rate
                .is_some_and(|previous| previous != rate)
                || self
                    .info
                    .channels
                    .is_some_and(|previous| previous != channels)
            {
                self.diagnostics.warn(format!(
                    "Audio specification changed to {rate} Hz / {channels} channels."
                ));
            }
            self.info.sample_rate = Some(rate);
            self.info.channels = Some(channels);
            // Symphonia converts all supported integer/float formats and interleaves planes.
            // This allocation owns only this packet's PCM, for the next consumer to drop.
            let mut samples: Vec<f32> = Vec::new();
            decoded.copy_to_vec_interleaved(&mut samples);
            self.info.bits_per_sample = self
                .decoder
                .codec_params()
                .bits_per_sample
                .or(self.info.bits_per_sample);
            return Ok(Some(DecodedChunk {
                start_frame,
                samples,
                frames,
                sample_rate: rate,
                channels,
            }));
        }
    }
}

fn media_error(stage: &str, error: Error) -> DecodeError {
    let code = match &error {
        Error::IoError(io) if io.kind() == ErrorKind::UnexpectedEof => "unexpected_eof",
        Error::IoError(io) if io.kind() == ErrorKind::PermissionDenied => "permission_denied",
        Error::IoError(_) => "file_io",
        Error::DecodeError(_) => "corrupt_media",
        Error::Unsupported(_) => "unsupported_feature",
        Error::ResetRequired => "reset_required",
        Error::LimitError(_) => "media_limit",
        _ => "decode_failed",
    };
    let detail = if matches!(error, Error::ResetRequired) {
        "Track/decoder reset required; chained or changing streams are not supported in this decode test.".to_owned()
    } else {
        error.to_string()
    };
    DecodeError::new(code, format!("{stage}: {detail}"))
}

fn read_revision(
    revision: &MetadataRevision,
    track_id: u32,
    tags: &mut MediaTags,
    mut artwork: Option<&mut HashSet<(usize, u64)>>,
) {
    read_metadata(&revision.media, tags, artwork.as_deref_mut());
    for track in &revision.per_track {
        if track.track_id == u64::from(track_id) {
            read_metadata(&track.metadata, tags, artwork.as_deref_mut());
        }
    }
}

fn remember_artwork(bytes: &[u8], artwork: &mut HashSet<(usize, u64)>) {
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    artwork.insert((bytes.len(), hash.finish()));
}

fn read_metadata(
    container: &MetadataContainer,
    tags: &mut MediaTags,
    artwork: Option<&mut HashSet<(usize, u64)>>,
) {
    for tag in &container.tags {
        match &tag.std {
            Some(StandardTag::TrackTitle(value)) => tags.title = Some(value.to_string()),
            Some(StandardTag::Artist(value)) => tags.artist = Some(value.to_string()),
            Some(StandardTag::Album(value)) => tags.album = Some(value.to_string()),
            Some(StandardTag::AlbumArtist(value)) => tags.album_artist = Some(value.to_string()),
            Some(StandardTag::Genre(value)) => tags.genre = Some(value.to_string()),
            Some(StandardTag::TrackNumber(value)) => tags.track = Some(*value),
            Some(StandardTag::DiscNumber(value)) => tags.disc = Some(*value),
            Some(StandardTag::ReleaseYear(value) | StandardTag::RecordingYear(value)) => {
                tags.year = Some(*value)
            }
            Some(StandardTag::ReleaseDate(value) | StandardTag::RecordingDate(value)) => {
                if let Some(year) = value.get(..4).and_then(|year| year.parse().ok()) {
                    tags.year = Some(year);
                }
            }
            _ => {}
        }
    }
    if let Some(artwork) = artwork {
        for visual in &container.visuals {
            remember_artwork(&visual.data, artwork);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use symphonia::core::meta::{Tag, Visual};

    #[test]
    fn standardized_tags_and_artwork_are_owned_and_not_counted_twice() {
        let mut metadata = MetadataContainer::default();
        for tag in [
            StandardTag::TrackTitle("A title".to_owned().into()),
            StandardTag::Artist("An artist".to_owned().into()),
            StandardTag::Album("An album".to_owned().into()),
            StandardTag::TrackNumber(3),
            StandardTag::DiscNumber(2),
            StandardTag::RecordingDate("2026-10-06".to_owned().into()),
            StandardTag::Genre("Test".to_owned().into()),
        ] {
            metadata
                .tags
                .push(Tag::new_from_parts("test", "test", Some(tag)));
        }
        metadata.visuals.push(Visual {
            media_type: Some("image/png".to_owned()),
            dimensions: None,
            color_mode: None,
            usage: None,
            tags: Vec::new(),
            data: vec![1, 2, 3].into_boxed_slice(),
        });
        let mut tags = MediaTags::default();
        let mut artwork = HashSet::new();
        read_metadata(&metadata, &mut tags, Some(&mut artwork));
        read_metadata(&metadata, &mut tags, Some(&mut artwork));
        assert_eq!(tags.title.as_deref(), Some("A title"));
        assert_eq!(tags.artist.as_deref(), Some("An artist"));
        assert_eq!(tags.album.as_deref(), Some("An album"));
        assert_eq!(tags.track, Some(3));
        assert_eq!(tags.disc, Some(2));
        assert_eq!(tags.year, Some(2026));
        assert_eq!(tags.genre.as_deref(), Some("Test"));
        assert_eq!(artwork.len(), 1);
        metadata.visuals[0].data = vec![4, 5, 6].into_boxed_slice();
        read_metadata(&metadata, &mut tags, Some(&mut artwork));
        assert_eq!(artwork.len(), 2);
    }
}
