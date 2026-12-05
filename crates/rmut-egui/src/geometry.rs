//! The window's size from one run to the next: remembered when it
//! closes, asked for when it opens, and shrunk on the first frame that
//! knows the monitor if it would not fit there (a smaller screen, a
//! lower resolution, another monitor). Its position is the window
//! manager's: Wayland lets no window read or set one, and placing a
//! window where a monitor no longer is would lose it.
//!
//! Sizes are kept in logical points, the desktop's, not egui's: those
//! move with the window's zoom.

use eframe::egui::{self, Vec2, ViewportCommand, ViewportInfo};

/// The size a window asks for when none was remembered, before its
/// first frame knows the monitor and takes [`first_size`] of it.
pub const DEFAULT: Vec2 = Vec2::new(1280.0, 800.0);

/// The most a first run takes, however big the screen.
const FIRST_MAX: Vec2 = Vec2::new(1680.0, 1050.0);

/// A first run's size on a monitor of `monitor`: most of it, within
/// reason.
pub fn first_size(monitor: Vec2) -> Vec2 {
    (monitor * 0.8).min(FIRST_MAX).max(MIN.min(monitor))
}

/// The smallest size remembered or asked for.
const MIN: Vec2 = Vec2::new(480.0, 320.0);

/// What is remembered: the size the window had when it was last not
/// maximized, and whether it was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub size: Vec2,
    pub maximized: bool,
}

impl Geometry {
    /// The file's text: `size W H`, and `maximized` when it was.
    pub fn to_text(self) -> String {
        let mut out = format!("size {} {}\n", self.size.x.round(), self.size.y.round());
        if self.maximized {
            out.push_str("maximized\n");
        }
        out
    }

    /// The file read back; None for anything it cannot make out, so a
    /// damaged file opens the default window rather than a strange one.
    pub fn parse(text: &str) -> Option<Geometry> {
        let mut size = None;
        let mut maximized = false;
        for line in text.lines() {
            let mut words = line.split_whitespace();
            match words.next() {
                Some("size") => {
                    let w: f32 = words.next()?.parse().ok()?;
                    let h: f32 = words.next()?.parse().ok()?;
                    let sane = |v: f32| v.is_finite() && (1.0..=100_000.0).contains(&v);
                    if !sane(w) || !sane(h) {
                        return None;
                    }
                    size = Some(Vec2::new(w, h).max(MIN));
                }
                Some("maximized") => maximized = true,
                _ => {}
            }
        }
        Some(Geometry {
            size: size?,
            maximized,
        })
    }
}

/// `size` made to fit a monitor of `monitor`, both in the same points:
/// None when it fits already.
pub fn fit(size: Vec2, monitor: Vec2) -> Option<Vec2> {
    if monitor.x <= 0.0 || monitor.y <= 0.0 {
        return None;
    }
    // A little short of the whole screen: panels and title bars take
    // their share of it.
    let room = monitor * 0.95;
    // A point's grace: sizes go through the file in whole points.
    match size.x <= room.x + 1.0 && size.y <= room.y + 1.0 {
        true => None,
        false => Some(size.min(room).max(MIN.min(room))),
    }
}

/// Follows the window: fits it to its monitor once, and keeps what is
/// to be remembered as it changes.
#[derive(Default)]
pub struct Tracker {
    fitted: bool,
    /// What the window opened at, if anything was remembered: None
    /// sizes it to its monitor on the first frame rather than only
    /// fitting it.
    opened: Option<Geometry>,
    seen: Option<Geometry>,
    /// The size to ask for once the window, un-maximized at our asking,
    /// says it is: asked with the un-maximize, the desktop's own
    /// restore would overrule it.
    pending: Option<Vec2>,
}

impl Tracker {
    /// `saved`: what this run opens at, if a size was remembered.
    pub fn new(saved: Option<Geometry>) -> Tracker {
        Tracker {
            opened: saved,
            // Until the window says otherwise, what it opened at is
            // what it has: a window the desktop maximizes before its
            // first frame keeps the size it should come back to.
            seen: saved,
            ..Tracker::default()
        }
    }

