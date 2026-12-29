//! Glyph runs of a frame that are drawn as one (not from upstream; docs/dotnet-architecture.md, "What the
//! renderer is not told").
//!
//! A page of labels is a page of short glyph runs, and Skia works per draw of a text blob, not per glyph: it finds
//! the blob in its cache, tests it against the clip, makes a key of its paint, records a draw and sorts it. The
//! glyphs of all runs with the same font, text options, colour and scale can be one blob instead. A run waits here
//! ([`MergedText::add`]) until something is drawn over its pixels or the canvas is given away, and then all that
//! wait are drawn at once ([`MergedText::draw`]).
//!
//! The pixels are the ones of the separate draws:
//!
//! - Skia draws a glyph of a mask at a whole pixel and one of four fractions of it, both read from the position of
//!   the glyph on the device. A merged blob is drawn with the scale of its runs and no translation, at positions
//!   that Skia takes to the same number of the device ([`place`]); a run with a glyph for which there is none is
//!   not merged.
//! - The pixels of the runs that wait are known ([`Coverage`]), and no draw that touches one of them, a run
//!   included, passes them. Draws that share no pixel give the same picture in either order.

use crate::drawing_context_impl::{SolidFillState, SolidState};
use crate::glyph_run_impl::GlyphRunImpl;
use crate::held_clips::DeviceRect;
use ferroui_rendering_contracts::media::TextOptions;
use skia_safe as sk;
use std::cell::RefCell;

/// The glyphs of the longest run that is merged. Skia keeps what it made of the blob of a run, and a merged blob is
/// made anew for each frame, at a cost per glyph: from about this length on, a run that stays where it is costs
/// less by itself. This is for a frame that is recorded: the threads of its bands look for the blob of a run in caches
/// of their own.
pub(crate) const MOST_GLYPHS: usize = 48;

/// The same for a frame that is drawn on its surface at once. Counted with 6 to 48 (desktop-performance.md, section
/// 9.114): texts of five letters are drawn for half the cost together, and those of 20 to 40 for 4 % less apart.
pub(crate) const MOST_GLYPHS_AT_ONCE: usize = 24;

/// The largest text that is merged, in pixels of the device: larger glyphs may be paths or distance fields, whose
/// place on the device is not a whole pixel.
const LARGEST_SIZE: f32 = 96.0;

/// The largest glyph that is merged, in pixels of the device (a glyph of more than 254 is not a mask of the atlas).
const LARGEST_GLYPH: f32 = 200.0;

/// The combinations of font, options, colour and scale that wait at once.
const MOST_BLOBS: usize = 64;

/// The sets of runs that a thread keeps for its next frames: one for each band of a frame.
const KEPT: usize = crate::held_clips::MOST_CANVASES;

/// How many frames in a row may use less than a quarter of the kept storage before it is given back.
const IDLE_FRAMES: u32 = 120;

const BLOCK: i32 = 64;

/// The pixels of a block of 64 by 64, a word for each row.
type Block = [u64; BLOCK as usize];

/// A set of pixels of the canvas, in blocks that exist where a pixel is in the set.
#[derive(Default)]
struct Coverage {
    /// The size of the canvas.
    width: i32,
    height: i32,
    /// How many blocks there are beside and below each other.
    columns: i32,
    rows: i32,
    /// For each block of the canvas its place in `blocks` plus one, or 0.
    places: Vec<u32>,
    /// The blocks, of which the first `used` are in use.
    blocks: Vec<Block>,
    /// The entry of `places` of each block in use.
    owners: Vec<u32>,
}

impl Coverage {
    /// Makes it the empty set for a canvas of `width` by `height` pixels.
    fn resize(&mut self, width: i32, height: i32) {
        (self.width, self.height) = (width.max(1), height.max(1));
        let columns = (self.width + BLOCK - 1) / BLOCK;
        let rows = (self.height + BLOCK - 1) / BLOCK;
        if (columns, rows) != (self.columns, self.rows) {
            (self.columns, self.rows) = (columns, rows);
            self.places.clear();
            self.places.resize((columns * rows) as usize, 0);
            self.owners.clear();
        } else {
            self.clear();
        }
    }

