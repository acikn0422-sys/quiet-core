//! Public AppKit/ColorSync adapter. All window/screen access stays on the main
//! thread; notification callbacks only signal the bounded, handle-free mailbox.
use super::{
    geometry::{Geometry, Monitor},
    lifecycle::SystemEvent,
    DisplaySnapshot,
};
use objc2::{define_class, msg_send, rc::Retained, sel, AllocAnyThread, DefinedClass};
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSFloatingWindowLevel, NSScreen, NSWindow,
    NSWindowCollectionBehavior as Behavior, NSWindowDidDeminiaturizeNotification,
    NSWindowDidMiniaturizeNotification, NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceDidWakeNotification, NSWorkspaceScreensDidSleepNotification,
    NSWorkspaceScreensDidWakeNotification, NSWorkspaceWillSleepNotification,
};
use objc2_core_foundation::{CFRetained, CFUUID};
use objc2_foundation::{
    ns_string, MainThreadMarker, NSNotification, NSNotificationCenter, NSNumber, NSObject,
    NSObjectProtocol, NSPoint, NSRect, NSSize,
};
use std::{cell::RefCell, ptr::NonNull};
use tauri::Manager;

// Declared by the installed SDK in ColorSyncDevice.h (public since macOS 10.4).
#[link(name = "ColorSync", kind = "framework")]
extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(id: u32) -> Option<NonNull<CFUUID>>;
}
fn identity(screen: &NSScreen) -> Option<(String, bool)> {
    let number = screen
        .deviceDescription()
        .objectForKey(ns_string!("NSScreenNumber"))?;
    let id = number.downcast_ref::<NSNumber>()?.unsignedIntValue();
    // SAFETY: public Create-rule API. CFRetained releases the returned UUID once.
    let uuid = unsafe { CGDisplayCreateUUIDFromDisplayID(id).map(|p| CFRetained::from_raw(p)) };
    Some(
        match uuid.and_then(|u| CFUUID::new_string(None, Some(&u))) {
            Some(uuid) => (uuid.to_string(), true),
            None => (format!("session-display:{id}"), false),
        },
    )
}
fn native(window: &tauri::WebviewWindow) -> Result<&NSWindow, String> {
    MainThreadMarker::new().ok_or("Island desktop access requires the main thread")?;
    // SAFETY: live Tauri-owned handle, only borrowed during this UI-thread call.
    Ok(unsafe {
        &*window
            .ns_window()
            .map_err(|e| e.to_string())?
            .cast::<NSWindow>()
    })
}
fn top_left(r: NSRect, top: f64) -> Geometry {
    Geometry {
        x: r.origin.x,
        y: top - r.origin.y - r.size.height,
        width: r.size.width,
        height: r.size.height,
    }
}
pub(super) fn snapshot(app: &tauri::AppHandle) -> Result<DisplaySnapshot, String> {
    let mtm = MainThreadMarker::new().ok_or("Monitor snapshot requires the main thread")?;
    let screens = NSScreen::screens(mtm);
    let first = screens
        .firstObject()
        .ok_or("No display is currently available")?;
    let top = first.frame().origin.y + first.frame().size.height;
    let main = app
        .get_webview_window("main")
        .and_then(|w| native(&w).ok().and_then(|n| n.screen()))
        .and_then(|screen| identity(&screen).map(|i| i.0));
    let mut monitors = Vec::new();
    for screen in &screens {
        let Some((id, reconnect)) = identity(&screen) else {
            continue;
        };
        let safe_top = if screen.respondsToSelector(sel!(safeAreaInsets)) {
            screen.safeAreaInsets().top
        } else {
            0.0
        };
        monitors.push(Monitor {
            id,
            reconnect,
            primary: std::ptr::eq(&*screen, &*first),
            bounds: top_left(screen.frame(), top),
            work: top_left(screen.visibleFrame(), top),
            safe_top,
            units: 1.0,
        });
    }
    // Ambiguous UUIDs (e.g. display adapters) must never restore to a guessed screen.
    let ids = monitors.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
    monitors.retain(|m| ids.iter().filter(|id| **id == m.id).count() == 1);
    Ok(DisplaySnapshot {
        monitors,
        main,
        desktop_top: top,
    })
}
pub(super) fn apply(
    window: &tauri::WebviewWindow,
    next: Geometry,
    top: f64,
) -> Result<bool, String> {
    let n = native(window)?;
    let frame = NSRect::new(
        NSPoint::new(next.x, top - next.y - next.height),
        NSSize::new(next.width, next.height),
    );
    if n.frame() == frame {
        return Ok(false);
    }
    n.setFrame_display(frame, true); // One atomic point-space update, never animated.
    Ok(true)
}
pub(super) fn policy(window: &tauri::WebviewWindow) -> Result<(), String> {
    let n = native(window)?;
    let behavior = Behavior::CanJoinAllSpaces | Behavior::IgnoresCycle | Behavior::FullScreenNone;
    if n.collectionBehavior() != behavior {
        n.setCollectionBehavior(behavior);
    }
    if n.level() != NSFloatingWindowLevel {
        n.setLevel(NSFloatingWindowLevel);
    }
    if n.hidesOnDeactivate() {
        n.setHidesOnDeactivate(false);
    }
    Ok(())
}
pub(super) fn show(window: &tauri::WebviewWindow) -> Result<(), String> {
    native(window)?.orderFrontRegardless(); // Neither makeKey nor application activation.
    Ok(())
}

