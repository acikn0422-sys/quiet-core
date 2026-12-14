pub mod audio;
mod commands;
mod island;
pub mod library;
pub mod models;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::media::DecodeTestState::default())
        .manage(std::sync::Arc::new(
            audio::coordinator::PlaybackCoordinator::new()
                .expect("Could not start playback coordinator"),
        ))
        .setup(|app| {
            let library = app
                .path()
                .app_data_dir()
                .map_err(|e| models::media::DecodeError::new("library_path", e.to_string()))
                .and_then(|data| {
                    let cache = app.path().app_cache_dir().map_err(|e| {
                        models::media::DecodeError::new("library_path", e.to_string())
                    })?;
                    library::LibraryService::open_app_data(&data, &cache)
                })
                .map(std::sync::Arc::new);
            app.manage(commands::library::LibraryState(library));
            island::setup(app.handle())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            island::quiet_island_settings,
            island::quiet_island_set_mode,
            island::quiet_island_ready,
            island::quiet_island_geometry,
            island::quiet_island_move,
            island::quiet_island_pointer_inside,
            island::quiet_island_show_main,
            island::quiet_island_snapshot,
            commands::library::library_queue,
            commands::library::library_queue_track,
            commands::library::library_query_artist_albums,
            commands::library::library_query_tracks,
            commands::library::library_query_albums,
            commands::library::library_query_artists,
            commands::library::library_query_album_tracks,
            commands::library::library_query_artist_tracks,
            commands::library::library_get_track,
            commands::library::library_recently_added,
            commands::library::library_stats,
            commands::library::library_revision,
            commands::library::library_query,
            commands::library::library_groups,
            commands::library::library_overview,
            commands::library::library_add_folder,
            commands::library::library_rescan,
            commands::library::library_reindex_metadata,
            commands::library::library_cancel_scan,
            commands::library::library_cover,
            commands::library::library_get_track_artwork,
            commands::library::library_artwork_status,
            commands::library::library_reindex_artwork,
            commands::library::library_repair_artwork_cache,
            commands::library::library_play,
            commands::system::core_status,
            commands::system::core_info,
            commands::audio::audio_output_devices,
            commands::audio::start_test_tone,
            commands::audio::stop_test_tone,
            commands::audio::test_tone_status,
            commands::media::decode_test,
            commands::queue::queue_replace_and_play,
            commands::queue::queue_append,
            commands::queue::queue_play_entry,
            commands::queue::queue_play_next,
            commands::queue::queue_remove,
            commands::queue::queue_move,
            commands::queue::queue_clear,
            commands::queue::queue_status,
            commands::queue::player_next,
            commands::queue::player_previous,
            commands::queue::player_set_shuffle,
            commands::queue::player_set_repeat,
            commands::audio::player_play,
            commands::audio::player_pause,
            commands::audio::player_resume,
            commands::audio::player_stop,
            commands::audio::player_status,
            commands::audio::player_seek,
            commands::audio::player_set_volume,
            commands::audio::player_set_muted,
            commands::audio::player_volume_status,
            commands::audio::start_file_playback,
            commands::audio::stop_file_playback,
            commands::audio::playback_status,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Quiet Core")
        .run(|app, event| island::event(app, &event));
}