    fn clear(&mut self) {
        for owner in self.owners.drain(..) {
            self.places[owner as usize] = 0;
        }
    }

    /// The part of `pixels` on the canvas.
    #[inline]
    fn on_canvas(&self, pixels: &DeviceRect) -> DeviceRect {
        pixels.intersect(&DeviceRect { left: 0, top: 0, right: self.width, bottom: self.height })
    }

    /// The columns of `pixels` in the block column `column`, as bits.
    #[inline]
    fn mask(pixels: &DeviceRect, column: i32) -> u64 {
        let start = (pixels.left - column * BLOCK).max(0);
        let end = (pixels.right - column * BLOCK).min(BLOCK);
        // `end` is in 1..=64 and `start` in 0..64 for a column the pixels meet.
        (u64::MAX << start) & (u64::MAX >> (BLOCK - end))
    }

    /// Whether one of `pixels` is in the set.
    fn meets(&self, pixels: &DeviceRect) -> bool {
        let pixels = self.on_canvas(pixels);
        if self.owners.is_empty() || pixels.is_empty() {
            return false;
        }
        for row in pixels.top / BLOCK..=(pixels.bottom - 1) / BLOCK {
            let lines = self.lines(&pixels, row);
            for column in pixels.left / BLOCK..=(pixels.right - 1) / BLOCK {
                let place = self.places[(row * self.columns + column) as usize];
                if place == 0 {
                    continue;
                }
                // All lines of the block, and not up to the first that is met: most runs meet none.
                let met = self.blocks[place as usize - 1][lines.clone()].iter().fold(0, |met, line| met | line);
                if met & Self::mask(&pixels, column) != 0 {
                    return true;
                }
            }
        }
        false
    }

    /// Adds `pixels` to the set.
    fn add(&mut self, pixels: &DeviceRect) {
        let pixels = self.on_canvas(pixels);
        if pixels.is_empty() {
            return;
        }
        for row in pixels.top / BLOCK..=(pixels.bottom - 1) / BLOCK {
            let lines = self.lines(&pixels, row);
            for column in pixels.left / BLOCK..=(pixels.right - 1) / BLOCK {
                let owner = (row * self.columns + column) as usize;
                if self.places[owner] == 0 {
                    let used = self.owners.len();
                    match self.blocks.get_mut(used) {
                        Some(block) => *block = [0; BLOCK as usize],
                        None => self.blocks.push([0; BLOCK as usize]),
                    }
                    self.owners.push(owner as u32);
                    self.places[owner] = used as u32 + 1;
                }
                let mask = Self::mask(&pixels, column);
                for line in &mut self.blocks[self.places[owner] as usize - 1][lines.clone()] {
                    *line |= mask;
                }
            }
        }
    }

    /// The rows of `pixels` in the block row `row`.
    #[inline]
    fn lines(&self, pixels: &DeviceRect, row: i32) -> std::ops::Range<usize> {
        let start = (pixels.top - row * BLOCK).max(0) as usize;
        let end = (pixels.bottom - row * BLOCK).min(BLOCK) as usize;
        start..end
    }
}

/// The glyphs of the runs with one font, colour and scale.
struct Blob {
    /// The font of the runs, without the text options.
    run_font: sk::Font,
    options: TextOptions,
    fill: SolidFillState,
    scale: [f32; 2],
    /// The font with the text options.
    font: sk::Font,
    glyphs: Vec<u16>,
    positions: Vec<sk::Point>,
}

/// A run to be merged: its glyphs under a transform that only scales and moves.
pub(crate) struct TextToMerge<'a> {
    pub run: &'a GlyphRunImpl,
    /// Resolved for the transform and the edge mode.
    pub options: TextOptions,
    pub fill: SolidFillState,
    pub origin: sk::Point,
    pub scale: [f32; 2],
    pub offset: [f32; 2],
    /// The pixels its glyphs touch.
    pub pixels: DeviceRect,
}

