//! Opt-in native integration of the real island module + real UI + real coordinator.
//! Uses a new private directory, private library/settings and generated silence at device rate.
#[path = "../src/audio/mod.rs"]
pub mod audio;
#[path = "../src/commands/mod.rs"]
mod commands;
#[allow(dead_code)]
#[path = "../src/island/mod.rs"]
mod island;
#[path = "../src/library/mod.rs"]
pub mod library;
#[path = "../src/models/mod.rs"]
pub mod models;
use cpal::traits::{DeviceTrait, HostTrait};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{Emitter, Manager};
struct Fixture {
    root: PathBuf,
    page: Mutex<Value>,
}
#[tauri::command]
fn qi_fixture_publish(page: Value, state: tauri::State<'_, Fixture>) {
    *state.page.lock().unwrap() = page;
}
#[tauri::command]
async fn qi_fixture_observe(app: tauri::AppHandle) -> Result<Value, String> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let ui = app.clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(island::desktop_diagnostics(&ui));
    })
    .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let lifecycle=rx.recv().map_err(|e|e.to_string())?;
        let state = app.state::<Fixture>();
        let mut windows = vec![];
        for (label,w) in app.webview_windows() {
            let p = w.outer_position().map_err(|e| e.to_string())?;
            let s = w.inner_size().map_err(|e| e.to_string())?;
            windows.push(json!({"label":label,"visible":w.is_visible().unwrap_or(false),"minimized":w.is_minimized().unwrap_or(false),"focused":w.is_focused().unwrap_or(false),"top":w.is_always_on_top().unwrap_or(false),"x":p.x,"y":p.y,"width":s.width,"height":s.height,"scale":w.scale_factor().unwrap_or(1.0)}));
        }
        let playback=app.state::<Arc<audio::coordinator::PlaybackCoordinator>>().queue(audio::coordinator::Action::Status).map_err(|e|e.to_string())?;
        let monitors=app.available_monitors().map_err(|e|e.to_string())?.iter().map(|m|json!({"position":m.position(),"workArea":m.work_area(),"scale":m.scale_factor()})).collect::<Vec<_>>();
        let page=state.page.lock().unwrap().clone();
        Ok(json!({"windows":windows,"page":page,"queue":playback,"root":state.root,"monitors":monitors,"lifecycle":lifecycle}))
    }).await.map_err(|e|e.to_string())?
}
#[cfg(target_os = "macos")]
fn tracking_audit(app: &tauri::AppHandle) -> Result<(), String> {
    use objc2_app_kit::{NSTrackingAreaOptions as Options, NSView, NSWindow};
    fn visit(view: &NSView, result: &mut Vec<Value>) {
        for area in view.trackingAreas() {
            let owner = area
                .owner()
                .map(|o| o.class().name().to_string_lossy().into_owned())
                .unwrap_or_default();
            result.push(json!({"view":view.class().name().to_string_lossy(),"owner":owner,"options":area.options().0,"activeAlways":area.options().contains(Options::ActiveAlways),"activeInKeyWindow":area.options().contains(Options::ActiveInKeyWindow),"visibleRect":area.options().contains(Options::InVisibleRect),"enterExit":area.options().contains(Options::MouseEnteredAndExited)}));
        }
        for child in view.subviews() {
            visit(&child, result);
        }
    }
    let window = app.get_webview_window("quiet-island").ok_or("no island")?;
    let native = unsafe {
        &*window
            .ns_window()
            .map_err(|e| e.to_string())?
            .cast::<NSWindow>()
    };
    let view = native.contentView().ok_or("no view")?;
    let mut areas = vec![];
    visit(&view, &mut areas);
    let custom = areas
        .iter()
        .filter(|a| a["owner"] == "QuietIslandHoverTarget")
        .collect::<Vec<_>>();
    if custom.len() != 1
        || custom[0]["activeAlways"] != true
        || custom[0]["visibleRect"] != true
        || custom[0]["enterExit"] != true
    {
        return Err(format!("Invalid tracking areas: {areas:?}"));
    }
    let native_class = native.class().name().to_string_lossy();
    let report = json!({"nativeClass":native_class,"key":native.isKeyWindow(),"canKey":native.canBecomeKeyWindow(),"canMain":native.canBecomeMainWindow(),"level":native.level(),"behavior":native.collectionBehavior().0,"hidesOnDeactivate":native.hidesOnDeactivate(),"lifecycle":island::desktop_diagnostics(app),"areas":areas});
    let path = app.state::<Fixture>().root.join("tracking-audit.json");
    std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
async fn qi_fixture_action(action: String, app: tauri::AppHandle) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let ui = app.clone();
    app.run_on_main_thread(move || {
        let result=(|| {
            let main=ui.get_webview_window("main").ok_or("no main")?;
            let island=ui.get_webview_window("quiet-island");
            match action.as_str() {
                "hover-enter" => ui.emit_to("quiet-island", "quiet-island://hover", true),
                "hover-leave" => ui.emit_to("quiet-island", "quiet-island://hover", false),
                "blur-island" => island.ok_or("no island")?.eval("window.dispatchEvent(new Event('blur'))"),
                "dom-leave" => island.ok_or("no island")?.eval("document.querySelector('.quiet-island').dispatchEvent(new PointerEvent('pointerout',{bubbles:true,relatedTarget:null}))"),
                "long-text" => island.ok_or("no island")?.eval("{const nodes=[document.querySelector('.island-summary strong'),document.querySelector('.island-identity strong'),document.querySelector('.island-identity > div > span')];window.__QI_TEXT__=nodes.map(n=>n.textContent);nodes.forEach(n=>n.textContent='Mixed Unicode — 長い曲名・日本語・中文 🎵 é 👩‍💻 '.repeat(20));}"),
                "restore-text" => island.ok_or("no island")?.eval("[document.querySelector('.island-summary strong'),document.querySelector('.island-identity strong'),document.querySelector('.island-identity > div > span')].forEach((n,i)=>n.textContent=window.__QI_TEXT__[i])"),
                "tracking-audit" => { #[cfg(target_os = "macos")] tracking_audit(&ui)?; Ok(()) },
                "setup-again" => {island::setup_at(&ui,ui.state::<Fixture>().root.join("island.json")).map_err(|e|e.to_string())?;Ok(())},
                #[cfg(target_os="macos")]
                "system-sleep" | "system-wake" | "display-sleep" | "display-wake" | "displays-changed" | "space-changed" => {
                    use objc2_app_kit::*;
                    use objc2_foundation::NSNotificationCenter;
                    // Synthetic notifications exercise the real observer and mailbox,
                    // without putting the user's machine to sleep or changing Spaces.
                    unsafe {
                        let (center,name)=match action.as_str() {
                            "system-sleep"=>(NSWorkspace::sharedWorkspace().notificationCenter(),NSWorkspaceWillSleepNotification),
                            "system-wake"=>(NSWorkspace::sharedWorkspace().notificationCenter(),NSWorkspaceDidWakeNotification),
                            "display-sleep"=>(NSWorkspace::sharedWorkspace().notificationCenter(),NSWorkspaceScreensDidSleepNotification),
                            "display-wake"=>(NSWorkspace::sharedWorkspace().notificationCenter(),NSWorkspaceScreensDidWakeNotification),
                            "space-changed"=>(NSWorkspace::sharedWorkspace().notificationCenter(),NSWorkspaceActiveSpaceDidChangeNotification),
                            _=>(NSNotificationCenter::defaultCenter(),NSApplicationDidChangeScreenParametersNotification),
                        };
                        center.postNotificationName_object(name,None);
                    }
                    Ok(())
                },
                "minimize" => main.minimize(),
                "restore" => main.unminimize(),
                "hide" => main.hide(),
                "reload" => island.ok_or("no island")?.eval("location.reload()"),
                "destroy" => island.ok_or("no island")?.destroy(),
                "blank-main" => main.navigate("about:blank".parse().unwrap()),
                "expand" => island.ok_or("no island")?.eval("document.querySelector('.island-state').click()"),
                "escape" => island.ok_or("no island")?.eval("document.querySelector('.quiet-island').dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))"),
                "pause" => island.ok_or("no island")?.eval("document.querySelector('button[aria-label=Pause]').click()"),
                "resume" => island.ok_or("no island")?.eval("document.querySelector('button[aria-label=Resume]').click()"),
                "next" => island.ok_or("no island")?.eval("document.querySelector('button[aria-label=\"Next track\"]').click()"),
                "previous" => island.ok_or("no island")?.eval("document.querySelector('button[aria-label=\"Previous track\"]').click()"),
                "seek" => island.ok_or("no island")?.eval("{let i=document.querySelector('input[type=range]');i.focus();i.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}));i.dispatchEvent(new KeyboardEvent('keyup',{key:'ArrowRight',bubbles:true}));}"),
                "show-main" => island.ok_or("no island")?.eval("document.querySelector('button[aria-label=\"Show Quiet Core\"]').click()"),
                "acl" => island.ok_or("no island")?.eval("Promise.all(['queue_clear','quiet_island_set_mode','plugin:window|create'].map(command=>window.__TAURI_INTERNALS__.invoke(command,{}).then(()=>({command,denied:false}),error=>({command,denied:/not allowed|permission/i.test(String(error)),error:String(error)})))).then(results=>window.__QI_ACL__=results)"),
                _ => return Err("unknown fixture action".into()),
            }.map_err(|e|e.to_string())
        })(); let _=tx.send(result);
    }).map_err(|e|e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || rx.recv().map_err(|e| e.to_string())?)
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
fn qi_fixture_finish(report: Value, app: tauri::AppHandle, state: tauri::State<'_, Fixture>) {
    std::fs::write(
        state.root.join("native-report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    println!("QI_REPORT {}", report);
    if report["passed"] == true && report["detachMain"] == true {
        let handle = app.clone();
        let root = state.root.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<Value, String> {
                let coordinator = handle.state::<Arc<audio::coordinator::PlaybackCoordinator>>();
                let before = coordinator
                    .queue(audio::coordinator::Action::Status)
                    .map_err(|e| e.to_string())?;
                let ui = handle.clone();
                handle
                    .run_on_main_thread(move || {
                        let _ = ui
                            .get_webview_window("main")
                            .unwrap()
                            .navigate("about:blank".parse().unwrap());
                    })
                    .map_err(|e| e.to_string())?;
                std::thread::sleep(Duration::from_millis(800));
                let after = coordinator
                    .queue(audio::coordinator::Action::Status)
                    .map_err(|e| e.to_string())?;
                if after.player.position_ms <= before.player.position_ms {
                    return Err("Position stopped after unloading main webview".into());
                }
                coordinator
                    .queue(audio::coordinator::Action::Pause)
                    .map_err(|e| e.to_string())?;
                // The test page's observation timer may be clamped while WebKit is occluded.
                // Wait for the published state instead of assuming a 700ms timer deadline.
                let started = std::time::Instant::now();
                let page = loop {
                    let page = handle.state::<Fixture>().page.lock().unwrap().clone();
                    if page["state"] == "paused" {
                        break page;
                    }
                    if started.elapsed() > Duration::from_secs(5) {
                        return Err(format!(
                            "Island missed update with main webview unloaded: {page}"
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(100));
                };
                Ok(
                    json!({"passed":true,"checks":["audio advances after main document replaced with about:blank","island receives Pause while main React is absent"],"beforeMs":before.player.position_ms,"afterMs":after.player.position_ms,"observationLatencyMs":started.elapsed().as_millis(),"page":page}),
                )
            })();
            let report = result.unwrap_or_else(|error| json!({"passed":false,"error":error}));
            let _ = std::fs::write(
                root.join("detached-report.json"),
                serde_json::to_vec_pretty(&report).unwrap(),
            );
            println!("QI_DETACHED {}", report);
            handle.exit(if report["passed"] == true { 0 } else { 1 });
        });
    } else if std::env::var_os("QUIET_ISLAND_HOLD").is_none() {
        app.exit(if report["passed"] == true { 0 } else { 1 });
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("New private fixture directory required")?,
    );
    if root.exists() {
        return Err("Fixture directory already exists; refusing overwrite".into());
    }
    std::fs::create_dir_all(&root)?;
    let root = root.canonicalize()?;
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("No audio device")?;
    let config = device.default_output_config()?;
    let rate = config.sample_rate();
    let channels = config.channels();
    let bytes = rate * channels as u32 * 2 * 60;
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
    std::fs::write(root.join("QI-A 静かな時間.wav"), &wav)?;
    std::fs::write(root.join("QI-B 次の曲.wav"), &wav)?;
    let library = Arc::new(library::LibraryService::open(&root)?);
    let coordinator = Arc::new(audio::coordinator::PlaybackCoordinator::new()?);
    let mut context = tauri::generate_context!();
    context.config_mut().build.dev_url = Some("http://localhost:1420".parse()?);
    context.config_mut().app.windows[0].url =
        tauri::WebviewUrl::External("http://localhost:1420".parse()?);
    let settings = root.join("island.json");
    tauri::Builder::default().plugin(tauri_plugin_dialog::init())
        .manage(commands::media::DecodeTestState::default()).manage(coordinator)
        .manage(commands::library::LibraryState(Ok(library)))
        .manage(Fixture{root,page:Mutex::new(Value::Null)})
        .setup(move|app|{
            println!("QI_SETUP");
            app.add_capability(r#"{"identifier":"qi-test-runtime","windows":["main","quiet-island"],"permissions":["qi-fixture"]}"#)?;
            island::setup_at(app.handle(),settings.clone())?;
            let handle=app.handle().clone();std::thread::spawn(move||{std::thread::sleep(Duration::from_secs(180));handle.exit(2);});
            Ok(())
        })
        .on_page_load(|window,event|{
            println!("QI_PAGE {} {:?} {}",window.label(),event.event(),event.url());
            if matches!(event.event(),tauri::webview::PageLoadEvent::Finished)&&event.url().scheme()!="about" {
                let script=if std::env::var_os("QUIET_ISLAND_V04").is_some(){"qi_v04_native_smoke.ts"}else{"qi_native_smoke.ts"};
                let _=window.eval(format!("import('/scripts/{script}').then(m=>m.run()).catch(e=>window.__TAURI_INTERNALS__.invoke('qi_fixture_finish',{{report:{{passed:false,error:String(e),url:location.href}}}}))"));
            }
        })
        .invoke_handler(tauri::generate_handler![
            qi_fixture_observe, qi_fixture_action, qi_fixture_publish, qi_fixture_finish,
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
        .build(context)?.run(|app,event| {
            island::event(app,&event);
            if matches!(event,tauri::RunEvent::Exit) {
                let report=island::desktop_diagnostics(app);
                let _=std::fs::write(app.state::<Fixture>().root.join("cleanup-audit.json"),serde_json::to_vec_pretty(&report).unwrap());
            }
        });
    Ok(())
}
