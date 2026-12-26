//! Y-X banded integer pixel region solver modeled on Skia `SkRegion`,
//! `pixman_region32`, and Flutter `DlRegion`.
//!
//! `PixelRegion` lives alongside [`PixelRect`] and [`LtrbPixelRect`] with zero
//! UI/object/visual dependencies so `ferroui-geometry` (#1776) can extract it
//! cleanly.
//!
//! # Representation & Canonical Invariants
//!
//! A `PixelRegion` represents an arbitrary finite union of half-open integer
//! rectangles `[left, right) × [top, bottom)` with coordinates clamped to
//! `[PixelRegion::MIN_COORD, PixelRegion::MAX_COORD]` (leaving `i32::MAX`
//! reserved as [`RUN_SENTINEL`]):
//!
//! - **Empty**: `bounds` is `(0, 0, 0, 0)`, `runs` and `band_offsets` are empty.
//! - **Single rectangle**: `bounds.left < bounds.right && bounds.top < bounds.bottom`,
//!   `runs` and `band_offsets` are empty (zero span-parsing overhead).
//! - **Complex (≥2 disjoint rectangles)**: `bounds` holds the exact tight bounding
//!   box, `runs` stores a single flat inline-first buffer of sentinel-terminated
//!   Y-X bands:
//!   `[y_top, y_bottom, x0, x1, ..., RUN_SENTINEL, ..., RUN_SENTINEL]`,
//!   and `band_offsets` stores the starting index of each band in `runs` for
//!   `O(log B)` binary search on Y followed by `O(log S)` binary search on X.
//!
//! Every band has `y_top < y_bottom`, non-empty strictly increasing X endpoints
//! (`x0 < x1 < x2 < x3 < ... < RUN_SENTINEL`, touching spans coalesced), and
//! vertically touching bands (`prev.y_bottom == curr.y_top`) never share
//! identical X-span runs (automatic vertical debanding). This canonical form is
//! unique for every representable pixel set.

use crate::platform::{LtrbPixelRect, LtrbRect};
use crate::{PixelPoint, PixelRect, PixelVector};
use smallvec::SmallVec;
use std::cmp::Ordering;
use std::fmt;

/// Sentinel value marking the end of a band's X-span list and the end of the
/// flat run buffer.
const RUN_SENTINEL: i32 = i32::MAX;

/// Inline run-buffer capacity in `i32` elements.
///
/// A single-span band occupies 5 `i32` values (`[y_top, y_bot, x0, x1, SENTINEL]`).
/// With 64 elements (256 bytes inline), up to 12 completely distinct Y bands
/// (`12 * 5 + 1 = 61 <= 64`) or 20+ multi-span rectangles fit without heap
/// allocation.
const INLINE_RUNS: usize = 64;

/// Inline band-offset capacity in `u32` elements (up to 12 Y bands inline).
const INLINE_BANDS: usize = 12;

/// Boolean set operations on [`PixelRegion`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PixelRegionOp {
    /// Set union (`A ∪ B`).
    Union = 0b1110,
    /// Set intersection (`A ∩ B`).
    Intersect = 0b1000,
    /// Set difference (`A \ B`).
    Difference = 0b0010,
    /// Symmetric difference (`A △ B`).
    Xor = 0b0110,
}

impl PixelRegionOp {
    #[inline]
    const fn mask(self) -> u8 {
        self as u8
    }
}

/// Canonical, Y-X banded integer pixel region.
#[derive(Clone)]
pub struct PixelRegion {
    bounds: LtrbPixelRect,
    runs: SmallVec<[i32; INLINE_RUNS]>,
    band_offsets: SmallVec<[u32; INLINE_BANDS]>,
}

impl Default for PixelRegion {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for PixelRegion {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.bounds == other.bounds && self.runs == other.runs
    }
}

impl Eq for PixelRegion {}

impl fmt::Debug for PixelRegion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PixelRegion")
            .field("bounds", &self.bounds)
            .field("rect_count", &self.rect_count())
            .field("band_count", &self.band_count())
            .finish()
    }
}

/// Zero-allocation iterator yielding minimal debanded disjoint [`PixelRect`]s.
#[derive(Clone)]
pub struct PixelRegionRects<'a> {
    inner: PixelRegionLtrbRects<'a>,
}

impl Iterator for PixelRegionRects<'_> {
    type Item = PixelRect;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(ltrb_to_pixel_rect_saturating)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

/// Zero-allocation iterator yielding minimal debanded disjoint [`LtrbPixelRect`]s.
#[derive(Clone)]
pub struct PixelRegionLtrbRects<'a> {
    runs: &'a [i32],
    single: Option<LtrbPixelRect>,
    cursor: usize,
    y_top: i32,
    y_bottom: i32,
    remaining: usize,
}

impl Iterator for PixelRegionLtrbRects<'_> {
    type Item = LtrbPixelRect;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if let Some(rect) = self.single.take() {
            self.remaining = 0;
            return Some(rect);
        }
        if self.remaining == 0 {
            return None;
        }
        loop {
            let x0 = *self.runs.get(self.cursor)?;
            if x0 != RUN_SENTINEL {
                let x1 = *self.runs.get(self.cursor + 1)?;
                self.cursor += 2;
                self.remaining -= 1;
                return Some(LtrbPixelRect::new(x0, self.y_top, x1, self.y_bottom));
            }
            // Advance past band terminator sentinel into the next band header.
            self.cursor += 1;
            let next_y_top = *self.runs.get(self.cursor)?;
            if next_y_top == RUN_SENTINEL {
                self.remaining = 0;
                return None;
            }
            self.y_top = next_y_top;
            self.y_bottom = *self.runs.get(self.cursor + 1)?;
            self.cursor += 2;
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl ExactSizeIterator for PixelRegionLtrbRects<'_> {
    #[inline]
    fn len(&self) -> usize {
        self.remaining
    }
}

impl ExactSizeIterator for PixelRegionRects<'_> {
    #[inline]
    fn len(&self) -> usize {
        self.inner.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BandSpans<'a> {
    Single([i32; 2]),
    Slice(&'a [i32]),
}

/// A horizontal scanline band `(y_top, y_bottom)` and its sorted, disjoint X-span
/// pairs `[x0, x1, x2, x3, ...]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRegionBand<'a> {
    pub y_top: i32,
    pub y_bottom: i32,
    spans: BandSpans<'a>,
}

impl<'a> PixelRegionBand<'a> {
    /// Returns the sorted, non-overlapping X-span endpoints `[x0, x1, ...]` of
    /// this band without allocating.
    #[inline]
    pub fn spans(&self) -> &[i32] {
        match &self.spans {
            BandSpans::Single(arr) => arr,
            BandSpans::Slice(s) => s,
        }
    }
}

/// Zero-allocation iterator over canonical horizontal bands of a [`PixelRegion`].
#[derive(Clone)]
pub struct PixelRegionBands<'a> {
    region: &'a PixelRegion,
    band_index: usize,
    single_done: bool,
}

impl<'a> Iterator for PixelRegionBands<'a> {
    type Item = PixelRegionBand<'a>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.region.is_empty() {
            return None;
        }
        if self.region.runs.is_empty() {
            if self.single_done {
                return None;
            }
            self.single_done = true;
            return Some(PixelRegionBand {
                y_top: self.region.bounds.top,
                y_bottom: self.region.bounds.bottom,
                spans: BandSpans::Single([self.region.bounds.left, self.region.bounds.right]),
            });
        }
        let b = self.band_index;
        let offsets = &self.region.band_offsets;
        if b >= offsets.len() {
            return None;
        }
        self.band_index = b + 1;
        let start = offsets[b] as usize;
        let end = band_end_index(&self.region.runs, offsets, b);
        Some(PixelRegionBand {
            y_top: self.region.runs[start],
            y_bottom: self.region.runs[start + 1],
            spans: BandSpans::Slice(&self.region.runs[start + 2..end]),
        })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = if self.region.is_empty() {
            0
        } else if self.region.runs.is_empty() {
            usize::from(!self.single_done)
        } else {
            self.region.band_offsets.len().saturating_sub(self.band_index)
        };
        (rem, Some(rem))
    }
}

impl ExactSizeIterator for PixelRegionBands<'_> {}

#[inline]
const fn is_valid_ltrb(r: LtrbPixelRect) -> bool {
    r.left < r.right && r.top < r.bottom
}

