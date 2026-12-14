use crate::{
    audio::coordinator::{Action, PlaybackCoordinator},
    library::{LibraryService, Result},
    models::{library::*, media::DecodeError, queue::QueueStatus},
};
use std::{path::PathBuf, sync::Arc};

// An unavailable database is visible in the library panel without disabling playback.
pub struct LibraryState(pub Result<Arc<LibraryService>>);
type State<'a> = tauri::State<'a, LibraryState>;
async fn call<T: Send + 'static>(
    state: State<'_>,
    f: impl FnOnce(Arc<LibraryService>) -> Result<T> + Send + 'static,
) -> Result<T> {
    let library = state.inner().0.clone()?;
    tauri::async_runtime::spawn_blocking(move || f(library))
        .await
        .map_err(|e| DecodeError::new("library_worker", e.to_string()))?
}
#[tauri::command]
pub async fn library_query(query: LibraryQuery, state: State<'_>) -> Result<LibraryPage> {
    call(state, move |l| l.query(query)).await
}
#[tauri::command]
pub async fn library_groups(
    albums: bool,
    search: String,
    state: State<'_>,
) -> Result<Vec<LibraryGroup>> {
    call(state, move |l| l.groups(albums, &search)).await
}
#[tauri::command]
pub async fn library_overview(state: State<'_>) -> Result<LibraryOverview> {
    call(state, move |l| l.overview()).await
}
#[tauri::command]
pub async fn library_add_folder(path: String, state: State<'_>) -> Result<ScanStatus> {
    call(state, move |l| l.start_scan(Some(&PathBuf::from(path)))).await
}
#[tauri::command]
pub async fn library_rescan(folder_id: Option<i64>, state: State<'_>) -> Result<ScanStatus> {
    call(state, move |l| l.rescan(folder_id)).await
}
#[tauri::command]
pub async fn library_reindex_metadata(
    folder_id: Option<i64>,
    state: State<'_>,
) -> Result<ScanStatus> {
    call(state, move |l| l.reindex_metadata(folder_id)).await
}
#[tauri::command]
pub async fn library_cancel_scan(job_id: String, state: State<'_>) -> Result<ScanStatus> {
    call(state, move |l| l.cancel_scan(&job_id)).await
}
#[tauri::command]
pub async fn library_cover(hash: String, state: State<'_>) -> Result<String> {
    call(state, move |l| l.cover(&hash)).await
}
#[tauri::command]
pub async fn library_play(
    track_ids: Vec<String>,
    append: bool,
    state: State<'_>,
    coordinator: tauri::State<'_, Arc<PlaybackCoordinator>>,
) -> Result<QueueStatus> {
    let coordinator = Arc::clone(coordinator.inner());
    call(state, move |l| {
        let paths = l.paths(&track_ids)?;
        coordinator.queue(if append {
            Action::Append(paths)
        } else {
            Action::Replace(paths)
        })
    })
    .await
}

#[tauri::command]
pub async fn library_get_track_artwork(track_id: String, state: State<'_>) -> Result<TrackArtwork> {
    call(state, move |l| l.track_artwork(&track_id)).await
}
#[tauri::command]
pub async fn library_artwork_status(state: State<'_>) -> Result<ArtworkStatus> {
    call(state, move |l| l.artwork_status()).await
}
#[tauri::command]
pub async fn library_reindex_artwork(
    folder_id: Option<i64>,
    state: State<'_>,
) -> Result<ScanStatus> {
    call(state, move |l| l.reindex_artwork(folder_id)).await
}
#[tauri::command]
pub async fn library_repair_artwork_cache(state: State<'_>) -> Result<ScanStatus> {
    call(state, move |l| l.repair_artwork_cache()).await
}

