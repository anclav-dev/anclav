//! The menu bar's icon, drawn here rather than shipped as a file: the
//! monochrome `anclav` monolith mark (open rectangular enclosure with a
//! right-side notch, matching `web/src/shared/ui/wordmark.tsx`), black on
//! clear. macOS takes it as a template image, so the system paints it in the
//! menu bar's own colour (light or dark, highlighted while open).

/// The menu bar's icons are 18 points high; drawn at 2x for Retina screens.
pub const SIZE: u32 = 36;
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

fn inside(p: (f64, f64), x: (f64, f64), y: (f64, f64)) -> bool {
    p.0 >= x.0 && p.0 <= x.1 && p.1 >= y.0 && p.1 <= y.1
}

fn inked(p: (f64, f64)) -> bool {
    inside(p, OUTER_X, OUTER_Y) && !inside(p, INNER_X, INNER_Y) && !inside(p, NOTCH_X, NOTCH_Y)
}

/// The icon as RGBA rows, `SIZE` × `SIZE`.
pub fn rgba() -> Vec<u8> {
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
                    hits += u32::from(inked(p));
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
}
