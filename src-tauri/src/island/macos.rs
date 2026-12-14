//! Local AppKit tracking, independent of WKWebView's key-window tracking policy.
//! Never activates an application, changes focus, or installs a global event monitor.
use objc2::{
    define_class, msg_send,
    rc::{Retained, Weak},
    AllocAnyThread, DefinedClass, MainThreadOnly,
};
use objc2_app_kit::{NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol};
use std::cell::{Cell, RefCell};
use tauri::{Emitter, Manager};

struct HoverIvars {
    app: tauri::AppHandle,
    view: Weak<NSView>,
    enabled: Cell<bool>,
    inside: Cell<Option<bool>>,
}

define_class!(
    // SAFETY: NSObject has no subclass requirements. Instances remain on the UI thread.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[name = "QuietIslandHoverTarget"]
    #[ivars = HoverIvars]
    struct HoverTarget;
    unsafe impl NSObjectProtocol for HoverTarget {}
    impl HoverTarget {
        #[unsafe(method(mouseEntered:))]
        fn entered(&self, _event: &NSEvent) { self.refresh(); }
        #[unsafe(method(mouseExited:))]
        fn exited(&self, _event: &NSEvent) { self.refresh(); }
    }
);

impl HoverTarget {
    fn contains_pointer(&self) -> bool {
        if !self.ivars().enabled.get() {
            return false;
        }
        let Some(view) = self.ivars().view.load() else {
            return false;
        };
        let Some(window) = view.window() else {
            return false;
        };
        if !window.isVisible() || !window.isOnActiveSpace() || view.isHiddenOrHasHiddenAncestor() {
            return false;
        }
        // Both values are AppKit view points. No screen-origin flip or Retina conversion.
        let p = view.convertPoint_fromView(window.mouseLocationOutsideOfEventStream(), None);
        let r = view.visibleRect();
        p.x >= r.origin.x
            && p.y >= r.origin.y
            && p.x < r.origin.x + r.size.width
            && p.y < r.origin.y + r.size.height
    }
    fn refresh(&self) -> bool {
        let inside = self.contains_pointer();
        if self.ivars().inside.replace(Some(inside)) != Some(inside) {
            let _ = self
                .ivars()
                .app
                .emit_to(super::LABEL, "quiet-island://hover", inside);
        }
        inside
    }
}

struct Tracking {
    view: Retained<NSView>,
    area: Retained<NSTrackingArea>,
    target: Retained<HoverTarget>,
}
impl Drop for Tracking {
    fn drop(&mut self) {
        self.target.ivars().enabled.set(false);
        // NSTrackingArea does not retain its owner. Remove it before dropping the owner.
        self.view.removeTrackingArea(&self.area);
    }
}
thread_local! { static TRACKING: RefCell<Option<Tracking>> = const { RefCell::new(None) }; }

pub(super) fn install(window: &tauri::WebviewWindow) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("Island tracking must run on the UI thread")?;
    // SAFETY: Tauri owns this NSWindow. Access occurs only on the UI thread, while it is live.
    let ns_window = unsafe {
        &*window
            .ns_window()
            .map_err(|e| e.to_string())?
            .cast::<NSWindow>()
    };
    let view = ns_window
        .contentView()
        .ok_or("Island content view unavailable")?;
    if TRACKING.with(|s| {
        s.borrow()
            .as_ref()
            .is_some_and(|t| std::ptr::eq(&*t.view, &*view))
    }) {
        return Ok(());
    }
    remove();
    let target = mtm.alloc::<HoverTarget>().set_ivars(HoverIvars {
        app: window.app_handle().clone(),
        view: Weak::from(&*view),
        enabled: Cell::new(true),
        inside: Cell::new(None),
    });
    // SAFETY: Standard NSObject initialization of the allocated subclass.
    let target: Retained<HoverTarget> = unsafe { msg_send![super(target), init] };
    let options = NSTrackingAreaOptions::MouseEnteredAndExited
        | NSTrackingAreaOptions::ActiveAlways
        | NSTrackingAreaOptions::InVisibleRect
        | NSTrackingAreaOptions::EnabledDuringMouseDrag;
    // SAFETY: Owner implements both tracking selectors and outlives the area.
    let area = unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            view.bounds(),
            options,
            Some(&target),
            None,
        )
    };
    view.addTrackingArea(&area);
    TRACKING.with(|s| *s.borrow_mut() = Some(Tracking { view, area, target }));
    Ok(())
}

/// Only called on actual geometry/show/ready changes, never on a polling timer.
pub(super) fn refresh() -> bool {
    TRACKING.with(|s| s.borrow().as_ref().is_some_and(|t| t.target.refresh()))
}
pub(super) fn visible(visible: bool) {
    TRACKING.with(|s| {
        if let Some(t) = s.borrow().as_ref() {
            t.target.ivars().enabled.set(visible);
            t.target.refresh();
        }
    });
}
pub(super) fn remove() {
    debug_assert!(MainThreadMarker::new().is_some());
    let old = TRACKING.with(|s| s.borrow_mut().take());
    drop(old);
}

#[cfg(debug_assertions)]
pub(super) fn tracking_targets() -> usize {
    debug_assert!(MainThreadMarker::new().is_some());
    TRACKING.with(|s| usize::from(s.borrow().is_some()))
}
