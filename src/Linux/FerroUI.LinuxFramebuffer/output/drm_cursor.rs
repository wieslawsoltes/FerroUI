//! DRM/KMS hardware cursor plane controller, built-in standard cursor sprite
//! rasterizer, rotation/HiDPI transform pipeline, and `ICursorFactory`
//! implementation.
//!
//! Features:
//! - Double-buffered `ARGB8888` cursor scanout slots (zero tearing on shape updates).
//! - Built-in crisp, high-contrast vector-rasterized sprites for all 24
//!   [`StandardCursorType`] shapes plus custom [`Bitmap`] and raw `RGBA8888` cursors.
//! - Exact coordinate, sprite-pixel, and hotspot rotation for
//!   `SurfaceOrientation::{Rotation0, Rotation90, Rotation180, Rotation270}` and HiDPI scaling.
//! - Atomic cursor plane commits (including optional `HOTSPOT_X`/`HOTSPOT_Y` and
//!   batching into primary page flips) with automatic fallback to legacy
//!   `drmModeSetCursor2` / `drmModeMoveCursor`.
//! - [`HardwareCursorPolicy`] support including `AutoHideOnTouch` for hybrid
//!   touch/pointer embedded HMIs, automotive clusters, and kiosks.

use super::drm_atomic::{AtomicPlaneState, DrmAtomicController};
use crate::{DrmOutputOptions, HardwareCursorPolicy};
use ferroui_geometry::{PixelPoint, PixelRect, PixelSize, Point, SurfaceOrientation};
use ferroui_graphics_contracts::platform::{AlphaFormat, PixelFormat};
use ferroui_rendering_contracts::media::imaging::Bitmap;
use ferroui_windowing_contracts::input::StandardCursorType;
use ferroui_windowing_contracts::platform::{ICursorFactory, ICursorImpl};
use std::any::Any;
use std::io;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

/// Premultiplied `ARGB8888` (little-endian `[B, G, R, A]` byte order, matching
/// `DRM_FORMAT_ARGB8888`) cursor image with hotspot coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorImageData {
    pub width: u32,
    pub height: u32,
    pub hotspot_x: i32,
    pub hotspot_y: i32,
    pub pixels_argb8888: Vec<u8>,
}

impl CursorImageData {
    /// Creates an empty transparent cursor image of `width × height`.
    pub fn transparent(width: u32, height: u32, hotspot_x: i32, hotspot_y: i32) -> Self {
        let len = (width as usize).saturating_mul(height as usize).saturating_mul(4);
        Self { width, height, hotspot_x, hotspot_y, pixels_argb8888: vec![0u8; len] }
    }

    /// Builds a premultiplied `ARGB8888` cursor image from straight (unpremultiplied) `RGBA8888` bytes.
    pub fn from_rgba8888(width: u32, height: u32, hotspot_x: i32, hotspot_y: i32, rgba: &[u8]) -> Self {
        let pixel_count = (width as usize).saturating_mul(height as usize);
        let mut out = vec![0u8; pixel_count * 4];
        let copy_pixels = pixel_count.min(rgba.len() / 4);
        for i in 0..copy_pixels {
            let r = rgba[i * 4] as u16;
            let g = rgba[i * 4 + 1] as u16;
            let b = rgba[i * 4 + 2] as u16;
            let a = rgba[i * 4 + 3] as u16;
            let pr = ((r * a + 127) / 255) as u8;
            let pg = ((g * a + 127) / 255) as u8;
            let pb = ((b * a + 127) / 255) as u8;
            out[i * 4] = pb;
            out[i * 4 + 1] = pg;
            out[i * 4 + 2] = pr;
            out[i * 4 + 3] = a as u8;
        }
        Self { width, height, hotspot_x, hotspot_y, pixels_argb8888: out }
    }

    /// Builds a premultiplied `ARGB8888` cursor image from `BGRA8888` bytes (premultiplied or straight).
    pub fn from_bgra8888(
        width: u32,
        height: u32,
        hotspot_x: i32,
        hotspot_y: i32,
        bgra: &[u8],
        premultiplied: bool,
    ) -> Self {
        let pixel_count = (width as usize).saturating_mul(height as usize);
        let mut out = vec![0u8; pixel_count * 4];
        let copy_pixels = pixel_count.min(bgra.len() / 4);
        if premultiplied {
            out[..copy_pixels * 4].copy_from_slice(&bgra[..copy_pixels * 4]);
        } else {
            for i in 0..copy_pixels {
                let b = bgra[i * 4] as u16;
                let g = bgra[i * 4 + 1] as u16;
                let r = bgra[i * 4 + 2] as u16;
                let a = bgra[i * 4 + 3] as u16;
                out[i * 4] = ((b * a + 127) / 255) as u8;
                out[i * 4 + 1] = ((g * a + 127) / 255) as u8;
                out[i * 4 + 2] = ((r * a + 127) / 255) as u8;
                out[i * 4 + 3] = a as u8;
            }
        }
        Self { width, height, hotspot_x, hotspot_y, pixels_argb8888: out }
    }

    /// Converts a FerroUI [`Bitmap`] and hotspot into a DRM hardware cursor image.
    pub fn from_bitmap(bitmap: &Bitmap, hotspot: PixelPoint) -> Option<Self> {
        let size = bitmap.pixel_size();
        if size.width <= 0 || size.height <= 0 {
            return None;
        }
        let width = size.width as u32;
        let height = size.height as u32;
        let stride = (width as i32).checked_mul(4)?;
        let mut raw = vec![0u8; (width as usize).checked_mul(height as usize)?.checked_mul(4)?];
        bitmap.copy_pixels(PixelRect::new(0, 0, size.width, size.height), &mut raw, stride);

        let format = bitmap.format().unwrap_or(PixelFormat::BGRA8888);
        let alpha = bitmap.alpha_format().unwrap_or(AlphaFormat::Premul);

        if format == PixelFormat::RGBA8888 {
            if alpha == AlphaFormat::Premul {
                for px in raw.as_chunks_mut::<4>().0 {
                    px.swap(0, 2);
                }
                Some(Self { width, height, hotspot_x: hotspot.x, hotspot_y: hotspot.y, pixels_argb8888: raw })
            } else {
                if alpha == AlphaFormat::Opaque {
                    for px in raw.as_chunks_mut::<4>().0 {
                        px[3] = 255;
                    }
                }
                Some(Self::from_rgba8888(width, height, hotspot.x, hotspot.y, &raw))
            }
        } else {
            if alpha == AlphaFormat::Opaque {
                for px in raw.as_chunks_mut::<4>().0 {
                    px[3] = 255;
                }
            }
            Some(Self::from_bgra8888(
                width,
                height,
                hotspot.x,
                hotspot.y,
                &raw,
                alpha == AlphaFormat::Premul,
            ))
        }
    }

