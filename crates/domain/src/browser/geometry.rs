//! Where the persona's browser is on its screen (ADR 0013): the screen, the
//! area Firefox calls available, the window and the page inside it, drawn
//! from the seed as Firefox on a Linux desktop shows them (scrapfly's fpgen
//! model `model-2/2026`, the records of Firefox on Linux; measured in the
//! machine for the pinned Camoufox), or on a claimed Windows or macOS desktop.
//! Nothing here is chosen, so every rule holds by how it is drawn: inner ≤
//! outer ≤ available ≤ screen, the window on the screen.

use super::persona::BrowserPersona;
use super::settings::BrowserOs;
use super::tables::{Draw, system};

/// Keeps the window's draw apart from the other tables'.
const WINDOW_SALT: u64 = 0x7769_6e64;

/// How tall Firefox draws its tab strip and toolbar. Stock Firefox makes them
/// compact by itself in a small window (`gUIDensity`'s auto-compact): when a
/// 36 px tab strip would take more than `browser.compactmode.auto.threshold`
/// (0.05) of the window's height, so below [`COMPACT_BELOW`]. A maximized
/// window is judged by the screen's free height, which is its height: the
/// same line (a Windows 1280×720 is compact maximized).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Density {
    Normal,
    Compact,
}

impl Density {
    /// Firefox's own frame around the page at this density, measured in the
    /// machine (the pinned build, its tabs in the title bar, each system's
    /// fontconfig): no side border, 85 px of tab strip and toolbar above, or
    /// 73 compact. 85 is also the most common height in the records. Its
    /// scrollbars float over the page, as GNOME's and KDE's do, so they take
    /// no width.
    pub const fn frame(self) -> (u16, u16) {
        match self {
            Self::Normal => (0, 85),
            Self::Compact => (0, 73),
        }
    }

    /// `browser.uidensity`. Set, it holds: auto-compact decides by the
    /// window's size at each resize, and a window between 708 and 731 px tall
    /// is stable at either density (85 px of frame puts its height over the
    /// line, 73 under it), so which one it ends at depends on how the window
    /// got there. Set to what stock reaches at this size, the frame is the one
    /// drawn.
    pub const fn pref(self) -> u8 {
        match self {
            Self::Normal => 0,
            Self::Compact => 1,
        }
    }
}

/// Auto-compact's line: 36 px of tab strip / 0.05.
pub const COMPACT_BELOW: u16 = 720;

/// A desktop's panels: what a maximized window leaves of the screen. On
/// Wayland a window is never told where it is (`screenX`/`screenY` 0); on X11
/// it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Desktop {
    pub left: u16,
    pub top: u16,
    pub bottom: u16,
    pub wayland: bool,
}

/// The desktops the records' maximized windows show, by how often:
/// GNOME's top bar (32 px), KDE Plasma's bottom panel (44 px), and Ubuntu's
/// top bar with its dock at the left (66 px) on X11.
const DESKTOPS: [(Desktop, f64); 3] = [
    (
        Desktop {
            left: 0,
            top: 32,
            bottom: 0,
            wayland: true,
        },
        0.4,
    ),
    (
        Desktop {
            left: 0,
            top: 0,
            bottom: 44,
            wayland: true,
        },
        0.3,
    ),
    (
        Desktop {
            left: 66,
            top: 32,
            bottom: 0,
            wayland: false,
        },
        0.3,
    ),
];

/// Consistent comfortable logical viewport target around 1280×800 so every
/// virtual screen size (from 1280×720 / 1366×768 up to 2560×1440) renders a
/// crisp browser window without microscopic downscaling or blurry upscaling,
/// while preserving `inner <= outer <= avail <= screen`.
const VIEWPORT_WIDTH: (u16, u16) = (1200, 1340);
const VIEWPORT_HEIGHT: (u16, u16) = (696, 840);

/// The browser's sizes, in CSS pixels at a ratio of 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub screen: (u16, u16),
    /// What Firefox reports as free of panels, and its top left corner. Its
    /// fingerprinting protection, on by default on desktop
    /// (`ScreenAvailToResolution`), reports the screen less a fixed bar,
    /// whatever the real desktop has (`nsRFPService`, its available-screen-size rule;
    /// the pinned Camoufox picks the bar by `navigator.platform`): the whole
    /// screen on Linux, 48 px less at the bottom on Windows, 25 px less at the
    /// top and 51 at the bottom on macOS, in CSS pixels at every display scale
    /// (only a page's zoom divides them). A page sees that whatever is set, so
    /// it is what is written; the claimed systems' desktops have those bars.
    pub avail: (u16, u16),
    pub avail_at: (u16, u16),
    pub outer: (u16, u16),
    pub inner: (u16, u16),
    /// The window's top left corner on the screen.
    pub at: (u16, u16),
    pub desktop: Desktop,
    /// The frame's: `outer − inner` is its height.
    pub density: Density,
}