// Task 011-F: read-only, versioned APIs. All work stays on the non-realtime blocking pool.
use crate::models::library_query::*;
#[tauri::command]
pub async fn library_query_tracks(
    query: TrackQuery,
    state: State<'_>,
) -> Result<Page<TrackSummary>> {
    call(state, move |l| l.query_tracks(query)).await
}
#[tauri::command]
pub async fn library_query_albums(
    query: GroupQuery,
    state: State<'_>,
) -> Result<Page<AlbumSummary>> {
    call(state, move |l| l.query_albums(query)).await
}
#[tauri::command]
pub async fn library_query_artists(
    query: GroupQuery,
    state: State<'_>,
) -> Result<Page<ArtistSummary>> {
    call(state, move |l| l.query_artists(query)).await
}
#[tauri::command]
pub async fn library_query_album_tracks(
    album_key: String,
    query: TrackQuery,
    state: State<'_>,
) -> Result<Page<TrackSummary>> {
    call(state, move |l| l.query_album_tracks(album_key, query)).await
}
#[tauri::command]
pub async fn library_query_artist_tracks(
    artist_key: String,
    query: TrackQuery,
    state: State<'_>,
) -> Result<Page<TrackSummary>> {
    call(state, move |l| l.query_artist_tracks(artist_key, query)).await
}
#[tauri::command]
pub async fn library_get_track(track_id: String, state: State<'_>) -> Result<TrackDetail> {
    call(state, move |l| l.track_detail(&track_id)).await
}
#[tauri::command]
pub async fn library_recently_added(
    query: TrackQuery,
    state: State<'_>,
) -> Result<Page<TrackSummary>> {
    call(state, move |l| l.recently_added(query)).await
}
#[tauri::command]
pub async fn library_stats(state: State<'_>) -> Result<LibraryStats> {
    call(state, move |l| l.library_stats()).await
}
#[tauri::command]
pub async fn library_revision(state: State<'_>) -> Result<u64> {
    call(state, move |l| l.library_revision()).await
}

use crate::models::library_playback::{LibraryQueueMode, LibrarySelection};
#[tauri::command]
pub async fn library_queue(
    selection: LibrarySelection,
    mode: LibraryQueueMode,
    start_track_id: Option<String>,
    state: State<'_>,
    coordinator: tauri::State<'_, Arc<PlaybackCoordinator>>,
) -> Result<QueueStatus> {
    let coordinator = Arc::clone(coordinator.inner());
    let ticket = coordinator.library_ticket(mode == LibraryQueueMode::Replace);
    call(state, move |l| {
        ticket.check()?;
        let mut attempts = 0;
        let tracks = loop {
            ticket.check()?;
            match l.resolve_selection(selection.clone()) {
                Ok(tracks) => break tracks,
                Err(error) if error.code == "library_query_busy" && attempts < 5 => {
                    attempts += 1;
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
                Err(error) => return Err(error),
            }
        };
        let start = match start_track_id {
            Some(id) => tracks
                .iter()
                .position(|t| t.summary.id == id)
                .ok_or_else(|| {
                    DecodeError::new(
                        "library_selection",
                        "The selected track is no longer in this query. Refresh and retry.",
                    )
                })?,
            None => 0,
        };
        crate::library::playback::preflight(&tracks, || ticket.check())?;
        coordinator.queue(Action::LibraryBatch {
            tracks,
            mode,
            start,
            ticket,
        })
    })
    .await
}
#[tauri::command]
pub async fn library_query_artist_albums(
    artist_key: String,
    query: GroupQuery,
    state: State<'_>,
) -> Result<Page<AlbumSummary>> {
    call(state, move |l| l.query_artist_albums(artist_key, query)).await
}
#[tauri::command]
pub async fn library_queue_track(
    entry_id: String,
    state: State<'_>,
    coordinator: tauri::State<'_, Arc<PlaybackCoordinator>>,
) -> Result<Option<TrackSummary>> {
    let coordinator = Arc::clone(coordinator.inner());
    call(state, move |l| {
        let status = coordinator.queue(Action::Status)?;
        let entry = status
            .entries
            .iter()
            .find(|e| e.id == entry_id)
            .ok_or_else(|| DecodeError::new("queue_entry", "Queue entry no longer exists."))?;
        l.queue_track_for_path(&entry.path)
    })
    .await
}
