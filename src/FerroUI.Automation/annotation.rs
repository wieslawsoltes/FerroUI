//! Pure-Rust RGBA screenshot manipulation, visual annotations, and pixel diffing.

use crate::error::{AutomationError, Result};
use crate::protocol::{PointF, RectF};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Cursor;
use std::path::Path;

/// 32-bit RGBA color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const RED: Self = Self::rgb(239, 68, 68);
    pub const GREEN: Self = Self::rgb(34, 197, 94);
    pub const BLUE: Self = Self::rgb(59, 130, 246);
    pub const AMBER: Self = Self::rgb(245, 158, 11);
    pub const PURPLE: Self = Self::rgb(168, 85, 247);
    pub const CYAN: Self = Self::rgb(6, 182, 212);
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    pub const BLACK: Self = Self::rgb(15, 23, 42);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// Parses named colors (`red`, `green`, `blue`, `amber`, `purple`, `cyan`, `white`, `black`)
    /// or hex (`#RRGGBB` / `#RRGGBBAA`).
    pub fn parse(name: &str) -> Result<Self> {
        let s = name.trim().to_ascii_lowercase();
        match s.as_str() {
            "red" => return Ok(Self::RED),
            "green" => return Ok(Self::GREEN),
            "blue" => return Ok(Self::BLUE),
            "amber" | "yellow" | "orange" => return Ok(Self::AMBER),
            "purple" | "magenta" => return Ok(Self::PURPLE),
            "cyan" | "teal" => return Ok(Self::CYAN),
            "white" => return Ok(Self::WHITE),
            "black" => return Ok(Self::BLACK),
            _ => {}
        }
        if let Some(hex) = s.strip_prefix('#') {
            if hex.len() == 6 || hex.len() == 8 {
                let r = u8::from_str_radix(&hex[0..2], 16)
                    .map_err(|_| AutomationError::invalid_input(format!("invalid hex color '{name}'")))?;
                let g = u8::from_str_radix(&hex[2..4], 16)
                    .map_err(|_| AutomationError::invalid_input(format!("invalid hex color '{name}'")))?;
                let b = u8::from_str_radix(&hex[4..6], 16)
                    .map_err(|_| AutomationError::invalid_input(format!("invalid hex color '{name}'")))?;
                let a = if hex.len() == 8 {
                    u8::from_str_radix(&hex[6..8], 16)
                        .map_err(|_| AutomationError::invalid_input(format!("invalid hex color '{name}'")))?
                } else {
                    255
                };
                return Ok(Self::new(r, g, b, a));
            }
        }
        Err(AutomationError::invalid_input(format!("unknown color '{name}'")))
    }
}

/// Declarative visual overlay drawn onto a captured screenshot or video frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Annotation {
    /// Highlight rectangle with optional callout badge label.
    Box {
        rect: RectF,
        label: Option<String>,
        color: Rgba,
        thickness: u32,
    },
    /// Dim the entire frame outside `rect` and highlight `rect` with a bright outline.
    Spotlight {
        rect: RectF,
        label: Option<String>,
        color: Rgba,
    },
    /// Concentric ripple ring showing a mouse click or touch tap point.
    Ripple {
        point: PointF,
        label: Option<String>,
        color: Rgba,
        radius: f64,
    },
    /// Directed arrow from `from` to `to` (drag, swipe, or focus movement).
    Arrow {
        from: PointF,
        to: PointF,
        label: Option<String>,
        color: Rgba,
    },
    /// Multi-point stroke trail (pen/stylus or multi-touch gesture path).
    Path {
        points: Vec<PointF>,
        color: Rgba,
    },
    /// Full-width HUD banner at the top or bottom of the frame.
    Banner {
        text: String,
        bottom: bool,
        background: Rgba,
        foreground: Rgba,
    },
}

/// Decoded RGBA8 image buffer supporting fast cropping, annotations, pixel diffing, and PNG I/O.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageBuffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Result of comparing two screenshots pixel by pixel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PixelDiff {
    pub width: u32,
    pub height: u32,
    pub total_pixels: u64,
    pub differing_pixels: u64,
    pub diff_ratio: f64,
    pub max_channel_delta: u8,
    pub diff_bounds: Option<RectF>,
}

