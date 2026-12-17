use std::time::{Duration, Instant};

use tauri::{LogicalPosition, PhysicalPosition, PhysicalSize, Position, Rect, Size};

use super::WIDTH;
use crate::tray_popover::{Blur, Click, FOCUS_SETTLE, Fit, Popover, REOPEN_AFTER};
use crate::tray_window::{MonitorBounds, popover_corner};

fn physical_rect(x: i32, y: i32, w: u32, h: u32) -> Rect {
    Rect {
        position: Position::Physical(PhysicalPosition::new(x, y)),
        size: Size::Physical(PhysicalSize::new(w, h)),
    }
}

#[test]
fn popover_corner_clamps_to_the_monitor_containing_the_tray_icon() {
    let primary = MonitorBounds {
        x: 0,
        y: 0,
        width: 2560,
        height: 1440,
        scale: 2.0,
    };
    let secondary_right = MonitorBounds {
        x: 2560,
        y: 0,
        width: 1920,
        height: 1080,
        scale: 1.0,
    };
    let secondary_left = MonitorBounds {
        x: -1920,
        y: 0,
        width: 1920,
        height: 1080,
        scale: 1.0,
    };
    let monitors = [primary, secondary_right, secondary_left];

    // Click near right edge of 1x secondary monitor on the right: must use scale=1.0
    // and clamp inside [2560 + 6, 2560 + 1920 - 320 - 6] = [2566, 4154].
    let right_icon = physical_rect(4440, 0, 24, 24);
    let corner = popover_corner(right_icon, WIDTH, &monitors, None, Some(primary), 2.0);
    assert_eq!(corner, LogicalPosition::new(4154.0, 30.0));

    // Click near left edge of 1x secondary monitor at negative x: clamps to [-1920 + 6].
    let left_icon = physical_rect(-1900, 0, 24, 24);
    let corner = popover_corner(left_icon, WIDTH, &monitors, None, Some(primary), 2.0);
    assert_eq!(corner, LogicalPosition::new(-1914.0, 30.0));

    // Click outside all listed monitors falls back to current_monitor (2x):
    // pixels of that screen, given back in points.
    let outside = physical_rect(9000, 0, 24, 24);
    let corner = popover_corner(outside, WIDTH, &monitors, None, Some(primary), 2.0);
    assert_eq!(corner, LogicalPosition::new((2560.0 - 640.0 - 12.0) / 2.0, 18.0));

    // Rounded -1 px at the top edge still resolves the monitor via icon center.
    let top_rounded = physical_rect(4440, -1, 24, 24);
    let corner = popover_corner(top_rounded, WIDTH, &monitors, None, Some(primary), 2.0);
    assert_eq!(corner, LogicalPosition::new(4154.0, 29.0));
}

#[test]
fn the_corner_is_in_points_of_the_icons_screen_whatever_screen_the_window_is_on() {
    // A 2x laptop (1512 x 982 pt) and a 1x display to its right, as tao gives
    // them: each origin and size in points times its own scale. The window was
    // last shown on the laptop (`default_scale` 2).
    let laptop = MonitorBounds {
        x: 0,
        y: 0,
        width: 3024,
        height: 1964,
        scale: 2.0,
    };
    let display = MonitorBounds {
        x: 1512,
        y: 0,
        width: 2560,
        height: 1440,
        scale: 1.0,
    };
    let screens = [laptop, display];
    // The icon at 2500 pt on the display: its pixels (2500) also fall inside
    // the laptop's (0..3024), so the pointer tells the screen.
    let icon = physical_rect(2500, 0, 24, 24);
    let pointer = Some(LogicalPosition::new(2510.0, 10.0));
    let corner = popover_corner(icon, WIDTH, &screens, pointer, Some(laptop), 2.0);
    // Centred under the icon in the display's points: 2512 - 160, not half of it.
    assert_eq!(corner, LogicalPosition::new(2352.0, 30.0));

    // On the laptop the icon at 1000 pt is 2000 px: the window goes in points too.
    let on_laptop = physical_rect(2000, 0, 48, 48);
    let pointer = Some(LogicalPosition::new(1010.0, 10.0));
    let corner = popover_corner(on_laptop, WIDTH, &screens, pointer, Some(display), 1.0);
    assert_eq!(corner, LogicalPosition::new(1012.0 - 160.0, 30.0));
}