    /// Rotates both cursor pixels and hotspot from logical scene orientation into physical
    /// scanout orientation (the exact inverse of `lib_input_backend::calibration_matrix`).
    pub fn rotated(&self, orientation: SurfaceOrientation) -> Self {
        if orientation == SurfaceOrientation::Rotation0 || self.width == 0 || self.height == 0 {
            return self.clone();
        }
        let w = self.width as usize;
        let h = self.height as usize;
        let (out_w, out_h) = match orientation {
            SurfaceOrientation::Rotation90 | SurfaceOrientation::Rotation270 => (h, w),
            SurfaceOrientation::Rotation0 | SurfaceOrientation::Rotation180 => (w, h),
        };
        let mut out = vec![0u8; out_w * out_h * 4];
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = match orientation {
                    SurfaceOrientation::Rotation0 => (x, y),
                    SurfaceOrientation::Rotation90 => (h - 1 - y, x),
                    SurfaceOrientation::Rotation180 => (w - 1 - x, h - 1 - y),
                    SurfaceOrientation::Rotation270 => (y, w - 1 - x),
                };
                let src_off = (y * w + x) * 4;
                let dst_off = (dy * out_w + dx) * 4;
                if src_off + 4 <= self.pixels_argb8888.len() && dst_off + 4 <= out.len() {
                    out[dst_off..dst_off + 4].copy_from_slice(&self.pixels_argb8888[src_off..src_off + 4]);
                }
            }
        }
        let (hx, hy) = match orientation {
            SurfaceOrientation::Rotation0 => (self.hotspot_x, self.hotspot_y),
            SurfaceOrientation::Rotation90 => (self.height as i32 - 1 - self.hotspot_y, self.hotspot_x),
            SurfaceOrientation::Rotation180 => (
                self.width as i32 - 1 - self.hotspot_x,
                self.height as i32 - 1 - self.hotspot_y,
            ),
            SurfaceOrientation::Rotation270 => (self.hotspot_y, self.width as i32 - 1 - self.hotspot_x),
        };
        Self {
            width: out_w as u32,
            height: out_h as u32,
            hotspot_x: hx,
            hotspot_y: hy,
            pixels_argb8888: out,
        }
    }

    /// Crops or clamps the image to fit inside `max_w × max_h`, keeping hotspot clamped in range.
    pub fn clamped_to(&self, max_w: u32, max_h: u32) -> Self {
        if self.width <= max_w && self.height <= max_h {
            let mut out = self.clone();
            out.hotspot_x = out.hotspot_x.clamp(0, out.width.saturating_sub(1) as i32);
            out.hotspot_y = out.hotspot_y.clamp(0, out.height.saturating_sub(1) as i32);
            return out;
        }
        let out_w = self.width.min(max_w);
        let out_h = self.height.min(max_h);
        let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
        for y in 0..out_h as usize {
            let src_start = y * (self.width as usize) * 4;
            let dst_start = y * (out_w as usize) * 4;
            let row_bytes = (out_w as usize) * 4;
            if src_start + row_bytes <= self.pixels_argb8888.len() {
                out[dst_start..dst_start + row_bytes]
                    .copy_from_slice(&self.pixels_argb8888[src_start..src_start + row_bytes]);
            }
        }
        Self {
            width: out_w,
            height: out_h,
            hotspot_x: self.hotspot_x.clamp(0, out_w.saturating_sub(1) as i32),
            hotspot_y: self.hotspot_y.clamp(0, out_h.saturating_sub(1) as i32),
            pixels_argb8888: out,
        }
    }

    /// Rasterizes a crisp, outlined built-in hardware cursor sprite for any [`StandardCursorType`].
    ///
    /// Returns `None` for [`StandardCursorType::None`] so callers hide the cursor plane.
    pub fn rasterize_standard(cursor_type: StandardCursorType, scale: f64, max_w: u32, max_h: u32) -> Option<Self> {
        if cursor_type == StandardCursorType::None {
            return None;
        }
        let clamped_scale = if scale.is_finite() && scale > 0.25 { scale.clamp(0.5, 3.0) } else { 1.0 };
        let base_size = (24.0 * clamped_scale).round() as u32;
        let dim = base_size.clamp(16, max_w.min(max_h).max(16));
        let mut canvas = SpriteCanvas::new(dim);
        let s = dim as f32 / 24.0;

        let (hx, hy) = match cursor_type {
            StandardCursorType::Arrow => {
                draw_pointer_arrow(&mut canvas, s);
                (1.0 * s, 1.0 * s)
            }
            StandardCursorType::AppStarting => {
                draw_pointer_arrow(&mut canvas, s);
                canvas.ring(17.5 * s, 17.5 * s, 4.0 * s, 2.0 * s);
                (1.0 * s, 1.0 * s)
            }
            StandardCursorType::Help => {
                draw_pointer_arrow(&mut canvas, s);
                canvas.ring(17.5 * s, 15.0 * s, 3.2 * s, 1.6 * s);
                canvas.disc(17.5 * s, 20.5 * s, 1.1 * s);
                (1.0 * s, 1.0 * s)
            }
            StandardCursorType::DragMove => {
                draw_pointer_arrow(&mut canvas, s);
                canvas.line(14.5 * s, 18.0 * s, 21.5 * s, 18.0 * s, 1.4 * s);
                canvas.line(18.0 * s, 14.5 * s, 18.0 * s, 21.5 * s, 1.4 * s);
                (1.0 * s, 1.0 * s)
            }
            StandardCursorType::DragCopy => {
                draw_pointer_arrow(&mut canvas, s);
                canvas.line(15.0 * s, 18.0 * s, 21.0 * s, 18.0 * s, 1.6 * s);
                canvas.line(18.0 * s, 15.0 * s, 18.0 * s, 21.0 * s, 1.6 * s);
                (1.0 * s, 1.0 * s)
            }
            StandardCursorType::DragLink => {
                draw_pointer_arrow(&mut canvas, s);
                canvas.line(15.0 * s, 20.5 * s, 20.5 * s, 15.0 * s, 1.6 * s);
                canvas.line(16.5 * s, 15.0 * s, 20.5 * s, 15.0 * s, 1.4 * s);
                canvas.line(20.5 * s, 15.0 * s, 20.5 * s, 19.0 * s, 1.4 * s);
                (1.0 * s, 1.0 * s)
            }
            StandardCursorType::Ibeam => {
                canvas.line(12.0 * s, 3.0 * s, 12.0 * s, 21.0 * s, 1.5 * s);
                canvas.line(8.0 * s, 3.0 * s, 16.0 * s, 3.0 * s, 1.5 * s);
                canvas.line(8.0 * s, 21.0 * s, 16.0 * s, 21.0 * s, 1.5 * s);
                (12.0 * s, 12.0 * s)
            }
            StandardCursorType::Cross => {
                canvas.line(3.0 * s, 12.0 * s, 21.0 * s, 12.0 * s, 1.5 * s);
                canvas.line(12.0 * s, 3.0 * s, 12.0 * s, 21.0 * s, 1.5 * s);
                (12.0 * s, 12.0 * s)
            }
            StandardCursorType::Wait => {
                canvas.ring(12.0 * s, 12.0 * s, 8.0 * s, 5.0 * s);
                canvas.line(12.0 * s, 12.0 * s, 12.0 * s, 6.5 * s, 1.5 * s);
                canvas.line(12.0 * s, 12.0 * s, 16.5 * s, 12.0 * s, 1.5 * s);
                (12.0 * s, 12.0 * s)
            }
            StandardCursorType::No => {
                canvas.ring(12.0 * s, 12.0 * s, 8.0 * s, 5.2 * s);
                canvas.line(6.5 * s, 6.5 * s, 17.5 * s, 17.5 * s, 2.0 * s);
                (12.0 * s, 12.0 * s)
            }
            StandardCursorType::UpArrow => {
                canvas.triangle((12.0 * s, 2.0 * s), (6.0 * s, 10.5 * s), (18.0 * s, 10.5 * s));
                canvas.line(12.0 * s, 9.5 * s, 12.0 * s, 21.0 * s, 2.4 * s);
                (12.0 * s, 2.0 * s)
            }
            StandardCursorType::Hand => {
                // Pointing index finger + palm silhouette.
                canvas.line(9.5 * s, 2.5 * s, 9.5 * s, 13.0 * s, 2.4 * s);
                canvas.line(12.5 * s, 8.0 * s, 12.5 * s, 14.5 * s, 2.0 * s);
                canvas.line(15.2 * s, 9.0 * s, 15.2 * s, 15.5 * s, 2.0 * s);
                canvas.line(17.8 * s, 10.5 * s, 17.8 * s, 16.5 * s, 1.8 * s);
                canvas.line(5.5 * s, 11.5 * s, 9.5 * s, 16.5 * s, 2.2 * s);
                canvas.disc(13.0 * s, 16.5 * s, 4.8 * s);
                (9.5 * s, 2.5 * s)
            }
            StandardCursorType::SizeWestEast | StandardCursorType::LeftSide | StandardCursorType::RightSide => {
                canvas.line(5.5 * s, 12.0 * s, 18.5 * s, 12.0 * s, 2.0 * s);
                canvas.triangle((2.0 * s, 12.0 * s), (7.5 * s, 7.5 * s), (7.5 * s, 16.5 * s));
                canvas.triangle((22.0 * s, 12.0 * s), (16.5 * s, 7.5 * s), (16.5 * s, 16.5 * s));
                (12.0 * s, 12.0 * s)
            }
            StandardCursorType::SizeNorthSouth | StandardCursorType::TopSide | StandardCursorType::BottomSide => {
                canvas.line(12.0 * s, 5.5 * s, 12.0 * s, 18.5 * s, 2.0 * s);
                canvas.triangle((12.0 * s, 2.0 * s), (7.5 * s, 7.5 * s), (16.5 * s, 7.5 * s));
                canvas.triangle((12.0 * s, 22.0 * s), (7.5 * s, 16.5 * s), (16.5 * s, 16.5 * s));
                (12.0 * s, 12.0 * s)
            }
            StandardCursorType::TopLeftCorner | StandardCursorType::BottomRightCorner => {
                canvas.line(5.5 * s, 5.5 * s, 18.5 * s, 18.5 * s, 2.0 * s);
                canvas.triangle((3.0 * s, 3.0 * s), (10.5 * s, 3.5 * s), (3.5 * s, 10.5 * s));
                canvas.triangle((21.0 * s, 21.0 * s), (13.5 * s, 20.5 * s), (20.5 * s, 13.5 * s));
                (12.0 * s, 12.0 * s)
            }
            StandardCursorType::TopRightCorner | StandardCursorType::BottomLeftCorner => {
                canvas.line(18.5 * s, 5.5 * s, 5.5 * s, 18.5 * s, 2.0 * s);
                canvas.triangle((21.0 * s, 3.0 * s), (13.5 * s, 3.5 * s), (20.5 * s, 10.5 * s));
                canvas.triangle((3.0 * s, 21.0 * s), (10.5 * s, 20.5 * s), (3.5 * s, 13.5 * s));
                (12.0 * s, 12.0 * s)
            }
            StandardCursorType::SizeAll => {
                canvas.line(5.5 * s, 12.0 * s, 18.5 * s, 12.0 * s, 1.8 * s);
                canvas.line(12.0 * s, 5.5 * s, 12.0 * s, 18.5 * s, 1.8 * s);
                canvas.triangle((2.0 * s, 12.0 * s), (6.8 * s, 8.5 * s), (6.8 * s, 15.5 * s));
                canvas.triangle((22.0 * s, 12.0 * s), (17.2 * s, 8.5 * s), (17.2 * s, 15.5 * s));
                canvas.triangle((12.0 * s, 2.0 * s), (8.5 * s, 6.8 * s), (15.5 * s, 6.8 * s));
                canvas.triangle((12.0 * s, 22.0 * s), (8.5 * s, 17.2 * s), (15.5 * s, 17.2 * s));
                (12.0 * s, 12.0 * s)
            }
            StandardCursorType::None => return None,
        };

        Some(canvas.finish_outlined(hx.round() as i32, hy.round() as i32))
    }
}

