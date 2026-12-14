use serde::Serialize;

/// A top-left rectangle in one coordinate system. macOS uses AppKit points after
/// flipping Y around the menu-bar screen; other platforms use physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Geometry {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
impl Geometry {
    pub fn valid(self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|n| n.is_finite())
            && self.width > 0.0
            && self.height > 0.0
    }
    pub fn intersect(self, other: Self) -> Option<Self> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let result = Self {
            x,
            y,
            width: (self.x + self.width).min(other.x + other.width) - x,
            height: (self.y + self.height).min(other.y + other.height) - y,
        };
        result.valid().then_some(result)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub id: String,
    pub reconnect: bool,
    pub primary: bool,
    pub bounds: Geometry,
    pub work: Geometry,
    pub safe_top: f64,
    /// Coordinate units per CSS pixel: 1 on macOS (points), scale elsewhere.
    pub units: f64,
}
/// Keep v0.3's dimensions and 40 + 8 point top protection. Actual safe area may
/// increase protection, but never adds a second menu-bar offset.
pub fn place(m: &Monitor, expanded: bool) -> Option<Geometry> {
    if !m.bounds.valid() {
        return None;
    }
    let units = if m.units.is_finite() && m.units > 0.0 {
        m.units
    } else {
        1.0
    };
    let work = m.work.intersect(m.bounds)?;
    let inset = 8.0 * units;
    let width = ((if expanded { 420.0 } else { 292.0 }) * units)
        .min((work.width - 2.0 * inset).max(1.0).min(work.width));
    let safe = if m.safe_top.is_finite() {
        m.safe_top.max(0.0)
    } else {
        0.0
    };
    let top = work.y.max(m.bounds.y + (40.0 * units).max(safe));
    let y = (top + inset)
        .min(work.y + work.height - work.height.min(1.0))
        .max(work.y);
    let height = ((if expanded { 228.0 } else { 44.0 }) * units).min(work.y + work.height - y);
    // Screen center, clamped only if a dock/usable-area boundary requires it.
    let x =
        (m.bounds.x + (m.bounds.width - width) / 2.0).clamp(work.x, work.x + work.width - width);
    Some(Geometry {
        x,
        y,
        width,
        height,
    })
}

/// Session-local, relative to the chosen display. Keep the same ideal anchor
/// when expansion at an edge temporarily requires a different origin.
pub struct DragAnchor {
    pub display: String,
    pub center: f64,
    pub top: f64,
}

impl DragAnchor {
    pub fn apply(&self, monitor: &Monitor, frame: &mut Geometry) {
        if self.display != monitor.id {
            return;
        }
        if let Some(work) = monitor.work.intersect(monitor.bounds) {
            frame.x = (work.x + self.center - frame.width / 2.0)
                .clamp(work.x, (work.x + work.width - frame.width).max(work.x));
            let safe_y = work.y.max(monitor.bounds.y + monitor.safe_top);
            let bottom = (work.y + work.height - frame.height).max(work.y);
            frame.y = (work.y + self.top).clamp(safe_y.min(bottom), bottom);
        }
    }
}

