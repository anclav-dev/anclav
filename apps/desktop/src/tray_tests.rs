use std::time::{Duration, Instant};

use tauri::{PhysicalPosition, PhysicalSize, Position, Rect, Size};

use super::{FOCUS_SETTLE, WIDTH, should_close_on_blur};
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
    let corner = popover_corner(right_icon, WIDTH, &monitors, Some(primary), 2.0);
    assert_eq!(corner, PhysicalPosition::new(4154.0, 30.0));

    // Click near left edge of 1x secondary monitor at negative x: clamps to [-1920 + 6].
    let left_icon = physical_rect(-1900, 0, 24, 24);
    let corner = popover_corner(left_icon, WIDTH, &monitors, Some(primary), 2.0);
    assert_eq!(corner, PhysicalPosition::new(-1914.0, 30.0));

    // Click outside all listed monitors falls back to current_monitor.
    let outside = physical_rect(9000, 0, 24, 24);
    let corner = popover_corner(outside, WIDTH, &monitors, Some(primary), 2.0);
    assert_eq!(corner, PhysicalPosition::new(2560.0 - 640.0 - 12.0, 36.0));

    // Rounded -1 px at the top edge still resolves the monitor via icon center.
    let top_rounded = physical_rect(4440, -1, 24, 24);
    let corner = popover_corner(top_rounded, WIDTH, &monitors, Some(primary), 2.0);
    assert_eq!(corner, PhysicalPosition::new(4154.0, 29.0));
}

#[test]
fn blur_before_show_or_within_settle_window_does_not_close_popover() {
    let now = Instant::now();
    assert!(!should_close_on_blur(None, now));
    assert!(!should_close_on_blur(Some(now), now));
    assert!(!should_close_on_blur(
        Some(now),
        now + FOCUS_SETTLE.saturating_sub(Duration::from_millis(1))
    ));
    assert!(should_close_on_blur(Some(now), now + FOCUS_SETTLE));
    assert!(should_close_on_blur(
        Some(now),
        now + FOCUS_SETTLE + Duration::from_millis(50)
    ));
}