fn draw_pointer_arrow(canvas: &mut SpriteCanvas, s: f32) {
    // Crisp classic pointer triangle + stem.
    canvas.triangle((1.5 * s, 1.5 * s), (1.5 * s, 18.5 * s), (13.8 * s, 13.5 * s));
    canvas.triangle((1.5 * s, 18.5 * s), (6.8 * s, 14.2 * s), (13.8 * s, 13.5 * s));
    canvas.line(7.2 * s, 13.5 * s, 11.4 * s, 21.5 * s, 2.4 * s);
}

struct SpriteCanvas {
    dim: usize,
    mask: Vec<bool>,
}

impl SpriteCanvas {
    fn new(dim: u32) -> Self {
        let d = dim as usize;
        Self { dim: d, mask: vec![false; d * d] }
    }

    fn set(&mut self, x: i32, y: i32) {
        if x >= 0 && y >= 0 && (x as usize) < self.dim && (y as usize) < self.dim {
            self.mask[y as usize * self.dim + x as usize] = true;
        }
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32) {
        let r2 = r * r;
        let min_x = (cx - r).floor().max(0.0) as i32;
        let max_x = (cx + r).ceil().min((self.dim - 1) as f32) as i32;
        let min_y = (cy - r).floor().max(0.0) as i32;
        let max_y = (cy + r).ceil().min((self.dim - 1) as f32) as i32;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                if dx * dx + dy * dy <= r2 {
                    self.set(x, y);
                }
            }
        }
    }

    fn ring(&mut self, cx: f32, cy: f32, outer_r: f32, inner_r: f32) {
        let o2 = outer_r * outer_r;
        let i2 = inner_r * inner_r;
        let min_x = (cx - outer_r).floor().max(0.0) as i32;
        let max_x = (cx + outer_r).ceil().min((self.dim - 1) as f32) as i32;
        let min_y = (cy - outer_r).floor().max(0.0) as i32;
        let max_y = (cy + outer_r).ceil().min((self.dim - 1) as f32) as i32;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d2 = dx * dx + dy * dy;
                if d2 <= o2 && d2 >= i2 {
                    self.set(x, y);
                }
            }
        }
    }

    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32) {
        let r = (width * 0.5).max(0.6);
        let r2 = r * r;
        let min_x = (x0.min(x1) - r).floor().max(0.0) as i32;
        let max_x = (x0.max(x1) + r).ceil().min((self.dim - 1) as f32) as i32;
        let min_y = (y0.min(y1) - r).floor().max(0.0) as i32;
        let max_y = (y0.max(y1) + r).ceil().min((self.dim - 1) as f32) as i32;
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len2 = vx * vx + vy * vy;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let t = if len2 > 1e-6 {
                    (((px - x0) * vx + (py - y0) * vy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cx = x0 + vx * t;
                let cy = y0 + vy * t;
                let dx = px - cx;
                let dy = py - cy;
                if dx * dx + dy * dy <= r2 {
                    self.set(x, y);
                }
            }
        }
    }

    fn triangle(&mut self, a: (f32, f32), b: (f32, f32), c: (f32, f32)) {
        let min_x = a.0.min(b.0).min(c.0).floor().max(0.0) as i32;
        let max_x = a.0.max(b.0).max(c.0).ceil().min((self.dim - 1) as f32) as i32;
        let min_y = a.1.min(b.1).min(c.1).floor().max(0.0) as i32;
        let max_y = a.1.max(b.1).max(c.1).ceil().min((self.dim - 1) as f32) as i32;
        let edge = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| (r.0 - p.0) * (q.1 - p.1) - (r.1 - p.1) * (q.0 - p.0);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let p = (x as f32 + 0.5, y as f32 + 0.5);
                let e0 = edge(a, b, p);
                let e1 = edge(b, c, p);
                let e2 = edge(c, a, p);
                let all_pos = e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0;
                let all_neg = e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0;
                if all_pos || all_neg {
                    self.set(x, y);
                }
            }
        }
    }

    fn finish_outlined(self, hotspot_x: i32, hotspot_y: i32) -> CursorImageData {
        let d = self.dim;
        let mut pixels = vec![0u8; d * d * 4];
        for y in 0..d {
            for x in 0..d {
                let idx = y * d + x;
                let off = idx * 4;
                if self.mask[idx] {
                    // Crisp opaque white interior (BGRA premultiplied).
                    pixels[off] = 255;
                    pixels[off + 1] = 255;
                    pixels[off + 2] = 255;
                    pixels[off + 3] = 255;
                } else {
                    // 1px dark high-contrast outline around any filled pixel.
                    let mut neighbor_filled = false;
                    for ny in y.saturating_sub(1)..=(y + 1).min(d - 1) {
                        for nx in x.saturating_sub(1)..=(x + 1).min(d - 1) {
                            if self.mask[ny * d + nx] {
                                neighbor_filled = true;
                                break;
                            }
                        }
                        if neighbor_filled {
                            break;
                        }
                    }
                    if neighbor_filled {
                        pixels[off] = 24;
                        pixels[off + 1] = 20;
                        pixels[off + 2] = 16;
                        pixels[off + 3] = 255;
                    }
                }
            }
        }
        CursorImageData {
            width: d as u32,
            height: d as u32,
            hotspot_x: hotspot_x.clamp(0, (d as i32).saturating_sub(1)),
            hotspot_y: hotspot_y.clamp(0, (d as i32).saturating_sub(1)),
            pixels_argb8888: pixels,
        }
    }
}

/// Converts a logical top-level DIP cursor coordinate into physical KMS scanout pixels,
/// applying DPI `scaling` and the inverse of `calibration_matrix(orientation)`.
pub fn logical_to_physical_cursor_position(
    logical_pos: Point,
    scaling: f64,
    orientation: SurfaceOrientation,
    physical_resolution: PixelSize,
) -> (i32, i32) {
    let pw = physical_resolution.width.max(1);
    let ph = physical_resolution.height.max(1);
    let (scene_w, scene_h) = match orientation {
        SurfaceOrientation::Rotation90 | SurfaceOrientation::Rotation270 => (ph, pw),
        SurfaceOrientation::Rotation0 | SurfaceOrientation::Rotation180 => (pw, ph),
    };
    let s = if scaling.is_finite() && scaling > 0.0 { scaling } else { 1.0 };
    let lx = (logical_pos.x * s).round().clamp(0.0, (scene_w - 1) as f64) as i32;
    let ly = (logical_pos.y * s).round().clamp(0.0, (scene_h - 1) as f64) as i32;

    match orientation {
        SurfaceOrientation::Rotation0 => (lx, ly),
        SurfaceOrientation::Rotation90 => (pw - 1 - ly, lx),
        SurfaceOrientation::Rotation180 => (pw - 1 - lx, ph - 1 - ly),
        SurfaceOrientation::Rotation270 => (ly, ph - 1 - lx),
    }
}