    /// One frame's look at the window: `inner` its size as the frame
    /// has it, in egui's points, which `zoom`, egui's zoom factor,
    /// scales. Not `info.inner_rect`: egui fills that only where the
    /// window has a place, which under Wayland it never has. What
    /// comes back is to be sent to the window: the size it should have
    /// to fit its monitor.
    pub fn observe(&mut self, info: &ViewportInfo, inner: Vec2, zoom: f32) -> Vec<ViewportCommand> {
        if inner.x <= 0.0 || inner.y <= 0.0 {
            return Vec::new();
        }
        let maximized = info.maximized.unwrap_or(false) || info.fullscreen.unwrap_or(false);
        // A maximized window keeps the size it had before, to come
        // back to.
        let size = match (maximized, self.seen) {
            (true, Some(seen)) => seen.size,
            _ => inner * zoom,
        };
        self.seen = Some(Geometry {
            size: size.max(MIN),
            maximized,
        });
        if !maximized && let Some(size) = self.pending.take() {
            return vec![ViewportCommand::InnerSize(size)];
        }
        if self.fitted {
            return Vec::new();
        }
        let Some(monitor) = info.monitor_size else {
            return Vec::new();
        };
        self.fitted = true;
        match (maximized, self.opened) {
            // Maximized by the desktop, not by the user: GNOME's
            // auto-maximize takes a window that opens about as big as
            // the screen. It gets its size back, fitted.
            (true, Some(opened)) if !opened.maximized => {
                let size = opened.size / zoom;
                self.pending = Some(fit(size, monitor).unwrap_or(size));
                vec![ViewportCommand::Maximized(false)]
            }
            (true, _) => Vec::new(),
            (false, None) => vec![ViewportCommand::InnerSize(first_size(monitor))],
            (false, Some(_)) => fit(inner, monitor)
                .map(ViewportCommand::InnerSize)
                .into_iter()
                .collect(),
        }
    }

    /// What to remember now, if the window has been seen.
    pub fn seen(&self) -> Option<Geometry> {
        self.seen
    }
}

/// Where the size is kept: the cache, beside the zoom.
pub fn path() -> Option<std::path::PathBuf> {
    // A test never writes the user's own.
    if cfg!(test) {
        return None;
    }
    Some(crate::app::zoom_path()?.with_file_name("gui-geometry"))
}

/// The size the last run closed at, if one did.
pub fn load() -> Option<Geometry> {
    Geometry::parse(&std::fs::read_to_string(path()?).ok()?)
}

/// Keep `geometry` for the next run. A cache that cannot be written
/// costs only that.
pub fn save(geometry: Geometry) {
    if let Some(path) = path() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, geometry.to_text());
    }
}

