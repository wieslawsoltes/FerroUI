//! What the glyphs of a run cover (not from upstream; docs/dotnet-architecture.md, "What the renderer is not
//! told").
//!
//! The bounds of a glyph run ([`IGlyphRunImpl::bounds`](ferroui_rendering_contracts::platform::IGlyphRunImpl::bounds)) are those of
//! its masks at the size of the run: whole pixels of a display at 100 percent, with a pixel around them. A small
//! label in a box that fits it lies inside the box, and its bounds do not. The ink is measured instead with a
//! glyph of 256 pixels to the em without hinting, so it is the box of the outline up to a pixel of that size, and it
//! scales with the text.
//!
//! Hinting is a program of the font, and on the systems that run it the masks do not follow from the outlines
//! (`tells_of_masks`): there the scaler is asked for the masks at the size they are drawn at.

use crate::glyph_bounds_cache::GlyphBoundsCache;
use crate::glyph_run_impl::resolve_font_hinting;
use ferroui_rendering_contracts::media::{BaselinePixelAlignment, TextOptions, TextRenderingMode};
use ferroui_rendering_contracts::Rect;
use skia_safe as sk;
use std::cell::RefCell;

/// The size the ink is measured at, in pixels to the em.
const MEASURED_SIZE: f32 = 256.0;

/// The typefaces whose glyphs a thread keeps measured.
const TYPEFACES: usize = 16;

/// The glyphs of a run whose bounds are measured on the stack.
const STACK_GLYPHS: usize = 64;

/// What the glyphs of a run cover, in the space of their positions.
#[derive(Clone, Copy)]
pub(crate) struct Ink {
    /// The box of the outlines of the glyphs.
    pub bounds: sk::Rect,
    /// The left and the right end of the box along the baseline.
    ends: [End; 2],
    /// The longer side of the largest glyph.
    pub largest_glyph: f32,
    /// Whether every glyph is on the baseline of the run.
    on_baseline: bool,
    /// Whether the box is the one of outlines that scale with the text; the glyphs of a colour font are pictures,
    /// and the strokes of a simulated bold do not scale, so for those it is the box of the masks.
    outlines: bool,
}

/// An end of the ink along the baseline. Skia moves each glyph to a place of its own there, so the one that reaches
/// furthest has to be known.
#[derive(Clone, Copy, Default)]
struct End {
    /// The position of the glyph that reaches furthest: to the edge of the box.
    position: f32,
    /// How far the other glyphs reach; infinite, inward, where there is none.
    others: f32,
}

/// How far the masks of a run may reach over the ink of its glyphs, in pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Room {
    /// To the left and to the right.
    pub along: f64,
    pub above: f64,
    pub below: f64,
}

/// The glyphs of a typeface that were measured.
struct Measured {
    /// The typeface, what the font changes of its outlines, and how the masks are made ([`mask_key`]); 0 for the
    /// outlines.
    key: (sk::typeface::TypefaceId, u32, u32, u32),
    /// Whether the glyphs of the typeface may be pictures.
    pictures: bool,
    glyphs: GlyphBoundsCache,
}