/// Telemetry counters for the DRM/KMS hardware cursor plane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HardwareCursorStats {
    pub buffer_uploads: u64,
    pub atomic_commits: u64,
    pub legacy_set_calls: u64,
    pub legacy_move_calls: u64,
    pub touch_auto_hides: u64,
    pub pointer_reveals: u64,
}

/// Low-level KMS cursor buffer & plane operations, abstracted for unit testing without hardware.
pub(crate) trait CursorPlaneOps: Send + Sync {
    fn cursor_plane_id(&self) -> Option<u32>;
    fn supports_atomic_cursor(&self) -> bool;
    fn cursor_dimensions(&self) -> (u32, u32);
    fn alloc_cursor_buffer(&self, width: u32, height: u32) -> io::Result<u64>;
    fn upload_cursor_buffer(&self, slot_id: u64, argb8888: &[u8], src_width: u32, src_height: u32) -> io::Result<()>;
    fn free_cursor_buffer(&self, slot_id: u64);
    fn fb_id_for_slot(&self, slot_id: u64) -> Option<u32>;
    fn commit_cursor_atomic(&self, state: &AtomicPlaneState) -> io::Result<()>;
    fn commit_cursor_atomic_blocking(&self, state: &AtomicPlaneState) -> io::Result<()> {
        self.commit_cursor_atomic(state)
    }
    fn legacy_set_cursor(
        &self,
        slot_id: Option<u64>,
        width: u32,
        height: u32,
        hot_x: i32,
        hot_y: i32,
    ) -> io::Result<()>;
    fn legacy_move_cursor(&self, x: i32, y: i32) -> io::Result<()>;
}

#[derive(Clone)]
enum CursorShape {
    Standard(StandardCursorType),
    Custom(Arc<CursorImageData>),
    Hidden,
}

struct CursorState {
    policy: HardwareCursorPolicy,
    physical_resolution: PixelSize,
    scaling: f64,
    orientation: SurfaceOrientation,
    cursor_w: u32,
    cursor_h: u32,
    slots: [u64; 2],
    front_slot: usize,
    shape: CursorShape,
    logical_pos: Point,
    physical_pos: (i32, i32),
    active_hotspot_phys: (i32, i32),
    explicitly_hidden: bool,
    hidden_by_touch: bool,
    seen_pointer_input: bool,
    image_uploaded: bool,
    pending_atomic_state: Option<AtomicPlaneState>,
    stats: HardwareCursorStats,
}

impl CursorState {
    fn should_be_visible(&self) -> bool {
        if self.policy == HardwareCursorPolicy::Disabled
            || self.explicitly_hidden
            || matches!(self.shape, CursorShape::Hidden | CursorShape::Standard(StandardCursorType::None))
        {
            return false;
        }
        match self.policy {
            HardwareCursorPolicy::Disabled => false,
            HardwareCursorPolicy::AlwaysVisible => true,
            HardwareCursorPolicy::Auto => self.seen_pointer_input && !self.hidden_by_touch,
            HardwareCursorPolicy::AutoHideOnTouch => !self.hidden_by_touch,
        }
    }
}

/// Thread-safe DRM/KMS hardware cursor plane controller.
///
/// Manages double-buffered `ARGB8888` cursor buffers, shape rasterization,
/// orientation/HiDPI transforms, touch auto-hide policy, and both atomic cursor
/// plane updates and legacy `drmModeSetCursor2` / `drmModeMoveCursor` fallback.
pub struct DrmHardwareCursorController {
    ops: Arc<dyn CursorPlaneOps>,
    crtc_id: u32,
    state: Mutex<CursorState>,
}

impl DrmHardwareCursorController {
    /// Creates a hardware cursor controller bound to a live Linux DRM card and [`DrmAtomicController`].
    #[cfg(target_os = "linux")]
    pub fn new_linux(
        fd: i32,
        crtc_id: u32,
        atomic: Arc<DrmAtomicController>,
        physical_resolution: PixelSize,
        options: &DrmOutputOptions,
    ) -> io::Result<Arc<Self>> {
        let ops: Arc<dyn CursorPlaneOps> = Arc::new(linux_imp::LibDrmCursorPlaneOps::new(fd, crtc_id, atomic)?);
        Self::new_with_ops(ops, crtc_id, physical_resolution, options)
    }

    /// Creates a hardware cursor controller with an injected [`CursorPlaneOps`] implementation.
    pub(crate) fn new_with_ops(
        ops: Arc<dyn CursorPlaneOps>,
        crtc_id: u32,
        physical_resolution: PixelSize,
        options: &DrmOutputOptions,
    ) -> io::Result<Arc<Self>> {
        let policy = if !options.enable_hardware_cursor {
            HardwareCursorPolicy::Disabled
        } else {
            options.cursor_policy
        };
        let (cursor_w, cursor_h) = ops.cursor_dimensions();
        let (slot0, slot1) = if policy == HardwareCursorPolicy::Disabled {
            (0, 0)
        } else {
            let s0 = ops.alloc_cursor_buffer(cursor_w, cursor_h)?;
            let s1 = match ops.alloc_cursor_buffer(cursor_w, cursor_h) {
                Ok(s) => s,
                Err(err) => {
                    ops.free_cursor_buffer(s0);
                    return Err(err);
                }
            };
            (s0, s1)
        };

        let logical_size = super::drm_output::rotated_size(options.orientation, physical_resolution);
        let center_logical = Point::new(
            (logical_size.width as f64) / (2.0 * options.scaling.max(0.25)),
            (logical_size.height as f64) / (2.0 * options.scaling.max(0.25)),
        );
        let initial_phys = logical_to_physical_cursor_position(
            center_logical,
            options.scaling,
            options.orientation,
            physical_resolution,
        );

        let controller = Arc::new(Self {
            ops,
            crtc_id,
            state: Mutex::new(CursorState {
                policy,
                physical_resolution,
                scaling: options.scaling,
                orientation: options.orientation,
                cursor_w,
                cursor_h,
                slots: [slot0, slot1],
                front_slot: 0,
                shape: CursorShape::Standard(StandardCursorType::Arrow),
                logical_pos: center_logical,
                physical_pos: initial_phys,
                active_hotspot_phys: (0, 0),
                explicitly_hidden: false,
                hidden_by_touch: false,
                seen_pointer_input: matches!(policy, HardwareCursorPolicy::AlwaysVisible),
                image_uploaded: false,
                pending_atomic_state: None,
                stats: HardwareCursorStats::default(),
            }),
        });

        if policy != HardwareCursorPolicy::Disabled {
            let mut st = controller.state.lock().unwrap_or_else(PoisonError::into_inner);
            controller.upload_current_shape_locked(&mut st);
            controller.commit_locked(&mut st, true);
        }

        Ok(controller)
    }

