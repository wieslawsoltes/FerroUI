//! The dirty area of a frame as the places that changed (docs/porting/desktop-performance.md,
//! section 9.148).
//!
//! What changes in a frame is often many small places all over the window. A few rectangles that
//! hold them all hold what did not change between them as well, and that is drawn again. Here the
//! surface is divided into cells of [`CELL`] pixels, and each cell keeps the rectangle around what
//! changed in it. When the frame begins, the rectangles of neighbouring cells become one again
//! where next to nothing lies between them, which gives a change that reaches over many cells back.
//! Of those, two are drawn as one where little lies between them: how little is up to what another
//! rectangle costs the target ([`IDirtyRectTracker::limit_rects`]). In two steps, as parts of a
//! change that are joined with those of the next one make it larger than both.
//!
//! Not in the C# source, whose `MultiDirtyRectTracker` serves an application that sets how many
//! rectangles there are.

use super::i_dirty_rect_tracker::{pixel_rect_from_rect_unscaled, surface_or_rect, VisualizeRandom, UNION_SHARE};
use super::{IDirtyRectCollector, IDirtyRectTracker};
use crate::media::immutable::ImmutableSolidColorBrush;
use crate::media::Color;
use crate::platform::{IDrawingContextImpl, IPlatformRenderInterface, IPlatformRenderInterfaceRegion, LtrbRect};
use crate::{PixelRect, Thickness};
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

/// The side of a cell, in pixels.
const CELL: i32 = 32;
const SIDE: u8 = CELL as u8;

/// The clean pixels between the rectangles of two cells that are drawn rather than kept apart.
const SLIVER: i64 = 64;

/// How many comparisons a look for the rectangle that is best joined with another one may cost for
/// a frame, and how many of the last rectangles are compared at least and at most for one.
const COMPARED: usize = 1 << 15;
const NEAR: (usize, usize) = (8, 64);

/// The left, top, right and bottom of what changed in a cell, from its corner.
type InCell = [u8; 4];
/// Nothing changed: what holds this and another rectangle is the other one.
const NOTHING: InCell = [SIDE, SIDE, 0, 0];
const ALL: InCell = [0, 0, SIDE, SIDE];

/// How the places of a frame become the rectangles it is drawn in.
#[derive(Clone, Copy)]
struct Limits {
    /// The most rectangles.
    most: usize,
    /// The clean pixels drawn rather than another rectangle.
    clean: f64,
    /// How many of them there may be for a pixel that changed.
    clean_for_changed: f64,
}

impl Limits {
    fn joins(&self, one: Place, other: Place) -> bool {
        let both = one.union(other);
        one.between(other) as f64 <= self.clean
            && (both.area() - both.changed) as f64 <= self.clean_for_changed * both.changed as f64
    }

    /// Those that leave fewer rectangles, and in the end one.
    fn looser(self) -> Self {
        Self { clean: self.clean * 2.0 + 64.0, clean_for_changed: f64::INFINITY, ..self }
    }
}

/// A rectangle of whole pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    /// How many of its pixels are in the rectangles of the cells it is made of.
    changed: i64,
}

impl Place {
    fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        let changed = i64::from(right - left) * i64::from(bottom - top);
        Self { left, top, right, bottom, changed }
    }

    fn area(self) -> i64 {
        i64::from(self.right - self.left) * i64::from(self.bottom - self.top)
    }

    fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
            changed: self.changed + other.changed,
        }
    }

    /// The pixels of the rectangle around the two that are in neither.
    fn between(self, other: Self) -> i64 {
        let width = (self.right.min(other.right) - self.left.max(other.left)).max(0);
        let height = (self.bottom.min(other.bottom) - self.top.max(other.top)).max(0);
        self.union(other).area() - self.area() - other.area() + i64::from(width) * i64::from(height)
    }

    fn rect(self) -> LtrbRect {
        LtrbRect::new(self.left.into(), self.top.into(), self.right.into(), self.bottom.into())
    }
}

