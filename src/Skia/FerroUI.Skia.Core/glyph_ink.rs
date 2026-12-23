//! What the glyphs of a run cover (not from upstream; docs/dotnet-architecture.md, "What the renderer is not
//! told").
//!
//! The bounds of a glyph run ([`IGlyphRunImpl::bounds`](ferroui_base::platform::IGlyphRunImpl::bounds)) are those of
//! its masks at the size of the run: whole pixels of a display at 100 percent, with a pixel around them. A small
//! label in a box that fits it lies inside the box, and its bounds do not. The ink is measured instead with a
//! glyph of 256 pixels to the em without hinting, so it is the box of the outline up to a pixel of that size, and it
//! scales with the text.

use crate::glyph_bounds_cache::GlyphBoundsCache;
use ferroui_base::media::{BaselinePixelAlignment, TextHintingMode, TextOptions, TextRenderingMode};
use ferroui_base::Rect;
use skia_safe as sk;
use std::cell::RefCell;

/// The size the ink is measured at, in pixels to the em.
const MEASURED_SIZE: f32 = 256.0;

/// The typefaces whose glyphs a thread keeps measured.
const TYPEFACES: usize = 16;

/// The glyphs of a run whose bounds are measured on the stack.
const STACK_GLYPHS: usize = 64;

/// What the glyphs of a run cover, in the space of their positions.
pub(crate) struct Ink {
    /// The box of the outlines of the glyphs.
    pub bounds: sk::Rect,
    /// The longer side of the largest glyph.
    pub largest_glyph: f32,
    /// Whether every glyph is on the baseline of the run.
    on_baseline: bool,
    /// Whether the box is the one of outlines that scale with the text; the glyphs of a colour font are pictures,
    /// and the strokes of a simulated bold do not scale, so for those it is the box of the masks.
    outlines: bool,
}

/// The glyphs of a typeface that were measured.
struct Measured {
    /// The typeface, and what the font changes of its outlines.
    key: (sk::typeface::TypefaceId, u32, u32),
    /// Whether the glyphs of the typeface may be pictures.
    pictures: bool,
    glyphs: GlyphBoundsCache,
}

ferroui_base::ferro_thread_local! {
    /// The typefaces, the one used last first.
    static MEASURED: RefCell<Vec<Measured>> = const { RefCell::new(Vec::new()) };
}

/// Whether the glyphs of the typeface may be pictures or painted layers.
fn has_pictures(typeface: &sk::Typeface) -> bool {
    [b"sbix", b"CBDT", b"COLR", b"SVG "]
        .iter()
        .any(|tag| typeface.get_table_size(u32::from_be_bytes(**tag)).is_some_and(|size| size > 0))
}

impl Ink {
    /// The ink of the glyphs at `positions`; `masks` are the bounds of their masks at the size of the font.
    pub(crate) fn new(font: &sk::Font, glyphs: &[u16], positions: &[sk::Point], masks: Rect) -> Self {
        let mut stack = [sk::Rect::default(); STACK_GLYPHS];
        let mut heap = Vec::new();
        let boxes = if glyphs.len() <= STACK_GLYPHS {
            &mut stack[..glyphs.len()]
        } else {
            heap.resize(glyphs.len(), sk::Rect::default());
            &mut heap[..]
        };
        let on_baseline = positions.iter().all(|position| position.y == 0.0);
        if font.is_embolden() || !measure(font, glyphs, boxes) {
            let bounds = sk::Rect::from_xywh(masks.x as f32, masks.y as f32, masks.width as f32, masks.height as f32);
            let largest_glyph = bounds.width().max(bounds.height());
            return Self { bounds, largest_glyph, on_baseline, outlines: false };
        }
        let scale = font.size() / MEASURED_SIZE;
        let mut bounds: Option<sk::Rect> = None;
        let mut largest_glyph = 0.0f32;
        for (glyph, position) in boxes.iter().zip(positions) {
            if glyph.is_empty() {
                continue;
            }
            largest_glyph = largest_glyph.max(glyph.width().max(glyph.height()) * scale);
            let ink = sk::Rect::new(
                position.x + glyph.left * scale,
                position.y + glyph.top * scale,
                position.x + glyph.right * scale,
                position.y + glyph.bottom * scale,
            );
            bounds = Some(match bounds {
                Some(bounds) => sk::Rect::new(
                    bounds.left.min(ink.left),
                    bounds.top.min(ink.top),
                    bounds.right.max(ink.right),
                    bounds.bottom.max(ink.bottom),
                ),
                None => ink,
            });
        }
        Self { bounds: bounds.unwrap_or_default(), largest_glyph, on_baseline, outlines: true }
    }