    pub fn is_enabled(&self) -> bool {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).policy != HardwareCursorPolicy::Disabled
    }

    pub fn is_visible(&self) -> bool {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).should_be_visible()
    }

    pub fn policy(&self) -> HardwareCursorPolicy {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).policy
    }

    pub fn set_policy(&self, policy: HardwareCursorPolicy) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if st.policy == policy {
            return;
        }
        // Allocate cursor buffers lazily if transitioning out of Disabled.
        if st.policy == HardwareCursorPolicy::Disabled && policy != HardwareCursorPolicy::Disabled && st.slots[0] == 0 {
            if let Ok(s0) = self.ops.alloc_cursor_buffer(st.cursor_w, st.cursor_h) {
                if let Ok(s1) = self.ops.alloc_cursor_buffer(st.cursor_w, st.cursor_h) {
                    st.slots = [s0, s1];
                } else {
                    self.ops.free_cursor_buffer(s0);
                    return;
                }
            } else {
                return;
            }
        }
        st.policy = policy;
        if policy == HardwareCursorPolicy::AlwaysVisible {
            st.hidden_by_touch = false;
            st.seen_pointer_input = true;
        }
        if policy != HardwareCursorPolicy::Disabled && !st.image_uploaded {
            self.upload_current_shape_locked(&mut st);
        }
        self.commit_locked(&mut st, true);
    }

    pub fn set_scaling(&self, scaling: f64) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if (st.scaling - scaling).abs() < f64::EPSILON {
            return;
        }
        st.scaling = scaling;
        st.physical_pos = logical_to_physical_cursor_position(
            st.logical_pos,
            st.scaling,
            st.orientation,
            st.physical_resolution,
        );
        if matches!(st.shape, CursorShape::Standard(_)) && st.policy != HardwareCursorPolicy::Disabled {
            self.upload_current_shape_locked(&mut st);
        }
        self.commit_locked(&mut st, true);
    }

    pub fn set_orientation(&self, orientation: SurfaceOrientation) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if st.orientation == orientation {
            return;
        }
        st.orientation = orientation;
        st.physical_pos = logical_to_physical_cursor_position(
            st.logical_pos,
            st.scaling,
            st.orientation,
            st.physical_resolution,
        );
        if st.policy != HardwareCursorPolicy::Disabled {
            self.upload_current_shape_locked(&mut st);
        }
        self.commit_locked(&mut st, true);
    }

    pub fn set_physical_resolution(&self, resolution: PixelSize) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.physical_resolution = resolution;
        st.physical_pos = logical_to_physical_cursor_position(
            st.logical_pos,
            st.scaling,
            st.orientation,
            st.physical_resolution,
        );
        self.commit_locked(&mut st, false);
    }

    /// Sets the hardware cursor shape to one of the 24 [`StandardCursorType`] icons.
    pub fn set_standard_cursor(&self, cursor_type: StandardCursorType) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.shape = if cursor_type == StandardCursorType::None {
            CursorShape::Hidden
        } else {
            CursorShape::Standard(cursor_type)
        };
        if st.policy == HardwareCursorPolicy::Disabled {
            return;
        }
        self.upload_current_shape_locked(&mut st);
        self.commit_locked(&mut st, true);
    }

    /// Sets the hardware cursor shape to a custom premultiplied `ARGB8888` image + hotspot.
    pub fn set_custom_cursor(&self, image: CursorImageData) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.shape = CursorShape::Custom(Arc::new(image));
        if st.policy == HardwareCursorPolicy::Disabled {
            return;
        }
        self.upload_current_shape_locked(&mut st);
        self.commit_locked(&mut st, true);
    }

    /// Applies an [`ICursorImpl`] created by [`DrmCursorFactory`] (or resets to default arrow if `None`).
    pub fn set_cursor_impl(&self, cursor: Option<&dyn ICursorImpl>) {
        let Some(cursor) = cursor else {
            self.set_standard_cursor(StandardCursorType::Arrow);
            return;
        };
        if let Some(drm_cursor) = cursor.as_any().downcast_ref::<DrmCursorImpl>() {
            match &drm_cursor.descriptor {
                DrmCursorDescriptor::Standard(kind) => self.set_standard_cursor(*kind),
                DrmCursorDescriptor::Custom(image) => self.set_custom_cursor((**image).clone()),
            }
        }
    }

    /// Explicitly hides the hardware cursor plane regardless of pointer motion until [`show`](Self::show) is called.
    pub fn hide(&self) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if st.explicitly_hidden {
            return;
        }
        st.explicitly_hidden = true;
        self.commit_locked(&mut st, true);
    }

    /// Clears an explicit [`hide`](Self::hide) call and restores visibility according to policy.
    pub fn show(&self) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if !st.explicitly_hidden {
            return;
        }
        st.explicitly_hidden = false;
        if st.policy != HardwareCursorPolicy::Disabled && !st.image_uploaded {
            self.upload_current_shape_locked(&mut st);
        }
        self.commit_locked(&mut st, true);
    }

    /// Updates cursor position from a logical DIP pointer coordinate (mouse / pen / absolute pointer).
    ///
    /// Automatically reveals the cursor under [`HardwareCursorPolicy::Auto`] and
    /// [`HardwareCursorPolicy::AutoHideOnTouch`].
    pub fn set_logical_position(&self, pos: Point) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if st.policy == HardwareCursorPolicy::Disabled {
            return;
        }
        let was_visible = st.should_be_visible();
        st.logical_pos = pos;
        st.seen_pointer_input = true;
        if st.hidden_by_touch {
            st.hidden_by_touch = false;
            st.stats.pointer_reveals += 1;
        }
        st.physical_pos = logical_to_physical_cursor_position(
            st.logical_pos,
            st.scaling,
            st.orientation,
            st.physical_resolution,
        );
        let now_visible = st.should_be_visible();
        let buffer_changed = !was_visible && now_visible;
        if buffer_changed && !st.image_uploaded {
            self.upload_current_shape_locked(&mut st);
        }
        self.commit_locked(&mut st, buffer_changed);
    }

    /// Notifies the cursor controller that touch input arrived; hides the cursor under
    /// [`HardwareCursorPolicy::Auto`] and [`HardwareCursorPolicy::AutoHideOnTouch`].
    pub fn on_touch_input(&self) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(st.policy, HardwareCursorPolicy::Auto | HardwareCursorPolicy::AutoHideOnTouch)
            && !st.hidden_by_touch
        {
            st.hidden_by_touch = true;
            st.stats.touch_auto_hides += 1;
            self.commit_locked(&mut st, true);
        }
    }

    /// Consumes any pending atomic cursor plane state so a primary-plane flip can batch it
    /// into the same atomic commit.
    pub fn take_pending_atomic_state(&self) -> Option<AtomicPlaneState> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pending_atomic_state
            .take()
    }

    /// Restores a previously taken pending atomic cursor state if a batched flip failed, without
    /// overwriting any newer cursor movement that arrived in the meantime.
    pub fn restore_pending_atomic_state(&self, state: AtomicPlaneState) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if st.pending_atomic_state.is_none() {
            st.pending_atomic_state = Some(state);
        }
    }

    /// Returns a snapshot of the current desired atomic cursor plane state (for initial modesets
    /// or `DRM_MODE_ATOMIC_TEST_ONLY` validation).
    pub fn current_atomic_state(&self) -> Option<AtomicPlaneState> {
        let st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        self.build_atomic_state_locked(&st)
    }

    pub fn stats(&self) -> HardwareCursorStats {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).stats
    }

    pub fn physical_position(&self) -> (i32, i32) {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).physical_pos
    }

    fn build_atomic_state_locked(&self, st: &CursorState) -> Option<AtomicPlaneState> {
        let plane_id = self.ops.cursor_plane_id()?;
        if !st.should_be_visible() || !st.image_uploaded {
            return Some(AtomicPlaneState::disabled(plane_id));
        }
        let slot_id = st.slots[st.front_slot];
        let fb_id = self.ops.fb_id_for_slot(slot_id)?;
        let hx = st.active_hotspot_phys.0.clamp(0, st.cursor_w.saturating_sub(1) as i32);
        let hy = st.active_hotspot_phys.1.clamp(0, st.cursor_h.saturating_sub(1) as i32);
        let crtc_x = st.physical_pos.0.saturating_sub(hx);
        let crtc_y = st.physical_pos.1.saturating_sub(hy);
        let mut state = AtomicPlaneState::positioned(
            plane_id,
            self.crtc_id,
            fb_id,
            crtc_x,
            crtc_y,
            st.cursor_w,
            st.cursor_h,
        );
        state.hotspot = Some((hx, hy));
        Some(state)
    }

    fn upload_current_shape_locked(&self, st: &mut CursorState) {
        if st.slots[0] == 0 {
            return;
        }
        let logical_image = match &st.shape {
            CursorShape::Hidden => {
                st.image_uploaded = false;
                return;
            }
            CursorShape::Standard(kind) => {
                match CursorImageData::rasterize_standard(*kind, st.scaling, st.cursor_w, st.cursor_h) {
                    Some(img) => img,
                    None => {
                        st.image_uploaded = false;
                        return;
                    }
                }
            }
            CursorShape::Custom(img) => (**img).clone(),
        };

        let rotated = logical_image
            .rotated(st.orientation)
            .clamped_to(st.cursor_w, st.cursor_h);

        // Upload into the *back* slot so the currently scanned-out slot is never mutated mid-scanout.
        let back_slot = 1 - st.front_slot;
        let slot_id = st.slots[back_slot];
        if self
            .ops
            .upload_cursor_buffer(slot_id, &rotated.pixels_argb8888, rotated.width, rotated.height)
            .is_ok()
        {
            st.front_slot = back_slot;
            st.active_hotspot_phys = (rotated.hotspot_x, rotated.hotspot_y);
            st.image_uploaded = true;
            st.stats.buffer_uploads += 1;
        }
    }

    fn commit_locked(&self, st: &mut CursorState, buffer_or_visibility_changed: bool) {
        if self.ops.supports_atomic_cursor() {
            if let Some(atomic_state) = self.build_atomic_state_locked(st) {
                match self.ops.commit_cursor_atomic(&atomic_state) {
                    Ok(()) => {
                        st.stats.atomic_commits += 1;
                        st.pending_atomic_state = None;
                        return;
                    }
                    Err(err) => {
                        // Driver may return EBUSY while a primary flip is in flight; record the
                        // latest state so the next primary page flip batches it cleanly without
                        // issuing conflicting legacy cursor ioctls on an atomic client.
                        st.pending_atomic_state = Some(atomic_state);
                        if err.kind() == io::ErrorKind::WouldBlock || err.raw_os_error() == Some(libc::EBUSY) {
                            return;
                        }
                    }
                }
            }
        }

        // Legacy DRM cursor fallback (`drmModeSetCursor2` + `drmModeMoveCursor`).
        if !st.should_be_visible() || !st.image_uploaded {
            if buffer_or_visibility_changed && self.ops.legacy_set_cursor(None, 0, 0, 0, 0).is_ok() {
                st.stats.legacy_set_calls += 1;
            }
            return;
        }

        let slot_id = st.slots[st.front_slot];
        if buffer_or_visibility_changed
            && self
                .ops
                .legacy_set_cursor(
                    Some(slot_id),
                    st.cursor_w,
                    st.cursor_h,
                    st.active_hotspot_phys.0,
                    st.active_hotspot_phys.1,
                )
                .is_ok()
        {
            st.stats.legacy_set_calls += 1;
        }
        let move_x = st.physical_pos.0.saturating_sub(st.active_hotspot_phys.0);
        let move_y = st.physical_pos.1.saturating_sub(st.active_hotspot_phys.1);
        if self.ops.legacy_move_cursor(move_x, move_y).is_ok() {
            st.stats.legacy_move_calls += 1;
        }
    }
}