/// What changed of a surface, by its cells.
#[derive(Default)]
struct Cells {
    width: i32,
    height: i32,
    /// The cells of a row.
    columns: usize,
    cells: Vec<InCell>,
    /// Of each row the cells something changed in, and what is between them.
    spans: Vec<Range<usize>>,
    /// The rows something changed in, and what is between them.
    rows: Range<usize>,
    /// The largest rectangle that was added: what is in it is in the cells.
    largest: Option<Place>,
    /// Whether everything changed.
    whole: bool,
}

impl Cells {
    /// Nothing changed of a surface of this size.
    fn clear(&mut self, width: i32, height: i32) {
        self.whole = false;
        self.largest = None;
        let rows = std::mem::take(&mut self.rows);
        if (width, height) == (self.width, self.height) {
            for row in rows {
                let span = std::mem::take(&mut self.spans[row]);
                self.cells[row * self.columns..][span].fill(NOTHING);
            }
            return;
        }
        (self.width, self.height) = (width, height);
        self.columns = (width as u32).div_ceil(CELL as u32) as usize;
        let rows = (height as u32).div_ceil(CELL as u32) as usize;
        self.cells.clear();
        self.cells.resize(self.columns * rows, NOTHING);
        self.spans.clear();
        self.spans.resize(rows, 0..0);
    }

    fn is_empty(&self) -> bool {
        self.rows.is_empty() && !(self.whole && self.width > 0 && self.height > 0)
    }

    fn add(&mut self, rect: LtrbRect) {
        // A rectangle that is none, with a member that is no number, says nothing of what changed.
        self.whole |= !rect.is_well_ordered();
        if self.whole || rect.is_zero_size() {
            return;
        }
        // Outwards to whole pixels. The conversion keeps to the range of the numbers.
        let (left, top) = ((rect.left.floor() as i32).max(0), (rect.top.floor() as i32).max(0));
        let (right, bottom) = ((rect.right.ceil() as i32).min(self.width), (rect.bottom.ceil() as i32).min(self.height));
        if left >= right || top >= bottom {
            return;
        }
        let place = Place::new(left, top, right, bottom);
        match self.largest {
            Some(largest) if largest.union(place).area() == largest.area() => return,
            Some(largest) if largest.area() >= place.area() => {}
            _ => self.largest = Some(place),
        }

        let (first, last) = ((left / CELL) as usize, ((right - 1) / CELL) as usize);
        let (from, to) = ((top / CELL) as usize, ((bottom - 1) / CELL) as usize);
        let (start, end) = ((left % CELL) as u8, (right - last as i32 * CELL) as u8);
        self.rows = if self.rows.is_empty() { from..to + 1 } else { self.rows.start.min(from)..self.rows.end.max(to + 1) };
        for row in from..=to {
            let span = &mut self.spans[row];
            *span = if span.start == span.end { first..last + 1 } else { span.start.min(first)..span.end.max(last + 1) };
            let corner = row as i32 * CELL;
            let (up, down) = ((top - corner).max(0) as u8, (bottom - corner).min(CELL) as u8);
            match &mut self.cells[row * self.columns..][first..=last] {
                [] => {}
                [only] => grow(only, [start, up, end, down]),
                [one, middle @ .., other] => {
                    grow(one, [start, up, SIDE, down]);
                    if (up, down) == (0, SIDE) {
                        middle.fill(ALL);
                    } else {
                        middle.iter_mut().for_each(|cell| grow(cell, [0, up, SIDE, down]));
                    }
                    grow(other, [0, up, end, down]);
                }
            }
        }
    }