impl BrowserPersona {
    /// The persona's desktop and window: `screen` and `avail` report the
    /// virtual monitor while `outer` is kept at a consistent, comfortable
    /// logical viewport around 1280×800 (clamped to `<= free <= avail <= screen`)
    /// and placed realistically on that virtual monitor. The display the person
    /// sees crops cleanly to `(at, outer)`.
    pub fn geometry(&self) -> Geometry {
        let screen = self.screen();
        let mut draw = Draw::new(self.seed(), WINDOW_SALT);
        let weights = DESKTOPS.map(|(_, w)| w);
        let linux = DESKTOPS[draw.weighted(&weights)].0;
        let desktop = system_desktop(self.os()).unwrap_or(linux);
        let free = (screen.0 - desktop.left, screen.1 - desktop.top - desktop.bottom);
        let outer = (
            in_range(&mut draw, VIEWPORT_WIDTH).min(free.0),
            in_range(&mut draw, VIEWPORT_HEIGHT).min(free.1),
        );
        let slack = (free.0 - outer.0, free.1 - outer.1);
        let offset = (centered(&mut draw, slack.0), centered(&mut draw, slack.1));
        let at = if desktop.wayland {
            (0, 0)
        } else {
            (desktop.left + offset.0, desktop.top + offset.1)
        };
        let density = if outer.1 < COMPACT_BELOW {
            Density::Compact
        } else {
            Density::Normal
        };
        let frame = density.frame();
        // Linux's panels are drawn, and reported as none.
        let (avail, avail_at) = if self.os() == BrowserOs::Linux {
            (screen, (0, 0))
        } else {
            (free, (desktop.left, desktop.top))
        };
        Geometry {
            screen,
            avail,
            avail_at,
            outer,
            inner: (outer.0 - frame.0, outer.1 - frame.1),
            at,
            desktop,
            density,
        }
    }
}

/// macOS's menu bar at the top; the rest of its bar is the dock, below.
const MAC_MENU_BAR: u16 = 25;

/// The desktop of a claimed Windows or macOS (ADR 0013): Windows' task bar
/// below, macOS' menu bar above and its dock below, each as tall as Camoufox's
/// recorded machines have them; a window there is told where it is. `None`:
/// Linux, whose desktops are drawn.
fn system_desktop(os: BrowserOs) -> Option<Desktop> {
    let bar = system(os)?.bar;
    let top = if os == BrowserOs::MacOs {
        MAC_MENU_BAR.min(bar)
    } else {
        0
    };
    Some(Desktop {
        left: 0,
        top,
        bottom: bar - top,
        wayland: false,
    })
}

/// A drawn value in `[lo, hi]` inclusive.
fn in_range(draw: &mut Draw, (lo, hi): (u16, u16)) -> u16 {
    let span = u64::from(hi.saturating_sub(lo)) + 1;
    lo.saturating_add(u16::try_from(draw.next() % span).unwrap_or(0))
}

/// A realistic offset in `[slack/4, slack - slack/4]` so non-maximized windows
/// sit near the center of a larger virtual monitor with natural per-seed jitter.
fn centered(draw: &mut Draw, slack: u16) -> u16 {
    let margin = slack / 4;
    let span = slack.saturating_sub(margin.saturating_mul(2));
    margin.saturating_add(upto(draw, span))
}

