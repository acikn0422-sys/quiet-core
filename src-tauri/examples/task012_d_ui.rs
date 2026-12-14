//! Opt-in actual App/WKWebView test with a private library and generated silent WAVs.
//! Never opens the user's production database. Fixtures stay outside the source tree.
pub use quiet_core_lib::{audio, library, models};
#[path = "../src/commands/mod.rs"]
mod commands;
use cpal::traits::{DeviceTrait, HostTrait};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tauri::Manager;
struct Fixture {
    root: PathBuf,
    done: Arc<AtomicBool>,
}
#[tauri::command]
fn fixture_resize(width: f64, height: f64, app: tauri::AppHandle) -> Result<(), String> {
    app.get_webview_window("main")
        .unwrap()
        .set_size(tauri::LogicalSize::new(width, height))
        .map_err(|e| e.to_string())
}
#[tauri::command]
fn ui_smoke_step(name: String) {
    println!("UI_STEP {name}");
}
#[tauri::command]
fn fixture_info(state: tauri::State<'_, Fixture>) -> String {
    state
        .root
        .join("media/00000.wav")
        .to_string_lossy()
        .into_owned()
}
#[tauri::command]
fn fixture_action(action: String, state: tauri::State<'_, Fixture>) -> Result<(), String> {
    let path = state.root.join("media/00149.wav");
    match action.as_str() {
        "delete" => std::fs::remove_file(path).map_err(|e| e.to_string()),
        "restore" => {
            std::fs::hard_link(state.root.join("silence.wav"), path).map_err(|e| e.to_string())
        }
        _ => Err("Unknown private fixture action".into()),
    }
}
#[tauri::command]
fn ui_smoke_report(
    report: serde_json::Value,
    app: tauri::AppHandle,
    state: tauri::State<'_, Fixture>,
) {
    std::fs::write(
        state.root.join("ui-report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    println!("UI_SMOKE {}", serde_json::to_string(&report).unwrap());
    state.done.store(true, Ordering::SeqCst);
    if std::env::var_os("QUIET_CORE_G_HOLD").is_none() {
        app.exit(if report["passed"] == true { 0 } else { 1 });
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let requested = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("new private fixture directory required")?,
    );
    assert!(!requested.exists());
    std::fs::create_dir_all(requested.join("media"))?;
    let root = requested.canonicalize()?;
    let config = cpal::default_host()
        .default_output_device()
        .ok_or("No output device")?
        .default_output_config()?;
    let rate = config.sample_rate();
    let channels = config.channels();
    let bytes = rate * channels as u32 * 2 * 12;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((bytes + 36).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(channels.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * channels as u32 * 2).to_le_bytes());
    wav.extend((channels * 2).to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    wav.resize(bytes as usize + 44, 0);
    std::fs::write(root.join("silence.wav"), wav)?;
    let library = Arc::new(library::LibraryService::open(&root)?);
    let mut db = rusqlite::Connection::open(root.join("library.db"))?;
    let tx = db.transaction()?;
    for i in 0..500 {
        let path = root.join(format!("media/{i:05}.wav"));
        std::fs::hard_link(root.join("silence.wav"), &path)?;
        let meta = std::fs::metadata(&path)?;
        let stamp = meta
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos() as i64;
        tx.execute("INSERT INTO tracks(id,canonical_path,file_name,file_size,mtime_ns,added_at,updated_at,title,artist,album,album_artist,duration_ms,disc_number,track_number,metadata_version,metadata_status,metadata_indexed_at) VALUES(?1,?2,?3,?4,?5,?6,?6,?7,?8,?9,?8,12000,1,?10,1,'ready',1)",rusqlite::params![format!("{i:06}"),path.to_str().unwrap(),format!("{i:05}.wav"),meta.len(),stamp,1704067200000i64+i as i64,format!("Song {i:03} 日本語"),if i<200 {Some("DECO*27")}else{None},format!("Album {:02}",i/10),i%10+1])?;
    }
    for i in 500..502 {
        tx.execute("INSERT INTO tracks(id,canonical_path,file_name,file_size,mtime_ns,added_at,updated_at,title,missing) VALUES(?1,?2,'missing.wav',0,0,1700000000000,1700000000000,?3,1)",rusqlite::params![format!("{i:06}"),format!("/private/offline-fixture/{i}.wav"),format!("Missing {i}")])?;
    }
    tx.commit()?;
    drop(db);
    library.start_scan(Some(&root.join("media")))?;
    while ["scanning", "cancelling"].contains(&library.scan_status()?.state.as_str()) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let coordinator = Arc::new(audio::coordinator::PlaybackCoordinator::new()?);
    coordinator.volume(audio::coordinator::Action::Muted(true))?;
    let done = Arc::new(AtomicBool::new(false));
    let mut context = tauri::generate_context!();
    context.config_mut().build.dev_url = Some("http://127.0.0.1:1421".parse()?);
    context.config_mut().app.windows[0].url =
        tauri::WebviewUrl::External("http://127.0.0.1:1421".parse()?);
    tauri::Builder::default().plugin(tauri_plugin_dialog::init())
        .manage(commands::media::DecodeTestState::default())
        .manage(coordinator)
        .manage(commands::library::LibraryState(Ok(library)))
        .manage(Fixture{root,done:done.clone()})
        .on_page_load(|window,event| {
            println!("PAGE {:?} {}",event.event(),event.url());
            if matches!(event.event(),tauri::webview::PageLoadEvent::Finished) {
                let _=window.eval("import('/scripts/task012_d_ui_smoke.ts').then(m=>m.run()).catch(e=>window.__TAURI_INTERNALS__.invoke('ui_smoke_report',{report:{passed:false,error:String(e),url:location.href}}))");
            }
        })
        .setup(move|app| {
            let window=app.get_webview_window("main").unwrap();window.set_title("Quiet Core · 012-D synthetic UI acceptance")?;
            let handle=app.handle().clone();std::thread::spawn(move||{
                std::thread::sleep(Duration::from_secs(240));
                if !done.load(Ordering::SeqCst) {eprintln!("UI smoke timeout");handle.exit(2);}
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ui_smoke_report, ui_smoke_step, fixture_resize, fixture_action, fixture_info,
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
        .run(context)?;
    Ok(())
}
