//! The images of a document: decoding, the effects on their colors, and a cache of the results.

use super::{tiff, PictureHead, Scene};
use crate::color::ColorContext;
use crate::color::{DrawingColor, Rgba};
use crate::picture::PictureEffect;
use ferroui_geometry::{PixelSize, Rect, Size, Vector};
use ferroui_graphics_contracts::platform::{AlphaFormat, PixelFormat};
use ferroui_rendering_contracts::media::imaging::Bitmap;
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Cursor;
use std::rc::Rc;
use std::sync::Arc;

/// An image of a document, still encoded.
#[derive(Clone, Debug)]
pub struct Image {
    pub data: Arc<[u8]>,
    /// The media type, such as `image/png`.
    pub content_type: Box<str>,
}

/// Finds the image of a relationship of the part that a shape is in.
pub trait ImageSource {
    fn image(&self, relationship: &str) -> Option<Image>;
}

/// A document without images.
pub struct NoImages;

impl ImageSource for NoImages {
    fn image(&self, _relationship: &str) -> Option<Image> {
        None
    }
}

/// A decoded image.
#[derive(Clone)]
pub enum ImageContent {
    Bitmap(Rc<Bitmap>),
    /// The commands of a metafile or a vector image, and its size.
    Vector(Rc<Scene>, Size),
}

impl ImageContent {
    /// The size in device-independent pixels.
    pub fn size(&self) -> Size {
        match self {
            ImageContent::Bitmap(bitmap) => bitmap.size(),
            ImageContent::Vector(_, size) => *size,
        }
    }
}

/// What makes one image out of another.
type Variant = Box<str>;

struct Entry {
    /// Keeps the address of the data, which is the key, from being used again.
    _data: Arc<[u8]>,
    content: Option<ImageContent>,
    bytes: u64,
    used: u64,
}

/// A reader of vector images, such as SVG, by media type.
pub type VectorReader = dyn Fn(&Image, &dyn IPlatformRenderInterface) -> Option<(Rc<Scene>, Size)>;

/// Keeps the decoded images of a document up to a number of bytes.
pub struct ImageCache {
    entries: RefCell<HashMap<(usize, Variant), Entry>>,
    clock: Cell<u64>,
    bytes: Cell<u64>,
    budget: Cell<u64>,
    vectors: RefCell<Vec<Box<VectorReader>>>,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::new(256 * 1024 * 1024)
    }
}

impl ImageCache {
    pub fn new(budget: u64) -> Self {
        Self {
            entries: RefCell::default(),
            clock: Cell::new(0),
            bytes: Cell::new(0),
            budget: Cell::new(budget),
            vectors: RefCell::default(),
        }
    }

    /// Adds a reader of a kind of vector image. The latest one is asked first.
    pub fn add_vector_reader(&self, reader: Box<VectorReader>) {
        self.vectors.borrow_mut().insert(0, reader);
    }

    /// The bytes of the decoded images that are kept.
    pub fn bytes(&self) -> u64 {
        self.bytes.get()
    }

    pub fn clear(&self) {
        self.entries.borrow_mut().clear();
        self.bytes.set(0);
    }

    fn tick(&self) -> u64 {
        self.clock.set(self.clock.get() + 1);
        self.clock.get()
    }

    fn cached(
        &self,
        data: &Arc<[u8]>,
        variant: &str,
        make: impl FnOnce() -> Option<ImageContent>,
    ) -> Option<ImageContent> {
        let key = (data.as_ptr() as usize, Variant::from(variant));
        let now = self.tick();
        if let Some(entry) = self.entries.borrow_mut().get_mut(&key) {
            entry.used = now;
            return entry.content.clone();
        }
        let content = make();
        let bytes = match &content {
            Some(ImageContent::Bitmap(bitmap)) => {
                let size = bitmap.pixel_size();
                size.width.max(0) as u64 * size.height.max(0) as u64 * 4
            }
            _ => 0,
        };
        let entry = Entry { _data: Arc::clone(data), content: content.clone(), bytes, used: now };
        self.entries.borrow_mut().insert(key, entry);
        self.bytes.set(self.bytes.get() + bytes);
        self.trim(now);
        content
    }

