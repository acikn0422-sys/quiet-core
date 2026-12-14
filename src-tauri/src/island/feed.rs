//! UI snapshots on an ordinary worker. No audio callback or engine changes.
use crate::{
    audio::coordinator::{Action, PlaybackCoordinator},
    library::{
        now_playing::{NowPlaying, Presentation},
        LibraryService,
    },
    models::queue::QueueStatus,
};
use serde::Serialize;
use std::sync::Mutex;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub sequence: u64,
    pub queue: QueueStatus,
    pub now_playing: NowPlaying,
}
#[derive(Default)]
struct FeedState {
    sequence: u64,
    presentation: Presentation,
}
#[derive(Default)]
pub struct Feed {
    state: Mutex<FeedState>,
}
impl Feed {
    pub fn read(
        &self,
        coordinator: &PlaybackCoordinator,
        library: Option<&LibraryService>,
    ) -> Result<Snapshot, String> {
        // Serialize capture AND numbering: a slower old query can never receive a newer sequence.
        let mut state = self.state.lock().map_err(|e| e.to_string())?;
        let queue = coordinator
            .queue(Action::Status)
            .map_err(|e| e.to_string())?;
        let now_playing = state.presentation.read(&queue, library);
        state.sequence += 1;
        Ok(Snapshot {
            sequence: state.sequence,
            queue,
            now_playing,
        })
    }
}
