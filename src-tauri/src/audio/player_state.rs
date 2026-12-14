//! All lifecycle rules live here. RT terminal notifications use only atomics.
use crate::models::playback::PlaybackState;
use std::{
    fmt,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc,
    },
};

#[derive(Debug)]
pub enum PlayerError {
    InvalidTransition {
        operation: &'static str,
        state: PlaybackState,
    },
    Cancelled,
    Busy,
    Open(crate::models::media::DecodeError),
    Backend(String),
    Unavailable,
}
impl fmt::Display for PlayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTransition { operation, state } => {
                write!(f, "Cannot {operation} while player is {}.", state.as_str())
            }
            Self::Cancelled => f.write_str("Playback loading was cancelled or replaced."),
            Self::Busy => f.write_str("A file is already being opened. Please wait."),
            Self::Open(error) => error.fmt(f),
            Self::Backend(message) => f.write_str(message),
            Self::Unavailable => {
                f.write_str("Player controls are unavailable; restart Quiet Core.")
            }
        }
    }
}
impl PlayerError {
    pub(crate) fn into_open_error(self) -> crate::models::media::DecodeError {
        use crate::models::media::DecodeError;
        match self {
            Self::Open(error) => error,
            Self::Busy => DecodeError::new("busy", self.to_string()),
            Self::Cancelled => DecodeError::new("cancelled", self.to_string()),
            Self::Backend(message) => {
                // Existing worker diagnostics retain their decoder error prefix.
                let code = message
                    .split_once(": ")
                    .map(|(code, _)| code)
                    .filter(|code| {
                        matches!(
                            *code,
                            "stream_init_failed"
                                | "resampling_init_failed"
                                | "resampling_failed"
                                | "output_config_unavailable"
                                | "unsupported_channels"
                                | "device_unavailable"
                                | "decode_failed"
                                | "unexpected_eof"
                                | "corrupt_media"
                                | "file_io"
                                | "permission_denied"
                                | "verification_failed"
                        )
                    })
                    .unwrap_or("decode_failed");
                DecodeError::new(code, &message)
            }
            other => DecodeError::new("player_unavailable", other.to_string()),
        }
    }
}
impl std::error::Error for PlayerError {}
impl From<String> for PlayerError {
    fn from(message: String) -> Self {
        Self::Backend(message)
    }
}

#[derive(Clone, Default)]
pub struct SharedPlaybackState(Arc<AtomicU8>);
impl SharedPlaybackState {
    pub fn load(&self) -> PlaybackState {
        match self.0.load(Ordering::SeqCst) {
            value if value == PlaybackState::Loading as u8 => PlaybackState::Loading,
            value if value == PlaybackState::Playing as u8 => PlaybackState::Playing,
            value if value == PlaybackState::Paused as u8 => PlaybackState::Paused,
            _ => PlaybackState::Stopped,
        }
    }
    fn transition(
        &self,
        from: PlaybackState,
        to: PlaybackState,
        operation: &'static str,
    ) -> Result<(), PlayerError> {
        self.0
            .compare_exchange(from as u8, to as u8, Ordering::SeqCst, Ordering::SeqCst)
            .map(|_| ())
            .map_err(|_| PlayerError::InvalidTransition {
                operation,
                state: self.load(),
            })
    }
    pub(crate) fn begin_loading(&self) -> Result<(), PlayerError> {
        self.transition(PlaybackState::Stopped, PlaybackState::Loading, "play")
    }
    pub(crate) fn start_playing(&self) -> Result<(), PlayerError> {
        self.transition(
            PlaybackState::Loading,
            PlaybackState::Playing,
            "finish loading",
        )
    }
    pub(crate) fn pause(&self) -> Result<(), PlayerError> {
        self.transition(PlaybackState::Playing, PlaybackState::Paused, "pause")
    }
    pub(crate) fn resume(&self) -> Result<(), PlayerError> {
        self.transition(PlaybackState::Paused, PlaybackState::Playing, "resume")
    }
    /// Stop is deliberately idempotent, including Loading cancellation and RT failure/drain.
    pub(crate) fn stop(&self) {
        self.0.store(PlaybackState::Stopped as u8, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legal_transitions_and_explicit_invalid_controls() {
        let state = SharedPlaybackState::default();
        assert!(state.pause().unwrap_err().to_string().contains("stopped"));
        assert!(state.resume().is_err());
        state.begin_loading().unwrap();
        assert!(state.pause().is_err());
        assert!(state.resume().is_err());
        state.start_playing().unwrap();
        assert!(state.resume().unwrap_err().to_string().contains("playing"));
        for _ in 0..10 {
            state.pause().unwrap();
            assert!(state.pause().is_err());
            state.resume().unwrap();
        }
        state.stop();
        state.begin_loading().unwrap();
        state.stop();
        assert!(state.start_playing().is_err());
        assert_eq!(
            serde_json::to_string(&PlaybackState::Paused).unwrap(),
            "\"paused\""
        );
    }
}

#[cfg(test)]
mod output_error_tests {
    use super::*;
    #[test]
    fn output_error_codes_survive_ipc_serialization() {
        for code in [
            "stream_init_failed",
            "resampling_init_failed",
            "resampling_failed",
            "output_config_unavailable",
            "unsupported_channels",
            "device_unavailable",
        ] {
            let error =
                PlayerError::Backend(format!("{code}: diagnostic detail")).into_open_error();
            assert_eq!(error.code, code);
            assert_eq!(serde_json::to_value(error).unwrap()["code"], code);
        }
    }
}