    /// Lets go of the images that were not used for the longest time.
    fn trim(&self, now: u64) {
        let mut entries = self.entries.borrow_mut();
        while self.bytes.get() > self.budget.get() {
            let oldest = entries
                .iter()
                .filter(|(_, entry)| entry.bytes > 0 && entry.used != now)
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| key.clone());
            let Some(entry) = oldest.and_then(|key| entries.remove(&key)) else { break };
            self.bytes.set(self.bytes.get() - entry.bytes);
        }
    }

    /// The image, decoded. `None` when it cannot be read.
    pub fn decode(&self, image: &Image, render: &dyn IPlatformRenderInterface) -> Option<ImageContent> {
        self.cached(&image.data, "", || {
            for reader in self.vectors.borrow().iter() {
                if let Some((scene, size)) = reader(image, render) {
                    return Some(ImageContent::Vector(scene, size));
                }
            }
            if let Some(mut picture) = tiff::read(&image.data) {
                let size = PixelSize::new(picture.width as i32, picture.height as i32);
                let dpi = Vector::new(picture.resolution.0, picture.resolution.1);
                return Some(ImageContent::Bitmap(Rc::new(make_bitmap(render, size, &mut picture.pixels, dpi))));
            }
            let bitmap = render.load_bitmap(&mut Cursor::new(&*image.data)).ok()?;
            Some(ImageContent::Bitmap(Rc::new(Bitmap::from_impl(bitmap))))
        })
    }

    /// The size of an image in the resolution that its file says, in device-independent pixels.
    pub fn natural_size(&self, image: &Image, render: &dyn IPlatformRenderInterface) -> Option<Size> {
        let content = self.decode(image, render)?;
        let ImageContent::Bitmap(bitmap) = &content else { return Some(content.size()) };
        let pixels = bitmap.pixel_size();
        let (across, down) = PictureHead::read(&image.data).resolution.unwrap_or((96.0, 96.0));
        Some(Size::new(f64::from(pixels.width) * 96.0 / across, f64::from(pixels.height) * 96.0 / down))
    }

    /// The image with the effects of a picture, other than its opacity and its blur, which are
    /// applied when it is drawn.
    pub fn with_effects(
        &self,
        image: &Image,
        effects: &[PictureEffect],
        colors: &ColorContext<'_>,
        render: &dyn IPlatformRenderInterface,
    ) -> Option<ImageContent> {
        let operations: Vec<_> = effects.iter().filter_map(|effect| PixelOperation::new(effect, colors)).collect();
        let content = self.decode(image, render)?;
        if operations.is_empty() {
            return Some(content);
        }
        let change = |color| operations.iter().fold(color, |color, operation| operation.apply(color));
        self.cached(&image.data, &format!("{operations:?}"), || match &content {
            ImageContent::Bitmap(bitmap) => {
                change_pixels(bitmap, render, change).map(|bitmap| ImageContent::Bitmap(Rc::new(bitmap)))
            }
            ImageContent::Vector(scene, size) => {
                Some(ImageContent::Vector(Rc::new(scene.with_colors(&change, render)), *size))
            }
        })
    }

    /// A part of a bitmap, given in parts of its size, in no more pixels than `largest`.
    pub(super) fn part(
        &self,
        bitmap: &Rc<Bitmap>,
        source: Rect,
        largest: Size,
        render: &dyn IPlatformRenderInterface,
    ) -> Rc<Bitmap> {
        let size = bitmap.pixel_size();
        let whole = source == Rect::new(0.0, 0.0, 1.0, 1.0);
        let (width, height) = (f64::from(size.width) * source.width, f64::from(size.height) * source.height);
        let pixels = |size: f64, largest: f64| (size.min(largest).round() as i32).max(1);
        let target = PixelSize::new(pixels(width, largest.width), pixels(height, largest.height));
        if whole && target == size {
            return Rc::clone(bitmap);
        }
        let Some((_, data)) = read_pixels(bitmap) else { return Rc::clone(bitmap) };
        let (left, top) = (source.x * f64::from(size.width), source.y * f64::from(size.height));
        let mut result = resample(&data, size, Rect::new(left, top, width, height), target);
        Rc::new(make_bitmap(render, target, &mut result, bitmap.dpi()))
    }

    /// The form of a bitmap in one color: its alpha is kept.
    pub(super) fn mask(&self, bitmap: &Rc<Bitmap>, color: Rgba, render: &dyn IPlatformRenderInterface) -> Rc<Bitmap> {
        change_pixels(bitmap, render, |pixel| Rgba { alpha: pixel.alpha * color.alpha, ..color })
            .map_or_else(|| Rc::clone(bitmap), Rc::new)
    }
}

