use crate::{
    audio::coordinator::{Action, PlaybackCoordinator},
    models::{
        audio::{AudioDeviceList, TestToneStatus},
        media::DecodeError,
        playback::{PlaybackStatus, VolumeStatus},
    },
};
use std::sync::Arc;
type Coordinator<'a> = tauri::State<'a, Arc<PlaybackCoordinator>>;

#[tauri::command]
pub async fn audio_output_devices() -> Result<AudioDeviceList, String> {
    tauri::async_runtime::spawn_blocking(crate::audio::devices::list_output_devices)
        .await
        .map_err(|e| format!("Audio device discovery worker failed: {e}"))?
}
pub(crate) async fn queue_call(
    state: Coordinator<'_>,
    action: Action,
) -> Result<crate::models::queue::QueueStatus, DecodeError> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || state.queue(action))
        .await
        .map_err(|e| DecodeError::new("worker_failed", format!("Playback command failed: {e}")))?
}
async fn volume_call(state: Coordinator<'_>, action: Action) -> Result<VolumeStatus, String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || state.volume(action).map_err(|e| e.to_string()))
        .await
        .map_err(|e| format!("Volume command failed: {e}"))?
}
async fn tone_call(state: Coordinator<'_>, action: Action) -> Result<TestToneStatus, String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || state.tone(action).map_err(|e| e.to_string()))
        .await
        .map_err(|e| format!("Test tone command failed: {e}"))?
}
macro_rules! tone_command {
    ($name:ident, $action:ident) => {
        #[tauri::command]
        pub async fn $name(coordinator: Coordinator<'_>) -> Result<TestToneStatus, String> {
            tone_call(coordinator, Action::$action).await
        }
    };
}
tone_command!(start_test_tone, StartTone);
tone_command!(stop_test_tone, StopTone);
tone_command!(test_tone_status, ToneStatus);

#[tauri::command]
pub async fn player_play(
    path: String,
    coordinator: Coordinator<'_>,
) -> Result<PlaybackStatus, DecodeError> {
    // Legacy open is a one-entry queue replacement, so Player B can never leave Queue A.
    queue_call(coordinator, Action::Replace(vec![path]))
        .await
        .map(|s| s.player)
}
macro_rules! player_command {
    ($name:ident, $action:ident) => {
        #[tauri::command]
        pub async fn $name(coordinator: Coordinator<'_>) -> Result<PlaybackStatus, String> {
            queue_call(coordinator, Action::$action)
                .await
                .map(|s| s.player)
                .map_err(|e| e.to_string())
        }
    };
}
player_command!(player_pause, Pause);
player_command!(player_resume, Resume);
player_command!(player_stop, Stop);
player_command!(player_status, Status);
player_command!(stop_file_playback, Stop);
player_command!(playback_status, Status);

#[tauri::command]
pub async fn player_seek(
    position_ms: i64,
    expected_session_id: Option<String>,
    coordinator: Coordinator<'_>,
) -> Result<PlaybackStatus, String> {
    let action = match expected_session_id {
        Some(session_id) => Action::SeekForSession {
            position_ms,
            session_id,
        },
        None => Action::Seek(position_ms),
    };
    queue_call(coordinator, action)
        .await
        .map(|s| s.player)
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn player_set_volume(
    volume: f32,
    coordinator: Coordinator<'_>,
) -> Result<VolumeStatus, String> {
    volume_call(coordinator, Action::Volume(volume)).await
}
#[tauri::command]
pub async fn player_set_muted(
    muted: bool,
    coordinator: Coordinator<'_>,
) -> Result<VolumeStatus, String> {
    volume_call(coordinator, Action::Muted(muted)).await
}
#[tauri::command]
pub async fn player_volume_status(coordinator: Coordinator<'_>) -> Result<VolumeStatus, String> {
    volume_call(coordinator, Action::VolumeStatus).await
}
#[tauri::command]
pub async fn start_file_playback(
    path: String,
    coordinator: Coordinator<'_>,
) -> Result<PlaybackStatus, String> {
    player_play(path, coordinator)
        .await
        .map_err(|e| e.to_string())
}