ferroui_rendering_contracts::ferro_thread_local! {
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
        with_boxes(glyphs.len(), |boxes| {
            if font.is_embolden() || !measure(font, glyphs, boxes) {
                let bounds =
                    sk::Rect::from_xywh(masks.x as f32, masks.y as f32, masks.width as f32, masks.height as f32);
                let largest_glyph = bounds.width().max(bounds.height());
                // Which glyph has the edge of the masks is not known: each may.
                let ends = [bounds.left, bounds.right].map(|others| End { position: 0.0, others });
                let on_baseline = is_on_baseline(positions);
                return Self { bounds, ends, largest_glyph, on_baseline, outlines: false };
            }
            Self::of_boxes(boxes, positions, font.size() / MEASURED_SIZE)
        })
    }

    /// The masks of the glyphs at `positions` as the scaler draws them at `scale` times the size of `font`, which has
    /// the options `options` of the text.
    #[cfg(not(target_vendor = "apple"))]
    pub(crate) fn of_masks(
        font: &sk::Font,
        options: TextOptions,
        glyphs: &[u16],
        positions: &[sk::Point],
        scale: f32,
    ) -> Self {
        let size = font.size() * scale;
        with_boxes(glyphs.len(), |boxes| {
            with_measured(font, mask_key(options), |measured| {
                measured.glyphs.get(size, glyphs, boxes, |glyphs, boxes| {
                    let mut font = font.clone();
                    font.set_size(size);
                    font.get_bounds(glyphs, boxes, None);
                });
            });
            Self::of_boxes(boxes, positions, 1.0 / scale)
        })
    }

    /// The ink of the glyphs at `positions` whose boxes are `boxes` times `scale`.
    fn of_boxes(boxes: &[sk::Rect], positions: &[sk::Point], scale: f32) -> Self {
        let mut bounds: Option<sk::Rect> = None;
        let mut ends = [End::default(); 2];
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
            let Some(all) = &mut bounds else {
                bounds = Some(ink);
                ends = [f32::INFINITY, f32::NEG_INFINITY].map(|others| End { position: position.x, others });
                continue;
            };
            let [left, right] = &mut ends;
            if ink.left < all.left {
                *left = End { position: position.x, others: all.left };
            } else {
                left.others = left.others.min(ink.left);
            }
            if ink.right > all.right {
                *right = End { position: position.x, others: all.right };
            } else {
                right.others = right.others.max(ink.right);
            }
            *all = sk::Rect::new(
                all.left.min(ink.left),
                all.top.min(ink.top),
                all.right.max(ink.right),
                all.bottom.max(ink.bottom),
            );
        }
        let on_baseline = is_on_baseline(positions);
        Self { bounds: bounds.unwrap_or_default(), ends, largest_glyph, on_baseline, outlines: true }
    }

    /// The left and the right edge of the ink on the device when Skia has moved each glyph along the baseline to one
    /// of its places. `x` takes a position of the run to the device.
    pub(crate) fn placed(&self, options: TextOptions, x: impl Fn(f32) -> f64) -> [f64; 2] {
        /// How far the position Skia works out in single precision may be from the one here.
        const UNCERTAIN: f64 = 1.0 / 256.0;
        let step = step(options);
        // Skia adds half a step and takes the place before that.
        let move_of = |position: f32, uncertain: f64| {
            let at = x(position);
            ((at + 0.5 * step + uncertain) / step).floor() * step - at
        };
        let [left, right] = &self.ends;
        [
            (x(self.bounds.left) + move_of(left.position, -UNCERTAIN)).min(x(left.others) - 0.5 * step),
            (x(self.bounds.right) + move_of(right.position, UNCERTAIN)).max(x(right.others) + 0.5 * step),
        ]
    }

    /// The baseline the masks of the run are drawn at, when Skia moves it to a whole pixel: `baseline` is the one of
    /// the run on the device.
    pub(crate) fn snapped_baseline(&self, options: TextOptions, size: f32, baseline: f32) -> Option<f32> {
        (self.on_baseline
            && size <= LARGEST_MASK
            && options.baseline_pixel_alignment != BaselinePixelAlignment::Unaligned)
            .then(|| (baseline + 0.5).floor())
    }

    /// How far the masks reach over the ink, where the glyphs are on a whole pixel of the baseline and have been
    /// moved along it ([`placed`](Self::placed)). `sizes` are the pixels to the em along and across the baseline.
    ///
    /// This is what the font scaler draws outside the outline. On Apple's systems CoreText draws hinted text, which
    /// there means smoothed, a little bolder: by at most 0.0025 of the size along the baseline, more across it. From
    /// 7 to 18 pixels to the em it also moves the upper edges of a glyph up to the next whole pixel, by up to 0.85
    /// pixels, with any hinting; the lower ones it never moves out. Without antialiasing it fits the outlines to the
    /// pixels in all directions, by up to 1.6 pixels at 18 and 2.3 at 64 pixels to the em. That was measured glyph by
    /// glyph on macOS 26 and 27, which are the same in it. FreeType draws the outlines as they are when they are not
    /// hinted, each point on the nearest 64th of a pixel. The filter for subpixels blurs over one more. The test
    /// `the_masks_of_glyphs_stay_within_their_ink` holds all of it.
    ///
    /// Of hinted text of the other scalers this is only what is taken where the masks are not asked for, when the
    /// glyphs are turned, which FreeType does not hint, or drawn as outlines.
    pub(crate) fn room(&self, options: TextOptions, sizes: [f32; 2]) -> Room {
        let size = f64::from(sizes[0].max(sizes[1]));
        let filtered = options.text_rendering_mode == TextRenderingMode::SubpixelAntialias;
        if cfg!(target_vendor = "apple") && options.text_rendering_mode == TextRenderingMode::Alias {
            let outside = 1.25 + size.min(f64::from(LARGEST_MASK)) / 32.0;
            return Room { along: outside, above: outside, below: outside };
        }
        if !self.outlines || size > f64::from(LARGEST_MASK) {
            return Room { along: 1.5, above: 1.5, below: 1.5 };
        }
        if cfg!(target_vendor = "apple") {
            let across = 0.05 + (0.02 * size).min(0.7);
            let along = if filtered { across } else { 0.01 + (0.005 * size).min(0.7) };
            let raised = RAISED.start < sizes[0].max(sizes[1]) && sizes[0].min(sizes[1]) < RAISED.end;
            return Room { along, above: if raised { across.max(1.0) } else { across }, below: across };
        }
        if is_hinted(options) || cfg!(windows) {
            let outside = 1.25 + if filtered { 1.0 } else { 0.0 };
            return Room { along: outside, above: outside, below: outside };
        }
        let across = 1.0 / 32.0;
        Room { along: across + if filtered { 1.0 } else { 0.0 }, above: across, below: across }
    }

    /// How far the masks reach over the boxes the scaler gave for them ([`of_masks`](Self::of_masks)): it gives those
    /// of text without the filter for subpixels.
    #[cfg(not(target_vendor = "apple"))]
    pub(crate) fn room_of_masks(options: TextOptions) -> Room {
        let filtered = options.text_rendering_mode == TextRenderingMode::SubpixelAntialias;
        Room { along: if filtered { 1.0 } else { 0.0 }, above: 0.0, below: 0.0 }
    }

    /// How far the masks reach over the ink on any side, wherever the glyphs are.
    pub(crate) fn room_anywhere(Room { along, above, below }: Room, options: TextOptions) -> f64 {
        // The baseline goes to the nearest pixel, too.
        (along + 0.5 * step(options)).max(above).max(below) + 0.5
    }
}