/// A change of every pixel of an image, with its colors resolved.
#[derive(Clone, Copy, Debug)]
enum PixelOperation {
    Grayscale,
    Threshold(f64),
    Luminance { brightness: f64, contrast: f64 },
    Duotone(Rgba, Rgba),
    ColorChange { from: Rgba, to: Rgba },
    ColorReplace(Rgba),
    Hsl { hue: f64, saturation: f64, luminance: f64 },
    Tint { hue: f64, amount: f64 },
    AlphaThreshold(f64),
    AlphaCeiling,
    AlphaFloor,
    AlphaInverse,
    AlphaReplace(f64),
}

impl PixelOperation {
    fn new(effect: &PictureEffect, colors: &ColorContext<'_>) -> Option<Self> {
        let fraction = |value: i32| f64::from(value) / 100_000.0;
        let degrees = |value: i32| f64::from(value) / 60_000.0;
        let color = |color: &DrawingColor| color.resolve(colors);
        Some(match effect {
            PictureEffect::Grayscale => PixelOperation::Grayscale,
            PictureEffect::BlackAndWhite(threshold) => PixelOperation::Threshold(fraction(*threshold)),
            PictureEffect::Luminance { brightness, contrast } => {
                PixelOperation::Luminance { brightness: fraction(*brightness), contrast: fraction(*contrast) }
            }
            PictureEffect::Duotone(dark, light) => PixelOperation::Duotone(color(dark), color(light)),
            PictureEffect::ColorChange { from, to, uses_alpha } => {
                let mut to = color(to);
                if !uses_alpha {
                    to.alpha = 1.0;
                }
                PixelOperation::ColorChange { from: color(from), to }
            }
            PictureEffect::ColorReplace(replacement) => PixelOperation::ColorReplace(color(replacement)),
            PictureEffect::Hsl { hue, saturation, luminance } => PixelOperation::Hsl {
                hue: degrees(*hue),
                saturation: fraction(*saturation),
                luminance: fraction(*luminance),
            },
            PictureEffect::Tint { hue, amount } => {
                PixelOperation::Tint { hue: degrees(*hue), amount: fraction(*amount) }
            }
            PictureEffect::AlphaThreshold(threshold) => PixelOperation::AlphaThreshold(fraction(*threshold)),
            PictureEffect::AlphaCeiling => PixelOperation::AlphaCeiling,
            PictureEffect::AlphaFloor => PixelOperation::AlphaFloor,
            PictureEffect::AlphaInverse => PixelOperation::AlphaInverse,
            PictureEffect::AlphaReplace(alpha) => PixelOperation::AlphaReplace(fraction(*alpha)),
            PictureEffect::Opacity(_) | PictureEffect::Blur(_) | PictureEffect::Other(_) => return None,
        })
    }

