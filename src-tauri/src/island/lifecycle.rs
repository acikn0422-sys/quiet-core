//! No window handles or playback state: the bounded recovery mailbox and its gate.
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::time::{Duration, Instant};
#[derive(Clone, Copy)]
pub(super) enum SystemEvent {
    Sleep,
    Wake,
    DisplaySleep,
    DisplayWake,
    Displays,
    Space,
    Reconcile,
}
pub(super) const RESET: u8 = 1;
pub(super) const DISPLAYS: u8 = 2;
pub(super) const RECONCILE: u8 = 4;
#[derive(Default)]
pub(super) struct Recovery {
    pub revision: AtomicU64,
    pub queued: AtomicBool,
    pub pending: AtomicU8,
    pub settle_revision: AtomicU64,
    asleep: AtomicBool,
    display_asleep: AtomicBool,
}
impl Recovery {
    pub fn suspended(&self) -> bool {
        self.asleep.load(Ordering::Acquire) || self.display_asleep.load(Ordering::Acquire)
    }
    pub fn signal(&self, event: SystemEvent) {
        let flags = match event {
            SystemEvent::Sleep => {
                if !self.asleep.swap(true, Ordering::AcqRel) {
                    RESET
                } else {
                    0
                }
            }
            SystemEvent::Wake => {
                if self.asleep.swap(false, Ordering::AcqRel) {
                    RESET
                } else {
                    0
                }
            }
            SystemEvent::DisplaySleep => {
                if !self.display_asleep.swap(true, Ordering::AcqRel) {
                    RESET
                } else {
                    0
                }
            }
            SystemEvent::DisplayWake => {
                if self.display_asleep.swap(false, Ordering::AcqRel) {
                    RESET
                } else {
                    0
                }
            }
            SystemEvent::Displays => DISPLAYS,
            SystemEvent::Space => RESET,
            SystemEvent::Reconcile => 0,
        };
        let revision = self.revision.fetch_add(1, Ordering::AcqRel) + 1;
        if matches!(
            event,
            SystemEvent::Wake
                | SystemEvent::DisplayWake
                | SystemEvent::Displays
                | SystemEvent::Space
        ) {
            self.settle_revision.store(revision, Ordering::Release);
        }
        self.pending.fetch_or(flags | RECONCILE, Ordering::AcqRel);
    }
    pub fn current(&self, revision: u64, terminating: bool, exists: bool) -> bool {
        !terminating && exists && revision == self.revision.load(Ordering::Acquire)
    }
}
/// Two finite settlement checks let AppKit finish a display/Space transition.
/// No periodic recovery timer: a newer generation cancels the old deadlines.
#[derive(Default)]
pub(super) struct Settlement {
    seen: u64,
    pending: Option<(u64, Instant, bool)>,
}
impl Settlement {
    pub fn arm(&mut self, revision: u64, now: Instant) {
        if revision != 0 && revision != self.seen {
            self.seen = revision;
            self.pending = Some((revision, now + Duration::from_millis(150), false));
        }
    }
    pub fn due(&mut self, revision: u64, suspended: bool, now: Instant) -> bool {
        let Some((ticket, deadline, last)) = self.pending else {
            return false;
        };
        if ticket != revision || suspended {
            self.pending = None;
            return false;
        }
        if now < deadline {
            return false;
        }
        self.pending = if last {
            None
        } else {
            Some((ticket, now + Duration::from_millis(750), true))
        };
        true
    }
    pub fn wait(&self, now: Instant, feed: Duration) -> Duration {
        self.pending
            .map(|(_, deadline, _)| deadline.saturating_duration_since(now).min(feed))
            .unwrap_or(feed)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settlement_is_finite_coalesced_and_generation_guarded() {
        let now = Instant::now();
        let mut s = Settlement::default();
        s.arm(1, now);
        s.arm(1, now + Duration::from_millis(100));
        assert!(!s.due(1, false, now));
        assert!(s.due(1, false, now + Duration::from_millis(150)));
        assert!(s.due(1, false, now + Duration::from_millis(900)));
        assert!(!s.due(1, false, now + Duration::from_secs(20)));
        s.arm(2, now);
        assert!(!s.due(3, false, now + Duration::from_secs(1)));
        s.arm(4, now);
        assert!(!s.due(4, true, now + Duration::from_secs(1)));
    }
    #[test]
    fn repeated_wake_display_events_are_bounded_and_stale_work_is_rejected() {
        let r = Recovery::default();
        r.signal(SystemEvent::Sleep);
        assert!(r.suspended());
        r.signal(SystemEvent::DisplaySleep);
        r.signal(SystemEvent::Wake);
        assert!(r.suspended());
        r.signal(SystemEvent::DisplayWake);
        assert!(!r.suspended());
        r.pending.store(0, Ordering::Release);
        for _ in 0..100 {
            r.signal(SystemEvent::Wake);
            r.signal(SystemEvent::Displays);
        }
        assert_eq!(r.pending.load(Ordering::Acquire), DISPLAYS | RECONCILE);
        let rev = r.revision.load(Ordering::Acquire);
        assert!(r.current(rev, false, true));
        assert!(!r.current(rev - 1, false, true));
        assert!(!r.current(rev, true, true));
        assert!(!r.current(rev, false, false));
        assert!(!r.queued.swap(true, Ordering::AcqRel));
        assert!(r.queued.swap(true, Ordering::AcqRel));
    }
}
