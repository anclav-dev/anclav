//! The menu bar's icon, drawn here rather than shipped as a file: the
//! monochrome `anclav` monolith mark (open rectangular enclosure with a
//! right-side notch, matching `web/src/shared/ui/wordmark.tsx`), black on
//! clear. macOS takes it as a template image, so the system paints it in the
//! menu bar's own colour (light or dark, highlighted while open).

use std::sync::atomic::Ordering;

use tauri::image::Image;
use tauri::Manager;
use crate::AppHandle;

/// The menu bar's icons are 18 points high; drawn at 2x for Retina screens.
pub const SIZE: u32 = 36;
/// Default menu bar tooltip when no agent tool requests are waiting.
pub const TOOLTIP_DEFAULT: &str = "anclav";
/// Menu bar tooltip when one or more agent tool requests are waiting for approval.
pub const TOOLTIP_ATTENTION: &str = "anclav — tool request waiting";
/// Each pixel is sampled this many times a side, for crisp edges.
const SAMPLES: u32 = 4;
const OPAQUE: f64 = 255.0;

/// Monolith geometry in 36×36 space (exact 1:1 mapping of the 32×32 brand mark
/// centered with a 2 px margin): outer frame `[6, 30] × [5, 31]`, inner hollow
/// `[12, 24] × [11, 25]`, and right-wall notch cutout `[24, 30] × [15, 21]`.
const OUTER_X: (f64, f64) = (6.0, 30.0);
const OUTER_Y: (f64, f64) = (5.0, 31.0);
const INNER_X: (f64, f64) = (12.0, 24.0);
const INNER_Y: (f64, f64) = (11.0, 25.0);
const NOTCH_X: (f64, f64) = (24.0, 30.0);
const NOTCH_Y: (f64, f64) = (15.0, 21.0);

/// Top-right notification dot `[25..34, 2..11]` with a clear cutout ring separating
/// it from the monolith, keeping template rendering crisp on light and dark bars.
const BADGE_CENTER: (f64, f64) = (29.5, 6.5);
const BADGE_RADIUS: f64 = 4.5;
const HALO_RADIUS: f64 = 6.2;

fn inside(p: (f64, f64), x: (f64, f64), y: (f64, f64)) -> bool {
    p.0 >= x.0 && p.0 <= x.1 && p.1 >= y.0 && p.1 <= y.1
}

fn inked(p: (f64, f64)) -> bool {
    inside(p, OUTER_X, OUTER_Y) && !inside(p, INNER_X, INNER_Y) && !inside(p, NOTCH_X, NOTCH_Y)
}

fn dist_sq(a: (f64, f64), b: (f64, f64)) -> f64 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    dx * dx + dy * dy
}

fn inked_badged(p: (f64, f64)) -> bool {
    let d2 = dist_sq(p, BADGE_CENTER);
    if d2 <= BADGE_RADIUS * BADGE_RADIUS {
        true
    } else if d2 <= HALO_RADIUS * HALO_RADIUS {
        false
    } else {
        inked(p)
    }
}

fn render(ink: impl Fn((f64, f64)) -> bool) -> Vec<u8> {
    let mut out = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    let step = 1.0 / f64::from(SAMPLES);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut hits = 0u32;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let p = (
                        f64::from(x) + (f64::from(sx) + 0.5) * step,
                        f64::from(y) + (f64::from(sy) + 0.5) * step,
                    );
                    hits += u32::from(ink(p));
                }
            }
            let coverage = f64::from(hits) / f64::from(SAMPLES * SAMPLES);
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a coverage of 0..1 scaled to a byte"
            )]
            let alpha = (coverage * OPAQUE).round() as u8;
            out.extend_from_slice(&[0, 0, 0, alpha]);
        }
    }
    out
}

/// The plain monolith icon as RGBA rows, `SIZE` × `SIZE`.
pub fn rgba() -> Vec<u8> {
    render(inked)
}

/// The monolith icon with a top-right pending-ask notification dot and clear halo,
/// as template-compatible RGBA rows, `SIZE` × `SIZE`.
pub fn rgba_badged() -> Vec<u8> {
    render(inked_badged)
}

/// The menu bar tooltip for normal vs pending-ask attention states.
#[must_use]
pub const fn tooltip(attention: bool) -> &'static str {
    if attention {
        TOOLTIP_ATTENTION
    } else {
        TOOLTIP_DEFAULT
    }
}