    fn apply(self, color: Rgba) -> Rgba {
        use crate::color::{from_hsl, to_hsl};
        let luma = 0.299 * color.red + 0.587 * color.green + 0.114 * color.blue;
        let gray = |value: f64| Rgba { red: value, green: value, blue: value, alpha: color.alpha };
        let with_alpha = |alpha: f64| Rgba { alpha, ..color };
        match self {
            PixelOperation::Grayscale => gray(luma),
            PixelOperation::Threshold(threshold) => gray(f64::from(u8::from(luma >= threshold))),
            PixelOperation::Luminance { brightness, contrast } => {
                // The contrast turns the curve about its middle, and the brightness moves it. It counts
                // half, as in the older form of the same effect (`gain` and `blacklevel` of VML): the
                // "Washout" of 70% brighter with 70% less contrast goes from a light gray to white.
                let slope = if contrast < 0.0 { 1.0 + contrast } else { 1.0 / (1.0 - contrast.min(0.9999)) };
                let channel = |value: f64| ((value - 0.5) * slope + 0.5 + brightness / 2.0).clamp(0.0, 1.0);
                Rgba {
                    red: channel(color.red),
                    green: channel(color.green),
                    blue: channel(color.blue),
                    alpha: color.alpha,
                }
            }
            PixelOperation::Duotone(dark, light) => {
                let mix = |from: f64, to: f64| from + (to - from) * luma;
                Rgba {
                    red: mix(dark.red, light.red),
                    green: mix(dark.green, light.green),
                    blue: mix(dark.blue, light.blue),
                    alpha: color.alpha * mix(dark.alpha, light.alpha),
                }
            }
            PixelOperation::ColorChange { from, to } => {
                // The edges of a compressed image are not exactly the color that was picked.
                const TOLERANCE: f64 = 9.0 / 255.0;
                let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
                if near(color.red, from.red) && near(color.green, from.green) && near(color.blue, from.blue) {
                    Rgba { alpha: to.alpha * color.alpha, ..to }
                } else {
                    color
                }
            }
            PixelOperation::ColorReplace(replacement) => Rgba { alpha: color.alpha * replacement.alpha, ..replacement },
            PixelOperation::Hsl { hue, saturation, luminance } => {
                let (h, s, l) = to_hsl(color);
                from_hsl(
                    (h + hue).rem_euclid(360.0),
                    (s * (1.0 + saturation)).clamp(0.0, 1.0),
                    (l + luminance).clamp(0.0, 1.0),
                    color.alpha,
                )
            }
            PixelOperation::Tint { hue, amount } => {
                let (_, s, l) = to_hsl(color);
                let target = from_hsl(hue, if amount < 0.0 { 0.0 } else { s.max(0.5) }, l, color.alpha);
                let mix = |from: f64, to: f64| from + (to - from) * amount.abs().min(1.0);
                Rgba {
                    red: mix(color.red, target.red),
                    green: mix(color.green, target.green),
                    blue: mix(color.blue, target.blue),
                    alpha: color.alpha,
                }
            }
            PixelOperation::AlphaThreshold(threshold) => with_alpha(f64::from(u8::from(color.alpha >= threshold))),
            PixelOperation::AlphaCeiling => with_alpha(color.alpha.ceil()),
            PixelOperation::AlphaFloor => with_alpha(color.alpha.floor()),
            PixelOperation::AlphaInverse => with_alpha(1.0 - color.alpha),
            PixelOperation::AlphaReplace(alpha) => with_alpha(alpha),
        }
    }
}