impl Drop for DrmHardwareCursorController {
    fn drop(&mut self) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.explicitly_hidden = true;
        let atomic_disabled = if let Some(plane_id) = self.ops.cursor_plane_id() {
            if self.ops.supports_atomic_cursor() {
                self.ops
                    .commit_cursor_atomic_blocking(&AtomicPlaneState::disabled(plane_id))
                    .is_ok()
            } else {
                false
            }
        } else {
            false
        };
        if !atomic_disabled {
            let _ = self.ops.legacy_set_cursor(None, 0, 0, 0, 0);
        }
        for slot in &mut st.slots {
            if *slot != 0 {
                self.ops.free_cursor_buffer(*slot);
                *slot = 0;
            }
        }
    }
}

#[derive(Clone)]
enum DrmCursorDescriptor {
    Standard(StandardCursorType),
    Custom(Arc<CursorImageData>),
}

/// Platform cursor handle backed by the DRM/KMS hardware cursor sprite pipeline.
pub struct DrmCursorImpl {
    descriptor: DrmCursorDescriptor,
}

impl DrmCursorImpl {
    pub fn standard(cursor_type: StandardCursorType) -> Self {
        Self { descriptor: DrmCursorDescriptor::Standard(cursor_type) }
    }

    pub fn custom(image: CursorImageData) -> Self {
        Self { descriptor: DrmCursorDescriptor::Custom(Arc::new(image)) }
    }
}

impl ICursorImpl for DrmCursorImpl {
    fn dispose(&self) {}

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// [`ICursorFactory`] implementation for DRM/KMS outputs with hardware cursor planes.
#[derive(Default)]
pub struct DrmCursorFactory;

impl ICursorFactory for DrmCursorFactory {
    fn get_cursor(&self, cursor_type: StandardCursorType) -> Rc<dyn ICursorImpl> {
        Rc::new(DrmCursorImpl::standard(cursor_type))
    }

    fn create_cursor(&self, cursor: &Bitmap, hot_spot: PixelPoint) -> Rc<dyn ICursorImpl> {
        match CursorImageData::from_bitmap(cursor, hot_spot) {
            Some(image) => Rc::new(DrmCursorImpl::custom(image)),
            None => Rc::new(DrmCursorImpl::standard(StandardCursorType::Arrow)),
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_imp {
    use super::*;
    use crate::output::drm::lib_drm::{
        drm_mode_create_dumb, drm_mode_destroy_dumb, gbm_color_formats, LibDrm, DRM_IOCTL_MODE_CREATE_DUMB,
        DRM_IOCTL_MODE_DESTROY_DUMB,
    };
    use crate::output::drm_scanout::{drm_mode_map_dumb, DRM_IOCTL_MODE_MAP_DUMB};
    use std::collections::HashMap;
    use std::ffi::c_void;

    struct DumbCursorBuffer {
        handle: u32,
        fb_id: u32,
        width: u32,
        height: u32,
        pitch: u32,
        size: usize,
        mapped: usize,
    }

    pub(crate) struct LibDrmCursorPlaneOps {
        fd: i32,
        crtc_id: u32,
        lib: &'static LibDrm,
        atomic: Arc<DrmAtomicController>,
        buffers: Mutex<HashMap<u64, DumbCursorBuffer>>,
        next_slot: Mutex<u64>,
    }

    impl LibDrmCursorPlaneOps {
        pub(crate) fn new(fd: i32, crtc_id: u32, atomic: Arc<DrmAtomicController>) -> io::Result<Self> {
            Ok(Self {
                fd,
                crtc_id,
                lib: LibDrm::get()?,
                atomic,
                buffers: Mutex::new(HashMap::new()),
                next_slot: Mutex::new(1),
            })
        }
    }

    impl CursorPlaneOps for LibDrmCursorPlaneOps {
        fn cursor_plane_id(&self) -> Option<u32> {
            self.atomic.cursor_plane().map(|p| p.plane_id)
        }

        fn supports_atomic_cursor(&self) -> bool {
            self.atomic.is_atomic()
                && self
                    .atomic
                    .cursor_plane()
                    .is_some_and(|p| p.props.has_required_atomic_props())
        }

        fn cursor_dimensions(&self) -> (u32, u32) {
            let caps = self.atomic.capabilities();
            (caps.cursor_width.clamp(32, 256), caps.cursor_height.clamp(32, 256))
        }

        fn alloc_cursor_buffer(&self, width: u32, height: u32) -> io::Result<u64> {
            let mut create = drm_mode_create_dumb {
                height,
                width,
                bpp: 32,
                flags: 0,
                handle: 0,
                pitch: 0,
                size: 0,
            };
            // SAFETY: open DRM card fd and stack `drm_mode_create_dumb` struct.
            let rc = unsafe { libc::ioctl(self.fd, DRM_IOCTL_MODE_CREATE_DUMB as _, &mut create) };
            if rc < 0 {
                return Err(io::Error::last_os_error());
            }

            let mut map = drm_mode_map_dumb { handle: create.handle, pad: 0, offset: 0 };
            // SAFETY: open DRM card fd and valid dumb buffer handle.
            let rc = unsafe { libc::ioctl(self.fd, DRM_IOCTL_MODE_MAP_DUMB as _, &mut map) };
            if rc < 0 {
                let err = io::Error::last_os_error();
                let mut destroy = drm_mode_destroy_dumb { handle: create.handle };
                // SAFETY: destroying the dumb buffer we created above on error.
                unsafe { libc::ioctl(self.fd, DRM_IOCTL_MODE_DESTROY_DUMB as _, &mut destroy) };
                return Err(err);
            }

            let size = create.size as usize;
            // SAFETY: mapping the dumb buffer returned by `DRM_IOCTL_MODE_MAP_DUMB`.
            let ptr = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    size,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    self.fd,
                    map.offset as libc::off_t,
                )
            };
            if ptr == libc::MAP_FAILED {
                let err = io::Error::last_os_error();
                let mut destroy = drm_mode_destroy_dumb { handle: create.handle };
                // SAFETY: destroying the dumb buffer we created above on error.
                unsafe { libc::ioctl(self.fd, DRM_IOCTL_MODE_DESTROY_DUMB as _, &mut destroy) };
                return Err(err);
            }

            // Clear buffer to transparent immediately.
            // SAFETY: `ptr` is a valid read/write mmap of `size` bytes.
            unsafe {
                std::ptr::write_bytes(ptr.cast::<u8>(), 0, size);
            }

            let handles = [create.handle, 0, 0, 0];
            let pitches = [create.pitch, 0, 0, 0];
            let offsets = [0u32; 4];
            let mut fb_id = 0u32;
            // SAFETY: open DRM fd and 4-element arrays for ARGB8888 framebuffer creation.
            let fb_rc = unsafe {
                self.lib.drm_mode_add_fb2(
                    self.fd,
                    width,
                    height,
                    gbm_color_formats::GBM_FORMAT_ARGB8888,
                    &handles,
                    &pitches,
                    &offsets,
                    &mut fb_id,
                    0,
                )
            };
            if fb_rc != 0 {
                // Legacy cursor path can still use `bo_handle` directly even without `fb_id`.
                fb_id = 0;
            }

            let mut next = self.next_slot.lock().unwrap_or_else(PoisonError::into_inner);
            let slot_id = *next;
            *next += 1;
            self.buffers.lock().unwrap_or_else(PoisonError::into_inner).insert(
                slot_id,
                DumbCursorBuffer {
                    handle: create.handle,
                    fb_id,
                    width,
                    height,
                    pitch: create.pitch,
                    size,
                    mapped: ptr as usize,
                },
            );
            Ok(slot_id)
        }

        fn upload_cursor_buffer(
            &self,
            slot_id: u64,
            argb8888: &[u8],
            src_width: u32,
            src_height: u32,
        ) -> io::Result<()> {
            let buffers = self.buffers.lock().unwrap_or_else(PoisonError::into_inner);
            let buf = buffers
                .get(&slot_id)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "cursor buffer slot not found"))?;
            // SAFETY: `buf.mapped` points to `buf.size` writable bytes owned by this buffer entry.
            let dst = unsafe { std::slice::from_raw_parts_mut(buf.mapped as *mut u8, buf.size) };
            dst.fill(0);

            let copy_w = src_width.min(buf.width) as usize;
            let copy_h = src_height.min(buf.height) as usize;
            let src_pitch = (src_width as usize) * 4;
            let dst_pitch = buf.pitch as usize;
            let row_bytes = copy_w * 4;

            for y in 0..copy_h {
                let src_start = y * src_pitch;
                let dst_start = y * dst_pitch;
                if src_start + row_bytes <= argb8888.len() && dst_start + row_bytes <= dst.len() {
                    dst[dst_start..dst_start + row_bytes]
                        .copy_from_slice(&argb8888[src_start..src_start + row_bytes]);
                }
            }
            Ok(())
        }