#[inline]
const fn ltrb_intersects(a: LtrbPixelRect, b: LtrbPixelRect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

#[inline]
const fn ltrb_contains(outer: LtrbPixelRect, inner: LtrbPixelRect) -> bool {
    inner.left >= outer.left
        && inner.right <= outer.right
        && inner.top >= outer.top
        && inner.bottom <= outer.bottom
}

#[inline]
fn ltrb_to_pixel_rect_saturating(r: LtrbPixelRect) -> PixelRect {
    let w = (i64::from(r.right) - i64::from(r.left)).clamp(0, i64::from(i32::MAX)) as i32;
    let h = (i64::from(r.bottom) - i64::from(r.top)).clamp(0, i64::from(i32::MAX)) as i32;
    PixelRect::new(r.left, r.top, w, h)
}

#[inline]
fn band_end_index(runs: &[i32], offsets: &[u32], band_idx: usize) -> usize {
    if band_idx + 1 < offsets.len() {
        offsets[band_idx + 1] as usize - 1
    } else {
        runs.len() - 2
    }
}

impl PixelRegion {
    /// Minimum representable integer coordinate.
    pub const MIN_COORD: i32 = i32::MIN;
    /// Maximum representable integer coordinate (`i32::MAX` is reserved as the
    /// internal run sentinel).
    pub const MAX_COORD: i32 = i32::MAX - 1;

    /// Creates an empty region without allocating.
    #[inline]
    pub fn new() -> Self {
        Self {
            bounds: LtrbPixelRect::new(0, 0, 0, 0),
            runs: SmallVec::new(),
            band_offsets: SmallVec::new(),
        }
    }

    /// Creates an empty region without allocating.
    #[inline]
    pub fn empty() -> Self {
        Self::new()
    }

    /// Normalizes and clamps a [`PixelRect`] to a non-empty [`LtrbPixelRect`],
    /// returning `None` if empty or degenerate.
    #[inline]
    pub fn normalize_pixel_rect(rect: PixelRect) -> Option<LtrbPixelRect> {
        if rect.width <= 0 || rect.height <= 0 {
            return None;
        }
        let left = rect.x.clamp(Self::MIN_COORD, Self::MAX_COORD);
        let top = rect.y.clamp(Self::MIN_COORD, Self::MAX_COORD);
        let right = (i64::from(rect.x) + i64::from(rect.width))
            .clamp(i64::from(Self::MIN_COORD), i64::from(Self::MAX_COORD)) as i32;
        let bottom = (i64::from(rect.y) + i64::from(rect.height))
            .clamp(i64::from(Self::MIN_COORD), i64::from(Self::MAX_COORD)) as i32;
        if left < right && top < bottom {
            Some(LtrbPixelRect::new(left, top, right, bottom))
        } else {
            None
        }
    }

    /// Normalizes and clamps an [`LtrbPixelRect`], returning `None` if empty or
    /// inverted.
    #[inline]
    pub fn normalize_ltrb(rect: LtrbPixelRect) -> Option<LtrbPixelRect> {
        let left = rect.left.clamp(Self::MIN_COORD, Self::MAX_COORD);
        let top = rect.top.clamp(Self::MIN_COORD, Self::MAX_COORD);
        let right = rect.right.clamp(Self::MIN_COORD, Self::MAX_COORD);
        let bottom = rect.bottom.clamp(Self::MIN_COORD, Self::MAX_COORD);
        if left < right && top < bottom {
            Some(LtrbPixelRect::new(left, top, right, bottom))
        } else {
            None
        }
    }

    /// Creates a region from a single [`PixelRect`] without allocating.
    #[inline]
    pub fn from_rect(rect: PixelRect) -> Self {
        let mut r = Self::new();
        r.set_rect(rect);
        r
    }

    /// Creates a region from a single [`LtrbPixelRect`] without allocating.
    #[inline]
    pub fn from_ltrb(rect: LtrbPixelRect) -> Self {
        let mut r = Self::new();
        r.set_ltrb(rect);
        r
    }

    /// Batch-constructs a canonical region from a slice of [`PixelRect`]s in
    /// `O(N log N)` time (avoiding `O(N^2)` incremental union blow-up).
    pub fn from_rects(rects: &[PixelRect]) -> Self {
        let mut r = Self::new();
        r.set_rects(rects);
        r
    }

    /// Batch-constructs a canonical region from a slice of [`LtrbPixelRect`]s in
    /// `O(N log N)` time.
    pub fn from_ltrb_rects(rects: &[LtrbPixelRect]) -> Self {
        let mut r = Self::new();
        r.set_ltrb_rects(rects);
        r
    }

    /// Resets the region to empty while retaining any allocated capacity for reuse.
    #[inline]
    pub fn clear(&mut self) {
        self.bounds = LtrbPixelRect::new(0, 0, 0, 0);
        self.runs.clear();
        self.band_offsets.clear();
    }

    /// Replaces this region with a single [`PixelRect`].
    #[inline]
    pub fn set_rect(&mut self, rect: PixelRect) {
        self.runs.clear();
        self.band_offsets.clear();
        self.bounds = Self::normalize_pixel_rect(rect).unwrap_or_default();
    }

    /// Replaces this region with a single [`LtrbPixelRect`].
    #[inline]
    pub fn set_ltrb(&mut self, rect: LtrbPixelRect) {
        self.runs.clear();
        self.band_offsets.clear();
        self.bounds = Self::normalize_ltrb(rect).unwrap_or_default();
    }

    /// Replaces this region with the batch union of `rects`.
    pub fn set_rects(&mut self, rects: &[PixelRect]) {
        let mut normalized: SmallVec<[LtrbPixelRect; 16]> = SmallVec::with_capacity(rects.len());
        for &r in rects {
            if let Some(nr) = Self::normalize_pixel_rect(r) {
                normalized.push(nr);
            }
        }
        self.build_from_normalized(&mut normalized);
    }

    /// Replaces this region with the batch union of `rects`.
    pub fn set_ltrb_rects(&mut self, rects: &[LtrbPixelRect]) {
        let mut normalized: SmallVec<[LtrbPixelRect; 16]> = SmallVec::with_capacity(rects.len());
        for &r in rects {
            if let Some(nr) = Self::normalize_ltrb(r) {
                normalized.push(nr);
            }
        }
        self.build_from_normalized(&mut normalized);
    }

    /// Builds canonical bands from a list of already-normalized non-empty rectangles.
    fn build_from_normalized(&mut self, rects: &mut [LtrbPixelRect]) {
        self.clear();
        match rects.len() {
            0 => return,
            1 => {
                self.bounds = rects[0];
                return;
            }
            _ => {}
        }

        // Sort by (top, left, bottom, right) so spatially adjacent rows and spans
        // coalesce immediately.
        rects.sort_unstable_by(|a, b| {
            a.top
                .cmp(&b.top)
                .then_with(|| a.left.cmp(&b.left))
                .then_with(|| a.bottom.cmp(&b.bottom))
                .then_with(|| a.right.cmp(&b.right))
        });

        // Fast linear pass: if sorted rects decompose cleanly into non-overlapping
        // horizontal bands (common for TreeDataGrid cells, already-debanded inputs,
        // and sparse dirty-rect lists), emit directly in O(N) with zero merges.
        if self.try_emit_sorted_disjoint_bands(rects) {
            return;
        }

        // General Y-sweep scanline emitter: collects all distinct Y event
        // coordinates and maintains an X-sorted active interval list per band
        // with zero intermediate `PixelRegion` allocations.
        let mut ys: SmallVec<[i32; 64]> = SmallVec::with_capacity(rects.len() * 2);
        for &r in rects.iter() {
            ys.push(r.top);
            ys.push(r.bottom);
        }
        ys.sort_unstable();
        ys.dedup();

        let mut active: SmallVec<[LtrbPixelRect; 32]> = SmallVec::new();
        let mut next_rect = 0usize;
        let mut min_x = i32::MAX;
        let mut max_x = i32::MIN;

        for pair in ys.windows(2) {
            let y0 = pair[0];
            let y1 = pair[1];
            active.retain(|r| r.bottom > y0);
            let mut added_any = false;
            while next_rect < rects.len() && rects[next_rect].top <= y0 {
                if rects[next_rect].bottom > y0 {
                    active.push(rects[next_rect]);
                    added_any = true;
                }
                next_rect += 1;
            }
            if active.is_empty() {
                continue;
            }
            if added_any && active.len() > 1 {
                active.sort_unstable_by_key(|r| r.left);
            }

            let band_start = self.runs.len();
            self.runs.push(y0);
            self.runs.push(y1);

            let mut cur_left = active[0].left;
            let mut cur_right = active[0].right;
            for r in &active[1..] {
                if r.left <= cur_right {
                    if r.right > cur_right {
                        cur_right = r.right;
                    }
                } else {
                    self.runs.push(cur_left);
                    self.runs.push(cur_right);
                    cur_left = r.left;
                    cur_right = r.right;
                }
            }
            self.runs.push(cur_left);
            self.runs.push(cur_right);
            self.runs.push(RUN_SENTINEL);

            let first_x = self.runs[band_start + 2];
            let last_x = self.runs[self.runs.len() - 2];
            if first_x < min_x {
                min_x = first_x;
            }
            if last_x > max_x {
                max_x = last_x;
            }
            finish_band(&mut self.runs, &mut self.band_offsets, band_start, y0, y1);
        }

        finalize_region_runs(self, min_x, max_x);
    }

    /// Attempts a single-pass O(N) band emission when every rectangle with the
    /// same `top` also shares the same `bottom` and never overlaps a later band's
    /// `top`. Returns `false` if any vertical overlap exists (clearing `self`).
    fn try_emit_sorted_disjoint_bands(&mut self, rects: &[LtrbPixelRect]) -> bool {
        let mut idx = 0usize;
        let mut min_x = i32::MAX;
        let mut max_x = i32::MIN;
        let mut prev_bottom = i32::MIN;

        while idx < rects.len() {
            let y_top = rects[idx].top;
            let y_bottom = rects[idx].bottom;
            if y_top < prev_bottom {
                self.clear();
                return false;
            }
            let band_start = self.runs.len();
            self.runs.push(y_top);
            self.runs.push(y_bottom);

            let mut cur_left = rects[idx].left;
            let mut cur_right = rects[idx].right;
            idx += 1;

            while idx < rects.len() && rects[idx].top == y_top {
                if rects[idx].bottom != y_bottom {
                    self.clear();
                    return false;
                }
                let next_left = rects[idx].left;
                let next_right = rects[idx].right;
                if next_left <= cur_right {
                    if next_right > cur_right {
                        cur_right = next_right;
                    }
                } else {
                    self.runs.push(cur_left);
                    self.runs.push(cur_right);
                    cur_left = next_left;
                    cur_right = next_right;
                }
                idx += 1;
            }
            self.runs.push(cur_left);
            self.runs.push(cur_right);
            self.runs.push(RUN_SENTINEL);

            // Check that the next rect (if any) starts at or after y_bottom.
            if idx < rects.len() && rects[idx].top < y_bottom {
                self.clear();
                return false;
            }

            // Vertical debanding with the immediately preceding band.
            let first_x = self.runs[band_start + 2];
            let last_x = self.runs[self.runs.len() - 2];
            if first_x < min_x {
                min_x = first_x;
            }
            if last_x > max_x {
                max_x = last_x;
            }
            finish_band(
                &mut self.runs,
                &mut self.band_offsets,
                band_start,
                y_top,
                y_bottom,
            );
            prev_bottom = y_bottom;
        }

        finalize_region_runs(self, min_x, max_x);
        true
    }

    // --- Queries ------------------------------------------------------------

    /// Returns `true` if the region contains no pixels.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        !is_valid_ltrb(self.bounds)
    }

    /// Returns `true` if the region is a single non-empty rectangle.
    #[inline]
    pub fn is_rect(&self) -> bool {
        is_valid_ltrb(self.bounds) && self.runs.is_empty()
    }

    /// Returns `true` if the region consists of 2 or more disjoint rectangles.
    #[inline]
    pub fn is_complex(&self) -> bool {
        !self.runs.is_empty()
    }

    /// Returns the tight integer bounding box of the region, or `(0, 0, 0, 0)`
    /// when empty.
    #[inline]
    pub const fn bounds(&self) -> LtrbPixelRect {
        self.bounds
    }

    /// Returns the tight bounding box as a [`PixelRect`].
    #[inline]
    pub fn bounds_pixel_rect(&self) -> PixelRect {
        if self.is_empty() {
            PixelRect::default()
        } else {
            ltrb_to_pixel_rect_saturating(self.bounds)
        }
    }

    /// Returns the tight bounding box as an unscaled [`LtrbRect`].
    #[inline]
    pub fn bounds_ltrb(&self) -> LtrbRect {
        if self.is_empty() {
            LtrbRect::default()
        } else {
            self.bounds.to_ltrb_rect_unscaled()
        }
    }

    /// Returns the number of canonical horizontal Y-bands (`0` when empty, `1`
    /// for a single rect).
    #[inline]
    pub fn band_count(&self) -> usize {
        if self.is_empty() {
            0
        } else if self.runs.is_empty() {
            1
        } else {
            self.band_offsets.len()
        }
    }

    /// Returns the exact number of minimal debanded rectangles in `O(1)` time.
    #[inline]
    pub fn rect_count(&self) -> usize {
        if self.is_empty() {
            0
        } else if self.runs.is_empty() {
            1
        } else {
            // runs.len() = 1 (trailing sentinel) + 3 * B (y_top, y_bot, sentinel per band) + 2 * R
            (self.runs.len() - 1 - 3 * self.band_offsets.len()) / 2
        }
    }

    /// Returns an `O(1)` upper bound (in fact exact count) of minimal debanded
    /// rectangles in this region.
    #[inline]
    pub fn rect_count_upper_bound(&self) -> usize {
        self.rect_count()
    }

    /// Returns `true` if the internal run buffer spilled onto the heap.
    #[inline]
    pub fn spilled(&self) -> bool {
        self.runs.spilled() || self.band_offsets.spilled()
    }

    /// Returns the exact total area covered by the region in pixels (`u64`).
    pub fn pixel_area(&self) -> u64 {
        if self.is_empty() {
            return 0;
        }
        if self.runs.is_empty() {
            let w = (i64::from(self.bounds.right) - i64::from(self.bounds.left)) as u64;
            let h = (i64::from(self.bounds.bottom) - i64::from(self.bounds.top)) as u64;
            return w.saturating_mul(h);
        }
        let mut total = 0u64;
        self.for_each_band(|y_top, y_bot, spans| {
            let h = (i64::from(y_bot) - i64::from(y_top)) as u64;
            let mut band_w = 0u64;
            for pair in spans.chunks_exact(2) {
                band_w = band_w.saturating_add((i64::from(pair[1]) - i64::from(pair[0])) as u64);
            }
            total = total.saturating_add(band_w.saturating_mul(h));
        });
        total
    }

    /// Tests whether `(pt.x, pt.y)` is inside the region (half-open
    /// `[left, right) × [top, bottom)` semantics) using `O(log B + log S)`
    /// binary search.
    #[inline]
    pub fn contains_point(&self, pt: PixelPoint) -> bool {
        self.contains_xy(pt.x, pt.y)
    }

    /// Tests whether `(x, y)` is inside the region (half-open semantics) using
    /// `O(log B + log S)` binary search.
    #[inline]
    pub fn contains_xy(&self, x: i32, y: i32) -> bool {
        if self.is_empty()
            || x < self.bounds.left
            || x >= self.bounds.right
            || y < self.bounds.top
            || y >= self.bounds.bottom
        {
            return false;
        }
        if self.runs.is_empty() {
            return true;
        }
        self.contains_xy_complex(x, y)
    }

    fn contains_xy_complex(&self, x: i32, y: i32) -> bool {
        let offsets = &self.band_offsets;
        let runs = &self.runs;
        let b = offsets.partition_point(|&off| runs[off as usize + 1] <= y);
        if b >= offsets.len() {
            return false;
        }
        let start = offsets[b] as usize;
        if y < runs[start] {
            return false;
        }
        let end = band_end_index(runs, offsets, b);
        let spans = &runs[start + 2..end];
        let pair_count = spans.len() / 2;
        let mut lo = 0usize;
        let mut hi = pair_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if spans[mid * 2 + 1] <= x {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo < pair_count && x >= spans[lo * 2]
    }

    /// Returns `true` if `rect` overlaps any pixel of this region.
    #[inline]
    pub fn intersects_rect(&self, rect: PixelRect) -> bool {
        match Self::normalize_pixel_rect(rect) {
            Some(r) => self.intersects_ltrb(r),
            None => false,
        }
    }

    /// Returns `true` if `rect` overlaps any pixel of this region.
    #[inline]
    pub fn intersects_ltrb(&self, rect: LtrbPixelRect) -> bool {
        let Some(r) = Self::normalize_ltrb(rect) else {
            return false;
        };
        if self.is_empty() || !ltrb_intersects(self.bounds, r) {
            return false;
        }
        if self.runs.is_empty() {
            return true;
        }
        self.intersects_ltrb_complex(r)
    }

    fn intersects_ltrb_complex(&self, r: LtrbPixelRect) -> bool {
        let offsets = &self.band_offsets;
        let runs = &self.runs;
        let mut b = offsets.partition_point(|&off| runs[off as usize + 1] <= r.top);
        while b < offsets.len() {
            let start = offsets[b] as usize;
            let y_top = runs[start];
            if y_top >= r.bottom {
                return false;
            }
            let end = band_end_index(runs, offsets, b);
            let spans = &runs[start + 2..end];
            if spans_intersect_range(spans, r.left, r.right) {
                return true;
            }
            b += 1;
        }
        false
    }

    /// Returns `true` if `self` and `other` share at least one pixel.
    pub fn intersects_region(&self, other: &PixelRegion) -> bool {
        if self.is_empty() || other.is_empty() || !ltrb_intersects(self.bounds, other.bounds) {
            return false;
        }
        if self.runs.is_empty() {
            return other.intersects_ltrb(self.bounds);
        }
        if other.runs.is_empty() {
            return self.intersects_ltrb(other.bounds);
        }
        // Two-pointer scanline intersection test with zero allocation.
        let mut ia = 0usize;
        let mut ib = 0usize;
        let a_offs = &self.band_offsets;
        let b_offs = &other.band_offsets;
        while ia < a_offs.len() && ib < b_offs.len() {
            let sa = a_offs[ia] as usize;
            let sb = b_offs[ib] as usize;
            let a_top = self.runs[sa];
            let a_bot = self.runs[sa + 1];
            let b_top = other.runs[sb];
            let b_bot = other.runs[sb + 1];

            if a_bot <= b_top {
                ia += 1;
            } else if b_bot <= a_top {
                ib += 1;
            } else {
                let ea = band_end_index(&self.runs, a_offs, ia);
                let eb = band_end_index(&other.runs, b_offs, ib);
                if spans_intersect_spans(&self.runs[sa + 2..ea], &other.runs[sb + 2..eb]) {
                    return true;
                }
                if a_bot <= b_bot {
                    ia += 1;
                }
                if b_bot <= a_bot {
                    ib += 1;
                }
            }
        }
        false
    }

    /// Returns `true` if `rect` is non-empty and completely contained inside
    /// this region.
    #[inline]
    pub fn contains_rect(&self, rect: PixelRect) -> bool {
        match Self::normalize_pixel_rect(rect) {
            Some(r) => self.contains_ltrb(r),
            None => false,
        }
    }

    /// Returns `true` if `rect` is non-empty and completely contained inside
    /// this region.
    #[inline]
    pub fn contains_ltrb(&self, rect: LtrbPixelRect) -> bool {
        let Some(r) = Self::normalize_ltrb(rect) else {
            return false;
        };
        if self.is_empty() || !ltrb_contains(self.bounds, r) {
            return false;
        }
        if self.runs.is_empty() {
            return true;
        }
        self.contains_ltrb_complex(r)
    }

    fn contains_ltrb_complex(&self, r: LtrbPixelRect) -> bool {
        let offsets = &self.band_offsets;
        let runs = &self.runs;
        let mut b = offsets.partition_point(|&off| runs[off as usize + 1] <= r.top);
        let mut covered_y = r.top;

        while covered_y < r.bottom {
            if b >= offsets.len() {
                return false;
            }
            let start = offsets[b] as usize;
            let y_top = runs[start];
            let y_bot = runs[start + 1];
            if y_top > covered_y {
                return false;
            }
            let end = band_end_index(runs, offsets, b);
            let spans = &runs[start + 2..end];
            if !spans_contain_range(spans, r.left, r.right) {
                return false;
            }
            covered_y = y_bot;
            b += 1;
        }
        true
    }

    /// Returns `true` if `other` is non-empty and every pixel of `other` is
    /// contained in `self`.
    pub fn contains_region(&self, other: &PixelRegion) -> bool {
        if self.is_empty() || other.is_empty() || !ltrb_contains(self.bounds, other.bounds) {
            return false;
        }
        if self.runs.is_empty() {
            return true;
        }
        if other.runs.is_empty() {
            return self.contains_ltrb(other.bounds);
        }
        let mut covered = true;
        other.for_each_band(|y_top, y_bot, spans| {
            if !covered {
                return;
            }
            for pair in spans.chunks_exact(2) {
                if !self.contains_ltrb_complex(LtrbPixelRect::new(pair[0], y_top, pair[1], y_bot)) {
                    covered = false;
                    return;
                }
            }
        });
        covered
    }

    // --- Iterators & Inspection ---------------------------------------------

    /// Returns a zero-allocation iterator emitting minimal debanded, disjoint
    /// [`PixelRect`]s in Y-X order.
    #[inline]
    pub fn rects(&self) -> PixelRegionRects<'_> {
        PixelRegionRects {
            inner: self.ltrb_rects(),
        }
    }

    /// Returns a zero-allocation iterator emitting minimal debanded, disjoint
    /// [`LtrbPixelRect`]s in Y-X order.
    #[inline]
    pub fn ltrb_rects(&self) -> PixelRegionLtrbRects<'_> {
        if self.is_empty() {
            PixelRegionLtrbRects {
                runs: &[],
                single: None,
                cursor: 0,
                y_top: 0,
                y_bottom: 0,
                remaining: 0,
            }
        } else if self.runs.is_empty() {
            PixelRegionLtrbRects {
                runs: &[],
                single: Some(self.bounds),
                cursor: 0,
                y_top: 0,
                y_bottom: 0,
                remaining: 1,
            }
        } else {
            PixelRegionLtrbRects {
                runs: &self.runs,
                single: None,
                cursor: 2,
                y_top: self.runs[0],
                y_bottom: self.runs[1],
                remaining: self.rect_count(),
            }
        }
    }

    /// Returns a zero-allocation iterator over canonical horizontal bands.
    #[inline]
    pub fn bands(&self) -> PixelRegionBands<'_> {
        PixelRegionBands {
            region: self,
            band_index: 0,
            single_done: false,
        }
    }

    /// Calls `f(y_top, y_bottom, x_spans)` for each canonical horizontal band
    /// (including single-rect regions) without allocating.
    #[inline]
    pub fn for_each_band(&self, mut f: impl FnMut(i32, i32, &[i32])) {
        if self.is_empty() {
            return;
        }
        if self.runs.is_empty() {
            let span = [self.bounds.left, self.bounds.right];
            f(self.bounds.top, self.bounds.bottom, &span);
            return;
        }
        let offsets = &self.band_offsets;
        let runs = &self.runs;
        for b in 0..offsets.len() {
            let start = offsets[b] as usize;
            let end = band_end_index(runs, offsets, b);
            f(runs[start], runs[start + 1], &runs[start + 2..end]);
        }
    }

    /// Returns raw internal run slice (empty when empty or single-rect).
    #[inline]
    pub fn raw_runs(&self) -> &[i32] {
        &self.runs
    }

    // --- Translation --------------------------------------------------------

    /// Translates the region in place by `offset`, saturating to
    /// `[MIN_COORD, MAX_COORD]`.
    pub fn translate(&mut self, offset: PixelVector) {
        if self.is_empty() || (offset.x == 0 && offset.y == 0) {
            return;
        }
        let dx = i64::from(offset.x);
        let dy = i64::from(offset.y);
        let min = i64::from(Self::MIN_COORD);
        let max = i64::from(Self::MAX_COORD);

        let new_l = i64::from(self.bounds.left) + dx;
        let new_r = i64::from(self.bounds.right) + dx;
        let new_t = i64::from(self.bounds.top) + dy;
        let new_b = i64::from(self.bounds.bottom) + dy;

        if new_l >= min && new_r <= max && new_t >= min && new_b <= max {
            // Fast monotonic shift: no clamping, no band collapse.
            self.bounds = LtrbPixelRect::new(new_l as i32, new_t as i32, new_r as i32, new_b as i32);
            if !self.runs.is_empty() {
                let offsets = &self.band_offsets;
                let runs = &mut self.runs;
                for b in 0..offsets.len() {
                    let start = offsets[b] as usize;
                    let end = band_end_index(runs, offsets, b);
                    runs[start] = runs[start].wrapping_add(offset.y);
                    runs[start + 1] = runs[start + 1].wrapping_add(offset.y);
                    for x in &mut runs[start + 2..end] {
                        *x = x.wrapping_add(offset.x);
                    }
                }
            }
            return;
        }

        // Clamping edge path: rebuild canonical bands from clamped rectangles.
        let mut shifted: SmallVec<[LtrbPixelRect; 16]> = SmallVec::with_capacity(self.rect_count());
        for r in self.ltrb_rects() {
            let l = (i64::from(r.left) + dx).clamp(min, max) as i32;
            let t = (i64::from(r.top) + dy).clamp(min, max) as i32;
            let ri = (i64::from(r.right) + dx).clamp(min, max) as i32;
            let bo = (i64::from(r.bottom) + dy).clamp(min, max) as i32;
            if l < ri && t < bo {
                shifted.push(LtrbPixelRect::new(l, t, ri, bo));
            }
        }
        self.build_from_normalized(&mut shifted);
    }

    /// Returns a translated copy of this region.
    #[inline]
    pub fn translated(&self, offset: PixelVector) -> Self {
        let mut copy = self.clone();
        copy.translate(offset);
        copy
    }

    // --- Boolean Set Algebra ------------------------------------------------

    /// Returns the union `self ∪ other`.
    #[inline]
    pub fn union(&self, other: &PixelRegion) -> PixelRegion {
        self.op(other, PixelRegionOp::Union)
    }

    /// Returns the intersection `self ∩ other`.
    #[inline]
    pub fn intersect(&self, other: &PixelRegion) -> PixelRegion {
        self.op(other, PixelRegionOp::Intersect)
    }

    /// Returns the difference `self \ other`.
    #[inline]
    pub fn difference(&self, other: &PixelRegion) -> PixelRegion {
        self.op(other, PixelRegionOp::Difference)
    }

    /// Returns the symmetric difference `self △ other`.
    #[inline]
    pub fn xor(&self, other: &PixelRegion) -> PixelRegion {
        self.op(other, PixelRegionOp::Xor)
    }

    /// Computes `self <op> other` as a new [`PixelRegion`].
    #[inline]
    pub fn op(&self, other: &PixelRegion, op: PixelRegionOp) -> PixelRegion {
        let mut out = PixelRegion::new();
        self.op_into(other, op, &mut out);
        out
    }

    /// Mutates `self` in place to `self ∪ other`.
    #[inline]
    pub fn union_with(&mut self, other: &PixelRegion) {
        self.op_with(other, PixelRegionOp::Union);
    }

    /// Mutates `self` in place to `self ∩ other`.
    #[inline]
    pub fn intersect_with(&mut self, other: &PixelRegion) {
        self.op_with(other, PixelRegionOp::Intersect);
    }

    /// Mutates `self` in place to `self \ other`.
    #[inline]
    pub fn difference_with(&mut self, other: &PixelRegion) {
        self.op_with(other, PixelRegionOp::Difference);
    }

    /// Mutates `self` in place to `self △ other`.
    #[inline]
    pub fn xor_with(&mut self, other: &PixelRegion) {
        self.op_with(other, PixelRegionOp::Xor);
    }

    /// Mutates `self` in place to `self <op> other`.
    #[inline]
    pub fn op_with(&mut self, other: &PixelRegion, op: PixelRegionOp) {
        let mut out = PixelRegion::new();
        self.op_into(other, op, &mut out);
        *self = out;
    }

    /// Unions a single [`PixelRect`] into `self`.
    #[inline]
    pub fn add_rect(&mut self, rect: PixelRect) {
        self.op_rect(rect, PixelRegionOp::Union);
    }

    /// Unions a single [`LtrbPixelRect`] into `self`.
    #[inline]
    pub fn add_ltrb(&mut self, rect: LtrbPixelRect) {
        self.op_ltrb(rect, PixelRegionOp::Union);
    }

    /// Applies `op` between `self` and a single [`PixelRect`].
    #[inline]
    pub fn op_rect(&mut self, rect: PixelRect, op: PixelRegionOp) {
        match Self::normalize_pixel_rect(rect) {
            Some(r) => self.op_ltrb_normalized(r, op),
            None => match op {
                PixelRegionOp::Union | PixelRegionOp::Difference | PixelRegionOp::Xor => {}
                PixelRegionOp::Intersect => self.clear(),
            },
        }
    }

    /// Applies `op` between `self` and a single [`LtrbPixelRect`].
    #[inline]
    pub fn op_ltrb(&mut self, rect: LtrbPixelRect, op: PixelRegionOp) {
        match Self::normalize_ltrb(rect) {
            Some(r) => self.op_ltrb_normalized(r, op),
            None => match op {
                PixelRegionOp::Union | PixelRegionOp::Difference | PixelRegionOp::Xor => {}
                PixelRegionOp::Intersect => self.clear(),
            },
        }
    }

    /// Unions a single [`PixelRect`] into `self`.
    #[inline]
    pub fn union_rect(&mut self, rect: PixelRect) {
        self.op_rect(rect, PixelRegionOp::Union);
    }

    /// Intersects `self` with a single [`PixelRect`].
    #[inline]
    pub fn intersect_rect(&mut self, rect: PixelRect) {
        self.op_rect(rect, PixelRegionOp::Intersect);
    }

    /// Subtracts a single [`PixelRect`] from `self`.
    #[inline]
    pub fn difference_rect(&mut self, rect: PixelRect) {
        self.op_rect(rect, PixelRegionOp::Difference);
    }

    /// Subtracts a single [`LtrbPixelRect`] from `self`.
    #[inline]
    pub fn difference_ltrb(&mut self, rect: LtrbPixelRect) {
        self.op_ltrb(rect, PixelRegionOp::Difference);
    }

    /// Computes symmetric difference of `self` with a single [`PixelRect`].
    #[inline]
    pub fn xor_rect(&mut self, rect: PixelRect) {
        self.op_rect(rect, PixelRegionOp::Xor);
    }

    fn op_ltrb_normalized(&mut self, r: LtrbPixelRect, op: PixelRegionOp) {
        // Fast-path empty `self` (always clear runs/band_offsets defensively so
        // any caught OOM unwind can never leave stale unterminated runs).
        if self.is_empty() {
            self.runs.clear();
            self.band_offsets.clear();
            match op {
                PixelRegionOp::Union | PixelRegionOp::Xor => {
                    self.bounds = r;
                }
                PixelRegionOp::Intersect | PixelRegionOp::Difference => {}
            }
            return;
        }

        // Fast-path single-rect `self`
        if self.runs.is_empty() {
            let a = self.bounds;
            match op {
                PixelRegionOp::Intersect => {
                    let l = a.left.max(r.left);
                    let t = a.top.max(r.top);
                    let ri = a.right.min(r.right);
                    let bo = a.bottom.min(r.bottom);
                    if l < ri && t < bo {
                        self.bounds = LtrbPixelRect::new(l, t, ri, bo);
                    } else {
                        self.clear();
                    }
                    return;
                }
                PixelRegionOp::Union => {
                    if ltrb_contains(a, r) {
                        return;
                    }
                    if ltrb_contains(r, a) {
                        self.bounds = r;
                        return;
                    }
                    if a.left == r.left && a.right == r.right && a.top <= r.bottom && r.top <= a.bottom {
                        self.bounds = LtrbPixelRect::new(a.left, a.top.min(r.top), a.right, a.bottom.max(r.bottom));
                        return;
                    }
                    if a.top == r.top && a.bottom == r.bottom && a.left <= r.right && r.left <= a.right {
                        self.bounds = LtrbPixelRect::new(a.left.min(r.left), a.top, a.right.max(r.right), a.bottom);
                        return;
                    }
                }
                PixelRegionOp::Difference => {
                    if !ltrb_intersects(a, r) {
                        return;
                    }
                    if ltrb_contains(r, a) {
                        self.clear();
                        return;
                    }
                }
                PixelRegionOp::Xor => {
                    if a == r {
                        self.clear();
                        return;
                    }
                }
            }
        } else {
            // Fast-path complex `self` vs single rect `r`
            match op {
                PixelRegionOp::Intersect => {
                    if !ltrb_intersects(self.bounds, r) {
                        self.clear();
                        return;
                    }
                    if ltrb_contains(r, self.bounds) {
                        return;
                    }
                }
                PixelRegionOp::Difference => {
                    if !ltrb_intersects(self.bounds, r) {
                        return;
                    }
                    if ltrb_contains(r, self.bounds) {
                        self.clear();
                        return;
                    }
                }
                PixelRegionOp::Union => {
                    if ltrb_contains(r, self.bounds) {
                        self.set_ltrb(r);
                        return;
                    }
                }
                PixelRegionOp::Xor => {}
            }
        }

        let b = PixelRegion {
            bounds: r,
            runs: SmallVec::new(),
            band_offsets: SmallVec::new(),
        };
        let mut out = PixelRegion::new();
        self.op_into(&b, op, &mut out);
        *self = out;
    }

    /// Writes `self <op> other` into `out`, reusing `out`'s existing buffers.
    ///
    /// Dispatches to the Miri-audited (`-Zmiri-strict-provenance`) raw-pointer
    /// scanline kernel, which benchmarked 1.16x–1.70x faster than bounds-checked
    /// slice indexing (and 1.38x–1.47x faster than C++ `SkRegion` on 128-cell
    /// grids across ARM64 and x86_64) while reducing ARM64 machine code by 42%
    /// with zero bounds-check panic paths (#2494).
    #[inline]
    pub fn op_into(&self, other: &PixelRegion, op: PixelRegionOp, out: &mut PixelRegion) {
        self.op_into_raw_ptr(other, op, out);
    }

    /// Safe two-pointer scanline band merger (baseline implementation).
    ///
    /// Exposed as `#[doc(hidden)]` for head-to-head benchmark and Miri
    /// comparison against [`Self::op_into_raw_ptr`] (#2494).
    #[doc(hidden)]
    pub fn op_into_safe(&self, other: &PixelRegion, op: PixelRegionOp, out: &mut PixelRegion) {
        if self.try_fast_op_into(other, op, out) {
            return;
        }
        let a_single: [i32; 6];
        let b_single: [i32; 6];
        let a_runs: &[i32] = if self.runs.is_empty() {
            a_single = [
                self.bounds.top,
                self.bounds.bottom,
                self.bounds.left,
                self.bounds.right,
                RUN_SENTINEL,
                RUN_SENTINEL,
            ];
            &a_single
        } else {
            &self.runs
        };
        let b_runs: &[i32] = if other.runs.is_empty() {
            b_single = [
                other.bounds.top,
                other.bounds.bottom,
                other.bounds.left,
                other.bounds.right,
                RUN_SENTINEL,
                RUN_SENTINEL,
            ];
            &b_single
        } else {
            &other.runs
        };

        combine_runs_safe(a_runs, b_runs, op.mask(), out);
    }

    /// Isolated raw-pointer scanline band merger mirroring C++ `DlRegion` /
    /// `SkRegion` sentinel-terminated pointer walks.
    ///
    /// Exposed as `#[doc(hidden)]` for head-to-head benchmark and Miri audit
    /// against [`Self::op_into_safe`] (#2494).
    #[doc(hidden)]
    pub fn op_into_raw_ptr(&self, other: &PixelRegion, op: PixelRegionOp, out: &mut PixelRegion) {
        if self.try_fast_op_into(other, op, out) {
            return;
        }
        let a_single: [i32; 6];
        let b_single: [i32; 6];
        let a_runs: &[i32] = if self.runs.is_empty() {
            a_single = [
                self.bounds.top,
                self.bounds.bottom,
                self.bounds.left,
                self.bounds.right,
                RUN_SENTINEL,
                RUN_SENTINEL,
            ];
            &a_single
        } else {
            &self.runs
        };
        let b_runs: &[i32] = if other.runs.is_empty() {
            b_single = [
                other.bounds.top,
                other.bounds.bottom,
                other.bounds.left,
                other.bounds.right,
                RUN_SENTINEL,
                RUN_SENTINEL,
            ];
            &b_single
        } else {
            &other.runs
        };

        // SAFETY: Both `a_runs` and `b_runs` are valid canonical non-empty run
        // buffers produced either by `self`/`other` (which enforce canonical
        // sentinel-terminated bands) or by the 6-element stack arrays above
        // (`[y_top, y_bot, left, right, RUN_SENTINEL, RUN_SENTINEL]`).
        unsafe {
            combine_runs_raw_ptr(a_runs, b_runs, op.mask(), out);
        }
    }

    #[inline]
    fn try_fast_op_into(&self, other: &PixelRegion, op: PixelRegionOp, out: &mut PixelRegion) -> bool {
        if self.is_empty() {
            match op {
                PixelRegionOp::Union | PixelRegionOp::Xor => out.copy_from(other),
                PixelRegionOp::Intersect | PixelRegionOp::Difference => out.clear(),
            }
            return true;
        }
        if other.is_empty() {
            match op {
                PixelRegionOp::Union | PixelRegionOp::Difference | PixelRegionOp::Xor => {
                    out.copy_from(self);
                }
                PixelRegionOp::Intersect => out.clear(),
            }
            return true;
        }

        let disjoint = !ltrb_intersects(self.bounds, other.bounds);
        if disjoint {
            match op {
                PixelRegionOp::Intersect => {
                    out.clear();
                    return true;
                }
                PixelRegionOp::Difference => {
                    out.copy_from(self);
                    return true;
                }
                PixelRegionOp::Union | PixelRegionOp::Xor => {}
            }
        }

        if self.runs.is_empty() && other.runs.is_empty() {
            let a = self.bounds;
            let b = other.bounds;
            match op {
                PixelRegionOp::Intersect => {
                    let l = a.left.max(b.left);
                    let t = a.top.max(b.top);
                    let r = a.right.min(b.right);
                    let bo = a.bottom.min(b.bottom);
                    if l < r && t < bo {
                        out.set_ltrb(LtrbPixelRect::new(l, t, r, bo));
                    } else {
                        out.clear();
                    }
                    return true;
                }
                PixelRegionOp::Union => {
                    if ltrb_contains(a, b) {
                        out.set_ltrb(a);
                        return true;
                    }
                    if ltrb_contains(b, a) {
                        out.set_ltrb(b);
                        return true;
                    }
                    if a.left == b.left && a.right == b.right && a.top <= b.bottom && b.top <= a.bottom {
                        out.set_ltrb(LtrbPixelRect::new(
                            a.left,
                            a.top.min(b.top),
                            a.right,
                            a.bottom.max(b.bottom),
                        ));
                        return true;
                    }
                    if a.top == b.top && a.bottom == b.bottom && a.left <= b.right && b.left <= a.right {
                        out.set_ltrb(LtrbPixelRect::new(
                            a.left.min(b.left),
                            a.top,
                            a.right.max(b.right),
                            a.bottom,
                        ));
                        return true;
                    }
                }
                PixelRegionOp::Difference => {
                    if ltrb_contains(b, a) {
                        out.clear();
                        return true;
                    }
                }
                PixelRegionOp::Xor => {
                    if a == b {
                        out.clear();
                        return true;
                    }
                }
            }
        } else if other.runs.is_empty() {
            match op {
                PixelRegionOp::Intersect if ltrb_contains(other.bounds, self.bounds) => {
                    out.copy_from(self);
                    return true;
                }
                PixelRegionOp::Difference if ltrb_contains(other.bounds, self.bounds) => {
                    out.clear();
                    return true;
                }
                PixelRegionOp::Union if ltrb_contains(other.bounds, self.bounds) => {
                    out.set_ltrb(other.bounds);
                    return true;
                }
                _ => {}
            }
        } else if self.runs.is_empty() {
            match op {
                PixelRegionOp::Intersect if ltrb_contains(self.bounds, other.bounds) => {
                    out.copy_from(other);
                    return true;
                }
                PixelRegionOp::Union if ltrb_contains(self.bounds, other.bounds) => {
                    out.set_ltrb(self.bounds);
                    return true;
                }
                _ => {}
            }
        }

        false
    }

    #[inline]
    fn copy_from(&mut self, src: &PixelRegion) {
        self.bounds = src.bounds;
        self.runs.clear();
        self.runs.extend_from_slice(&src.runs);
        self.band_offsets.clear();
        self.band_offsets.extend_from_slice(&src.band_offsets);
    }

    /// Produces a disjoint, minimal-waste covering list of at most `max_rects`
    /// integer rectangles covering this region.
    ///
    /// When `max_rects == 0` or `self.rect_count() <= max_rects`, emits the exact
    /// canonical debanded rectangles. Otherwise, compacts very large band sets
    /// linearly by adjacent-span coalescing and iteratively merges the pair of
    /// rectangles whose union adds the least wasted pixel area (coalescing any
    /// transitively overlapped boxes so covered area is never double-counted),
    /// avoiding diagonal viewport blow-up.
    pub fn collect_budgeted_rects(&self, max_rects: usize, out: &mut Vec<LtrbPixelRect>) {
        out.clear();
        if self.is_empty() {
            return;
        }
        out.extend(self.ltrb_rects());
        if max_rects == 0 || out.len() <= max_rects {
            return;
        }
        if max_rects == 1 {
            out.clear();
            out.push(self.bounds);
            return;
        }

        #[inline]
        fn rect_area_u64(r: LtrbPixelRect) -> u64 {
            ((i64::from(r.right) - i64::from(r.left)).max(0) as u64)
                .saturating_mul((i64::from(r.bottom) - i64::from(r.top)).max(0) as u64)
        }

        // Pre-reduce very large rect counts (> 64) in O(N) by collapsing each
        // horizontal band to its band bounding box before the quadratic merge
        // pass, avoiding O(N^3) blow-up on dense 500+ cell updates.
        const GREEDY_PAIR_LIMIT: usize = 64;
        if out.len() > GREEDY_PAIR_LIMIT && max_rects < GREEDY_PAIR_LIMIT {
            let mut band_boxes: Vec<LtrbPixelRect> = Vec::with_capacity(self.band_offsets.len().max(1));
            for band in self.band_offsets.iter() {
                let off = *band as usize;
                let y0 = self.runs[off];
                let y1 = self.runs[off + 1];
                let mut idx = off + 2;
                let first_x = self.runs[idx];
                let mut last_x = first_x;
                while self.runs[idx] != RUN_SENTINEL {
                    last_x = self.runs[idx + 1];
                    idx += 2;
                }
                band_boxes.push(LtrbPixelRect::new(first_x, y0, last_x, y1));
            }
            if !band_boxes.is_empty() && band_boxes.len() < out.len() {
                *out = band_boxes;
            }
            // If still above the limit (many Y bands), merge adjacent Y bands linearly.
            while out.len() > GREEDY_PAIR_LIMIT.max(max_rects) {
                let mut next = Vec::with_capacity(out.len().div_ceil(2));
                let mut k = 0usize;
                while k < out.len() {
                    if k + 1 < out.len() {
                        next.push(out[k].union(out[k + 1]));
                        k += 2;
                    } else {
                        next.push(out[k]);
                        k += 1;
                    }
                }
                *out = next;
            }
        }

        // Track conservative covered area per disjoint box; whenever a merge
        // overlaps any third box we coalesce them immediately so all entries
        // remain strictly disjoint and covered areas never double-count.
        let mut covered: SmallVec<[u64; 64]> = out.iter().copied().map(rect_area_u64).collect();

        while out.len() > max_rects {
            let mut best_pair = (0usize, 1usize);
            let mut best_waste = u64::MAX;

            for i in 0..out.len() {
                for j in (i + 1)..out.len() {
                    let u = out[i].union(out[j]);
                    let union_area = rect_area_u64(u);
                    let sum = covered[i].saturating_add(covered[j]).min(union_area);
                    let waste = union_area - sum;
                    if waste < best_waste {
                        best_waste = waste;
                        best_pair = (i, j);
                        if waste == 0 {
                            break;
                        }
                    }
                }
                if best_waste == 0 {
                    break;
                }
            }

            let (mut i, j) = best_pair;
            let mut merged = out[i].union(out[j]);
            let mut merged_cov = covered[i].saturating_add(covered[j]).min(rect_area_u64(merged));
            out[i] = merged;
            covered[i] = merged_cov;
            out.swap_remove(j);
            covered.swap_remove(j);
            if i == out.len() {
                i = j;
            }

            // Immediately coalesce any third box overlapped by the grown box
            // so `out` stays strictly disjoint and `covered` stays exact.
            let mut k = 0usize;
            while k < out.len() {
                if k != i && ltrb_intersects(merged, out[k]) {
                    merged = merged.union(out[k]);
                    merged_cov = merged_cov.saturating_add(covered[k]).min(rect_area_u64(merged));
                    out[i] = merged;
                    covered[i] = merged_cov;
                    out.swap_remove(k);
                    covered.swap_remove(k);
                    if i == out.len() {
                        i = k;
                    }
                    k = 0;
                    continue;
                }
                k += 1;
            }
        }

        // Keep deterministic top-to-bottom, left-to-right ordering.
        out.sort_unstable_by(|a, b| a.top.cmp(&b.top).then_with(|| a.left.cmp(&b.left)));
    }
}