#[derive(Default, Debug)]
pub struct MonitorSelection {
    pub preferred: Option<String>,
    pub current: Option<String>,
    initialized: bool,
}
impl MonitorSelection {
    pub fn resolve<'a>(
        &mut self,
        monitors: &'a [Monitor],
        main: Option<&str>,
    ) -> Option<&'a Monitor> {
        let find = |id: Option<&str>| {
            monitors
                .iter()
                .find(|m| Some(m.id.as_str()) == id && place(m, false).is_some())
        };
        let primary = || {
            monitors
                .iter()
                .find(|m| m.primary && place(m, false).is_some())
        };
        let selected = if !self.initialized {
            find(main).or_else(primary)
        } else {
            find(self.preferred.as_deref())
                .or_else(|| find(self.current.as_deref()))
                .or_else(primary)
        }?;
        if !self.initialized {
            self.preferred = selected.reconnect.then(|| selected.id.clone());
            self.initialized = true;
        }
        self.current = Some(selected.id.clone());
        Some(selected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn monitor(id: &str, x: f64, y: f64, width: f64, height: f64, units: f64) -> Monitor {
        Monitor {
            id: id.into(),
            reconnect: true,
            primary: id == "A",
            bounds: Geometry {
                x,
                y,
                width,
                height,
            },
            work: Geometry {
                x,
                y,
                width,
                height,
            },
            safe_top: 0.0,
            units,
        }
    }
    #[test]
    fn retina_anchor_work_area_and_negative_origins() {
        let mut m = monitor("A", -3024., 0., 3024., 1890., 2.);
        m.work = Geometry {
            x: -3024.,
            y: 74.,
            width: 3024.,
            height: 1816.,
        };
        let a = place(&m, false).unwrap();
        let b = place(&m, true).unwrap();
        assert_eq!((a.width, a.height), (584., 88.));
        assert_eq!((b.width, b.height), (840., 456.));
        assert_eq!(a.x * 2. + a.width, b.x * 2. + b.width);
        assert_eq!(a.y, 96.);
        assert!(b.y + b.height <= 1890.);
    }
    #[test]
    fn moved_anchor_survives_resize_clamps_and_monitor_fallback() {
        let m = monitor("B", -1000., -200., 1000., 800., 1.);
        let mut a = DragAnchor {
            display: "B".into(),
            center: 320.,
            top: 150.,
        };
        for expanded in [false, true, false] {
            let mut frame = place(&m, expanded).unwrap();
            a.apply(&m, &mut frame);
            assert_eq!((frame.x + frame.width / 2., frame.y), (-680., -50.));
        }
        a.center = 990.;
        a.top = 790.;
        let mut frame = place(&m, true).unwrap();
        a.apply(&m, &mut frame);
        assert_eq!((frame.x + frame.width, frame.y + frame.height), (0., 600.));
        let other = monitor("A", 0., 0., 1200., 800., 1.);
        let default = place(&other, true).unwrap();
        let mut fallback = default;
        a.apply(&other, &mut fallback);
        assert_eq!(fallback, default);
    }
    #[test]
    fn hidden_menu_dock_fractional_scale_and_tiny_screen_stay_inside() {
        for scale in [1.0, 1.5, 2.0, f64::NAN, 0.0] {
            for (width, height) in [(1920., 1000.), (300., 100.), (8., 8.)] {
                let m = monitor("A", 1280., -1080., width, height, scale);
                for expanded in [false, true] {
                    let p = place(&m, expanded).unwrap();
                    assert!(p.x >= m.work.x && p.y >= m.work.y);
                    assert!(
                        p.x + p.width <= m.work.x + width && p.y + p.height <= m.work.y + height
                    );
                }
            }
        }
    }
    #[test]
    fn geometry_negative_origins_mixed_retina_narrow_and_changed_bounds() {
        for units in [1.0, 1.5, 2.0] {
            for (x, y, w, h) in [
                (0., 0., 1512., 982.),
                (-1920., -1080., 1920., 1080.),
                (1920., -800., 1280., 720.),
                (-300., 0., 300., 100.),
                (-8., -8., 8., 8.),
            ] {
                let m = monitor("A", x, y, w, h, units);
                let a = place(&m, false).unwrap();
                let b = place(&m, true).unwrap();
                assert!((a.x + a.width / 2.0 - b.x - b.width / 2.0).abs() < 0.001);
                for p in [a, b] {
                    assert!(
                        p.x >= x && p.y >= y && p.x + p.width <= x + w && p.y + p.height <= y + h
                    );
                }
            }
        }
        let mut m = monitor("A", 0., 0., 1512., 982., 1.);
        assert_eq!(place(&m, false).unwrap().y, 48.);
        m.safe_top = 54.;
        assert_eq!(place(&m, false).unwrap().y, 62.);
        m.work.y = 70.;
        m.work.height -= 70.;
        assert_eq!(place(&m, false).unwrap().y, 78.);
        m.bounds.width = 0.;
        assert_eq!(place(&m, false), None);
    }
    #[test]
    fn selection_sticks_falls_back_and_restores_only_reliable_identity() {
        let a = monitor("A", 0., 0., 1512., 982., 1.);
        let b = monitor("B", -1920., 0., 1920., 1080., 1.);
        let mut s = MonitorSelection::default();
        let both = [a.clone(), b.clone()];
        assert_eq!(s.resolve(&both, Some("B")).unwrap().id, "B");
        assert_eq!(s.resolve(&both, Some("A")).unwrap().id, "B");
        assert!(s.resolve(&[], None).is_none());
        assert_eq!(s.current.as_deref(), Some("B"));
        assert_eq!(s.resolve(std::slice::from_ref(&a), None).unwrap().id, "A");
        assert_eq!(s.resolve(&both, None).unwrap().id, "B");
        let mut s = MonitorSelection::default();
        assert_eq!(s.resolve(&both, Some("missing")).unwrap().id, "A");
        let mut changed = both.clone();
        changed[0].primary = false;
        changed[1].primary = true;
        assert_eq!(s.resolve(&changed, None).unwrap().id, "A");
        assert_eq!(s.resolve(&changed[1..], None).unwrap().id, "B");
        let mut ephemeral = b;
        ephemeral.reconnect = false;
        let mut s = MonitorSelection::default();
        s.resolve(&[a.clone(), ephemeral.clone()], Some("B"));
        s.resolve(std::slice::from_ref(&a), None);
        assert_eq!(s.resolve(&[a, ephemeral], None).unwrap().id, "A");
    }
}
