//! Framebuffer resizing, PNG/JPEG encoding, and screenshot-to-screen coordinate
//! mapping for shared RFB browser control (ADR 0031).

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// Supported screenshot image formats.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    #[default]
    Jpeg,
    Png,
}

impl ImageFormat {
    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
        }
    }
}

/// Coordinate space used by `click`, `move`, and `scroll` calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoordinateSpace {
    /// Coordinates in the most recent resized screenshot returned to the agent.
    Image,
    /// Native Xvnc screen coordinates.
    Screen,
}

/// Dimensions of a captured screenshot alongside the native Xvnc screen dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenshotMeta {
    pub image_width: u16,
    pub image_height: u16,
    pub screen_width: u16,
    pub screen_height: u16,
}

impl ScreenshotMeta {
    /// Ratio `image_width / screen_width` (1.0 when unscaled).
    pub fn scale(self) -> f64 {
        if self.screen_width == 0 {
            1.0
        } else {
            f64::from(self.image_width) / f64::from(self.screen_width)
        }
    }

    /// Maps `(x, y)` from the requested coordinate space into clamped native X11
    /// screen coordinates.
    pub fn resolve_point(self, x: u16, y: u16, space: CoordinateSpace) -> Result<(u16, u16)> {
        if self.screen_width == 0 || self.screen_height == 0 {
            bail!("screen has zero dimensions");
        }
        let (sx, sy) = match space {
            CoordinateSpace::Screen => (x, y),
            CoordinateSpace::Image => {
                if self.image_width == 0 || self.image_height == 0 {
                    (x, y)
                } else {
                    let mapped_x = scale_coord(x, self.image_width, self.screen_width);
                    let mapped_y = scale_coord(y, self.image_height, self.screen_height);
                    (mapped_x, mapped_y)
                }
            }
        };
        Ok((
            sx.min(self.screen_width.saturating_sub(1)),
            sy.min(self.screen_height.saturating_sub(1)),
        ))
    }
}

/// Scales one coordinate from `[0, from)` to `[0, to)` using pixel-center mapping.
fn scale_coord(pos: u16, from: u16, to: u16) -> u16 {
    if from == to || from == 0 {
        return pos;
    }
    let numerator = u64::from(pos) * 2 + 1;
    let scaled = (numerator * u64::from(to)) / (u64::from(from) * 2);
    u16::try_from(scaled.min(u64::from(to.saturating_sub(1)))).unwrap_or(to.saturating_sub(1))
}