    /// The baseline the masks of the run are drawn at, when Skia moves it to a whole pixel: `baseline` is the one of
    /// the run on the device.
    pub(crate) fn snapped_baseline(&self, options: TextOptions, size: f32, baseline: f32) -> Option<f32> {
        (self.on_baseline
            && size <= LARGEST_MASK
            && options.baseline_pixel_alignment != BaselinePixelAlignment::Unaligned)
            .then(|| (baseline + 0.5).floor())
    }

    /// How far a glyph may reach over its ink across and along the baseline, in pixels, when it is drawn with
    /// `size` pixels to the em on a whole pixel of the baseline.
    ///
    /// Skia moves a glyph along the baseline by up to half a step of its positions: a quarter of a pixel, or a
    /// pixel for text without antialiasing. The rest is what the font scaler draws outside the outline. CoreText
    /// draws hinted text, which on Apple's systems means smoothed, a little bolder: by 0.27 pixels along and 0.53
    /// across the baseline at 48 and more pixels to the em, and in proportion below (the test
    /// `the_masks_of_glyphs_stay_within_their_ink` measures it). The hinting of the other scalers moves an edge to
    /// the next pixel, and their filter for subpixels blurs over one more. From macOS 27 on CoreText does so too, across
    /// the baseline and with any hinting: by up to 0.72 pixels from 7 to 17 pixels to the em, and not from 20 on. An
    /// edge on its way to a whole pixel goes less than one.
    pub(crate) fn reach(&self, options: TextOptions, size: f32) -> [f64; 2] {
        let step = if options.text_rendering_mode == TextRenderingMode::Alias { 0.5 } else { 0.125 };
        let outside = if !self.outlines || size > LARGEST_MASK {
            1.5
        } else if cfg!(target_vendor = "apple") {
            0.05 + (0.02 * f64::from(size)).min(0.7)
        } else {
            let hinted = if options.text_hinting_mode == TextHintingMode::None { 0.1 } else { 1.25 };
            hinted + if options.text_rendering_mode == TextRenderingMode::SubpixelAntialias { 1.0 } else { 0.0 }
        };
        let across = if cfg!(target_vendor = "apple") && size < SNAPPED_BELOW { outside.max(1.0) } else { outside };
        [outside + step, across]
    }
}

/// The size below which CoreText may move the edges of a glyph to whole pixels across the baseline.
const SNAPPED_BELOW: f32 = 24.0;

/// The size from which on glyphs may be drawn as paths or distance fields, on no whole pixel.
const LARGEST_MASK: f32 = 128.0;

/// Writes the box of each glyph at [`MEASURED_SIZE`]; `false` when the glyphs of the typeface may be pictures.
fn measure(font: &sk::Font, glyphs: &[u16], boxes: &mut [sk::Rect]) -> bool {
    let typeface = font.typeface();
    let key = (typeface.unique_id(), font.skew_x().to_bits(), font.scale_x().to_bits());
    MEASURED.with(|measured| {
        let mut measured = measured.borrow_mut();
        match measured.iter().position(|measured| measured.key == key) {
            Some(0) => {}
            Some(position) => measured[..=position].rotate_right(1),
            None => {
                measured.truncate(TYPEFACES - 1);
                let pictures = has_pictures(&typeface);
                measured.insert(0, Measured { key, pictures, glyphs: GlyphBoundsCache::default() });
            }
        }
        let measured = &measured[0];
        if measured.pictures {
            return false;
        }
        measured.glyphs.get(MEASURED_SIZE, glyphs, boxes, |glyphs, boxes| {
            let mut font = font.clone();
            font.set_size(MEASURED_SIZE);
            font.set_hinting(sk::FontHinting::None);
            font.set_edging(sk::font::Edging::AntiAlias);
            font.set_subpixel(true);
            font.get_bounds(glyphs, boxes, None);
        });
        true
    })
}
