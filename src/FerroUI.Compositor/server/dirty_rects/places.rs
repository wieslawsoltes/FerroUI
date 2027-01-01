//! The rectangles a frame is drawn in, for one walk of the scene that draws into all of them
//! (docs/porting/desktop-performance.md, section 9.150).
//!
//! A drawing is drawn once in each rectangle it touches, under a clip that is the rectangle. No two
//! rectangles have a pixel in common, so that no pixel is drawn twice.

use crate::platform::{IDrawingContextImpl, LtrbRect};
use crate::Matrix;
use smallvec::SmallVec;

/// The height of a row of the index.
const ROW: f64 = 32.0;

/// Around no rectangle at all: no other one meets it.
const NOWHERE: LtrbRect = LtrbRect { left: f64::INFINITY, top: f64::INFINITY, right: f64::NEG_INFINITY, bottom: f64::NEG_INFINITY };

pub(crate) struct Places {
    rects: Vec<LtrbRect>,
    /// The rectangle around them all.
    all: LtrbRect,
    /// The first row of the index something is in.
    first: f64,
    /// Where the rectangles of each row begin in `in_rows`, and where those of the last one end.
    rows: Vec<usize>,
    in_rows: Vec<u32>,
    /// Kept for their memory: the rectangles from the top to the bottom, and those that reach below
    /// the top of the one that is looked at.
    sorted: Vec<LtrbRect>,
    open: Vec<usize>,
}

impl Default for Places {
    fn default() -> Self {
        let (rects, rows, in_rows, sorted, open) = Default::default();
        Self { rects, all: NOWHERE, first: 0.0, rows, in_rows, sorted, open }
    }
}

impl Places {
    /// The pixels of `rects`, which are whole ones and may be in several of them.
    pub(crate) fn set(&mut self, rects: &[LtrbRect]) {
        self.separate(rects);
        self.index();
    }

    pub(crate) fn rects(&self) -> &[LtrbRect] {
        &self.rects
    }

    /// Cuts out of each rectangle what is in one before it.
    fn separate(&mut self, rects: &[LtrbRect]) {
        let Self { rects: apart, sorted, open, .. } = self;
        apart.clear();
        open.clear();
        sorted.clear();
        sorted.extend(rects.iter().filter(|rect| rect.left < rect.right && rect.top < rect.bottom));
        use ferroui_system::collections::SharedSort;
        sorted.sort_shared_by(|one, other| one.top.total_cmp(&other.top));
        for rect in sorted.iter() {
            open.retain(|&at| apart[at].bottom > rect.top);
            let mut pieces: SmallVec<[LtrbRect; 8]> = SmallVec::from_slice(&[*rect]);
            for &at in open.iter() {
                if apart[at].intersects(*rect) {
                    let mut left: SmallVec<[LtrbRect; 8]> = SmallVec::new();
                    pieces.iter().for_each(|piece| cut(*piece, apart[at], &mut left));
                    pieces = left;
                }
            }
            open.extend(apart.len()..apart.len() + pieces.len());
            apart.extend(pieces);
        }
    }

    fn index(&mut self) {
        self.all = self.rects.iter().copied().reduce(|all, rect| all.union(rect)).unwrap_or(NOWHERE);
        self.first = (self.all.top / ROW).floor();
        let count = if self.rects.is_empty() { 0 } else { ((self.all.bottom / ROW).floor() - self.first) as usize + 1 };
        // How many there are in each row, then where each row ends, and from there back to where it begins.
        self.rows.clear();
        self.rows.resize(count + 1, 0);
        for at in 0..self.rects.len() {
            for row in self.rows_of(self.rects[at]) {
                self.rows[row] += 1;
            }
        }
        let mut end = 0;
        for row in &mut self.rows {
            end += *row;
            *row = end;
        }
        self.in_rows.clear();
        self.in_rows.resize(end, 0);
        for at in (0..self.rects.len()).rev() {
            for row in self.rows_of(self.rects[at]) {
                self.rows[row] -= 1;
                self.in_rows[self.rows[row]] = at as u32;
            }
        }
    }

