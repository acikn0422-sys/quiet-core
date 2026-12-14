use super::audio::queue_call;
use crate::{
    audio::coordinator::{Action, PlaybackCoordinator},
    models::{
        media::DecodeError,
        queue::{QueueStatus, RepeatMode},
    },
};
use std::sync::Arc;
type Coordinator<'a> = tauri::State<'a, Arc<PlaybackCoordinator>>;

macro_rules! paths_command {
    ($name:ident, $action:ident) => {
        #[tauri::command]
        pub async fn $name(
            paths: Vec<String>,
            coordinator: Coordinator<'_>,
        ) -> Result<QueueStatus, DecodeError> {
            queue_call(coordinator, Action::$action(paths)).await
        }
    };
}
paths_command!(queue_replace_and_play, Replace);
paths_command!(queue_append, Append);
macro_rules! entry_command {
    ($name:ident, $action:ident) => {
        #[tauri::command]
        pub async fn $name(
            entry_id: String,
            coordinator: Coordinator<'_>,
        ) -> Result<QueueStatus, DecodeError> {
            queue_call(coordinator, Action::$action(entry_id)).await
        }
    };
}
entry_command!(queue_play_entry, PlayEntry);
entry_command!(queue_play_next, PlayNext);
entry_command!(queue_remove, Remove);
#[tauri::command]
pub async fn queue_move(
    entry_id: String,
    index: usize,
    coordinator: Coordinator<'_>,
) -> Result<QueueStatus, DecodeError> {
    queue_call(coordinator, Action::Move(entry_id, index)).await
}
#[tauri::command]
pub async fn queue_clear(coordinator: Coordinator<'_>) -> Result<QueueStatus, DecodeError> {
    queue_call(coordinator, Action::Clear).await
}
#[tauri::command]
pub async fn queue_status(coordinator: Coordinator<'_>) -> Result<QueueStatus, DecodeError> {
    queue_call(coordinator, Action::Status).await
}
#[tauri::command]
pub async fn player_next(
    automatic_revision: Option<u64>,
    coordinator: Coordinator<'_>,
) -> Result<QueueStatus, DecodeError> {
    queue_call(coordinator, Action::Next { automatic_revision }).await
}
#[tauri::command]
pub async fn player_previous(coordinator: Coordinator<'_>) -> Result<QueueStatus, DecodeError> {
    queue_call(coordinator, Action::Previous).await
}
#[tauri::command]
pub async fn player_set_shuffle(
    enabled: bool,
    coordinator: Coordinator<'_>,
) -> Result<QueueStatus, DecodeError> {
    queue_call(coordinator, Action::Shuffle(enabled)).await
}
#[tauri::command]
pub async fn player_set_repeat(
    mode: RepeatMode,
    coordinator: Coordinator<'_>,
) -> Result<QueueStatus, DecodeError> {
    queue_call(coordinator, Action::Repeat(mode)).await
}