struct ObserverIvars {
    app: tauri::AppHandle,
}
define_class!(
    // SAFETY: NSObject has no subclass requirements. Ivars are Send + Sync;
    // callbacks may run on the posting thread and never touch AppKit windows.
    #[unsafe(super=NSObject)]
    #[name="QuietIslandLifecycleObserver"]
    #[ivars=ObserverIvars]
    struct Observer;
    unsafe impl NSObjectProtocol for Observer {}
    impl Observer {
        #[unsafe(method(systemSleep:))] fn sleep(&self,_n:&NSNotification) {super::schedule(&self.ivars().app,SystemEvent::Sleep);}
        #[unsafe(method(systemWake:))] fn wake(&self,_n:&NSNotification) {super::schedule(&self.ivars().app,SystemEvent::Wake);}
        #[unsafe(method(displaySleep:))] fn display_sleep(&self,_n:&NSNotification) {super::schedule(&self.ivars().app,SystemEvent::DisplaySleep);}
        #[unsafe(method(displayWake:))] fn display_wake(&self,_n:&NSNotification) {super::schedule(&self.ivars().app,SystemEvent::DisplayWake);}
        #[unsafe(method(displaysChanged:))] fn displays(&self,_n:&NSNotification) {super::schedule(&self.ivars().app,SystemEvent::Displays);}
        #[unsafe(method(spaceChanged:))] fn space(&self,_n:&NSNotification) {super::schedule(&self.ivars().app,SystemEvent::Space);}
        #[unsafe(method(mainChanged:))] fn main(&self,_n:&NSNotification) {super::schedule(&self.ivars().app,SystemEvent::Reconcile);}
    }
);
struct Observers {
    target: Retained<Observer>,
    application: Retained<NSNotificationCenter>,
    workspace: Retained<NSNotificationCenter>,
}
impl Drop for Observers {
    fn drop(&mut self) {
        // SAFETY: remove from BOTH owning centers before releasing the selector target.
        unsafe {
            self.application.removeObserver(&self.target);
            self.workspace.removeObserver(&self.target);
        }
    }
}
thread_local! { static OBSERVERS:RefCell<Option<Observers>>=const {RefCell::new(None)}; }
pub(super) fn install(app: &tauri::AppHandle) -> Result<(), String> {
    MainThreadMarker::new().ok_or("Observer ownership requires the main thread")?;
    if OBSERVERS.with(|s| s.borrow().is_some()) {
        return Ok(());
    }
    let target = Observer::alloc().set_ivars(ObserverIvars { app: app.clone() });
    // SAFETY: standard NSObject initialization; selectors have notification signatures.
    let target: Retained<Observer> = unsafe { msg_send![super(target), init] };
    let application = NSNotificationCenter::defaultCenter();
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: exported notification names are from the linked AppKit SDK. Target is
    // retained in OBSERVERS, and removed before release. No raw window is captured.
    unsafe {
        for (name, selector) in [
            (NSWorkspaceWillSleepNotification, sel!(systemSleep:)),
            (NSWorkspaceDidWakeNotification, sel!(systemWake:)),
            (NSWorkspaceScreensDidSleepNotification, sel!(displaySleep:)),
            (NSWorkspaceScreensDidWakeNotification, sel!(displayWake:)),
            (
                NSWorkspaceActiveSpaceDidChangeNotification,
                sel!(spaceChanged:),
            ),
        ] {
            workspace.addObserver_selector_name_object(&target, selector, Some(name), None);
        }
        for (name, selector) in [
            (
                NSApplicationDidChangeScreenParametersNotification,
                sel!(displaysChanged:),
            ),
            (NSWindowDidMiniaturizeNotification, sel!(mainChanged:)),
            (NSWindowDidDeminiaturizeNotification, sel!(mainChanged:)),
        ] {
            application.addObserver_selector_name_object(&target, selector, Some(name), None);
        }
    }
    OBSERVERS.with(|s| {
        *s.borrow_mut() = Some(Observers {
            target,
            application,
            workspace,
        })
    });
    Ok(())
}
pub(super) fn remove() {
    debug_assert!(MainThreadMarker::new().is_some());
    drop(OBSERVERS.with(|s| s.borrow_mut().take()));
}

#[cfg(debug_assertions)]
pub(super) fn observer_targets() -> usize {
    debug_assert!(MainThreadMarker::new().is_some());
    OBSERVERS.with(|s| usize::from(s.borrow().is_some()))
}