        fn free_cursor_buffer(&self, slot_id: u64) {
            let Some(buf) = self.buffers.lock().unwrap_or_else(PoisonError::into_inner).remove(&slot_id) else {
                return;
            };
            // SAFETY: tearing down mmap, optional DRM framebuffer, and dumb buffer once.
            unsafe {
                if buf.mapped != 0 {
                    libc::munmap(buf.mapped as *mut c_void, buf.size);
                }
                if buf.fb_id != 0 {
                    self.lib.drm_mode_rm_fb(self.fd, buf.fb_id);
                }
                let mut destroy = drm_mode_destroy_dumb { handle: buf.handle };
                libc::ioctl(self.fd, DRM_IOCTL_MODE_DESTROY_DUMB as _, &mut destroy);
            }
        }

        fn fb_id_for_slot(&self, slot_id: u64) -> Option<u32> {
            let buffers = self.buffers.lock().unwrap_or_else(PoisonError::into_inner);
            buffers.get(&slot_id).and_then(|b| (b.fb_id != 0).then_some(b.fb_id))
        }

        fn commit_cursor_atomic(&self, state: &AtomicPlaneState) -> io::Result<()> {
            self.atomic.commit_cursor_plane(state)
        }

        fn commit_cursor_atomic_blocking(&self, state: &AtomicPlaneState) -> io::Result<()> {
            self.atomic.commit_cursor_plane_blocking(state)
        }

        fn legacy_set_cursor(
            &self,
            slot_id: Option<u64>,
            width: u32,
            height: u32,
            hot_x: i32,
            hot_y: i32,
        ) -> io::Result<()> {
            let bo_handle = match slot_id {
                Some(id) => self
                    .buffers
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get(&id)
                    .map(|b| b.handle)
                    .unwrap_or(0),
                None => 0,
            };
            // SAFETY: valid DRM fd, CRTC ID, and dumb buffer handle (or 0 to hide cursor).
            let rc = unsafe {
                self.lib
                    .drm_mode_set_cursor2(self.fd, self.crtc_id, bo_handle, width, height, hot_x, hot_y)
            };
            if rc != 0 {
                return Err(io::Error::other(format!("drmModeSetCursor2 failed ({rc})")));
            }
            Ok(())
        }

        fn legacy_move_cursor(&self, x: i32, y: i32) -> io::Result<()> {
            // SAFETY: valid DRM fd and CRTC ID.
            let rc = unsafe { self.lib.drm_mode_move_cursor(self.fd, self.crtc_id, x, y) };
            if rc != 0 {
                return Err(io::Error::other(format!("drmModeMoveCursor failed ({rc})")));
            }
            Ok(())
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    pub(crate) struct MockCursorState {
        pub atomic_supported: bool,
        pub cursor_plane_id: Option<u32>,
        pub cursor_dims: (u32, u32),
        pub fail_atomic_once: bool,
        pub next_slot: u64,
        pub slots: HashMap<u64, (u32, Vec<u8>)>,
        pub freed_slots: Vec<u64>,
        pub atomic_commits: Vec<AtomicPlaneState>,
        pub legacy_sets: Vec<(Option<u64>, u32, u32, i32, i32)>,
        pub legacy_moves: Vec<(i32, i32)>,
    }

    pub(crate) struct MockCursorPlaneOps {
        pub state: Mutex<MockCursorState>,
    }

    impl MockCursorPlaneOps {
        pub(crate) fn new(atomic_supported: bool) -> Arc<Self> {
            Arc::new(Self {
                state: Mutex::new(MockCursorState {
                    atomic_supported,
                    cursor_plane_id: atomic_supported.then_some(32),
                    cursor_dims: (64, 64),
                    next_slot: 1,
                    ..Default::default()
                }),
            })
        }
    }

    impl CursorPlaneOps for MockCursorPlaneOps {
        fn cursor_plane_id(&self) -> Option<u32> {
            self.state.lock().unwrap().cursor_plane_id
        }

        fn supports_atomic_cursor(&self) -> bool {
            self.state.lock().unwrap().atomic_supported
        }

        fn cursor_dimensions(&self) -> (u32, u32) {
            self.state.lock().unwrap().cursor_dims
        }

        fn alloc_cursor_buffer(&self, width: u32, height: u32) -> io::Result<u64> {
            let mut st = self.state.lock().unwrap();
            let id = st.next_slot;
            st.next_slot += 1;
            let fb_id = 700 + id as u32;
            st.slots.insert(id, (fb_id, vec![0u8; (width * height * 4) as usize]));
            Ok(id)
        }

        fn upload_cursor_buffer(
            &self,
            slot_id: u64,
            argb8888: &[u8],
            _src_width: u32,
            _src_height: u32,
        ) -> io::Result<()> {
            let mut st = self.state.lock().unwrap();
            let entry = st
                .slots
                .get_mut(&slot_id)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "missing slot"))?;
            entry.1 = argb8888.to_vec();
            Ok(())
        }

        fn free_cursor_buffer(&self, slot_id: u64) {
            let mut st = self.state.lock().unwrap();
            st.slots.remove(&slot_id);
            st.freed_slots.push(slot_id);
        }

        fn fb_id_for_slot(&self, slot_id: u64) -> Option<u32> {
            self.state.lock().unwrap().slots.get(&slot_id).map(|(fb, _)| *fb)
        }

        fn commit_cursor_atomic(&self, state: &AtomicPlaneState) -> io::Result<()> {
            let mut st = self.state.lock().unwrap();
            if st.fail_atomic_once {
                st.fail_atomic_once = false;
                return Err(io::Error::new(io::ErrorKind::WouldBlock, "EBUSY"));
            }
            st.atomic_commits.push(state.clone());
            Ok(())
        }