    /// Puts what changed into `places`: the rectangles of the cells, and one for neighbours with next
    /// to nothing between them, first along each row of cells, then with what is above.
    fn collect(&self, places: &mut Vec<Place>) {
        places.clear();
        if self.whole {
            places.push(Place::new(0, 0, self.width, self.height));
            return;
        }
        let mut in_row: SmallVec<[Place; 32]> = SmallVec::new();
        // The places the last row was put into, from left to right.
        let mut above: SmallVec<[usize; 32]> = SmallVec::new();
        let mut below: SmallVec<[usize; 32]> = SmallVec::new();
        for row in self.rows.clone() {
            in_row.clear();
            let span = self.spans[row].clone();
            for (column, cell) in span.clone().zip(&self.cells[row * self.columns..][span]) {
                if *cell == NOTHING {
                    continue;
                }
                let (x, y) = (column as i32 * CELL, row as i32 * CELL);
                let [left, top, right, bottom] = cell.map(i32::from);
                let place = Place::new(x + left, y + top, x + right, y + bottom);
                match in_row.last_mut() {
                    Some(last) if last.between(place) <= SLIVER => *last = last.union(place),
                    _ => in_row.push(place),
                }
            }
            below.clear();
            let mut at = 0;
            for place in &in_row {
                while above.get(at + 1).is_some_and(|&next| places[next].left <= place.left) {
                    at += 1;
                }
                // The one that begins left of it, and the one after that.
                let near = above.iter().skip(at).take(2).copied().min_by_key(|&near| places[near].between(*place));
                let index = match near.filter(|&near| places[near].between(*place) <= SLIVER) {
                    Some(near) => {
                        places[near] = places[near].union(*place);
                        near
                    }
                    None => {
                        places.push(*place);
                        places.len() - 1
                    }
                };
                if below.last() != Some(&index) {
                    below.push(index);
                }
            }
            std::mem::swap(&mut above, &mut below);
        }
    }
}

/// Makes one of two `places` where that is worth it: each with the one before it that has the least
/// between them, as long as there are more than `enough`. They are in the order of the rows, so what
/// is near is among the last ones.
fn join(places: &mut Vec<Place>, limits: Limits, enough: usize) {
    let near = (COMPARED / places.len().max(1)).clamp(NEAR.0, NEAR.1);
    let mut kept = 0;
    for at in 0..places.len() {
        let place = places[at];
        let compared = if kept + places.len() - at > enough { kept.saturating_sub(near)..kept } else { 0..0 };
        let best = compared.min_by_key(|&other| places[other].between(place));
        match best.filter(|&other| limits.joins(places[other], place)) {
            Some(other) => places[other] = places[other].union(place),
            None => {
                places[kept] = place;
                kept += 1;
            }
        }
    }
    places.truncate(kept);
}

/// Makes `cell` hold `other` as well.
#[inline]
fn grow(cell: &mut InCell, other: InCell) {
    *cell = [cell[0].min(other[0]), cell[1].min(other[1]), cell[2].max(other[2]), cell[3].max(other[3])];
}

/// Tracks the dirty area as the places that changed.
pub(crate) struct ChangedPlaces {
    cells: RefCell<Cells>,
    limits: Cell<Limits>,
    /// The rectangles of the frame before they grow by the pixel a soft edge reaches out.
    places: RefCell<Vec<Place>>,
    /// The rectangles the frame is drawn in.
    rects: RefCell<Vec<LtrbRect>>,
    combined_rect: Cell<LtrbRect>,
    region: Rc<dyn IPlatformRenderInterfaceRegion>,
    random: VisualizeRandom,
}

impl ChangedPlaces {
    pub(crate) fn new(platform_render: &dyn IPlatformRenderInterface) -> Self {
        Self {
            cells: RefCell::default(),
            limits: Cell::new(Limits { most: 1, clean: 0.0, clean_for_changed: 0.0 }),
            places: RefCell::default(),
            rects: RefCell::default(),
            combined_rect: Cell::default(),
            region: platform_render.create_region(),
            random: VisualizeRandom::new(),
        }
    }

    /// The region of the rectangles of the frame.
    fn region(&self) -> &dyn IPlatformRenderInterfaceRegion {
        self.region.reset();
        for rect in self.rects.borrow().iter() {
            self.region.add_rect(pixel_rect_from_rect_unscaled(*rect));
        }
        &*self.region
    }
}