/// The window as it opens: the remembered size, or the default, and
/// maximized if it was. eframe keeps it within the largest monitor; the
/// first frame fits it to its own.
pub fn builder(builder: egui::ViewportBuilder, saved: Option<Geometry>) -> egui::ViewportBuilder {
    // Not eframe's clamp: it takes the largest monitor's size before
    // the window exists, by the output's whole-number scale, which
    // under fractional scaling is rounded up (125% reads as 200%), so
    // a 2560x1440 screen at 125% capped every window at 1280x720. The
    // first frame fits the window to its monitor instead, by the
    // scale the window really has.
    let builder = builder.with_clamp_size_to_monitor_size(false);
    match saved {
        Some(g) => builder.with_inner_size(g.size).with_maximized(g.maximized),
        None => builder.with_inner_size(DEFAULT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of a window whose size the made-up info carries.
    fn observe_info(t: &mut Tracker, info: &ViewportInfo, zoom: f32) -> Option<ViewportCommand> {
        let inner = info.inner_rect.map_or(Vec2::ZERO, |r| r.size());
        let mut cmds = t.observe(info, inner, zoom);
        assert!(cmds.len() <= 1, "{cmds:?}");
        cmds.pop()
    }

    fn info(inner: Vec2, monitor: Option<Vec2>, maximized: bool) -> ViewportInfo {
        ViewportInfo {
            inner_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, inner)),
            monitor_size: monitor,
            maximized: Some(maximized),
            ..Default::default()
        }
    }

    #[test]
    fn the_file_reads_back_and_damage_is_refused() {
        let g = Geometry {
            size: Vec2::new(1200.0, 800.0),
            maximized: true,
        };
        assert_eq!(Geometry::parse(&g.to_text()), Some(g));
        assert_eq!(Geometry::parse("size 1200"), None);
        assert_eq!(Geometry::parse("size x 800"), None);
        assert_eq!(Geometry::parse("size NaN 800"), None);
        assert_eq!(Geometry::parse("size 1e9 800"), None);
        assert_eq!(Geometry::parse(""), None);
        assert_eq!(
            Geometry::parse("size 10 10").map(|g| g.size),
            Some(MIN),
            "too small comes back at the least"
        );
    }

    /// A window remembered on a bigger screen is shrunk to the one it
    /// opened on, once; one that fits is left alone.
    #[test]
    fn a_window_too_big_for_its_monitor_is_fitted_once() {
        let mut t = Tracker::new(Some(Geometry {
            size: DEFAULT,
            maximized: false,
        }));
        // No monitor known yet: nothing to fit against.
        assert_eq!(
            observe_info(&mut t, &info(Vec2::new(2400.0, 1400.0), None, false), 1.0),
            None
        );
        let cmd = observe_info(
            &mut t,
            &info(
                Vec2::new(2400.0, 1400.0),
                Some(Vec2::new(1920.0, 1080.0)),
                false,
            ),
            1.0,
        );
        let Some(ViewportCommand::InnerSize(size)) = cmd else {
            panic!("fitted: {cmd:?}");
        };
        assert!(size.x <= 1920.0 && size.y <= 1080.0, "{size:?}");
        // Fitted once: the user may make it big again.
        assert_eq!(
            observe_info(
                &mut t,
                &info(
                    Vec2::new(2400.0, 1400.0),
                    Some(Vec2::new(1920.0, 1080.0)),
                    false
                ),
                1.0
            ),
            None
        );
        let mut t = Tracker::new(Some(Geometry {
            size: DEFAULT,
            maximized: false,
        }));
        assert_eq!(
            observe_info(
                &mut t,
                &info(
                    Vec2::new(980.0, 640.0),
                    Some(Vec2::new(1920.0, 1080.0)),
                    false
                ),
                1.0
            ),
            None
        );
    }

    /// What is remembered: the size in the desktop's points (egui's
    /// shrink with the zoom), and a maximized window's size from before.
    #[test]
    fn the_size_remembered_is_the_desktops_and_the_unmaximized_one() {
        let mut t = Tracker::new(Some(Geometry {
            size: DEFAULT,
            maximized: false,
        }));
        let monitor = Some(Vec2::new(2560.0, 1440.0));
        observe_info(&mut t, &info(Vec2::new(500.0, 400.0), monitor, false), 2.0);
        assert_eq!(t.seen().map(|g| g.size), Some(Vec2::new(1000.0, 800.0)));
        observe_info(&mut t, &info(Vec2::new(1280.0, 720.0), monitor, true), 2.0);
        assert_eq!(
            t.seen(),
            Some(Geometry {
                size: Vec2::new(1000.0, 800.0),
                maximized: true
            })
        );
        observe_info(&mut t, &info(Vec2::new(600.0, 450.0), monitor, false), 2.0);
        assert_eq!(
            t.seen(),
            Some(Geometry {
                size: Vec2::new(1200.0, 900.0),
                maximized: false
            })
        );
    }

    /// A first run, nothing remembered, opens at most of the screen it
    /// finds, within reason; a remembered size is kept as it was.
    #[test]
    fn a_first_run_takes_most_of_the_screen() {
        let monitor = Some(Vec2::new(1920.0, 1080.0));
        let mut t = Tracker::new(None);
        let cmd = observe_info(&mut t, &info(DEFAULT, monitor, false), 1.0);
        assert_eq!(
            cmd,
            Some(ViewportCommand::InnerSize(Vec2::new(1536.0, 864.0)))
        );
        // A big screen: within reason.
        let mut t = Tracker::new(None);
        let cmd = observe_info(
            &mut t,
            &info(DEFAULT, Some(Vec2::new(3840.0, 2160.0)), false),
            1.0,
        );
        assert_eq!(
            cmd,
            Some(ViewportCommand::InnerSize(Vec2::new(1680.0, 1050.0)))
        );
        let mut t = Tracker::new(Some(Geometry {
            size: DEFAULT,
            maximized: false,
        }));
        assert_eq!(
            observe_info(&mut t, &info(DEFAULT, monitor, false), 1.0),
            None
        );
    }

    /// Under Wayland no window has a place, so egui's inner_rect is
    /// never there: the size comes from the frame, and is remembered
    /// and fitted all the same.
    #[test]
    fn a_window_with_no_place_is_remembered_and_fitted() {
        let wayland = ViewportInfo {
            inner_rect: None,
            monitor_size: Some(Vec2::new(1920.0, 1080.0)),
            maximized: Some(false),
            ..Default::default()
        };
        let mut t = Tracker::new(Some(Geometry {
            size: DEFAULT,
            maximized: false,
        }));
        let cmd = t.observe(&wayland, Vec2::new(2400.0, 1400.0), 1.0);
        assert!(
            matches!(cmd.as_slice(), [ViewportCommand::InnerSize(_)]),
            "{cmd:?}"
        );
        t.observe(&wayland, Vec2::new(1100.0, 720.0), 1.0);
        assert_eq!(t.seen().map(|g| g.size), Some(Vec2::new(1100.0, 720.0)));
    }

    /// A size the window took from the room itself, rounded to whole
    /// points on the way through the file, still fits: asking a window
    /// to shrink by a fraction of a point is a resize the desktop
    /// answers its own way.
    #[test]
    fn a_size_rounded_from_the_room_still_fits() {
        let monitor = Vec2::new(2048.0, 1152.0);
        let filled = (monitor * 0.95).round();
        assert_eq!(fit(filled, monitor), None, "{filled:?}");
    }

    /// The window opens without eframe's clamp, which under fractional
    /// scaling held every window to half the screen; the first frame
    /// fits it instead.
    #[test]
    fn the_window_opens_unclamped() {
        let saved = Geometry {
            size: Vec2::new(1946.0, 1094.0),
            maximized: false,
        };
        for g in [Some(saved), None] {
            let b = builder(egui::ViewportBuilder::default(), g);
            assert_eq!(b.clamp_size_to_monitor_size, Some(false));
        }
    }

    /// A window the desktop maximized on its own (GNOME's
    /// auto-maximize, for one that opens about as big as the screen,
    /// or bigger) is given back its size, fitted; one that was
    /// maximized when it closed stays so. Either way the size kept is
    /// the one it had, not the maximized one.
    #[test]
    fn a_window_the_desktop_maximized_gets_its_size_back() {
        let monitor = Some(Vec2::new(2048.0, 1152.0));
        let saved = Geometry {
            size: Vec2::new(1800.0, 1200.0),
            maximized: false,
        };
        let mut t = Tracker::new(Some(saved));
        let maxed = info(Vec2::new(2040.0, 1088.0), monitor, true);
        let cmds = t.observe(&maxed, Vec2::new(2040.0, 1088.0), 1.0);
        assert_eq!(cmds, [ViewportCommand::Maximized(false)]);
        // The desktop puts back a size of its own as it lets go: the
        // size is asked for once the window is no longer maximized,
        // or the un-maximize would overrule it.
        let freed = info(Vec2::new(1823.2, 1215.2), monitor, false);
        let cmds = t.observe(&freed, Vec2::new(1823.2, 1215.2), 1.0);
        let [ViewportCommand::InnerSize(size)] = cmds.as_slice() else {
            panic!("{cmds:?}");
        };
        assert!(size.x == 1800.0 && size.y <= 1095.0, "fitted: {size:?}");
        let cmds = t.observe(&freed, Vec2::new(1800.0, 1094.0), 1.0);
        assert!(cmds.is_empty(), "asked once: {cmds:?}");
        assert_eq!(t.seen().map(|g| g.size), Some(Vec2::new(1800.0, 1094.0)));
        let mut t = Tracker::new(Some(Geometry {
            maximized: true,
            ..saved
        }));
        let cmds = t.observe(
            &info(Vec2::new(2040.0, 1088.0), monitor, true),
            Vec2::new(2040.0, 1088.0),
            1.0,
        );
        assert!(cmds.is_empty(), "{cmds:?}");
        assert_eq!(t.seen().map(|g| g.size), Some(Vec2::new(1800.0, 1200.0)));
    }

    #[test]
    fn fit_leaves_room_for_the_desktop() {
        assert_eq!(
            fit(Vec2::new(800.0, 600.0), Vec2::new(1920.0, 1080.0)),
            None
        );
        let fitted = fit(Vec2::new(1920.0, 1080.0), Vec2::new(1920.0, 1080.0)).unwrap();
        assert!(fitted.x < 1920.0 && fitted.y < 1080.0);
        assert_eq!(fit(Vec2::new(800.0, 600.0), Vec2::ZERO), None);
    }
}