impl TextToMerge<'_> {
    /// Whether a run can be merged at all: one of up to `most` glyphs that are masks at the scale.
    pub(crate) fn is_mergeable(run: &GlyphRunImpl, scale: [f32; 2], most: usize) -> bool {
        let scale = scale[0].max(scale[1]);
        let glyphs = run.glyph_indices().len();
        glyphs > 0
            && glyphs <= most
            // An empty box: only spaces, or glyphs of which nothing is known.
            && !run.ink().bounds.is_empty()
            && run.font().size() * scale <= LARGEST_SIZE
            && run.ink().largest_glyph * scale <= LARGEST_GLYPH
    }
}

/// The glyph runs of a canvas that wait to be drawn.
#[derive(Default)]
pub(crate) struct MergedText {
    covered: Coverage,
    blobs: Vec<Blob>,
    /// The blob the last run was added to.
    last: usize,
    runs: usize,
    /// The storage of blobs that were drawn.
    spare: Vec<(Vec<u16>, Vec<sk::Point>)>,
    /// How often in the frame the runs were drawn because something came over them, and how many runs.
    covered_draws: usize,
    covered_runs: usize,
    /// The most blocks in use at once in the frame.
    most_blocks: usize,
    idle_frames: u32,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static MERGED_TEXTS: RefCell<Vec<Box<MergedText>>> = const { RefCell::new(Vec::new()) };
}

impl MergedText {
    /// An empty set of runs for a canvas of the given size.
    pub(crate) fn take(width: i32, height: i32) -> Box<Self> {
        let mut text = MERGED_TEXTS.with(|kept| kept.borrow_mut().pop()).unwrap_or_default();
        text.covered.resize(width, height);
        text
    }

    /// Keeps the storage for a later frame of this thread.
    pub(crate) fn recycle(mut self: Box<Self>) {
        debug_assert!(self.is_empty(), "runs that wait are drawn before the canvas ends");
        self.blobs.clear();
        self.covered.clear();
        (self.last, self.runs, self.covered_draws, self.covered_runs) = (0, 0, 0, 0);
        let used = std::mem::take(&mut self.most_blocks);
        if self.covered.blocks.len() > 4 * used.max(16) {
            self.idle_frames += 1;
            if self.idle_frames >= IDLE_FRAMES {
                self.idle_frames = 0;
                self.covered.blocks.truncate(2 * used);
                self.covered.blocks.shrink_to_fit();
                self.spare = Vec::new();
            }
        } else {
            self.idle_frames = 0;
        }
        MERGED_TEXTS.with(|kept| {
            let mut kept = kept.borrow_mut();
            if kept.len() < KEPT {
                kept.push(self);
            }
        });
    }