// --- Span helpers -----------------------------------------------------------

#[inline]
fn spans_intersect_range(spans: &[i32], left: i32, right: i32) -> bool {
    let pair_count = spans.len() / 2;
    let mut lo = 0usize;
    let mut hi = pair_count;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if spans[mid * 2 + 1] <= left {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo < pair_count && spans[lo * 2] < right
}

#[inline]
fn spans_contain_range(spans: &[i32], left: i32, right: i32) -> bool {
    let pair_count = spans.len() / 2;
    let mut lo = 0usize;
    let mut hi = pair_count;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if spans[mid * 2 + 1] <= left {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo < pair_count && spans[lo * 2] <= left && spans[lo * 2 + 1] >= right
}

#[inline]
fn spans_intersect_spans(a: &[i32], b: &[i32]) -> bool {
    let mut ia = 0usize;
    let mut ib = 0usize;
    while ia + 1 < a.len() && ib + 1 < b.len() {
        let a0 = a[ia];
        let a1 = a[ia + 1];
        let b0 = b[ib];
        let b1 = b[ib + 1];
        if a1 <= b0 {
            ia += 2;
        } else if b1 <= a0 {
            ib += 2;
        } else {
            return true;
        }
    }
    false
}

/// Completes a newly appended band `[y_top, y_bottom, spans..., RUN_SENTINEL]`
/// starting at `band_start`, vertically debanding with the immediately preceding
/// band whenever `prev.y_bottom == y_top` and the X-span runs are identical.
#[inline]
fn finish_band(
    runs: &mut SmallVec<[i32; INLINE_RUNS]>,
    band_offsets: &mut SmallVec<[u32; INLINE_BANDS]>,
    band_start: usize,
    y_top: i32,
    y_bottom: i32,
) {
    if let Some(&prev_off) = band_offsets.last() {
        let prev = prev_off as usize;
        let prev_y_bot = runs[prev + 1];
        if prev_y_bot == y_top {
            let prev_len = band_start - (prev + 2);
            let curr_len = runs.len() - (band_start + 2);
            if prev_len == curr_len && runs[prev + 2..band_start] == runs[band_start + 2..] {
                runs[prev + 1] = y_bottom;
                runs.truncate(band_start);
                return;
            }
        }
    }
    debug_assert!(band_start <= u32::MAX as usize);
    let offset = u32::try_from(band_start).expect("PixelRegion band offset exceeds u32::MAX");
    band_offsets.push(offset);
}

/// Finalizes `out` after all bands have been emitted into `out.runs` and
/// `out.band_offsets`, collapsing empty and single-rect results to their
/// zero-run canonical form.
#[inline]
fn finalize_region_runs(out: &mut PixelRegion, min_x: i32, max_x: i32) {
    if out.band_offsets.is_empty() {
        out.clear();
        return;
    }
    let y_top = out.runs[0];
    let last_off = *out.band_offsets.last().unwrap() as usize;
    let y_bottom = out.runs[last_off + 1];

    // Collapse single-band, single-span region (`[y_top, y_bot, x0, x1, SENTINEL]`,
    // length 5 before trailing sentinel) to inline single-rect representation.
    if out.band_offsets.len() == 1 && out.runs.len() == 5 {
        out.bounds = LtrbPixelRect::new(out.runs[2], y_top, out.runs[3], y_bottom);
        out.runs.clear();
        out.band_offsets.clear();
        return;
    }

    out.runs.push(RUN_SENTINEL);
    out.bounds = LtrbPixelRect::new(min_x, y_top, max_x, y_bottom);
}

/// Emits a single band copied directly from one input's span slice.
#[inline]
fn emit_single_source_band(
    runs: &mut SmallVec<[i32; INLINE_RUNS]>,
    band_offsets: &mut SmallVec<[u32; INLINE_BANDS]>,
    y_top: i32,
    y_bottom: i32,
    spans: &[i32],
    min_x: &mut i32,
    max_x: &mut i32,
) {
    if spans.is_empty() {
        return;
    }
    let first_x = spans[0];
    let last_x = spans[spans.len() - 1];
    if first_x < *min_x {
        *min_x = first_x;
    }
    if last_x > *max_x {
        *max_x = last_x;
    }
    let band_start = runs.len();
    runs.push(y_top);
    runs.push(y_bottom);
    runs.extend_from_slice(spans);
    runs.push(RUN_SENTINEL);
    finish_band(runs, band_offsets, band_start, y_top, y_bottom);
}

// --- Safe Scanline Band Merger ----------------------------------------------

/// Locates `(y_top, y_bottom, spans_slice, next_band_cursor)` at `cursor` in a
/// canonical run buffer. Returns `None` at the terminating sentinel.
#[inline]
fn read_band_safe(runs: &[i32], cursor: usize) -> Option<(i32, i32, &[i32], usize)> {
    let y_top = *runs.get(cursor)?;
    if y_top == RUN_SENTINEL {
        return None;
    }
    let y_bot = *runs.get(cursor + 1)?;
    let mut end = cursor + 2;
    while let Some(&v) = runs.get(end) {
        if v == RUN_SENTINEL {
            break;
        }
        end += 1;
    }
    Some((y_top, y_bot, &runs[cursor + 2..end], end + 1))
}

/// Safe, non-generic, unwind-clean two-pointer scanline band merger.
fn combine_runs_safe(a_runs: &[i32], b_runs: &[i32], op_mask: u8, out: &mut PixelRegion) {
    out.clear();
    let keep_a = (op_mask & 0b0010) != 0;
    let keep_b = (op_mask & 0b0100) != 0;

    let mut cur_a = read_band_safe(a_runs, 0);
    let mut cur_b = read_band_safe(b_runs, 0);
    let mut y_cur = i32::MIN;
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;

    loop {
        match (cur_a, cur_b) {
            (None, None) => break,
            (Some((a_top, a_bot, a_spans, a_next)), None) => {
                if !keep_a {
                    break;
                }
                let eff_top = a_top.max(y_cur);
                if eff_top < a_bot {
                    emit_single_source_band(
                        &mut out.runs,
                        &mut out.band_offsets,
                        eff_top,
                        a_bot,
                        a_spans,
                        &mut min_x,
                        &mut max_x,
                    );
                }
                y_cur = a_bot;
                cur_a = read_band_safe(a_runs, a_next);
            }
            (None, Some((b_top, b_bot, b_spans, b_next))) => {
                if !keep_b {
                    break;
                }
                let eff_top = b_top.max(y_cur);
                if eff_top < b_bot {
                    emit_single_source_band(
                        &mut out.runs,
                        &mut out.band_offsets,
                        eff_top,
                        b_bot,
                        b_spans,
                        &mut min_x,
                        &mut max_x,
                    );
                }
                y_cur = b_bot;
                cur_b = read_band_safe(b_runs, b_next);
            }
            (
                Some((a_top, a_bot, a_spans, a_next)),
                Some((b_top, b_bot, b_spans, b_next)),
            ) => {
                let a_eff = a_top.max(y_cur);
                let b_eff = b_top.max(y_cur);
                match a_eff.cmp(&b_eff) {
                    Ordering::Less => {
                        let y_bot = a_bot.min(b_eff);
                        if keep_a {
                            emit_single_source_band(
                                &mut out.runs,
                                &mut out.band_offsets,
                                a_eff,
                                y_bot,
                                a_spans,
                                &mut min_x,
                                &mut max_x,
                            );
                        }
                        y_cur = y_bot;
                        if y_cur >= a_bot {
                            cur_a = read_band_safe(a_runs, a_next);
                        }
                    }
                    Ordering::Greater => {
                        let y_bot = b_bot.min(a_eff);
                        if keep_b {
                            emit_single_source_band(
                                &mut out.runs,
                                &mut out.band_offsets,
                                b_eff,
                                y_bot,
                                b_spans,
                                &mut min_x,
                                &mut max_x,
                            );
                        }
                        y_cur = y_bot;
                        if y_cur >= b_bot {
                            cur_b = read_band_safe(b_runs, b_next);
                        }
                    }
                    Ordering::Equal => {
                        let y_bot = a_bot.min(b_bot);
                        let band_start = out.runs.len();
                        out.runs.push(a_eff);
                        out.runs.push(y_bot);
                        merge_spans_safe(a_spans, b_spans, op_mask, &mut out.runs);
                        if out.runs.len() > band_start + 2 {
                            let first_x = out.runs[band_start + 2];
                            let last_x = out.runs[out.runs.len() - 1];
                            if first_x < min_x {
                                min_x = first_x;
                            }
                            if last_x > max_x {
                                max_x = last_x;
                            }
                            out.runs.push(RUN_SENTINEL);
                            finish_band(
                                &mut out.runs,
                                &mut out.band_offsets,
                                band_start,
                                a_eff,
                                y_bot,
                            );
                        } else {
                            out.runs.truncate(band_start);
                        }
                        y_cur = y_bot;
                        if y_cur >= a_bot {
                            cur_a = read_band_safe(a_runs, a_next);
                        }
                        if y_cur >= b_bot {
                            cur_b = read_band_safe(b_runs, b_next);
                        }
                    }
                }
            }
        }
    }

    finalize_region_runs(out, min_x, max_x);
}

/// Safe 1D two-pointer boolean span sweep using the 4-bit operation truth mask.
///
/// Both `a` and `b` are strictly increasing sorted endpoint lists (even index
/// enters an interval, odd index exits). Advancing both cursors at equal X
/// automatically coalesces touching output spans.
#[inline]
fn merge_spans_safe(a: &[i32], b: &[i32], op_mask: u8, out: &mut SmallVec<[i32; INLINE_RUNS]>) {
    let mut ia = 0usize;
    let mut ib = 0usize;
    let a_len = a.len();
    let b_len = b.len();
    let mut was_inside = false;

    while ia < a_len || ib < b_len {
        let xa = if ia < a_len { a[ia] } else { RUN_SENTINEL };
        let xb = if ib < b_len { b[ib] } else { RUN_SENTINEL };
        let next_x = if xa <= xb { xa } else { xb };
        if xa == next_x {
            ia += 1;
        }
        if xb == next_x {
            ib += 1;
        }
        let state = ((ia & 1) | ((ib & 1) << 1)) as u32;
        let now_inside = ((op_mask >> state) & 1) != 0;
        if now_inside != was_inside {
            out.push(next_x);
            was_inside = now_inside;
        }
    }
}

// --- Isolated Unsafe Raw-Pointer Scanline Band Merger (#2494) ---------------

/// Sentinel-terminated raw-pointer scanline sweep matching Skia/DlRegion's
/// pointer-walk structure.
///
/// # Safety
/// `a_runs` and `b_runs` must be valid canonical run buffers:
/// - Each band begins with `[y_top, y_bottom]` (`y_top < y_bottom < RUN_SENTINEL`),
///   followed by a non-empty even count of strictly increasing `i32` coordinates
///   all strictly `< RUN_SENTINEL`, terminated by `RUN_SENTINEL`.
/// - The sequence of bands is terminated by a final `RUN_SENTINEL`.
unsafe fn combine_runs_raw_ptr(
    a_runs: &[i32],
    b_runs: &[i32],
    op_mask: u8,
    out: &mut PixelRegion,
) {
    out.clear();
    let keep_a = (op_mask & 0b0010) != 0;
    let keep_b = (op_mask & 0b0100) != 0;

    // SAFETY: Caller guarantees canonical sentinel-terminated buffers.
    let mut pa = a_runs.as_ptr();
    let mut pb = b_runs.as_ptr();
    let mut y_cur = i32::MIN;
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;

    unsafe {
        let mut a_top = *pa;
        let mut b_top = *pb;

        while a_top != RUN_SENTINEL || b_top != RUN_SENTINEL {
            if b_top == RUN_SENTINEL {
                if !keep_a {
                    break;
                }
                let a_bot = *pa.add(1);
                let spans_ptr = pa.add(2);
                let mut end = spans_ptr;
                while *end != RUN_SENTINEL {
                    end = end.add(1);
                }
                let eff_top = a_top.max(y_cur);
                if eff_top < a_bot {
                    let len = end.offset_from(spans_ptr) as usize;
                    let spans = std::slice::from_raw_parts(spans_ptr, len);
                    emit_single_source_band(
                        &mut out.runs,
                        &mut out.band_offsets,
                        eff_top,
                        a_bot,
                        spans,
                        &mut min_x,
                        &mut max_x,
                    );
                }
                y_cur = a_bot;
                pa = end.add(1);
                a_top = *pa;
            } else if a_top == RUN_SENTINEL {
                if !keep_b {
                    break;
                }
                let b_bot = *pb.add(1);
                let spans_ptr = pb.add(2);
                let mut end = spans_ptr;
                while *end != RUN_SENTINEL {
                    end = end.add(1);
                }
                let eff_top = b_top.max(y_cur);
                if eff_top < b_bot {
                    let len = end.offset_from(spans_ptr) as usize;
                    let spans = std::slice::from_raw_parts(spans_ptr, len);
                    emit_single_source_band(
                        &mut out.runs,
                        &mut out.band_offsets,
                        eff_top,
                        b_bot,
                        spans,
                        &mut min_x,
                        &mut max_x,
                    );
                }
                y_cur = b_bot;
                pb = end.add(1);
                b_top = *pb;
            } else {
                let a_eff = a_top.max(y_cur);
                let b_eff = b_top.max(y_cur);
                let a_bot = *pa.add(1);
                let b_bot = *pb.add(1);

                match a_eff.cmp(&b_eff) {
                    Ordering::Less => {
                        let y_bot = a_bot.min(b_eff);
                        if keep_a {
                            let spans_ptr = pa.add(2);
                            let mut end = spans_ptr;
                            while *end != RUN_SENTINEL {
                                end = end.add(1);
                            }
                            let len = end.offset_from(spans_ptr) as usize;
                            let spans = std::slice::from_raw_parts(spans_ptr, len);
                            emit_single_source_band(
                                &mut out.runs,
                                &mut out.band_offsets,
                                a_eff,
                                y_bot,
                                spans,
                                &mut min_x,
                                &mut max_x,
                            );
                            y_cur = y_bot;
                            if y_cur >= a_bot {
                                pa = end.add(1);
                                a_top = *pa;
                            }
                        } else {
                            y_cur = y_bot;
                            if y_cur >= a_bot {
                                let mut end = pa.add(2);
                                while *end != RUN_SENTINEL {
                                    end = end.add(1);
                                }
                                pa = end.add(1);
                                a_top = *pa;
                            }
                        }
                    }
                    Ordering::Greater => {
                        let y_bot = b_bot.min(a_eff);
                        if keep_b {
                            let spans_ptr = pb.add(2);
                            let mut end = spans_ptr;
                            while *end != RUN_SENTINEL {
                                end = end.add(1);
                            }
                            let len = end.offset_from(spans_ptr) as usize;
                            let spans = std::slice::from_raw_parts(spans_ptr, len);
                            emit_single_source_band(
                                &mut out.runs,
                                &mut out.band_offsets,
                                b_eff,
                                y_bot,
                                spans,
                                &mut min_x,
                                &mut max_x,
                            );
                            y_cur = y_bot;
                            if y_cur >= b_bot {
                                pb = end.add(1);
                                b_top = *pb;
                            }
                        } else {
                            y_cur = y_bot;
                            if y_cur >= b_bot {
                                let mut end = pb.add(2);
                                while *end != RUN_SENTINEL {
                                    end = end.add(1);
                                }
                                pb = end.add(1);
                                b_top = *pb;
                            }
                        }
                    }
                    Ordering::Equal => {
                        let y_bot = a_bot.min(b_bot);
                        let band_start = out.runs.len();
                        out.runs.push(a_eff);
                        out.runs.push(y_bot);

                        let (end_a, end_b) =
                            merge_spans_raw_ptr(pa.add(2), pb.add(2), op_mask, &mut out.runs);

                        if out.runs.len() > band_start + 2 {
                            let first_x = out.runs[band_start + 2];
                            let last_x = out.runs[out.runs.len() - 1];
                            if first_x < min_x {
                                min_x = first_x;
                            }
                            if last_x > max_x {
                                max_x = last_x;
                            }
                            out.runs.push(RUN_SENTINEL);
                            finish_band(
                                &mut out.runs,
                                &mut out.band_offsets,
                                band_start,
                                a_eff,
                                y_bot,
                            );
                        } else {
                            out.runs.truncate(band_start);
                        }

                        y_cur = y_bot;
                        if y_cur >= a_bot {
                            pa = end_a.add(1);
                            a_top = *pa;
                        }
                        if y_cur >= b_bot {
                            pb = end_b.add(1);
                            b_top = *pb;
                        }
                    }
                }
            }
        }
    }

    finalize_region_runs(out, min_x, max_x);
}

/// Sentinel-terminated raw-pointer 1D X-span sweep returning pointers to the
/// `RUN_SENTINEL` elements ending `a` and `b`.
///
/// # Safety
/// `pa` and `pb` must point to strictly increasing `i32` sequences terminated by
/// `RUN_SENTINEL` (`i32::MAX`).
#[inline]
unsafe fn merge_spans_raw_ptr(
    mut pa: *const i32,
    mut pb: *const i32,
    op_mask: u8,
    out: &mut SmallVec<[i32; INLINE_RUNS]>,
) -> (*const i32, *const i32) {
    let mut in_a: u32 = 0;
    let mut in_b: u32 = 0;
    let mut was_inside = false;

    unsafe {
        let mut xa = *pa;
        let mut xb = *pb;

        while xa != RUN_SENTINEL || xb != RUN_SENTINEL {
            let next_x = if xa <= xb { xa } else { xb };
            if xa == next_x {
                pa = pa.add(1);
                xa = *pa;
                in_a ^= 1;
            }
            if xb == next_x {
                pb = pb.add(1);
                xb = *pb;
                in_b ^= 1;
            }
            let state = in_a | (in_b << 1);
            let now_inside = ((op_mask >> state) & 1) != 0;
            if now_inside != was_inside {
                out.push(next_x);
                was_inside = now_inside;
            }
        }
    }

    (pa, pb)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies every canonical Y-X banded invariant on `region`.
    fn assert_invariants(region: &PixelRegion) {
        if region.is_empty() {
            assert_eq!(region.bounds, LtrbPixelRect::new(0, 0, 0, 0));
            assert!(region.runs.is_empty());
            assert!(region.band_offsets.is_empty());
            assert_eq!(region.rect_count(), 0);
            assert_eq!(region.band_count(), 0);
            assert!(!region.is_rect());
            assert!(!region.is_complex());
            return;
        }
        assert!(region.bounds.left < region.bounds.right);
        assert!(region.bounds.top < region.bounds.bottom);
        assert!(region.bounds.right <= PixelRegion::MAX_COORD);
        assert!(region.bounds.bottom <= PixelRegion::MAX_COORD);

        if region.runs.is_empty() {
            assert!(region.band_offsets.is_empty());
            assert!(region.is_rect());
            assert!(!region.is_complex());
            assert_eq!(region.rect_count(), 1);
            assert_eq!(region.band_count(), 1);
            return;
        }

        assert!(!region.is_rect());
        assert!(region.is_complex());
        assert_eq!(region.runs.last(), Some(&RUN_SENTINEL));
        assert!(!region.band_offsets.is_empty());

        let mut min_x = i32::MAX;
        let mut max_x = i32::MIN;
        let mut prev_y_bot = i32::MIN;
        let mut prev_spans: Option<&[i32]> = None;
        let mut total_rects = 0usize;

        for b in 0..region.band_offsets.len() {
            let start = region.band_offsets[b] as usize;
            let end = band_end_index(&region.runs, &region.band_offsets, b);
            assert_eq!(region.runs[end], RUN_SENTINEL);
            let y_top = region.runs[start];
            let y_bot = region.runs[start + 1];
            assert!(y_top < y_bot);
            assert!(y_bot <= PixelRegion::MAX_COORD);
            assert!(y_top >= prev_y_bot, "bands overlap or unsorted in Y");
            let spans = &region.runs[start + 2..end];
            assert!(!spans.is_empty() && spans.len() % 2 == 0);
            for w in spans.windows(2) {
                assert!(w[0] < w[1], "spans must be strictly increasing (touching spans coalesced)");
            }
            assert!(spans[spans.len() - 1] <= PixelRegion::MAX_COORD);
            if let Some(ps) = prev_spans {
                if prev_y_bot == y_top {
                    assert_ne!(ps, spans, "adjacent identical bands must be debanded");
                }
            }
            min_x = min_x.min(spans[0]);
            max_x = max_x.max(spans[spans.len() - 1]);
            total_rects += spans.len() / 2;
            prev_y_bot = y_bot;
            prev_spans = Some(spans);
        }

        assert!(total_rects >= 2, "single-rect region must collapse to inline rect");
        assert_eq!(region.rect_count(), total_rects);
        assert_eq!(region.ltrb_rects().count(), total_rects);
        assert_eq!(region.rects().count(), total_rects);
        assert_eq!(
            region.bounds,
            LtrbPixelRect::new(min_x, region.runs[0], max_x, prev_y_bot)
        );
    }

    /// 64×64 dense bitmap reference oracle over `[0, 64) × [0, 64)`.
    #[derive(Clone, PartialEq, Eq)]
    struct BitmapOracle {
        rows: [u64; 64],
    }

    impl BitmapOracle {
        fn empty() -> Self {
            Self { rows: [0; 64] }
        }

        fn from_rects(rects: &[LtrbPixelRect]) -> Self {
            let mut bmp = Self::empty();
            for &r in rects {
                if r.left >= r.right || r.top >= r.bottom {
                    continue;
                }
                for y in r.top.max(0)..r.bottom.min(64) {
                    let l = r.left.max(0) as u32;
                    let ri = r.right.min(64) as u32;
                    if l < ri {
                        let width = ri - l;
                        let mask = if width == 64 {
                            u64::MAX
                        } else {
                            ((1u64 << width) - 1) << l
                        };
                        bmp.rows[y as usize] |= mask;
                    }
                }
            }
            bmp
        }

        fn from_region(region: &PixelRegion) -> Self {
            let rects: Vec<LtrbPixelRect> = region.ltrb_rects().collect();
            // Also verify emitted rects are pairwise disjoint.
            for i in 0..rects.len() {
                for j in (i + 1)..rects.len() {
                    assert!(
                        !ltrb_intersects(rects[i], rects[j]),
                        "emitted rects overlap: {:?} vs {:?}",
                        rects[i],
                        rects[j]
                    );
                }
            }
            Self::from_rects(&rects)
        }

        fn op(&self, other: &Self, op: PixelRegionOp) -> Self {
            let mut out = Self::empty();
            for y in 0..64 {
                out.rows[y] = match op {
                    PixelRegionOp::Union => self.rows[y] | other.rows[y],
                    PixelRegionOp::Intersect => self.rows[y] & other.rows[y],
                    PixelRegionOp::Difference => self.rows[y] & !other.rows[y],
                    PixelRegionOp::Xor => self.rows[y] ^ other.rows[y],
                };
            }
            out
        }

        fn contains(&self, x: i32, y: i32) -> bool {
            if !(0..64).contains(&x) || !(0..64).contains(&y) {
                return false;
            }
            ((self.rows[y as usize] >> (x as u32)) & 1) != 0
        }

        fn area(&self) -> u64 {
            self.rows.iter().map(|r| u64::from(r.count_ones())).sum()
        }
    }

    /// Coordinate-compressed reference oracle for arbitrary `i32` coordinates
    /// (including negatives and `i32::MIN` / `i32::MAX` clamping).
    struct CompressedOracle {
        xs: Vec<i32>,
        ys: Vec<i32>,
        cells: Vec<bool>,
    }

    impl CompressedOracle {
        fn build(all_rects: &[LtrbPixelRect], active_rects: &[LtrbPixelRect]) -> Self {
            let mut xs = Vec::new();
            let mut ys = Vec::new();
            for &r in all_rects {
                if let Some(nr) = PixelRegion::normalize_ltrb(r) {
                    xs.push(nr.left);
                    xs.push(nr.right);
                    ys.push(nr.top);
                    ys.push(nr.bottom);
                }
            }
            xs.sort_unstable();
            xs.dedup();
            ys.sort_unstable();
            ys.dedup();
            let nx = xs.len().saturating_sub(1);
            let ny = ys.len().saturating_sub(1);
            let mut cells = vec![false; nx * ny];
            for &r in active_rects {
                let Some(nr) = PixelRegion::normalize_ltrb(r) else {
                    continue;
                };
                let x0 = xs.binary_search(&nr.left).unwrap();
                let x1 = xs.binary_search(&nr.right).unwrap();
                let y0 = ys.binary_search(&nr.top).unwrap();
                let y1 = ys.binary_search(&nr.bottom).unwrap();
                for cy in y0..y1 {
                    for cx in x0..x1 {
                        cells[cy * nx + cx] = true;
                    }
                }
            }
            Self { xs, ys, cells }
        }

        fn op(&self, other: &Self, op: PixelRegionOp) -> Self {
            assert_eq!(self.xs, other.xs);
            assert_eq!(self.ys, other.ys);
            let cells = self
                .cells
                .iter()
                .zip(&other.cells)
                .map(|(&a, &b)| match op {
                    PixelRegionOp::Union => a || b,
                    PixelRegionOp::Intersect => a && b,
                    PixelRegionOp::Difference => a && !b,
                    PixelRegionOp::Xor => a ^ b,
                })
                .collect();
            Self {
                xs: self.xs.clone(),
                ys: self.ys.clone(),
                cells,
            }
        }

        fn matches_region(&self, region: &PixelRegion) {
            let nx = self.xs.len().saturating_sub(1);
            let ny = self.ys.len().saturating_sub(1);
            for cy in 0..ny {
                let y = self.ys[cy];
                let y_next = self.ys[cy + 1];
                for cx in 0..nx {
                    let x = self.xs[cx];
                    let x_next = self.xs[cx + 1];
                    let expected = self.cells[cy * nx + cx];
                    assert_eq!(
                        region.contains_xy(x, y),
                        expected,
                        "mismatch at ({x}, {y})"
                    );
                    let cell_rect = LtrbPixelRect::new(x, y, x_next, y_next);
                    assert_eq!(region.intersects_ltrb(cell_rect), expected);
                    assert_eq!(region.contains_ltrb(cell_rect), expected);
                }
            }
        }
    }

    struct Lcg(u64);
    impl Lcg {
        fn next_u32(&mut self) -> u32 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 32) as u32
        }
        fn range(&mut self, lo: i32, hi: i32) -> i32 {
            lo + (self.next_u32() % (hi - lo) as u32) as i32
        }
    }

    #[test]
    fn zero_heap_allocation_for_eight_disjoint_rects() {
        let mut r = PixelRegion::new();
        for i in 0..8 {
            r.add_rect(PixelRect::new(i * 20, i * 20, 10, 10));
        }
        assert_invariants(&r);
        assert_eq!(r.rect_count(), 8);
        assert_eq!(r.band_count(), 8);
        assert!(!r.spilled(), "8 disjoint rects must stay inline with zero heap allocation");

        // Batch construction of 12 distinct Y bands also fits inline!
        let batch: Vec<PixelRect> = (0..12)
            .map(|i| PixelRect::new(i * 15, i * 15, 8, 8))
            .collect();
        let r12 = PixelRegion::from_rects(&batch);
        assert_invariants(&r12);
        assert_eq!(r12.rect_count(), 12);
        assert!(!r12.spilled(), "12 disjoint rects must stay inline with zero heap allocation");
    }

    #[test]
    fn touching_horizontal_and_vertical_coalescing() {
        // Horizontal touching spans coalesce into a single rect.
        let r = PixelRegion::from_rects(&[
            PixelRect::new(0, 0, 10, 10),
            PixelRect::new(10, 0, 15, 10),
        ]);
        assert_invariants(&r);
        assert!(r.is_rect());
        assert_eq!(r.bounds(), LtrbPixelRect::new(0, 0, 25, 10));

        // Vertical touching identical bands coalesce into a single rect.
        let v = PixelRegion::from_rects(&[
            PixelRect::new(0, 0, 10, 10),
            PixelRect::new(0, 10, 10, 20),
        ]);
        assert_invariants(&v);
        assert!(v.is_rect());
        assert_eq!(v.bounds(), LtrbPixelRect::new(0, 0, 10, 30));

        // Two-column vertical debanding: 4 rects -> 2 rects in 1 band.
        let cols = PixelRegion::from_rects(&[
            PixelRect::new(0, 0, 10, 10),
            PixelRect::new(20, 0, 10, 10),
            PixelRect::new(0, 10, 10, 10),
            PixelRect::new(20, 10, 10, 10),
        ]);
        assert_invariants(&cols);
        assert_eq!(cols.band_count(), 1);
        assert_eq!(cols.rect_count(), 2);
        assert_eq!(
            cols.rects().collect::<Vec<_>>(),
            vec![PixelRect::new(0, 0, 10, 20), PixelRect::new(20, 0, 10, 20)]
        );
    }

    #[test]
    fn differential_64x64_oracle_safe_and_raw_ptr() {
        let mut rng = Lcg(0x5EED_CAFE_BABE_1234);
        let ops = [
            PixelRegionOp::Union,
            PixelRegionOp::Intersect,
            PixelRegionOp::Difference,
            PixelRegionOp::Xor,
        ];

        // Keep iteration count Miri-friendly while exercising thousands of pairs.
        let cases = if cfg!(miri) { 40 } else { 800 };

        let mut reuse_safe = PixelRegion::new();
        let mut reuse_raw = PixelRegion::new();

        for _ in 0..cases {
            let na = (rng.next_u32() % 10) as usize;
            let nb = (rng.next_u32() % 10) as usize;
            let mut ra = Vec::with_capacity(na);
            let mut rb = Vec::with_capacity(nb);
            for _ in 0..na {
                let x0 = rng.range(0, 64);
                let y0 = rng.range(0, 64);
                let x1 = rng.range(0, 65);
                let y1 = rng.range(0, 65);
                ra.push(LtrbPixelRect::new(x0, y0, x1, y1));
            }
            for _ in 0..nb {
                let x0 = rng.range(0, 64);
                let y0 = rng.range(0, 64);
                let x1 = rng.range(0, 65);
                let y1 = rng.range(0, 65);
                rb.push(LtrbPixelRect::new(x0, y0, x1, y1));
            }

            let reg_a = PixelRegion::from_ltrb_rects(&ra);
            let reg_b = PixelRegion::from_ltrb_rects(&rb);
            assert_invariants(&reg_a);
            assert_invariants(&reg_b);

            // Also verify incremental add_ltrb matches batch from_ltrb_rects.
            let mut inc_a = PixelRegion::new();
            for &r in &ra {
                inc_a.add_ltrb(r);
            }
            assert_invariants(&inc_a);
            assert_eq!(reg_a, inc_a);

            let bmp_a = BitmapOracle::from_rects(&ra);
            let bmp_b = BitmapOracle::from_rects(&rb);
            assert!(BitmapOracle::from_region(&reg_a) == bmp_a);
            assert!(BitmapOracle::from_region(&reg_b) == bmp_b);

            for &op in &ops {
                reg_a.op_into_safe(&reg_b, op, &mut reuse_safe);
                reg_a.op_into_raw_ptr(&reg_b, op, &mut reuse_raw);
                assert_invariants(&reuse_safe);
                assert_invariants(&reuse_raw);
                assert_eq!(
                    reuse_safe, reuse_raw,
                    "safe and raw-ptr sweeps diverged on op {:?}",
                    op
                );

                let expected = bmp_a.op(&bmp_b, op);
                assert!(
                    BitmapOracle::from_region(&reuse_safe) == expected,
                    "oracle mismatch on op {:?}",
                    op
                );
                assert_eq!(reuse_safe.pixel_area(), expected.area());
            }

            // Spot-check point, rect, and region queries against oracle.
            for _ in 0..8 {
                let px = rng.range(-2, 66);
                let py = rng.range(-2, 66);
                assert_eq!(reg_a.contains_xy(px, py), bmp_a.contains(px, py));
            }
            let intersects_oracle = bmp_a.op(&bmp_b, PixelRegionOp::Intersect).area() > 0;
            assert_eq!(reg_a.intersects_region(&reg_b), intersects_oracle);
            let contains_oracle = !reg_a.is_empty()
                && !reg_b.is_empty()
                && bmp_b.op(&bmp_a, PixelRegionOp::Difference).area() == 0;
            assert_eq!(reg_a.contains_region(&reg_b), contains_oracle);
        }
    }

    #[test]
    fn coordinate_compressed_extreme_i32_and_negative_oracle() {
        let coords = [
            i32::MIN,
            i32::MIN + 1,
            -1_000_000,
            -10,
            0,
            10,
            1_000_000,
            i32::MAX - 2,
            i32::MAX - 1,
            i32::MAX,
        ];
        let mut rng = Lcg(0xDEAD_BEEF_9988_7766);
        let ops = [
            PixelRegionOp::Union,
            PixelRegionOp::Intersect,
            PixelRegionOp::Difference,
            PixelRegionOp::Xor,
        ];
        let cases = if cfg!(miri) { 20 } else { 150 };

        for _ in 0..cases {
            let mut ra = Vec::new();
            let mut rb = Vec::new();
            for _ in 0..6 {
                let x0 = coords[(rng.next_u32() as usize) % coords.len()];
                let x1 = coords[(rng.next_u32() as usize) % coords.len()];
                let y0 = coords[(rng.next_u32() as usize) % coords.len()];
                let y1 = coords[(rng.next_u32() as usize) % coords.len()];
                ra.push(LtrbPixelRect::new(x0, y0, x1, y1));
            }
            for _ in 0..6 {
                let x0 = coords[(rng.next_u32() as usize) % coords.len()];
                let x1 = coords[(rng.next_u32() as usize) % coords.len()];
                let y0 = coords[(rng.next_u32() as usize) % coords.len()];
                let y1 = coords[(rng.next_u32() as usize) % coords.len()];
                rb.push(LtrbPixelRect::new(x0, y0, x1, y1));
            }
            let mut all = Vec::with_capacity(ra.len() + rb.len());
            all.extend_from_slice(&ra);
            all.extend_from_slice(&rb);

            let reg_a = PixelRegion::from_ltrb_rects(&ra);
            let reg_b = PixelRegion::from_ltrb_rects(&rb);
            assert_invariants(&reg_a);
            assert_invariants(&reg_b);

            let ora_a = CompressedOracle::build(&all, &ra);
            let ora_b = CompressedOracle::build(&all, &rb);
            ora_a.matches_region(&reg_a);
            ora_b.matches_region(&reg_b);

            let mut safe_out = PixelRegion::new();
            let mut raw_out = PixelRegion::new();
            for &op in &ops {
                reg_a.op_into_safe(&reg_b, op, &mut safe_out);
                reg_a.op_into_raw_ptr(&reg_b, op, &mut raw_out);
                assert_invariants(&safe_out);
                assert_invariants(&raw_out);
                assert_eq!(safe_out, raw_out);
                ora_a.op(&ora_b, op).matches_region(&safe_out);
            }
        }
    }

    #[test]
    fn translate_normal_and_saturated() {
        let mut r = PixelRegion::from_rects(&[
            PixelRect::new(10, 20, 30, 40),
            PixelRect::new(100, 200, 50, 60),
        ]);
        r.translate(PixelVector::new(-5, 15));
        assert_invariants(&r);
        assert_eq!(
            r.rects().collect::<Vec<_>>(),
            vec![PixelRect::new(5, 35, 30, 40), PixelRect::new(95, 215, 50, 60)]
        );

        // Saturate at MAX_COORD without violating sentinel invariant.
        let mut sat = PixelRegion::from_ltrb_rects(&[
            LtrbPixelRect::new(i32::MAX - 20, 0, i32::MAX - 10, 10),
            LtrbPixelRect::new(i32::MAX - 5, 0, i32::MAX - 1, 10),
        ]);
        sat.translate(PixelVector::new(15, 0));
        assert_invariants(&sat);
        assert!(sat.is_rect());
        assert_eq!(
            sat.bounds(),
            LtrbPixelRect::new(i32::MAX - 5, 0, PixelRegion::MAX_COORD, 10)
        );
    }

    #[test]
    fn budgeted_rect_merging_avoids_diagonal_collapse() {
        // 4 tightly clustered rects in top-left + 4 in bottom-right = 8 disjoint rects.
        let mut r = PixelRegion::new();
        for i in 0..4 {
            r.add_rect(PixelRect::new(i * 12, 0, 10, 10));
            r.add_rect(PixelRect::new(900 + i * 12, 900, 10, 10));
        }
        assert_invariants(&r);
        assert_eq!(r.rect_count(), 8);

        let mut budgeted = Vec::new();
        r.collect_budgeted_rects(2, &mut budgeted);
        assert_eq!(budgeted.len(), 2);
        // Should merge the 4 top-left rects together and the 4 bottom-right rects
        // together instead of merging across the 900×900 diagonal!
        assert_eq!(budgeted[0], LtrbPixelRect::new(0, 0, 46, 10));
        assert_eq!(budgeted[1], LtrbPixelRect::new(900, 900, 946, 910));
    }

    #[test]
    fn chained_boolean_expressions_and_buffer_reuse() {
        let a = PixelRegion::from_rects(&[
            PixelRect::new(0, 0, 100, 100),
            PixelRect::new(120, 0, 50, 80),
        ]);
        let hole = PixelRegion::from_rect(PixelRect::new(20, 20, 60, 60));
        let frame = a.difference(&hole);
        assert_invariants(&frame);
        // Removing a centered hole from a 100x100 square yields 4 rects + 120..170 = 5 rects (or 4 bands).
        assert!(frame.contains_xy(5, 5));
        assert!(!frame.contains_xy(50, 50));
        assert!(frame.contains_xy(130, 10));

        // Re-adding the hole recovers `a` identically!
        let restored = frame.union(&hole);
        assert_invariants(&restored);
        assert_eq!(restored, a);

        // A ^ B ^ B == A
        let xor1 = a.xor(&hole);
        let xor2 = xor1.xor(&hole);
        assert_invariants(&xor2);
        assert_eq!(xor2, a);
    }
}
