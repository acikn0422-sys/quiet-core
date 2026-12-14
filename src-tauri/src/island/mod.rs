//! Independent window lifecycle; every window mutation runs on the Tauri UI thread.
mod feed;
mod geometry;
mod lifecycle;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod macos_desktop;
use crate::audio::coordinator::PlaybackCoordinator;
use feed::{Feed, Snapshot};
use geometry::{place, DragAnchor, Geometry, Monitor, MonitorSelection};
use lifecycle::{Recovery, Settlement, SystemEvent};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
#[cfg(not(target_os = "macos"))]
use tauri::{PhysicalPosition, PhysicalSize};

pub const LABEL: &str = "quiet-island";
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    #[default]
    Always,
    MinimizedOnly,
    Off,
}
impl Mode {
    fn visible(self, minimized: bool) -> bool {
        self == Self::Always || (self == Self::MinimizedOnly && minimized)
    }
}
#[derive(Serialize, Deserialize)]
struct Preferences {
    version: u8,
    mode: Mode,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    mode: Mode,
    error: Option<String>,
}
struct WindowState {
    mode: Mode,
    error: Option<String>,
    ready: bool,
    expanded: bool,
    epoch: u64,
    request: u64,
    geometry: Option<Geometry>,
    target: MonitorSelection,
    anchor: Option<DragAnchor>,
    monitors: Vec<Monitor>,
    desired_visible: bool,
}
pub struct Island {
    window: Mutex<WindowState>,
    path: PathBuf,
    feed: Feed,
    stop: AtomicBool,
    recovery: Recovery,
    wake: Mutex<Option<std::sync::mpsc::SyncSender<()>>>,
}
impl Island {
    fn new(path: PathBuf) -> Self {
        let loaded = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                serde_json::from_slice::<Preferences>(&bytes)
                    .map_err(|e| e.to_string())
                    .and_then(|p| {
                        if p.version == 1 {
                            Ok(p.mode)
                        } else {
                            Err("Unsupported Quiet Island settings version".into())
                        }
                    })
            });
        let (mode, error) = match loaded {
            Ok(mode) => (mode, None),
            Err(_) if !path.exists() => (Mode::Always, None),
            Err(e) => (
                Mode::Always,
                Some(format!("Quiet Island settings could not be read: {e}")),
            ),
        };
        Self {
            window: Mutex::new(WindowState {
                mode,
                error,
                ready: false,
                expanded: false,
                epoch: 0,
                request: 0,
                geometry: None,
                target: MonitorSelection::default(),
                anchor: None,
                monitors: Vec::new(),
                desired_visible: false,
            }),
            path,
            feed: Feed::default(),
            stop: AtomicBool::new(false),
            recovery: Recovery::default(),
            wake: Mutex::new(None),
        }
    }
    fn save(&self, mode: Mode) -> Result<(), String> {
        let parent = self.path.parent().ok_or("Settings directory unavailable")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let bytes =
            serde_json::to_vec(&Preferences { version: 1, mode }).map_err(|e| e.to_string())?;
        let temp = self.path.with_extension("json.tmp");
        std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(temp, &self.path).map_err(|e| e.to_string())
    }
}
struct DisplaySnapshot {
    monitors: Vec<Monitor>,
    main: Option<String>,
    #[cfg(target_os = "macos")]
    desktop_top: f64,
}
#[cfg(target_os = "macos")]
fn display_snapshot(app: &tauri::AppHandle) -> Result<DisplaySnapshot, String> {
    macos_desktop::snapshot(app)
}
#[cfg(not(target_os = "macos"))]
fn display_snapshot(app: &tauri::AppHandle) -> Result<DisplaySnapshot, String> {
    // Tauri does not expose a stable hardware ID. Only retain unique session
    // descriptions and never promise reconnect restoration on these platforms.
    let available = app.available_monitors().map_err(|e| e.to_string())?;
    let key = |m: &tauri::Monitor| format!("{:?}:{:?}:{:?}", m.name(), m.position(), m.size());
    let main = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .map(|m| key(&m));
    let primary = app.primary_monitor().ok().flatten().map(|m| key(&m));
    let monitors = available
        .iter()
        .map(|m| {
            let work = m.work_area();
            let id = key(m);
            Monitor {
                primary: primary.as_ref() == Some(&id),
                id,
                reconnect: false,
                bounds: Geometry {
                    x: m.position().x as f64,
                    y: m.position().y as f64,
                    width: m.size().width as f64,
                    height: m.size().height as f64,
                },
                work: Geometry {
                    x: work.position.x as f64,
                    y: work.position.y as f64,
                    width: work.size.width as f64,
                    height: work.size.height as f64,
                },
                safe_top: 0.0,
                units: m.scale_factor(),
            }
        })
        .collect();
    Ok(DisplaySnapshot { monitors, main })
}
fn reset_interaction(app: &tauri::AppHandle, state: &mut WindowState) {
    state.epoch += 1;
    state.request = 0;
    state.expanded = false;
    #[cfg(target_os = "macos")]
    macos::visible(false);
    if state.ready {
        let _ = app.emit_to(
            LABEL,
            "quiet-island://lifecycle",
            Ready {
                epoch: state.epoch,
                native_hover: cfg!(target_os = "macos"),
                inside: false,
            },
        );
    }
}
fn apply_snapshot(
    app: &tauri::AppHandle,
    state: &mut WindowState,
    snapshot: DisplaySnapshot,
    revision: u64,
) -> Result<(), String> {
    let island = app.state::<Arc<Island>>();
    let Some(window) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    if !island
        .recovery
        .current(revision, island.stop.load(Ordering::Acquire), true)
    {
        return Ok(());
    }
    let selected = state
        .target
        .resolve(&snapshot.monitors, snapshot.main.as_deref())
        .ok_or("No valid target display available")?;
    let mut next = place(selected, state.expanded).ok_or("Invalid display geometry")?;
    if let Some(anchor) = &state.anchor {
        anchor.apply(selected, &mut next);
    }
    #[cfg(target_os = "macos")]
    let changed = macos_desktop::apply(&window, next, snapshot.desktop_top)?;
    #[cfg(not(target_os = "macos"))]
    let changed = {
        let size = PhysicalSize::new(next.width.round() as u32, next.height.round() as u32);
        let position = PhysicalPosition::new(next.x.round() as i32, next.y.round() as i32);
        let resize = window.inner_size().ok() != Some(size);
        let move_window = window.outer_position().ok() != Some(position);
        if resize {
            window.set_size(size).map_err(|e| e.to_string())?;
        }
        if move_window {
            window.set_position(position).map_err(|e| e.to_string())?;
        }
        resize || move_window
    };
    state.geometry = Some(next);
    state.monitors = snapshot.monitors;
    #[cfg(target_os = "macos")]
    if changed {
        macos::refresh();
    }
    #[cfg(not(target_os = "macos"))]
    let _ = changed;
    Ok(())
}
fn apply_geometry(app: &tauri::AppHandle, state: &mut WindowState) -> Result<(), String> {
    let island = app.state::<Arc<Island>>();
    if island.stop.load(Ordering::Acquire) || island.recovery.suspended() {
        return Ok(());
    }
    let revision = island.recovery.revision.load(Ordering::Acquire);
    apply_snapshot(app, state, display_snapshot(app)?, revision)
}
fn reconcile_inner(
    app: &tauri::AppHandle,
    state: &mut WindowState,
    flags: u8,
    revision: u64,
) -> Result<(), String> {
    let island = app.state::<Arc<Island>>();
    if flags & lifecycle::RESET != 0 {
        reset_interaction(app, state);
    }
    if island.recovery.suspended() {
        return Ok(());
    }
    let minimized = app
        .get_webview_window("main")
        .and_then(|w| w.is_minimized().ok())
        .unwrap_or(false);
    let visible = state.mode.visible(minimized);
    if state.desired_visible != visible {
        state.desired_visible = visible;
        if !visible {
            reset_interaction(app, state);
        }
    }
    if !visible {
        if let Some(window) = app.get_webview_window(LABEL) {
            if window.is_visible().unwrap_or(false) {
                #[cfg(target_os = "macos")]
                macos::visible(false);
                window.hide().map_err(|e| e.to_string())?;
            }
        }
        return Ok(());
    }
    if app.get_webview_window(LABEL).is_none() {
        state.ready = false;
        state.expanded = false;
        state.geometry = None;
        WebviewWindowBuilder::new(
            app,
            LABEL,
            WebviewUrl::App("index.html?quiet-island".into()),
        )
        .title("Quiet Island")
        .inner_size(292.0, 44.0)
        .decorations(false)
        .transparent(true)
        // A visible floating player must keep rendering when another app is active.
        // Public WebKit policy supported on macOS 14+; older systems use the CSS fallback.
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .shadow(false)
        .focused(false)
        .focusable(!cfg!(target_os = "macos"))
        .accept_first_mouse(true)
        .visible(false)
        .disable_drag_drop_handler()
        .build()
        .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    if let Some(window) = app.get_webview_window(LABEL) {
        macos::install(&window)?;
    }
    let snapshot = display_snapshot(app)?;
    if flags & lifecycle::DISPLAYS != 0 && state.monitors != snapshot.monitors && state.expanded {
        reset_interaction(app, state);
    }
    apply_snapshot(app, state, snapshot, revision)?;
    if !island.recovery.current(
        revision,
        island.stop.load(Ordering::Acquire),
        app.get_webview_window(LABEL).is_some(),
    ) {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if let Some(window) = app.get_webview_window(LABEL) {
        macos_desktop::policy(&window)?;
    }
    if state.ready {
        let window = app
            .get_webview_window(LABEL)
            .ok_or("Quiet Island window unavailable")?;
        if !window.is_visible().unwrap_or(false) {
            #[cfg(target_os = "macos")]
            macos_desktop::show(&window)?;
            #[cfg(not(target_os = "macos"))]
            {
                window.set_focusable(false).map_err(|e| e.to_string())?;
                let shown = window.show();
                let restored = window.set_focusable(true);
                shown.map_err(|e| e.to_string())?;
                restored.map_err(|e| e.to_string())?;
            }
        }
        #[cfg(target_os = "macos")]
        macos::visible(true);
    }
    Ok(())
}
pub fn reconcile(app: &tauri::AppHandle) {
    reconcile_flags(app, 0);
}
fn reconcile_flags(app: &tauri::AppHandle, flags: u8) {
    let island = app.state::<Arc<Island>>();
    if island.stop.load(Ordering::Acquire) {
        return;
    }
    if let Ok(mut state) = island.window.lock() {
        let revision = island.recovery.revision.load(Ordering::Acquire);
        if let Err(e) = reconcile_inner(app, &mut state, flags, revision) {
            state.error = Some(e);
        }
    };
}
pub fn setup(app: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    setup_at(app, app.path().app_data_dir()?.join("quiet-island.v1.json"))
}
// The integration fixture supplies a private settings path; production always uses app data.
pub(crate) fn setup_at(
    app: &tauri::AppHandle,
    path: PathBuf,
) -> Result<(), Box<dyn std::error::Error>> {
    if app.try_state::<Arc<Island>>().is_some() {
        return Ok(());
    }
    let state = Arc::new(Island::new(path));
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    *state
        .wake
        .lock()
        .map_err(|_| "Island mailbox unavailable")? = Some(send);
    if !app.manage(state.clone()) {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if let Err(error) = macos_desktop::install(app) {
        state
            .window
            .lock()
            .map_err(|_| "Island state unavailable")?
            .error = Some(error);
    }
    reconcile(app);
    let app = app.clone();
    std::thread::Builder::new()
        .name("quiet-island-presentation".into())
        .spawn(move || {
            let mut next_feed = Instant::now();
            let mut settlement = Settlement::default();
            while !state.stop.load(Ordering::Acquire) {
                settlement.arm(
                    state.recovery.settle_revision.load(Ordering::Acquire),
                    Instant::now(),
                );
                if settlement.due(
                    state.recovery.revision.load(Ordering::Acquire),
                    state.recovery.suspended(),
                    Instant::now(),
                ) {
                    state
                        .recovery
                        .pending
                        .fetch_or(lifecycle::RECONCILE, Ordering::AcqRel);
                }
                dispatch_recovery(&app, &state);
                if !state.recovery.suspended() && Instant::now() >= next_feed {
                    next_feed = Instant::now() + Duration::from_millis(250);
                    // Preserve the v0.3 feed and cadence; system events never control audio.
                    if app
                        .get_webview_window(LABEL)
                        .is_some_and(|w| w.is_visible().unwrap_or(false))
                    {
                        let coordinator = app.state::<Arc<PlaybackCoordinator>>();
                        let library = app.state::<crate::commands::library::LibraryState>();
                        match state
                            .feed
                            .read(&coordinator, library.0.as_ref().ok().map(AsRef::as_ref))
                        {
                            Ok(snapshot) => {
                                let _ = app.emit_to(LABEL, "quiet-island://snapshot", snapshot);
                            }
                            Err(e) => {
                                let _ = app.emit_to(LABEL, "quiet-island://error", e);
                            }
                        }
                    }
                }
                if state.recovery.suspended() {
                    let _ = receive.recv();
                } else {
                    let _ = receive.recv_timeout(settlement.wait(
                        Instant::now(),
                        next_feed.saturating_duration_since(Instant::now()),
                    ));
                }
            }
        })?;
    Ok(())
}
// Callbacks never lock WindowState or access a native handle. The existing worker
// forwards at most one UI closure, avoiding reentrant AppKit notification deadlocks.
fn schedule(app: &tauri::AppHandle, event: SystemEvent) {
    let Some(s) = app.try_state::<Arc<Island>>() else {
        return;
    };
    if s.stop.load(Ordering::Acquire) {
        return;
    }
    s.recovery.signal(event);
    if let Ok(wake) = s.wake.lock() {
        if let Some(wake) = wake.as_ref() {
            let _ = wake.try_send(());
        }
    };
}
fn dispatch_recovery(app: &tauri::AppHandle, state: &Arc<Island>) {
    if state.recovery.pending.load(Ordering::Acquire) == 0
        || state.recovery.queued.swap(true, Ordering::AcqRel)
    {
        return;
    }
    let ui = app.clone();
    let s = state.clone();
    if app
        .run_on_main_thread(move || {
            let flags = s.recovery.pending.swap(0, Ordering::AcqRel);
            reconcile_flags(&ui, flags);
            s.recovery.queued.store(false, Ordering::Release);
            if s.recovery.pending.load(Ordering::Acquire) != 0 {
                if let Ok(wake) = s.wake.lock() {
                    if let Some(wake) = wake.as_ref() {
                        let _ = wake.try_send(());
                    }
                }
            }
        })
        .is_err()
    {
        state.recovery.pending.store(0, Ordering::Release);
        state.recovery.queued.store(false, Ordering::Release);
        if let Ok(mut w) = state.window.lock() {
            w.error = Some("Island UI dispatch unavailable".into());
        }
    }
}
fn shutdown(app: &tauri::AppHandle) {
    let s = app.state::<Arc<Island>>();
    s.stop.store(true, Ordering::Release);
    s.recovery.revision.fetch_add(1, Ordering::AcqRel);
    if let Ok(wake) = s.wake.lock() {
        if let Some(wake) = wake.as_ref() {
            let _ = wake.try_send(());
        }
    }
    #[cfg(target_os = "macos")]
    {
        macos_desktop::remove();
        macos::remove();
    }
}

pub fn event(app: &tauri::AppHandle, event: &tauri::RunEvent) {
    match event {
        tauri::RunEvent::Exit => shutdown(app),
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } if label == "main" => {
            shutdown(app);
            app.exit(0); // Preserve the existing main-close = quit contract.
        }
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } if label == LABEL => {
            #[cfg(target_os = "macos")]
            macos::remove();
            let s = app.state::<Arc<Island>>();
            if let Ok(mut w) = s.window.lock() {
                w.ready = false;
                w.epoch += 1;
                w.request = 0;
                w.geometry = None;
            }
            schedule(app, SystemEvent::Reconcile);
        }
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::CloseRequested { api, .. },
            ..
        } if label == LABEL => {
            // No titlebar close button; Cmd-W has an explicit, persistent Off meaning.
            api.prevent_close();
            let state = app.state::<Arc<Island>>();
            match state.save(Mode::Off) {
                Ok(()) => {
                    if let Ok(mut window) = state.window.lock() {
                        window.mode = Mode::Off;
                    }
                    reconcile(app);
                }
                Err(e) => {
                    if let Ok(mut window) = state.window.lock() {
                        window.error = Some(e);
                    }
                }
            }
        }
        tauri::RunEvent::WindowEvent {
            label,
            event:
                tauri::WindowEvent::Resized(_)
                | tauri::WindowEvent::Moved(_)
                | tauri::WindowEvent::Focused(_)
                | tauri::WindowEvent::ScaleFactorChanged { .. },
            ..
        } if label == "main" => schedule(app, SystemEvent::Reconcile),
        tauri::RunEvent::Resumed => schedule(app, SystemEvent::Wake),
        _ => (),
    }
}
async fn on_ui<T: Send + 'static>(
    app: tauri::AppHandle,
    f: impl FnOnce(&tauri::AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        let ui = app.clone();
        app.run_on_main_thread(move || {
            let _ = send.send(f(&ui));
        })
        .map_err(|e| e.to_string())?;
        receive.recv().map_err(|e| e.to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn quiet_island_settings(app: tauri::AppHandle) -> Result<Settings, String> {
    on_ui(app, |app| {
        let s = app.state::<Arc<Island>>();
        let w = s.window.lock().map_err(|e| e.to_string())?;
        Ok(Settings {
            mode: w.mode,
            error: w.error.clone(),
        })
    })
    .await
}
#[tauri::command]
pub async fn quiet_island_set_mode(app: tauri::AppHandle, mode: Mode) -> Result<Settings, String> {
    on_ui(app, move |app| {
        let s = app.state::<Arc<Island>>();
        s.save(mode)?;
        {
            let mut w = s.window.lock().map_err(|e| e.to_string())?;
            w.mode = mode;
            w.error = None;
        }
        reconcile(app);
        let w = s.window.lock().map_err(|e| e.to_string())?;
        Ok(Settings {
            mode: w.mode,
            error: w.error.clone(),
        })
    })
    .await
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ready {
    epoch: u64,
    native_hover: bool,
    inside: bool,
}
#[tauri::command]
pub async fn quiet_island_ready(app: tauri::AppHandle) -> Result<Ready, String> {
    on_ui(app, |app| {
        let s = app.state::<Arc<Island>>();
        let epoch = {
            let mut w = s.window.lock().map_err(|e| e.to_string())?;
            w.epoch += 1;
            w.request = 0;
            w.expanded = false;
            w.ready = true;
            w.epoch
        };
        reconcile(app);
        #[cfg(target_os = "macos")]
        let inside = {
            let window = app
                .get_webview_window(LABEL)
                .ok_or("Quiet Island unavailable")?;
            macos::install(&window)?;
            macos::refresh()
        };
        #[cfg(not(target_os = "macos"))]
        let inside = false;
        Ok(Ready {
            epoch,
            native_hover: cfg!(target_os = "macos"),
            inside,
        })
    })
    .await
}
#[tauri::command]
pub async fn quiet_island_move(
    app: tauri::AppHandle,
    epoch: u64,
    x: f64,
    y: f64,
) -> Result<(), String> {
    on_ui(app, move |app| {
        let s = app.state::<Arc<Island>>();
        let mut w = s.window.lock().map_err(|e| e.to_string())?;
        if !x.is_finite()
            || !y.is_finite()
            || w.epoch != epoch
            || !w.ready
            || !w.desired_visible
            || s.recovery.suspended()
            || s.stop.load(Ordering::Acquire)
        {
            return Ok(());
        }
        let snapshot = display_snapshot(app)?;
        let screen = snapshot
            .monitors
            .iter()
            .find(|m| {
                let b = m.bounds;
                x >= b.x && x < b.x + b.width && y >= b.y && y < b.y + b.height
            })
            .or_else(|| {
                snapshot
                    .monitors
                    .iter()
                    .find(|m| Some(&m.id) == w.target.current.as_ref())
            })
            .ok_or("Island display unavailable")?;
        let work = screen
            .work
            .intersect(screen.bounds)
            .ok_or("Invalid work area")?;
        w.anchor = Some(DragAnchor {
            display: screen.id.clone(),
            center: x - work.x,
            top: y - work.y,
        });
        w.target.current = Some(screen.id.clone());
        w.target.preferred = screen.reconnect.then(|| screen.id.clone());
        apply_snapshot(
            app,
            &mut w,
            snapshot,
            s.recovery.revision.load(Ordering::Acquire),
        )
    })
    .await
}
#[tauri::command]
pub async fn quiet_island_geometry(
    app: tauri::AppHandle,
    epoch: u64,
    request: u64,
    expanded: bool,
) -> Result<(), String> {
    on_ui(app, move |app| {
        let s = app.state::<Arc<Island>>();
        let mut w = s.window.lock().map_err(|e| e.to_string())?;
        if s.stop.load(Ordering::Acquire)
            || s.recovery.suspended()
            || !w.desired_visible
            || w.epoch != epoch
            || request <= w.request
        {
            return Err("Superseded window request".into());
        }
        w.request = request;
        w.expanded = expanded;
        apply_geometry(app, &mut w)
    })
    .await
}
#[tauri::command]
pub async fn quiet_island_pointer_inside(app: tauri::AppHandle) -> Result<bool, String> {
    on_ui(app, |app| {
        let window = app
            .get_webview_window(LABEL)
            .ok_or("Quiet Island unavailable")?;
        #[cfg(target_os = "macos")]
        {
            let _ = window;
            Ok(macos::refresh())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let p = window.cursor_position().map_err(|e| e.to_string())?;
            let origin = window.outer_position().map_err(|e| e.to_string())?;
            let size = window.inner_size().map_err(|e| e.to_string())?;
            Ok(p.x >= origin.x as f64
                && p.y >= origin.y as f64
                && p.x < origin.x as f64 + size.width as f64
                && p.y < origin.y as f64 + size.height as f64)
        }
    })
    .await
}
#[tauri::command]
pub async fn quiet_island_show_main(app: tauri::AppHandle) -> Result<(), String> {
    on_ui(app, |app| {
        let main = app
            .get_webview_window("main")
            .ok_or("Main window unavailable")?;
        main.unminimize().map_err(|e| e.to_string())?;
        main.show().map_err(|e| e.to_string())?;
        main.set_focus().map_err(|e| e.to_string())?;
        reconcile(app);
        Ok(())
    })
    .await
}
#[tauri::command]
pub async fn quiet_island_snapshot(
    state: tauri::State<'_, Arc<Island>>,
    coordinator: tauri::State<'_, Arc<PlaybackCoordinator>>,
    library: tauri::State<'_, crate::commands::library::LibraryState>,
) -> Result<Snapshot, String> {
    let state = state.inner().clone();
    let coordinator = coordinator.inner().clone();
    let library = library.0.clone().ok();
    tauri::async_runtime::spawn_blocking(move || state.feed.read(&coordinator, library.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modes_do_not_depend_on_main_focus() {
        assert!(Mode::Always.visible(false));
        assert!(Mode::Always.visible(true));
        assert!(!Mode::MinimizedOnly.visible(false));
        assert!(Mode::MinimizedOnly.visible(true));
        assert!(!Mode::Off.visible(true));
        assert!(!Mode::Off.visible(false));
    }
    #[test]
    fn persisted_mode_reloads_and_corrupt_settings_are_preserved() {
        let root = std::env::temp_dir().join(format!(
            "qi-settings-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = root.join("island.json");
        let first = Island::new(path.clone());
        assert_eq!(first.window.lock().unwrap().mode, Mode::Always);
        first.save(Mode::Off).unwrap();
        assert_eq!(
            Island::new(path.clone()).window.lock().unwrap().mode,
            Mode::Off
        );
        first.save(Mode::MinimizedOnly).unwrap();
        assert_eq!(
            Island::new(path.clone()).window.lock().unwrap().mode,
            Mode::MinimizedOnly
        );
        std::fs::write(&path, b"broken").unwrap();
        let broken = Island::new(path.clone());
        assert_eq!(broken.window.lock().unwrap().mode, Mode::Always);
        assert!(broken.window.lock().unwrap().error.is_some());
        assert_eq!(std::fs::read(&path).unwrap(), b"broken");
        std::fs::remove_dir_all(root).unwrap(); // Owned test directory only.
    }
    #[test]
    fn preferences_round_trip_and_reject_invalid_modes() {
        for mode in [Mode::Always, Mode::MinimizedOnly, Mode::Off] {
            let text = serde_json::to_string(&Preferences { version: 1, mode }).unwrap();
            assert_eq!(
                serde_json::from_str::<Preferences>(&text).unwrap().mode,
                mode
            );
        }
        assert!(serde_json::from_str::<Preferences>(r#"{"version":1,"mode":"unknown"}"#).is_err());
    }
}

// Read-only diagnostics for the existing opt-in native fixture; no production IPC.
#[cfg(debug_assertions)]
#[allow(dead_code)]
pub(crate) fn desktop_diagnostics(app: &tauri::AppHandle) -> serde_json::Value {
    let s = app.state::<Arc<Island>>();
    let Ok(w) = s.window.lock() else {
        return serde_json::Value::Null;
    };
    #[cfg(target_os = "macos")]
    let resources = (macos_desktop::observer_targets(), macos::tracking_targets());
    #[cfg(not(target_os = "macos"))]
    let resources = (0, 0);
    serde_json::json!({"observerTargets":resources.0,"trackingTargets":resources.1,"epoch":w.epoch,"recoveryRevision":s.recovery.revision.load(Ordering::Acquire),
        "targetMonitorId":w.target.current,"preferredMonitorId":w.target.preferred,
        "desiredVisible":w.desired_visible,"expanded":w.expanded,"suspended":s.recovery.suspended(),
        "geometry":w.geometry,"error":w.error,"stopped":s.stop.load(Ordering::Acquire)})
}