    /// How many runs wait.
    #[cfg(test)]
    pub(crate) fn runs(&self) -> usize {
        self.runs
    }

    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.runs == 0
    }

    /// Whether a run that waits touches one of `pixels` (`None`: any pixel).
    #[inline]
    pub(crate) fn meets(&self, pixels: Option<&DeviceRect>) -> bool {
        !self.is_empty() && pixels.is_none_or(|pixels| self.covered.meets(pixels))
    }

    /// Whether merging pays on this canvas: not when the runs of the frame were drawn a few at a time, because each
    /// lies over the one before.
    #[inline]
    pub(crate) fn pays(&self) -> bool {
        self.covered_draws < 16 || self.covered_runs >= 4 * self.covered_draws
    }

    /// Adds a run whose pixels none that waits touches. `false`, adding nothing, when it has to be drawn by itself.
    pub(crate) fn add(&mut self, text: &TextToMerge<'_>) -> bool {
        let Some(index) = self.blob_for(text) else { return false };
        let blob = &mut self.blobs[index];
        let glyphs = text.run.glyph_indices();
        let before = blob.positions.len();
        // Skia prepends the origin to the transform: `scale * origin + offset`, rounded twice.
        let place_x = Placement::new(text.scale[0], text.scale[0] * text.origin.x + text.offset[0]);
        let place_y = Placement::new(text.scale[1], text.scale[1] * text.origin.y + text.offset[1]);
        let positions = text.run.glyph_positions();
        let fits = match place_x.exact && place_y.exact {
            true => place_all(positions, &mut blob.positions, |at| (place_x.place_exact(at.x), place_y.place_exact(at.y))),
            false => place_all(positions, &mut blob.positions, |at| (place_x.place(at.x), place_y.place(at.y))),
        };
        if !fits {
            blob.positions.truncate(before);
            return false;
        }
        blob.glyphs.extend_from_slice(glyphs);
        use ferroui_rendering_contracts::diagnostics::perf_counters::{add, PerfCounter};
        add(PerfCounter::RenderGlyphsDrawn, glyphs.len() as u64);
        add(PerfCounter::SkiaTextRunsMerged, 1);
        self.last = index;
        self.runs += 1;
        self.covered.add(&text.pixels);
        true
    }

    /// The blob for a run; `None` when as many wait as may.
    fn blob_for(&mut self, text: &TextToMerge<'_>) -> Option<usize> {
        let font = text.run.font();
        let fits = |blob: &Blob| {
            blob.fill == text.fill && blob.scale == text.scale && blob.options == text.options && blob.run_font == *font
        };
        // The runs of a repeated item come in the same order each time: the search begins after the last one.
        let count = self.blobs.len();
        let found = (1..=count).map(|step| (self.last + step) % count).find(|index| fits(&self.blobs[*index]));
        if found.is_some() || count >= MOST_BLOBS {
            return found;
        }
        let (glyphs, positions) = self.spare.pop().unwrap_or_default();
        self.blobs.push(Blob {
            run_font: font.clone(),
            options: text.options,
            fill: text.fill,
            scale: text.scale,
            font: text.run.font_with(text.options),
            glyphs,
            positions,
        });
        Some(count)
    }

    /// Draws the runs that wait; `covered` when a draw comes over one of them. The canvas has no clip of the context,
    /// and its matrix is another one afterwards.
    pub(crate) fn draw(&mut self, canvas: &sk::Canvas, covered: bool) {
        use ferroui_rendering_contracts::diagnostics::perf_counters::{add, PerfCounter};
        add(PerfCounter::SkiaMergedTextsDrawn, self.blobs.len() as u64);
        crate::glyph_caches::thread_draws_text();
        let mut paint = sk::Paint::default();
        let mut known = None;
        for mut blob in self.blobs.drain(..) {
            blob.fill.apply(&mut paint, known);
            known = Some(blob.fill);
            canvas.set_matrix(&sk::M44::scale(blob.scale[0], blob.scale[1], 1.0));
            // As glyphs and not as a text blob: the blob of a frame is not drawn again, and Skia would keep what it
            // makes of it for the next time.
            canvas.draw_glyphs_at(&blob.glyphs[..], &blob.positions[..], (0.0, 0.0), &blob.font, &paint);
            blob.glyphs.clear();
            blob.positions.clear();
            if self.spare.len() < 8 {
                self.spare.push((blob.glyphs, blob.positions));
            }
        }
        if covered {
            ferroui_rendering_contracts::perf_count!(SkiaMergedTextsDrawnEarly);
            self.covered_draws += 1;
            self.covered_runs += self.runs;
        }
        self.runs = 0;
        self.last = 0;
        self.most_blocks = self.most_blocks.max(self.covered.owners.len());
        self.covered.clear();
    }
}

/// Adds `positions` to `placed`, each axis by `place`. Whether all of them have a place.
#[inline]
fn place_all(
    positions: &[sk::Point],
    placed: &mut Vec<sk::Point>,
    place: impl Fn(sk::Point) -> ((f32, bool), (f32, bool)),
) -> bool {
    let mut fits = true;
    placed.extend(positions.iter().map(|position| {
        let ((x, has_x), (y, has_y)) = place(*position);
        fits &= has_x & has_y;
        sk::Point::new(x, y)
    }));
    fits
}

/// How the positions of a run on one axis are taken to those of a merged blob.
#[derive(Clone, Copy)]
struct Placement {
    scale: f32,
    offset: f32,
    /// The scale is a power of two, so a product with it is exact.
    exact: bool,
    /// One divided by the scale.
    inverse: f32,
}

/// What Skia adds to a position before it takes the whole pixel and the fraction: half of a fraction of a quarter
/// pixel where glyphs have fractions, half a pixel where they have none.
const ROUNDINGS: [f32; 2] = [0.125, 0.5];