fn shown_at(at: Instant) -> (Popover, u64) {
    let mut p = Popover::default();
    p.fit(300);
    let generation = p.request().expect("sized: shows at once");
    p.shown(generation, at);
    (p, generation)
}

#[test]
fn the_first_open_waits_for_the_page_and_later_ones_show_at_once() {
    // The window is made on the first click: nothing is known of its page yet.
    let mut p = Popover::default();
    assert_eq!(p.click(Instant::now()), Click::Show);
    assert_eq!(p.request(), None, "no height yet: wait");
    assert!(p.is_open());
    let fit = p.fit(240);
    assert!(fit.resize);
    let first = fit.show.expect("shows once the height is in");
    // Later heights only resize.
    assert_eq!(
        p.fit(240),
        Fit {
            resize: false,
            show: None
        }
    );
    assert_eq!(
        p.fit(260),
        Fit {
            resize: true,
            show: None
        }
    );

    assert!(p.hide(None));
    // The page keeps saying its height while hidden; it never shows by it.
    assert_eq!(
        p.fit(280),
        Fit {
            resize: true,
            show: None
        }
    );
    assert!(!p.is_open());
    let second = p.request().expect("sized: shows in the same step");
    assert_ne!(first, second);
}

#[test]
fn a_click_hides_the_open_window_and_the_click_that_closed_it_does_not_reopen_it() {
    let now = Instant::now();
    let (mut p, _) = shown_at(now);
    assert_eq!(p.click(now), Click::Hide);
    assert!(p.hide(Some(now)));
    assert!(!p.hide(Some(now)), "already hidden");
    assert_eq!(p.click(now + REOPEN_AFTER / 2), Click::Ignore);
    assert_eq!(p.click(now + REOPEN_AFTER), Click::Show);

    // Hidden by one of its actions: the next click opens it.
    let (mut p, _) = shown_at(now);
    p.hide(None);
    assert_eq!(p.click(now), Click::Show);
}

#[test]
fn blur_before_show_or_within_settle_window_does_not_close_popover() {
    let now = Instant::now();
    let mut waiting = Popover::default();
    waiting.request();
    assert_eq!(waiting.blur(now), Blur::Ignore, "not in front yet");

    let (mut p, generation) = shown_at(now);
    let early = now + FOCUS_SETTLE.saturating_sub(Duration::from_millis(1));
    assert_eq!(p.blur(early), Blur::Recheck(generation));
    assert_eq!(p.blur(early), Blur::Ignore, "one recheck at a time");
    assert!(p.still_shown(generation));
    assert_eq!(p.blur(now + FOCUS_SETTLE), Blur::Hide);
    assert_eq!(p.blur(now + FOCUS_SETTLE + Duration::from_millis(50)), Blur::Hide);

    p.hide(Some(now));
    assert!(!p.still_shown(generation), "a recheck after hiding does nothing");
    assert_eq!(p.blur(now + FOCUS_SETTLE), Blur::Ignore, "hidden: its own blur");
}

#[test]
fn a_late_shown_callback_of_an_earlier_open_is_ignored() {
    let now = Instant::now();
    let mut p = Popover::default();
    p.fit(200);
    let first = p.request().expect("sized");
    p.hide(None);
    let second = p.request().expect("sized");
    p.shown(first, now);
    assert!(!p.still_shown(first));
    assert!(!p.still_shown(second));
    p.shown(second, now);
    assert!(p.still_shown(second));
}

#[test]
fn a_new_window_waits_for_its_page_again() {
    let mut p = Popover::default();
    p.fit(200);
    p.forget();
    assert!(!p.is_open());
    assert_eq!(p.request(), None);
    assert!(p.fit(200).show.is_some());
}