/// The menu bar icon as a Tauri [`Image`], plain or with a pending-ask badge.
#[must_use]
pub fn image(attention: bool) -> Image<'static> {
    let bytes = if attention { rgba_badged() } else { rgba() };
    Image::new_owned(bytes, SIZE, SIZE)
}

/// Updates the menu bar icon badge, tooltip, and (on Linux) native menu when
/// the number of open computer-tool asks transitions between zero and non-zero.
pub fn set_attention(app: &AppHandle, count: usize) {
    let prev = app
        .state::<crate::Shared>()
        .inner()
        .tray
        .pending_asks
        .swap(count, Ordering::AcqRel);
    if (prev > 0) == (count > 0) || crate::window::test_copy() {
        return;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || apply_attention(&handle));
}

fn apply_attention(app: &AppHandle) {
    let state = &app.state::<crate::Shared>().inner().tray;
    let attention = state.pending_asks.load(Ordering::Acquire) > 0;
    if state.rendered_attention.load(Ordering::Acquire) == attention {
        return;
    }
    let Some(tray) = app.tray_by_id(crate::tray::ICON_ID) else {
        return;
    };
    state.rendered_attention.store(attention, Ordering::Release);
    #[cfg(target_os = "linux")]
    {
        drop(tray);
        let _ = crate::tray::apply(app, false);
        if let Err(e) = crate::tray::apply(app, true) {
            eprintln!("anclav: the menu bar icon: {e}");
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = tray.set_icon_with_as_template(Some(image(attention)), true);
        let _ = tray.set_tooltip(Some(tooltip(attention)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(icon: &[u8], x: u32, y: u32) -> u8 {
        icon[((y * SIZE + x) * 4 + 3) as usize]
    }

    #[test]
    fn the_icon_is_the_monochrome_anclav_monolith_mark_on_clear() {
        let icon = rgba();
        assert_eq!(icon.len(), (SIZE * SIZE * 4) as usize);
        assert_eq!(alpha(&icon, 0, 0), 0, "a clear corner");
        assert_eq!(alpha(&icon, 18, 7), 255, "the monolith top wall");
        assert_eq!(alpha(&icon, 18, 28), 255, "the monolith bottom wall");
        assert_eq!(alpha(&icon, 9, 18), 255, "the monolith left wall");
        assert_eq!(alpha(&icon, 18, 18), 0, "the hollow interior");
        assert_eq!(alpha(&icon, 27, 12), 255, "the right wall above the notch");
        assert_eq!(alpha(&icon, 27, 18), 0, "the right-side notch cutout");
        assert_eq!(alpha(&icon, 27, 23), 255, "the right wall below the notch");
        assert!(
            icon.chunks(4).all(|p| p[..3] == [0, 0, 0]),
            "black only: a template"
        );
    }

    #[test]
    fn badged_icon_draws_top_right_dot_with_clear_halo_and_stays_template_black() {
        let plain = rgba();
        let badged = rgba_badged();
        assert_eq!(badged.len(), (SIZE * SIZE * 4) as usize);
        assert!(
            badged.chunks(4).all(|p| p[..3] == [0, 0, 0]),
            "black only: template-compatible on light and dark bars"
        );
        // Badge dot center and interior are solidly inked.
        assert_eq!(alpha(&badged, 29, 6), 255, "badge center");
        assert_eq!(alpha(&badged, 32, 6), 255, "badge right edge");
        assert_eq!(alpha(&badged, 29, 3), 255, "badge top edge");
        // Halo ring punches a clear cutout into the monolith's upper-right wall.
        assert_eq!(alpha(&plain, 24, 6), 255, "monolith wall in plain icon");
        assert_eq!(alpha(&badged, 24, 6), 0, "clear halo ring cuts into monolith");
        assert_eq!(alpha(&badged, 24, 7), 0, "clear halo ring below top wall");
        // Rest of the monolith stays intact.
        assert_eq!(alpha(&badged, 18, 7), 255, "top wall");
        assert_eq!(alpha(&badged, 18, 28), 255, "bottom wall");
        assert_eq!(alpha(&badged, 9, 18), 255, "left wall");
        assert_eq!(alpha(&badged, 18, 18), 0, "hollow interior");
        assert_eq!(alpha(&badged, 27, 18), 0, "notch cutout");
        assert_eq!(alpha(&badged, 27, 23), 255, "right wall below notch");
        // Tooltip switches cleanly with attention state.
        assert_eq!(tooltip(false), TOOLTIP_DEFAULT);
        assert_eq!(tooltip(true), TOOLTIP_ATTENTION);
    }
}
