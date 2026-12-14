//! Local path checks and decoder preparation, entirely off the realtime callback.
use super::decoder::symphonia::SymphoniaDecoder;
use crate::models::media::DecodeError;
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

// Symphonia 0.6.1 features=["all"]. Opus is not an available decoder feature.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "flac", "mp3", "wav", "wave", "m4a", "mp4", "aac", "ogg", "oga", "aiff", "aif", "caf", "mka",
    "mkv", "mp1", "mp2",
];

pub(crate) fn path_error(stage: &str, error: io::Error) -> DecodeError {
    let code = match error.kind() {
        io::ErrorKind::NotFound => "file_not_found",
        io::ErrorKind::PermissionDenied => "permission_denied",
        _ => "file_io",
    };
    DecodeError::new(code, format!("{stage}: {error}"))
}

pub(crate) fn open_regular_file(path: &Path) -> Result<(PathBuf, File), DecodeError> {
    if !path.is_absolute() {
        return Err(DecodeError::new(
            "invalid_path",
            "Choose an absolute local audio file path.",
        ));
    }
    let canonical = fs::canonicalize(path).map_err(|e| path_error("Resolving file path", e))?;
    // Check before open: a folder/device/FIFO must never become a blocking source.
    let metadata =
        fs::metadata(&canonical).map_err(|e| path_error("Reading file information", e))?;
    if !metadata.is_file() {
        return Err(DecodeError::new(
            "not_a_file",
            "Folder import is not supported yet. Choose one regular audio file.",
        ));
    }
    let file = File::open(&canonical).map_err(|e| path_error("Opening audio file", e))?;
    if !file
        .metadata()
        .map_err(|e| path_error("Checking opened file", e))?
        .is_file()
    {
        return Err(DecodeError::new(
            "not_a_file",
            "The selected path is not a regular file.",
        ));
    }
    Ok((canonical, file))
}

pub(crate) fn prepare_decoder(path: &Path) -> Result<SymphoniaDecoder, DecodeError> {
    // Validate file kind before extension so folders receive the correct explanation.
    let (canonical, file) = open_regular_file(path)?;
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !AUDIO_EXTENSIONS.contains(&extension.as_str()) {
        return Err(DecodeError::new(
            "unsupported_format",
            if extension == "opus" {
                "Opus decoding is not supported by the current Symphonia build."
            } else {
                "This file extension is not supported. Choose an audio file from the listed formats."
            },
        ));
    }
    // The extension is a quick filter only. Probe/track/codec and real PCM decide support.
    let mut decoder = SymphoniaDecoder::from_file(&canonical, file)?;
    decoder.prepare_first_chunk()?;
    Ok(decoder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::decoder::{
        tests::{wav, Fixture},
        StreamingDecoder,
    };
    #[test]
    fn prepared_unicode_space_uppercase_path_keeps_first_packet_and_canonical_name() {
        let fixture = Fixture::new(&wav(1, 16, 2, &[0; 40_000]), "WAV");
        let parent = fixture.0.parent().unwrap();
        let directory = parent.join(format!("quiet-core-中文 日本語-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("music sample .WAV");
        fs::copy(&fixture.0, &path).unwrap();
        let mut decoder = prepare_decoder(&path).unwrap();
        assert_eq!(
            decoder.info().path,
            fs::canonicalize(&path).unwrap().to_string_lossy()
        );
        assert_eq!(decoder.next_chunk().unwrap().unwrap().start_frame, 0);
        let mut decoded = 0;
        let mut decoder = prepare_decoder(&path).unwrap();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            decoded += chunk.frames;
        }
        assert_eq!(decoded, 10_000); // Preparation did not discard or duplicate a packet.
        drop(decoder);
        fs::remove_file(path).unwrap();
        fs::remove_dir(directory).unwrap();
    }
    #[test]
    fn extension_is_only_a_hint_and_corrupt_empty_unsupported_codec_are_rejected() {
        let valid = Fixture::new(&wav(1, 16, 2, &[0; 400]), "flac");
        assert_eq!(prepare_decoder(&valid.0).unwrap().info().codec, "pcm_s16le");
        for fixture in [
            Fixture::new(b"bad media header", "wav"),
            Fixture::new(b"", "mp3"),
        ] {
            assert_eq!(
                prepare_decoder(&fixture.0).err().unwrap().code,
                "unsupported_format"
            );
        }
        let empty_audio = Fixture::new(&wav(1, 16, 2, &[]), "wav");
        assert_eq!(
            prepare_decoder(&empty_audio.0).err().unwrap().code,
            "decode_failed"
        );
        let text = Fixture::new(&wav(1, 16, 2, &[0; 40]), "txt");
        assert_eq!(
            prepare_decoder(&text.0).err().unwrap().code,
            "unsupported_format"
        );
        let opus = Fixture::new(b"Opus", "opus");
        assert!(prepare_decoder(&opus.0)
            .err()
            .unwrap()
            .message
            .contains("Opus"));
        let unknown_codec = Fixture::new(&wav(0xfffe, 16, 2, &[0; 40]), "wav");
        let error = prepare_decoder(&unknown_codec.0).err().unwrap();
        assert!(
            matches!(
                error.code.as_str(),
                "unsupported_codec" | "unexpected_eof" | "corrupt_media"
            ),
            "{error}"
        );
    }
    #[cfg(unix)]
    #[test]
    fn symlink_is_canonicalized_and_unreadable_file_returns_permission_denied() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let fixture = Fixture::new(&wav(1, 16, 2, &[0; 400]), "wav");
        let link = fixture.0.with_extension("link.wav");
        symlink(&fixture.0, &link).unwrap();
        assert_eq!(
            prepare_decoder(&link).unwrap().info().path,
            fs::canonicalize(&fixture.0).unwrap().to_string_lossy()
        );
        fs::remove_file(link).unwrap();
        fs::set_permissions(&fixture.0, fs::Permissions::from_mode(0o0)).unwrap();
        let result = prepare_decoder(&fixture.0);
        fs::set_permissions(&fixture.0, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            result
                .err()
                .expect("run this test as an unprivileged user")
                .code,
            "permission_denied"
        );
    }
    #[test]
    fn existing_generated_video_and_opus_fixtures_return_distinct_track_and_codec_errors() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures/local");
        for (name, extension, expected) in [
            ("no-audio.webm", "mkv", "no_audio_track"),
            ("unsupported-opus.ogg", "ogg", "unsupported_codec"),
        ] {
            let path = root.join(name);
            if !path.exists() {
                continue;
            } // Optional generated fixtures, not user music.
            let fixture = Fixture::new(&fs::read(path).unwrap(), extension);
            assert_eq!(
                prepare_decoder(&fixture.0).err().unwrap().code,
                expected,
                "{name}"
            );
        }
    }
    #[test]
    fn permission_errors_are_distinct_and_readable() {
        let error = path_error(
            "Opening audio file",
            io::Error::from(io::ErrorKind::PermissionDenied),
        );
        assert_eq!(error.code, "permission_denied");
        assert!(error.message.contains("Opening audio file"));
    }
    #[test]
    fn missing_relative_and_directory_are_rejected_before_decode() {
        assert_eq!(
            prepare_decoder(Path::new("relative.wav"))
                .err()
                .unwrap()
                .code,
            "invalid_path"
        );
        let missing = std::env::temp_dir().join("quiet-core-task009-missing/file.wav");
        assert_eq!(
            prepare_decoder(&missing).err().unwrap().code,
            "file_not_found"
        );
        assert_eq!(
            prepare_decoder(&std::env::temp_dir()).err().unwrap().code,
            "not_a_file"
        );
    }
}