        fn legacy_set_cursor(
            &self,
            slot_id: Option<u64>,
            width: u32,
            height: u32,
            hot_x: i32,
            hot_y: i32,
        ) -> io::Result<()> {
            self.state
                .lock()
                .unwrap()
                .legacy_sets
                .push((slot_id, width, height, hot_x, hot_y));
            Ok(())
        }

        fn legacy_move_cursor(&self, x: i32, y: i32) -> io::Result<()> {
            self.state.lock().unwrap().legacy_moves.push((x, y));
            Ok(())
        }
    }

    #[test]
    fn rasterizes_all_standard_cursors_with_high_contrast_pixels() {
        let visible_types = [
            StandardCursorType::Arrow,
            StandardCursorType::Ibeam,
            StandardCursorType::Wait,
            StandardCursorType::Cross,
            StandardCursorType::UpArrow,
            StandardCursorType::SizeWestEast,
            StandardCursorType::SizeNorthSouth,
            StandardCursorType::SizeAll,
            StandardCursorType::No,
            StandardCursorType::Hand,
            StandardCursorType::AppStarting,
            StandardCursorType::Help,
            StandardCursorType::TopSide,
            StandardCursorType::BottomSide,
            StandardCursorType::LeftSide,
            StandardCursorType::RightSide,
            StandardCursorType::TopLeftCorner,
            StandardCursorType::TopRightCorner,
            StandardCursorType::BottomLeftCorner,
            StandardCursorType::BottomRightCorner,
            StandardCursorType::DragMove,
            StandardCursorType::DragCopy,
            StandardCursorType::DragLink,
        ];
        for kind in visible_types {
            let img = CursorImageData::rasterize_standard(kind, 1.5, 64, 64).unwrap();
            assert_eq!(img.width, 36);
            assert_eq!(img.height, 36);
            assert!(img.hotspot_x >= 0 && img.hotspot_x < img.width as i32);
            assert!(img.hotspot_y >= 0 && img.hotspot_y < img.height as i32);
            let opaque_pixels = img.pixels_argb8888.chunks_exact(4).filter(|p| p[3] == 255).count();
            assert!(opaque_pixels > 20, "cursor {kind:?} should draw visible pixels");
        }
        assert!(CursorImageData::rasterize_standard(StandardCursorType::None, 1.0, 64, 64).is_none());
    }

    #[test]
    fn rotates_cursor_position_pixels_and_hotspot_across_all_orientations() {
        let phys = PixelSize::new(800, 600);
        assert_eq!(
            logical_to_physical_cursor_position(Point::new(10.0, 20.0), 2.0, SurfaceOrientation::Rotation0, phys),
            (20, 40)
        );
        // Rotation90: logical top-left (0, 0) maps to physical top-right (799, 0).
        assert_eq!(
            logical_to_physical_cursor_position(Point::new(0.0, 0.0), 1.0, SurfaceOrientation::Rotation90, phys),
            (799, 0)
        );
        // Rotation180: logical top-left (0, 0) maps to physical bottom-right (799, 599).
        assert_eq!(
            logical_to_physical_cursor_position(Point::new(0.0, 0.0), 1.0, SurfaceOrientation::Rotation180, phys),
            (799, 599)
        );
        // Rotation270: logical top-left (0, 0) maps to physical bottom-left (0, 599).
        assert_eq!(
            logical_to_physical_cursor_position(Point::new(0.0, 0.0), 1.0, SurfaceOrientation::Rotation270, phys),
            (0, 599)
        );

        // 4x2 sprite with a marked pixel at (1, 0) and hotspot (1, 0).
        let mut img = CursorImageData::transparent(4, 2, 1, 0);
        img.pixels_argb8888[4..8].copy_from_slice(&[10, 20, 30, 255]);
        let r90 = img.rotated(SurfaceOrientation::Rotation90);
        assert_eq!((r90.width, r90.height), (2, 4));
        assert_eq!((r90.hotspot_x, r90.hotspot_y), (1, 1));
        let off = (1 * 2 + 1) * 4;
        assert_eq!(&r90.pixels_argb8888[off..off + 4], &[10, 20, 30, 255]);
        let r180 = img.rotated(SurfaceOrientation::Rotation180);
        assert_eq!((r180.hotspot_x, r180.hotspot_y), (2, 1));
        let r270 = img.rotated(SurfaceOrientation::Rotation270);
        assert_eq!((r270.hotspot_x, r270.hotspot_y), (0, 2));
    }

    #[test]
    fn atomic_cursor_controller_double_buffers_auto_hides_on_touch_and_cleans_up() {
        let ops = MockCursorPlaneOps::new(true);
        let opts = DrmOutputOptions {
            cursor_policy: HardwareCursorPolicy::Auto,
            scaling: 1.0,
            ..Default::default()
        };
        let ctrl = DrmHardwareCursorController::new_with_ops(ops.clone(), 10, PixelSize::new(1920, 1080), &opts)
            .unwrap();

        // Under Auto policy, cursor stays hidden until first pointer event.
        assert!(!ctrl.is_visible());

        // Pointer movement reveals cursor on atomic plane 32.
        ctrl.set_logical_position(Point::new(100.0, 200.0));
        assert!(ctrl.is_visible());
        assert_eq!(ctrl.physical_position(), (100, 200));

        // Changing cursor shape alternates double-buffered FB slots (702 -> 701).
        let fb_before = ops.state.lock().unwrap().atomic_commits.last().unwrap().fb_id;
        ctrl.set_standard_cursor(StandardCursorType::Hand);
        let fb_after = ops.state.lock().unwrap().atomic_commits.last().unwrap().fb_id;
        assert_ne!(fb_before, fb_after);

        // Touch input hides cursor; subsequent pointer motion reveals it again.
        ctrl.on_touch_input();
        assert!(!ctrl.is_visible());
        assert_eq!(ops.state.lock().unwrap().atomic_commits.last().unwrap().fb_id, 0);
        ctrl.set_logical_position(Point::new(120.0, 220.0));
        assert!(ctrl.is_visible());
        assert_eq!(ctrl.stats().touch_auto_hides, 1);
        assert_eq!(ctrl.stats().pointer_reveals, 1);

        // Simulate EBUSY during primary flip -> pending atomic state is queued for flip batching
        // without issuing conflicting legacy cursor ioctls.
        ops.state.lock().unwrap().fail_atomic_once = true;
        ctrl.set_logical_position(Point::new(150.0, 250.0));
        {
            let st = ops.state.lock().unwrap();
            assert!(st.legacy_sets.is_empty(), "atomic EBUSY must not fall back to legacy SetCursor");
            assert!(st.legacy_moves.is_empty(), "atomic EBUSY must not fall back to legacy MoveCursor");
        }
        let pending = ctrl.take_pending_atomic_state().expect("EBUSY should leave pending atomic cursor state");
        assert_eq!(pending.plane_id, 32);
        assert!(ctrl.take_pending_atomic_state().is_none());
        // Restoring pending state works when no newer move arrived.
        ctrl.restore_pending_atomic_state(pending.clone());
        assert_eq!(ctrl.take_pending_atomic_state(), Some(pending));

        drop(ctrl);
        let st = ops.state.lock().unwrap();
        assert_eq!(st.freed_slots.len(), 2);
        assert_eq!(st.atomic_commits.last().unwrap().fb_id, 0);
        assert!(st.legacy_sets.is_empty(), "blocking atomic disable on Drop should not call legacy SetCursor");
    }

    #[test]
    fn legacy_cursor_controller_uses_set_cursor2_and_move_cursor() {
        let ops = MockCursorPlaneOps::new(false);
        let opts = DrmOutputOptions {
            cursor_policy: HardwareCursorPolicy::AlwaysVisible,
            ..Default::default()
        };
        let ctrl =
            DrmHardwareCursorController::new_with_ops(ops.clone(), 10, PixelSize::new(1280, 720), &opts).unwrap();
        assert!(ctrl.is_visible());

        ctrl.set_logical_position(Point::new(50.0, 60.0));
        ctrl.set_custom_cursor(CursorImageData::from_rgba8888(4, 4, 2, 2, &[255; 64]));
        assert_eq!(ctrl.stats().legacy_set_calls, 2);
        assert!(ctrl.stats().legacy_move_calls >= 2);
    }
}