impl IDirtyRectCollector for ChangedPlaces {
    fn add_rect(&self, rect: LtrbRect) {
        self.cells.borrow_mut().add(rect);
    }
}

impl IDirtyRectTracker for ChangedPlaces {
    fn limit_rects(&self, most: usize, clean: f64, clean_for_changed: f64) {
        self.limits.set(Limits { most: most.max(1), clean, clean_for_changed });
    }

    fn finalize_frame(&self, bounds: LtrbRect) {
        let (cells, mut places, mut rects) = (self.cells.borrow(), self.places.borrow_mut(), self.rects.borrow_mut());
        cells.collect(&mut places);
        let mut limits = self.limits.get();
        join(&mut places, limits, 0);
        while places.len() > limits.most {
            limits = limits.looser();
            join(&mut places, limits, limits.most);
        }
        rects.clear();
        rects.extend(places.iter().map(|place| place.rect().inflate(Thickness::uniform(1.0)).intersect_or_empty(bounds)));
        let all = rects.iter().copied().reduce(|all, rect| all.union(rect)).unwrap_or_default();
        // Rectangles that fill the one around them are that one (section 9.54).
        let area = |rect: &LtrbRect| rect.width() * rect.height();
        if rects.len() > 1 && rects.iter().map(area).sum::<f64>() >= UNION_SHARE * area(&all) {
            rects.clear();
            rects.push(all);
            let place = places.drain(..).reduce(Place::union);
            places.extend(place);
        }
        if let [rect] = rects.as_mut_slice() {
            *rect = surface_or_rect(*rect, bounds);
            self.combined_rect.set(*rect);
        } else {
            self.combined_rect.set(all);
        }
    }

    fn include(&self, rect: LtrbRect, bounds: LtrbRect) {
        self.add_rect(rect);
        self.finalize_frame(bounds);
    }

    fn begin_draw(&self, ctx: &mut dyn IDrawingContextImpl) {
        ctx.push_clip_region(self.region());
    }

    fn end_draw(&self, ctx: &mut dyn IDrawingContextImpl) {
        ctx.pop_clip();
    }

    fn is_empty(&self) -> bool {
        self.cells.borrow().is_empty()
    }

    fn intersects(&self, rect: LtrbRect) -> bool {
        self.rects.borrow().iter().any(|drawn| drawn.intersects(rect))
    }

    fn initialize(&self, bounds: LtrbRect) {
        let size = |to: f64| (to.ceil() as i32).max(0);
        self.cells.borrow_mut().clear(size(bounds.right), size(bounds.bottom));
        self.places.borrow_mut().clear();
        self.rects.borrow_mut().clear();
        self.combined_rect.set(LtrbRect::default());
    }

    fn visualize(&self, context: &mut dyn IDrawingContextImpl) {
        let part = || self.random.next(255) as u8;
        let brush = ImmutableSolidColorBrush::new(Color::new(150, part(), part(), part()));
        context.draw_region(Some(&brush), None, self.region());
    }

    fn combined_rect(&self) -> LtrbRect {
        self.combined_rect.get()
    }

    fn copy_rects(&self, rects: &mut Vec<PixelRect>) {
        rects.clear();
        rects.extend(self.rects.borrow().iter().map(|rect| pixel_rect_from_rect_unscaled(*rect).to_pixel_rect()));
    }

    fn copy_uninflated_rects(&self, rects: &mut Vec<LtrbRect>) {
        rects.clear();
        rects.extend(self.places.borrow().iter().map(|place| place.rect()));
    }

    fn collect_dirty_rects(&self, out: &mut SmallVec<[LtrbRect; 16]>) {
        out.clear();
        out.extend_from_slice(&self.rects.borrow());
    }

    /// The rectangles as they are. Where two of them have pixels in common, both draw those, whole.
    fn separate_rects(&self, rects: &mut Vec<LtrbRect>) {
        rects.clear();
        rects.extend_from_slice(&self.rects.borrow());
    }
}

#[cfg(test)]
#[path = "changed_places_tests.rs"]
mod tests;