    /// The rows `rect` is in: two rectangles that have a pixel in common have a row in common.
    #[inline]
    fn rows_of(&self, rect: LtrbRect) -> std::ops::RangeInclusive<usize> {
        let last = self.rows.len().saturating_sub(2) as f64;
        let row = |y: f64| ((y / ROW).floor() - self.first).clamp(0.0, last) as usize;
        row(rect.top)..=row(rect.bottom)
    }

    /// Whether a pixel of `rect` is in one of them.
    #[inline]
    pub(crate) fn touches(&self, rect: LtrbRect) -> bool {
        self.all.intersects(rect)
            && self.rows_of(rect).any(|row| self.row(row).iter().any(|&at| self.rects[at as usize].intersects(rect)))
    }

    /// Calls `with` for each of them that has a pixel of `rect`.
    pub(crate) fn each(&self, rect: LtrbRect, mut with: impl FnMut(LtrbRect)) {
        if !self.all.intersects(rect) {
            return;
        }
        let rows = self.rows_of(rect);
        for row in rows.clone() {
            for &at in self.row(row) {
                let place = self.rects[at as usize];
                // One that is in several of the rows is met in the first.
                if place.intersects(rect) && row == (*rows.start()).max(*self.rows_of(place).start()) {
                    with(place);
                }
            }
        }
    }

    #[inline]
    fn row(&self, row: usize) -> &[u32] {
        &self.in_rows[self.rows[row]..self.rows[row + 1]]
    }
}

/// Puts what of `rect` is not in `other` into `left`.
fn cut(rect: LtrbRect, other: LtrbRect, left: &mut SmallVec<[LtrbRect; 8]>) {
    if !rect.intersects(other) {
        left.push(rect);
        return;
    }
    let (top, bottom) = (rect.top.max(other.top), rect.bottom.min(other.bottom));
    if rect.top < top {
        left.push(LtrbRect { bottom: top, ..rect });
    }
    if rect.left < other.left {
        left.push(LtrbRect { top, bottom, right: other.left, ..rect });
    }
    if rect.right > other.right {
        left.push(LtrbRect { top, bottom, left: other.right, ..rect });
    }
    if rect.bottom > bottom {
        left.push(LtrbRect { top: bottom, ..rect });
    }
}

/// The rectangles as a walk of the scene draws into them.
#[derive(Clone, Copy)]
pub(crate) struct InPlaces<'a> {
    pub(crate) places: &'a Places,
    /// The part of the surface the walk draws on.
    pub(crate) part: LtrbRect,
    /// The transform of the canvas to the space of the rectangles.
    pub(crate) transform: Matrix,
}

impl InPlaces<'_> {
    /// Clears every rectangle.
    pub(crate) fn clear(&self, canvas: &mut dyn IDrawingContextImpl) {
        for place in self.places.rects() {
            self.clipped(canvas, *place, &mut |canvas| canvas.clear(crate::media::Colors::TRANSPARENT));
        }
    }

    /// Calls `draw` once for each rectangle `world` touches, under a clip that is the rectangle. The
    /// transform of the canvas is for `draw` to set, and another one afterwards.
    ///
    /// The number is what that is more than to draw it once and whole: every time but the first, and
    /// every clip that cuts it. A clip around all of it never gets to the renderer.
    pub(crate) fn draw(&self, canvas: &mut dyn IDrawingContextImpl, world: LtrbRect, mut draw: impl FnMut(&mut dyn IDrawingContextImpl)) -> u32 {
        let (mut times, mut cuts) = (0u32, 0u32);
        self.places.each(world, |place| {
            if self.clipped(canvas, place, &mut draw) {
                times += 1;
                cuts += u32::from(!place.contains_rect(world));
            }
        });
        times.saturating_sub(1) + cuts
    }

    fn clipped(&self, canvas: &mut dyn IDrawingContextImpl, place: LtrbRect, draw: &mut dyn FnMut(&mut dyn IDrawingContextImpl)) -> bool {
        let clip = place.intersect_or_empty(self.part);
        if clip.is_zero_size() {
            return false;
        }
        canvas.set_transform(self.transform);
        canvas.push_clip(clip.to_rect());
        draw(canvas);
        canvas.pop_clip();
        true
    }
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;