impl Placement {
    fn new(scale: f32, offset: f32) -> Self {
        const MANTISSA: u32 = (1 << (f32::MANTISSA_DIGITS - 1)) - 1;
        Self { scale, offset, exact: scale.to_bits() & MANTISSA == 0, inverse: 1.0 / scale }
    }

    /// The position that `scale` alone takes to the number of the device that `scale` and `offset` take `position`
    /// to, and whether there is one: both with what Skia adds for the rounding, and with a product that is rounded
    /// before the addition or with it, as the compiler of Skia chose.
    #[inline]
    fn place(&self, position: f32) -> (f32, bool) {
        let placed = (self.scale * position + self.offset) / self.scale;
        let same = ROUNDINGS.iter().all(|rounding| {
            let offset = self.offset + rounding;
            self.scale * placed + rounding == self.scale * position + offset
                && (self.exact || self.scale.mul_add(placed, *rounding) == self.scale.mul_add(position, offset))
        });
        (placed, same)
    }

    /// The same where the scale is a power of two, as it is on most displays. The products and the quotient are exact
    /// then, so the number of the device is known before it is divided, and nothing here branches: a run is placed
    /// several glyphs at a time.
    #[inline]
    fn place_exact(&self, position: f32) -> (f32, bool) {
        let scaled = self.scale * position;
        let at = scaled + self.offset;
        let [part, half] = ROUNDINGS;
        let same = (at + part == scaled + (self.offset + part)) & (at + half == scaled + (self.offset + half));
        (at * self.inverse, same)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sequence of numbers that looks random and is the same in every run.
    struct Numbers(u64);

    impl Numbers {
        fn below(&mut self, limit: u32) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            ((self.0 >> 24) as u32) % limit
        }
    }

    #[test]
    fn a_set_of_pixels_answers_as_a_picture_of_them_does() {
        const SIZE: i32 = 200;
        let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
        let mut covered = Coverage::default();
        for _ in 0..40 {
            covered.resize(SIZE, SIZE);
            let mut picture = vec![false; (SIZE * SIZE) as usize];
            for _ in 0..30 {
                let left = numbers.below(260) as i32 - 30;
                let top = numbers.below(260) as i32 - 30;
                let pixels = DeviceRect {
                    left,
                    top,
                    right: left + numbers.below(90) as i32,
                    bottom: top + numbers.below(90) as i32,
                };
                let inside =
                    |x: i32, y: i32| x >= pixels.left && x < pixels.right && y >= pixels.top && y < pixels.bottom;
                let met = (0..SIZE * SIZE).any(|at| picture[at as usize] && inside(at % SIZE, at / SIZE));
                assert_eq!(met, covered.meets(&pixels), "{pixels:?}");
                if numbers.below(3) != 0 {
                    covered.add(&pixels);
                    for at in 0..SIZE * SIZE {
                        picture[at as usize] |= inside(at % SIZE, at / SIZE);
                    }
                }
            }
        }
    }

    #[test]
    fn a_placed_glyph_keeps_its_number_of_the_device() {
        let mut numbers = Numbers(0x2545_f491_4f6c_dd1d);
        for scale in [1.0f32, 2.0, 3.0, 1.25, 1.5, 0.5, 4.0] {
            let mut placed = 0;
            for _ in 0..10_000 {
                let offset = numbers.below(2_000_000) as f32 / 1000.0 - 100.0;
                let position = numbers.below(1_000_000) as f32 / 10_000.0;
                let place = Placement::new(scale, offset);
                let (at, fits) = place.place(position);
                if place.exact {
                    let (exactly, fits_exactly) = place.place_exact(position);
                    assert_eq!((exactly.to_bits(), fits_exactly), (at.to_bits(), fits));
                }
                if !fits {
                    continue;
                }
                placed += 1;
                for rounding in ROUNDINGS {
                    assert_eq!(scale * at + rounding, scale * position + (offset + rounding));
                }
            }
            // On the scales of a display almost every glyph has a place; on the others one that has none is drawn as
            // it always was.
            let least = if scale == 1.0 || scale == 2.0 { 9_900 } else { 1_000 };
            assert!(placed >= least, "{placed} of 10,000 glyphs were placed at scale {scale}");
        }
    }
}