/// Bilinearly downscales an RGB24 buffer `(src_w x src_h)` so width `<= max_width`.
/// Returns `(rgb_bytes, out_w, out_h)`.
pub fn resize_rgb(rgb: &[u8], src_w: u16, src_h: u16, max_width: Option<u16>) -> Result<(Vec<u8>, u16, u16)> {
    let expected = usize::from(src_w) * usize::from(src_h) * 3;
    if rgb.len() != expected || src_w == 0 || src_h == 0 {
        bail!("invalid RGB framebuffer size");
    }
    let Some(cap) = max_width.filter(|&w| w > 0 && w < src_w) else {
        return Ok((rgb.to_vec(), src_w, src_h));
    };
    let dst_w = cap;
    let dst_h_u32 = (u32::from(src_h) * u32::from(dst_w) + u32::from(src_w) / 2) / u32::from(src_w);
    let dst_h = u16::try_from(dst_h_u32.max(1)).unwrap_or(src_h);

    let mut out = vec![0u8; usize::from(dst_w) * usize::from(dst_h) * 3];
    let sw = usize::from(src_w);
    let sh = usize::from(src_h);
    let dw = usize::from(dst_w);
    let dh = usize::from(dst_h);

    let x_scale = f64::from(src_w) / f64::from(dst_w);
    let y_scale = f64::from(src_h) / f64::from(dst_h);
    let max_x = f64::from(src_w - 1);
    let max_y = f64::from(src_h - 1);

    for dy in 0..dst_h {
        let fy = ((f64::from(dy) + 0.5) * y_scale - 0.5).clamp(0.0, max_y);
        let y0 = f64_to_u16(fy.floor());
        let y1 = (usize::from(y0) + 1).min(sh - 1);
        let wy = fy - f64::from(y0);
        let row0 = usize::from(y0) * sw * 3;
        let row1 = y1 * sw * 3;
        let dst_row = usize::from(dy) * dw * 3;

        for dx in 0..dst_w {
            let fx = ((f64::from(dx) + 0.5) * x_scale - 0.5).clamp(0.0, max_x);
            let x0 = f64_to_u16(fx.floor());
            let x1 = (usize::from(x0) + 1).min(sw - 1);
            let wx = fx - f64::from(x0);

            let i00 = row0 + usize::from(x0) * 3;
            let i10 = row0 + x1 * 3;
            let i01 = row1 + usize::from(x0) * 3;
            let i11 = row1 + x1 * 3;
            let di = dst_row + usize::from(dx) * 3;

            let w00 = (1.0 - wx) * (1.0 - wy);
            let w10 = wx * (1.0 - wy);
            let w01 = (1.0 - wx) * wy;
            let w11 = wx * wy;

            for c in 0..3 {
                let v = f64::from(rgb[i00 + c]) * w00
                    + f64::from(rgb[i10 + c]) * w10
                    + f64::from(rgb[i01 + c]) * w01
                    + f64::from(rgb[i11 + c]) * w11;
                out[di + c] = f64_to_u8(v);
            }
        }
    }
    let _ = dh;
    Ok((out, dst_w, dst_h))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn f64_to_u16(v: f64) -> u16 {
    v.clamp(0.0, f64::from(u16::MAX)) as u16
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn f64_to_u8(v: f64) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

/// Encodes an RGB24 buffer to JPEG (`quality` clamped to `40..=95`) or PNG.
pub fn encode_rgb(rgb: &[u8], width: u16, height: u16, format: ImageFormat, quality: u8) -> Result<Vec<u8>> {
    match format {
        ImageFormat::Jpeg => {
            let mut out = Vec::with_capacity(usize::from(width) * usize::from(height) / 6);
            let encoder = jpeg_encoder::Encoder::new(&mut out, quality.clamp(40, 95));
            encoder
                .encode(rgb, width, height, jpeg_encoder::ColorType::Rgb)
                .context("encode JPEG screenshot")?;
            Ok(out)
        }
        ImageFormat::Png => {
            let mut out = Vec::with_capacity(usize::from(width) * usize::from(height) / 4);
            {
                let mut encoder = png::Encoder::new(&mut out, u32::from(width), u32::from(height));
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_depth(png::BitDepth::Eight);
                encoder.set_compression(png::Compression::Fast);
                let mut writer = encoder.write_header().context("write PNG header")?;
                writer.write_image_data(rgb).context("write PNG pixels")?;
            }
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_image_coordinates_to_native_screen_coordinates() {
        let meta = ScreenshotMeta {
            image_width: 1280,
            image_height: 720,
            screen_width: 2560,
            screen_height: 1440,
        };
        assert_eq!(
            meta.resolve_point(640, 360, CoordinateSpace::Image).unwrap(),
            (1281, 721)
        );
        assert_eq!(
            meta.resolve_point(640, 360, CoordinateSpace::Screen).unwrap(),
            (640, 360)
        );
        assert_eq!(
            meta.resolve_point(9999, 9999, CoordinateSpace::Screen).unwrap(),
            (2559, 1439)
        );
    }

    #[test]
    fn downscales_and_encodes_png_and_jpeg() {
        let mut rgb = vec![0u8; 40 * 20 * 3];
        for (i, b) in rgb.iter_mut().enumerate() {
            *b = u8::try_from(i % 251).unwrap_or(0);
        }
        let (small, w, h) = resize_rgb(&rgb, 40, 20, Some(20)).unwrap();
        assert_eq!((w, h), (20, 10));
        let jpeg = encode_rgb(&small, w, h, ImageFormat::Jpeg, 80).unwrap();
        assert!(jpeg.starts_with(&[0xff, 0xd8]));
        let png_bytes = encode_rgb(&small, w, h, ImageFormat::Png, 80).unwrap();
        assert!(png_bytes.starts_with(&[0x89, b'P', b'N', b'G']));
    }
}