/// Whether the outlines of the glyphs are fitted to the pixels.
fn is_hinted(options: TextOptions) -> bool {
    resolve_font_hinting(options.text_hinting_mode, cfg!(target_os = "emscripten")) != sk::FontHinting::None
}

/// Whether only the scaler knows how far the masks of upright text reach over the outlines.
///
/// The hinting of FreeType is what the program of the font does, and that may be anything: an accent goes up by 5
/// pixels at 126 pixels to the em, and the letters of a font that was not made for 6 are 20 pixels wider there. The
/// masks of DirectWrite are wider than the outlines also without hinting.
#[cfg(not(target_vendor = "apple"))]
pub(crate) fn tells_of_masks(options: TextOptions) -> bool {
    cfg!(windows) || is_hinted(options)
}

/// What of the options of a text changes its masks, and never 0.
#[cfg(not(target_vendor = "apple"))]
fn mask_key(options: TextOptions) -> u32 {
    1 << 16 | (options.text_rendering_mode as u32) << 8 | options.text_hinting_mode as u32
}

fn is_on_baseline(positions: &[sk::Point]) -> bool {
    positions.iter().all(|position| position.y == 0.0)
}

/// Calls `measure` with the boxes of `glyphs` glyphs, on the stack where they fit there.
fn with_boxes<R>(glyphs: usize, measure: impl FnOnce(&mut [sk::Rect]) -> R) -> R {
    if glyphs <= STACK_GLYPHS {
        measure(&mut [sk::Rect::default(); STACK_GLYPHS][..glyphs])
    } else {
        measure(&mut vec![sk::Rect::default(); glyphs])
    }
}

/// How far apart the places are that Skia moves a glyph along the baseline to: a quarter of a pixel, or a pixel for
/// text without antialiasing.
fn step(options: TextOptions) -> f64 {
    if options.text_rendering_mode == TextRenderingMode::Alias { 1.0 } else { 0.25 }
}

/// The sizes, in pixels to the em, at which CoreText moves the upper edges of a glyph to whole pixels: 7 to 18, and
/// a little more on both sides.
const RAISED: std::ops::Range<f32> = 6.5..20.0;

/// The size from which on glyphs may be drawn as paths or distance fields, on no whole pixel.
pub(crate) const LARGEST_MASK: f32 = 128.0;

/// Calls `use_it` with what is kept of the glyphs of the typeface of `font`, made in the way `masks` says.
fn with_measured<R>(font: &sk::Font, masks: u32, use_it: impl FnOnce(&Measured) -> R) -> R {
    let typeface = font.typeface();
    let key = (typeface.unique_id(), font.skew_x().to_bits(), font.scale_x().to_bits(), masks);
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
        use_it(&measured[0])
    })
}

/// Writes the box of each glyph at [`MEASURED_SIZE`]; `false` when the glyphs of the typeface may be pictures.
fn measure(font: &sk::Font, glyphs: &[u16], boxes: &mut [sk::Rect]) -> bool {
    with_measured(font, 0, |measured| {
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