/// A drawn number from 0 to `most`.
fn upto(draw: &mut Draw, most: u16) -> u16 {
    u16::try_from(draw.next() % (u64::from(most) + 1)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::browser::persona::{BrowserChange, SCREENS, screens_of};
    use crate::browser::settings::Setting;

    fn all() -> impl Iterator<Item = Geometry> {
        SCREENS
            .into_iter()
            .flat_map(|s| (0..2000).map(move |seed| BrowserPersona::new(s, seed).unwrap().geometry()))
    }

    #[test]
    fn the_page_fits_the_window_the_window_fits_the_screen() {
        for g in all() {
            let axes = [
                (g.inner.0, g.outer.0, g.avail.0, g.screen.0, g.at.0),
                (g.inner.1, g.outer.1, g.avail.1, g.screen.1, g.at.1),
            ];
            for (inner, outer, avail, screen, at) in axes {
                assert!(inner <= outer && outer <= avail && avail <= screen, "{g:?}");
                assert!(at + outer <= screen, "on the screen: {g:?}");
            }
            assert_eq!(g.avail, g.screen, "as Firefox reports it on Linux: {g:?}");
            assert_eq!(
                (g.outer.0 - g.inner.0, g.outer.1 - g.inner.1),
                g.density.frame(),
                "{g:?}"
            );
            assert_eq!(
                g.density == Density::Compact,
                g.outer.1 < COMPACT_BELOW,
                "compact as stock makes it: {g:?}"
            );
            assert_ne!(g.outer, g.screen, "a desktop's panel always takes room: {g:?}");
            let d = g.desktop;
            assert!(g.outer.0 <= g.screen.0 - d.left && g.outer.1 <= g.screen.1 - d.top - d.bottom);
            assert!(
                g.inner.0 >= VIEWPORT_WIDTH.0.min(g.screen.0 - d.left),
                "consistent comfortable viewport width: {g:?}"
            );
            assert!(
                g.outer.0 <= VIEWPORT_WIDTH.1 && g.outer.1 <= VIEWPORT_HEIGHT.1,
                "decoupled from oversized virtual screens: {g:?}"
            );
            if d.wayland {
                assert_eq!(g.at, (0, 0), "Wayland tells no place: {g:?}");
            } else {
                assert!(g.at.0 >= d.left && g.at.1 >= d.top, "off the panels: {g:?}");
            }
        }
    }

    #[test]
    fn every_system_has_compact_and_normal_windows_by_their_height() {
        let mut seen = BTreeSet::new();
        for os in [BrowserOs::Linux, BrowserOs::Windows, BrowserOs::MacOs] {
            for (w, h, _) in screens_of(os) {
                for seed in 0..300 {
                    let g = BrowserPersona::new((1920, 1080), seed)
                        .unwrap()
                        .changed(BrowserChange::Os(Setting::Custom(os)))
                        .and_then(|p| p.changed(BrowserChange::Screen((w, h))))
                        .unwrap()
                        .geometry();
                    assert_eq!(g.density == Density::Compact, g.outer.1 < COMPACT_BELOW, "{g:?}");
                    assert_eq!(g.inner.1, g.outer.1 - g.density.frame().1, "{g:?}");
                    seen.insert((os.name(), g.density.pref()));
                }
            }
        }
        assert_eq!(seen.len(), 6, "each system has small and large windows: {seen:?}");
    }

    #[test]
    fn windows_and_macos_report_the_bar_stock_firefox_reports_at_every_scale() {
        // `nsRFPService`'s available-screen-size rule: Windows 48 below; macOS 25 above, 76 in all.
        for (os, top, bar) in [(BrowserOs::Windows, 0, 48), (BrowserOs::MacOs, 25, 76)] {
            for (w, h, _) in screens_of(os) {
                for seed in 0..200 {
                    let g = BrowserPersona::new((1920, 1080), seed)
                        .unwrap()
                        .changed(BrowserChange::Os(Setting::Custom(os)))
                        .and_then(|p| p.changed(BrowserChange::Screen((w, h))))
                        .unwrap()
                        .geometry();
                    assert_eq!((g.avail, g.avail_at), ((w, h - bar), (0, top)), "{os:?} {g:?}");
                    assert!(g.outer.0 <= g.avail.0 && g.outer.1 <= g.avail.1, "{g:?}");
                    assert!(g.at.1 >= top && g.at.1 + g.outer.1 <= top + g.avail.1, "{g:?}");
                }
            }
        }
    }

    #[test]
    fn profiles_differ_and_one_profile_keeps_its_window() {
        let p = BrowserPersona::new((1920, 1080), 42).unwrap();
        assert_eq!(p.geometry(), p.geometry());
        let windows: BTreeSet<_> = (0..200)
            .map(|seed| BrowserPersona::new((1920, 1080), seed).unwrap().geometry().outer)
            .collect();
        assert!(windows.len() > 50, "{}", windows.len());
        // Virtual 2560x1440 monitor stays 2560x1440 while rendered window stays
        // in the comfortable ~1280x800 visual viewport band.
        for seed in 0..100 {
            let g = BrowserPersona::new((2560, 1440), seed).unwrap().geometry();
            assert_eq!(g.screen, (2560, 1440));
            assert_eq!(g.avail, (2560, 1440));
            assert!(
                (VIEWPORT_WIDTH.0..=VIEWPORT_WIDTH.1).contains(&g.outer.0),
                "{g:?}"
            );
            assert!(
                (VIEWPORT_HEIGHT.0..=VIEWPORT_HEIGHT.1).contains(&g.outer.1),
                "{g:?}"
            );
            assert!(g.inner.0 <= g.outer.0 && g.outer.0 <= g.avail.0 && g.avail.0 <= g.screen.0);
            assert!(g.inner.1 <= g.outer.1 && g.outer.1 <= g.avail.1 && g.avail.1 <= g.screen.1);
            assert!(g.at.0 + g.outer.0 <= g.screen.0 && g.at.1 + g.outer.1 <= g.screen.1);
        }
        // Virtual 1366x768 monitor clamps cleanly to <= avail with no blurry shrink.
        for seed in 0..100 {
            let g = BrowserPersona::new((1366, 768), seed).unwrap().geometry();
            assert_eq!(g.screen, (1366, 768));
            assert!(g.outer.0 >= VIEWPORT_WIDTH.0 && g.outer.0 <= g.avail.0, "{g:?}");
            assert!(g.outer.1 <= g.avail.1 && g.inner.1 <= g.outer.1, "{g:?}");
        }
        let placed = (0..200)
            .map(|seed| BrowserPersona::new((1920, 1080), seed).unwrap().geometry().at)
            .filter(|at| *at != (0, 0) && *at != (66, 32))
            .count();
        assert!(
            placed > 0,
            "a window placed on X11 sits realistically inside the virtual monitor"
        );
    }
}