impl ImageBuffer {
    /// Creates a solid-color RGBA8 image.
    pub fn solid(width: u32, height: u32, color: Rgba) -> Self {
        let len = (width as usize) * (height as usize) * 4;
        let mut pixels = Vec::with_capacity(len);
        for _ in 0..(width as usize) * (height as usize) {
            pixels.extend_from_slice(&[color.r, color.g, color.b, color.a]);
        }
        Self { width, height, pixels }
    }

    /// Decodes a PNG byte slice into an RGBA8 `ImageBuffer`.
    pub fn from_png(bytes: &[u8]) -> Result<Self> {
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder
            .read_info()
            .map_err(|e| AutomationError::io(format!("PNG decode header failed: {e}")))?;
        let buf_size = reader
            .output_buffer_size()
            .ok_or_else(|| AutomationError::io("PNG output buffer size overflow"))?;
        let mut raw = vec![0u8; buf_size];
        let info = reader
            .next_frame(&mut raw)
            .map_err(|e| AutomationError::io(format!("PNG decode frame failed: {e}")))?;
        raw.truncate(info.buffer_size());

        let width = info.width;
        let height = info.height;
        let pixel_count = (width as usize) * (height as usize);
        let pixels = match info.color_type {
            png::ColorType::Rgba => raw,
            png::ColorType::Rgb => {
                let mut out = Vec::with_capacity(pixel_count * 4);
                for px in raw.as_chunks::<3>().0 {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
                out
            }
            png::ColorType::GrayscaleAlpha => {
                let mut out = Vec::with_capacity(pixel_count * 4);
                for px in raw.as_chunks::<2>().0 {
                    out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
                out
            }
            png::ColorType::Grayscale => {
                let mut out = Vec::with_capacity(pixel_count * 4);
                for &g in &raw {
                    out.extend_from_slice(&[g, g, g, 255]);
                }
                out
            }
            other => {
                return Err(AutomationError::io(format!(
                    "unsupported PNG color type {other:?}"
                )));
            }
        };
        Ok(Self { width, height, pixels })
    }

    /// Encodes this buffer as PNG bytes.
    pub fn to_png(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder
                .write_header()
                .map_err(|e| AutomationError::io(format!("PNG encode header failed: {e}")))?;
            writer
                .write_image_data(&self.pixels)
                .map_err(|e| AutomationError::io(format!("PNG encode data failed: {e}")))?;
        }
        Ok(out)
    }

    /// Writes this image to disk as a PNG file, creating parent directories if needed.
    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, self.to_png()?)?;
        Ok(())
    }

    /// Crops a sub-rectangle clamped to the image bounds.
    pub fn crop(&self, rect: RectF) -> Self {
        let x0 = (rect.x.floor().max(0.0) as u32).min(self.width);
        let y0 = (rect.y.floor().max(0.0) as u32).min(self.height);
        let x1 = (rect.right().ceil().max(0.0) as u32).min(self.width);
        let y1 = (rect.bottom().ceil().max(0.0) as u32).min(self.height);
        let w = x1.saturating_sub(x0).max(1).min(self.width.saturating_sub(x0));
        let h = y1.saturating_sub(y0).max(1).min(self.height.saturating_sub(y0));
        let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
        for row in 0..h {
            let src_start = (((y0 + row) * self.width + x0) * 4) as usize;
            let dst_start = ((row * w) * 4) as usize;
            let bytes = (w as usize) * 4;
            out[dst_start..dst_start + bytes].copy_from_slice(&self.pixels[src_start..src_start + bytes]);
        }
        Self {
            width: w,
            height: h,
            pixels: out,
        }
    }

    /// Counts distinct RGB colors across a grid sample (fast non-blank render check).
    pub fn sampled_distinct_colors(&self) -> usize {
        if self.width == 0 || self.height == 0 {
            return 0;
        }
        let step_x = (self.width / 64).max(1);
        let step_y = (self.height / 64).max(1);
        let mut set = HashSet::new();
        let mut y = 0;
        while y < self.height {
            let mut x = 0;
            while x < self.width {
                let idx = ((y * self.width + x) * 4) as usize;
                set.insert([self.pixels[idx], self.pixels[idx + 1], self.pixels[idx + 2]]);
                x += step_x;
            }
            y += step_y;
        }
        set.len()
    }

    /// Compares `self` against `other` with per-channel tolerance and produces a diff image highlighting changed pixels in magenta.
    pub fn diff(&self, other: &Self, channel_tolerance: u8) -> Result<(PixelDiff, ImageBuffer)> {
        if self.width != other.width || self.height != other.height {
            return Err(AutomationError::assertion(format!(
                "screenshot dimension mismatch: {}x{} vs {}x{}",
                self.width, self.height, other.width, other.height
            )));
        }
        let mut diff_img = Self::solid(self.width, self.height, Rgba::BLACK);
        let mut differing: u64 = 0;
        let mut max_delta: u8 = 0;
        let mut min_x = u32::MAX;
        let mut min_y = u32::MAX;
        let mut max_x = 0u32;
        let mut max_y = 0u32;

        for y in 0..self.height {
            for x in 0..self.width {
                let i = ((y * self.width + x) * 4) as usize;
                let dr = self.pixels[i].abs_diff(other.pixels[i]);
                let dg = self.pixels[i + 1].abs_diff(other.pixels[i + 1]);
                let db = self.pixels[i + 2].abs_diff(other.pixels[i + 2]);
                let da = self.pixels[i + 3].abs_diff(other.pixels[i + 3]);
                let delta = dr.max(dg).max(db).max(da);
                if delta > max_delta {
                    max_delta = delta;
                }
                if delta > channel_tolerance {
                    differing += 1;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                    diff_img.pixels[i..i + 4].copy_from_slice(&[255, 40, 140, 255]);
                } else {
                    // Dim matching background for clear visual contrast.
                    diff_img.pixels[i] = self.pixels[i] / 3;
                    diff_img.pixels[i + 1] = self.pixels[i + 1] / 3;
                    diff_img.pixels[i + 2] = self.pixels[i + 2] / 3;
                    diff_img.pixels[i + 3] = 255;
                }
            }
        }
        let total = u64::from(self.width) * u64::from(self.height);
        let diff_bounds = (differing > 0).then(|| {
            RectF::new(
                f64::from(min_x),
                f64::from(min_y),
                f64::from(max_x - min_x + 1),
                f64::from(max_y - min_y + 1),
            )
        });
        let summary = PixelDiff {
            width: self.width,
            height: self.height,
            total_pixels: total,
            differing_pixels: differing,
            diff_ratio: if total == 0 {
                0.0
            } else {
                differing as f64 / total as f64
            },
            max_channel_delta: max_delta,
            diff_bounds,
        };
        Ok((summary, diff_img))
    }

    /// Applies a slice of visual annotations in order (scaled by `scale` from logical DIPs to pixel coordinates).
    pub fn apply_annotations(&mut self, annotations: &[Annotation], scale: f64) {
        let s = if scale > 0.0 { scale } else { 1.0 };
        for ann in annotations {
            match ann {
                Annotation::Box {
                    rect,
                    label,
                    color,
                    thickness,
                } => {
                    let r = scale_rect(*rect, s);
                    self.fill_rect(r, color.with_alpha(36));
                    self.stroke_rect(r, *color, (*thickness).max(1));
                    if let Some(text) = label {
                        self.draw_callout_badge(r.x, (r.y - 22.0).max(4.0), text, *color, Rgba::WHITE);
                    }
                }
                Annotation::Spotlight { rect, label, color } => {
                    let r = scale_rect(*rect, s);
                    let dim = Rgba::new(10, 14, 24, 150);
                    let x0 = r.x.floor().max(0.0) as i32;
                    let y0 = r.y.floor().max(0.0) as i32;
                    let x1 = r.right().ceil().min(f64::from(self.width)) as i32;
                    let y1 = r.bottom().ceil().min(f64::from(self.height)) as i32;
                    for y in 0..self.height as i32 {
                        for x in 0..self.width as i32 {
                            if x < x0 || x >= x1 || y < y0 || y >= y1 {
                                self.blend_pixel(x, y, dim);
                            }
                        }
                    }
                    self.stroke_rect(r, *color, 3);
                    if let Some(text) = label {
                        self.draw_callout_badge(r.x, (r.y - 24.0).max(4.0), text, *color, Rgba::WHITE);
                    }
                }
                Annotation::Ripple {
                    point,
                    label,
                    color,
                    radius,
                } => {
                    let cx = point.x * s;
                    let cy = point.y * s;
                    let rad = (radius * s).max(8.0);
                    self.fill_circle(cx, cy, rad * 0.35, color.with_alpha(200));
                    self.stroke_circle(cx, cy, rad, *color, 2);
                    self.stroke_circle(cx, cy, rad * 1.45, color.with_alpha(140), 2);
                    if let Some(text) = label {
                        self.draw_callout_badge(cx + rad + 4.0, (cy - 10.0).max(4.0), text, *color, Rgba::WHITE);
                    }
                }
                Annotation::Arrow {
                    from,
                    to,
                    label,
                    color,
                } => {
                    let fx = from.x * s;
                    let fy = from.y * s;
                    let tx = to.x * s;
                    let ty = to.y * s;
                    self.draw_line(fx, fy, tx, ty, *color, 3);
                    self.draw_arrowhead(fx, fy, tx, ty, *color);
                    if let Some(text) = label {
                        let mx = (fx + tx) * 0.5;
                        let my = (fy + ty) * 0.5 - 16.0;
                        self.draw_callout_badge(mx, my.max(4.0), text, *color, Rgba::WHITE);
                    }
                }
                Annotation::Path { points, color } => {
                    for pair in points.windows(2) {
                        self.draw_line(
                            pair[0].x * s,
                            pair[0].y * s,
                            pair[1].x * s,
                            pair[1].y * s,
                            *color,
                            3,
                        );
                    }
                    for p in points {
                        self.fill_circle(p.x * s, p.y * s, 4.0, *color);
                    }
                }
                Annotation::Banner {
                    text,
                    bottom,
                    background,
                    foreground,
                } => {
                    let banner_h = 28.0;
                    let y = if *bottom {
                        (f64::from(self.height) - banner_h).max(0.0)
                    } else {
                        0.0
                    };
                    self.fill_rect(
                        RectF::new(0.0, y, f64::from(self.width), banner_h),
                        *background,
                    );
                    self.draw_text(10, (y as i32) + 7, text, *foreground, 2);
                }
            }
        }
    }

    pub fn blend_pixel(&mut self, x: i32, y: i32, color: Rgba) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = (((y as u32) * self.width + (x as u32)) * 4) as usize;
        let a = u32::from(color.a);
        if a == 0 {
            return;
        }
        if a == 255 {
            self.pixels[idx] = color.r;
            self.pixels[idx + 1] = color.g;
            self.pixels[idx + 2] = color.b;
            self.pixels[idx + 3] = 255;
            return;
        }
        let inv = 255 - a;
        self.pixels[idx] = ((u32::from(color.r) * a + u32::from(self.pixels[idx]) * inv) / 255) as u8;
        self.pixels[idx + 1] = ((u32::from(color.g) * a + u32::from(self.pixels[idx + 1]) * inv) / 255) as u8;
        self.pixels[idx + 2] = ((u32::from(color.b) * a + u32::from(self.pixels[idx + 2]) * inv) / 255) as u8;
        self.pixels[idx + 3] = 255;
    }

    pub fn fill_rect(&mut self, rect: RectF, color: Rgba) {
        let x0 = rect.x.floor() as i32;
        let y0 = rect.y.floor() as i32;
        let x1 = rect.right().ceil() as i32;
        let y1 = rect.bottom().ceil() as i32;
        for y in y0.max(0)..y1.min(self.height as i32) {
            for x in x0.max(0)..x1.min(self.width as i32) {
                self.blend_pixel(x, y, color);
            }
        }
    }

    pub fn stroke_rect(&mut self, rect: RectF, color: Rgba, thickness: u32) {
        let t = f64::from(thickness.max(1));
        self.fill_rect(RectF::new(rect.x, rect.y, rect.width, t), color);
        self.fill_rect(RectF::new(rect.x, rect.bottom() - t, rect.width, t), color);
        self.fill_rect(RectF::new(rect.x, rect.y + t, t, (rect.height - 2.0 * t).max(0.0)), color);
        self.fill_rect(
            RectF::new(rect.right() - t, rect.y + t, t, (rect.height - 2.0 * t).max(0.0)),
            color,
        );
    }

    pub fn fill_circle(&mut self, cx: f64, cy: f64, radius: f64, color: Rgba) {
        let r2 = radius * radius;
        let x0 = (cx - radius).floor() as i32;
        let y0 = (cy - radius).floor() as i32;
        let x1 = (cx + radius).ceil() as i32;
        let y1 = (cy + radius).ceil() as i32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = f64::from(x) - cx;
                let dy = f64::from(y) - cy;
                if dx * dx + dy * dy <= r2 {
                    self.blend_pixel(x, y, color);
                }
            }
        }
    }

    pub fn stroke_circle(&mut self, cx: f64, cy: f64, radius: f64, color: Rgba, thickness: u32) {
        let outer = radius;
        let inner = (radius - f64::from(thickness.max(1))).max(0.0);
        let outer2 = outer * outer;
        let inner2 = inner * inner;
        let x0 = (cx - outer).floor() as i32;
        let y0 = (cy - outer).floor() as i32;
        let x1 = (cx + outer).ceil() as i32;
        let y1 = (cy + outer).ceil() as i32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = f64::from(x) - cx;
                let dy = f64::from(y) - cy;
                let d2 = dx * dx + dy * dy;
                if d2 <= outer2 && d2 >= inner2 {
                    self.blend_pixel(x, y, color);
                }
            }
        }
    }

    pub fn draw_line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, color: Rgba, thickness: u32) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
        let half = f64::from(thickness.max(1)) * 0.5;
        for i in 0..=steps {
            let t = f64::from(i) / f64::from(steps);
            let px = x0 + dx * t;
            let py = y0 + dy * t;
            self.fill_circle(px, py, half, color);
        }
    }

    fn draw_arrowhead(&mut self, fx: f64, fy: f64, tx: f64, ty: f64, color: Rgba) {
        let angle = (ty - fy).atan2(tx - fx);
        let head_len = 12.0;
        let spread = 0.45;
        let x1 = tx - head_len * (angle - spread).cos();
        let y1 = ty - head_len * (angle - spread).sin();
        let x2 = tx - head_len * (angle + spread).cos();
        let y2 = ty - head_len * (angle + spread).sin();
        self.draw_line(tx, ty, x1, y1, color, 3);
        self.draw_line(tx, ty, x2, y2, color, 3);
    }

    /// Draws a high-contrast callout badge with bitmap text.
    pub fn draw_callout_badge(&mut self, x: f64, y: f64, text: &str, bg: Rgba, fg: Rgba) {
        let scale = 2i32;
        let char_w = 6 * scale;
        let pad_x = 6;
        let pad_y = 4;
        let w = (text.chars().count() as i32) * char_w + pad_x * 2;
        let h = 7 * scale + pad_y * 2;
        let clamped_x = (x as i32).clamp(2, (self.width as i32 - w - 2).max(2));
        let clamped_y = (y as i32).clamp(2, (self.height as i32 - h - 2).max(2));
        self.fill_rect(
            RectF::new(f64::from(clamped_x), f64::from(clamped_y), f64::from(w), f64::from(h)),
            bg.with_alpha(235),
        );
        self.draw_text(clamped_x + pad_x, clamped_y + pad_y, text, fg, scale);
    }

    /// Draws crisp 5x7 ASCII bitmap text at `(x, y)` with integer scale factor.
    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, color: Rgba, scale: i32) {
        let scale = scale.max(1);
        let mut cursor_x = x;
        for ch in text.chars() {
            let glyph = glyph_5x7(ch);
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..5 {
                    if (bits >> (4 - col)) & 1 != 0 {
                        for sy in 0..scale {
                            for sx in 0..scale {
                                self.blend_pixel(
                                    cursor_x + col * scale + sx,
                                    y + (row as i32) * scale + sy,
                                    color,
                                );
                            }
                        }
                    }
                }
            }
            cursor_x += 6 * scale;
        }
    }
}

fn scale_rect(rect: RectF, scale: f64) -> RectF {
    RectF::new(rect.x * scale, rect.y * scale, rect.width * scale, rect.height * scale)
}

/// Compact 5x7 bitmap font covering printable ASCII for zero-dependency crisp visual annotations.
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        '#' => [0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '=' => [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '?' => [0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0b00000, 0b00100],
        '&' => [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        '>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        '<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        ' ' => [0b00000; 7],
        _ => [0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100],
    }
}