/// The pixels of a bitmap as straight RGBA, row by row.
pub(super) fn read_pixels(bitmap: &Bitmap) -> Option<(PixelSize, Vec<u8>)> {
    let platform = bitmap.platform_impl().item();
    let readable = platform.as_readable_bitmap()?;
    let frame = readable.lock();
    let (size, stride) = (frame.size(), frame.row_bytes().max(0) as usize);
    let (width, height) = (size.width.max(0) as usize, size.height.max(0) as usize);
    let (format, alpha) = (frame.format(), frame.alpha_format());
    let swaps = format == PixelFormat::BGRA8888;
    if !swaps && format != PixelFormat::RGBA8888 {
        frame.dispose();
        return None;
    }
    let mut pixels = Vec::with_capacity(width * height * 4);
    frame.with_data(&mut |data| {
        for row in data.chunks(stride.max(1)).take(height) {
            pixels.extend_from_slice(&row[..(width * 4).min(row.len())]);
        }
    });
    frame.dispose();
    if pixels.len() != width * height * 4 {
        return None;
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        if swaps {
            pixel.swap(0, 2);
        }
        match alpha {
            AlphaFormat::Premul if pixel[3] != 0 && pixel[3] != 255 => {
                let alpha = u32::from(pixel[3]);
                for channel in &mut pixel[..3] {
                    *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
            AlphaFormat::Opaque => pixel[3] = 255,
            _ => {}
        }
    }
    Some((size, pixels))
}

/// The mean of the pixels under each pixel of the result.
fn resample(data: &[u8], size: PixelSize, source: Rect, target: PixelSize) -> Vec<u8> {
    let (width, height) = (size.width as usize, size.height as usize);
    let span = |index: i32, count: i32, start: f64, length: f64, limit: usize| {
        let step = length / f64::from(count);
        let first = ((start + f64::from(index) * step).round() as usize).min(limit - 1);
        let last = ((start + f64::from(index + 1) * step).round() as usize).clamp(first + 1, limit);
        first..last
    };
    let columns: Vec<_> =
        (0..target.width).map(|column| span(column, target.width, source.x, source.width, width)).collect();
    let mut result = Vec::with_capacity(target.width as usize * target.height as usize * 4);
    for row in 0..target.height {
        let rows = span(row, target.height, source.y, source.height, height);
        for columns in &columns {
            let (mut sum, mut alpha, mut count) = ([0u32; 3], 0u32, 0u32);
            for y in rows.clone() {
                for pixel in data[(y * width + columns.start) * 4..(y * width + columns.end) * 4].as_chunks::<4>().0 {
                    let weight = u32::from(pixel[3]);
                    for (sum, channel) in sum.iter_mut().zip(pixel) {
                        *sum += u32::from(*channel) * weight / 255;
                    }
                    alpha += weight;
                    count += 1;
                }
            }
            let straight = |sum: u32| ((sum * 255).checked_div(alpha).unwrap_or(0)).min(255) as u8;
            result.extend([straight(sum[0]), straight(sum[1]), straight(sum[2]), (alpha / count) as u8]);
        }
    }
    result
}

/// A bitmap of straight RGBA pixels.
pub(super) fn make_bitmap(
    render: &dyn IPlatformRenderInterface,
    size: PixelSize,
    pixels: &mut [u8],
    dpi: Vector,
) -> Bitmap {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha != 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
    }
    Bitmap::from_impl(render.load_bitmap_from_pixels(
        PixelFormat::RGBA8888,
        AlphaFormat::Premul,
        pixels,
        size,
        dpi,
        size.width * 4,
    ))
}

pub(super) fn change_pixels(
    bitmap: &Bitmap,
    render: &dyn IPlatformRenderInterface,
    change: impl Fn(Rgba) -> Rgba,
) -> Option<Bitmap> {
    let (size, mut pixels) = read_pixels(bitmap)?;
    // Neighbouring pixels of a flat area are the same.
    let mut last = ([0; 4], None);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let value = *pixel;
        let result = match last {
            (known, Some(result)) if known == value => result,
            _ => {
                let unit = |channel: u8| f64::from(channel) / 255.0;
                let color = change(Rgba {
                    red: unit(value[0]),
                    green: unit(value[1]),
                    blue: unit(value[2]),
                    alpha: unit(value[3]),
                })
                .to_color();
                [color.r, color.g, color.b, color.a]
            }
        };
        last = (value, Some(result));
        *pixel = result;
    }
    Some(make_bitmap(render, size, &mut pixels, bitmap.dpi()))
}
