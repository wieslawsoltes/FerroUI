//! The dirty area of a frame as the places that changed (docs/porting/desktop-performance.md,
//! section 9.150).
//!
//! What changes in a frame is often many small places all over the window. A few rectangles that
//! hold them all hold what did not change between them as well, and that is drawn again.
//!
//! **Up to [`FEW`] rectangles** are kept as they come, by the rules of `MultiDirtyRectTracker`: a
//! change becomes one with the first of them that has little between it and the change, and is a new
//! one otherwise. They are handed out in the order of the first change in each.
//!
//! **When there is one more**, the surface is divided into cells of [`CELL`] pixels, and each cell
//! keeps the rectangle around what changed in it. When the frame begins, the rectangles of
//! neighbouring cells become one again where next to nothing lies between them, which gives a change
//! that reaches over many cells back. Of those, two are drawn as one where little lies between them:
//! how little is up to what another rectangle costs the target
//! ([`IDirtyRectTracker::limit_rects`]). In two steps, as parts of a change that are joined with
//! those of the next one make it larger than both.
//!
//! Not in the C# source, whose `MultiDirtyRectTracker` serves an application that sets how many
//! rectangles there are.

use super::i_dirty_rect_tracker::{
    pixel_rect_from_rect_unscaled, pixel_rect_to_ltrb_rect_unscaled, separate_dirty_rects, separate_pixel_region_rects,
    simplify_dirty_rects, VisualizeRandom, SEPARATE_RECTS, UNION_SHARE,
};
use super::{IDirtyRectCollector, IDirtyRectTracker};
use crate::media::immutable::ImmutableSolidColorBrush;
use crate::media::Color;
use crate::platform::{
    IDrawingContextImpl, IPlatformRenderInterface, IPlatformRenderInterfaceRegion, LtrbPixelRect, LtrbRect,
};
use crate::{PixelRect, PixelRegion, Thickness};
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

/// The rectangles that are kept without cells: as many as the area had before there were any.
const FEW: usize = 24;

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
    /// Two rectangles with fewer clean pixels than this between them are drawn as one.
    clean: f64,
    /// Whether the rectangles are for a target that draws them as they are, one after the other.
    free: bool,
}

impl Limits {
    fn joins(&self, one: Place, other: Place) -> bool {
        (one.between(other) as f64) < self.clean
    }

    /// The same for a change that comes, where it is not known yet how many there will be: on a
    /// target that takes any number of rectangles they are joined later.
    fn joins_at_once(&self, one: Place, other: Place) -> bool {
        if self.free {
            one.between(other) <= SLIVER
        } else {
            self.joins(one, other)
        }
    }

    /// Those that leave fewer rectangles, and in the end one.
    fn looser(self) -> Self {
        Self { clean: self.clean * 2.0 + 64.0, ..self }
    }
}

/// A rectangle of whole pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Place {
    fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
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
        }
    }

    /// The pixels of the rectangle around the two that are in neither.
    fn between(self, other: Self) -> i64 {
        let width = (self.right.min(other.right) - self.left.max(other.left)).max(0);
        let height = (self.bottom.min(other.bottom) - self.top.max(other.top)).max(0);
        self.union(other).area() - self.area() - other.area() + i64::from(width) * i64::from(height)
    }

    fn meets(self, other: Self) -> bool {
        self.left < other.right && other.left < self.right && self.top < other.bottom && other.top < self.bottom
    }

    fn rect(self) -> LtrbRect {
        LtrbRect::new(self.left.into(), self.top.into(), self.right.into(), self.bottom.into())
    }
}

/// What changed of a surface.
#[derive(Default)]
struct Changes {
    width: i32,
    height: i32,
    /// The rectangles in the order of the first change in each, and the first ones of a frame whose
    /// changes are in the cells.
    few: Vec<Place>,
    /// Whether the changes are in the cells.
    in_cells: bool,
    /// The cells of a row.
    columns: usize,
    cells: Vec<InCell>,
    /// Of each row the cells something changed in, and what is between them.
    spans: Vec<Range<usize>>,
    /// The rows something changed in, and what is between them.
    rows: Range<usize>,
    /// The largest rectangle that was put into the cells: what is in it is in them.
    largest: Option<Place>,
    /// Whether everything changed.
    whole: bool,
}

impl Changes {
    /// Nothing changed of a surface of this size.
    fn clear(&mut self, width: i32, height: i32) {
        self.whole = false;
        self.largest = None;
        self.few.clear();
        self.in_cells = false;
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
        self.few.is_empty() && self.rows.is_empty() && !(self.whole && self.width > 0 && self.height > 0)
    }

    fn add(&mut self, rect: LtrbRect, limits: Limits) {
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
        if !self.in_cells {
            if let Some(near) = self.few.iter_mut().find(|near| limits.joins_at_once(**near, place)) {
                *near = near.union(place);
                return;
            }
            if self.few.len() < FEW {
                self.few.push(place);
                return;
            }
            self.go_to_cells();
        }
        self.put_into_cells(place);
    }

    /// From here on the changes of the frame are kept in the cells.
    fn go_to_cells(&mut self) {
        self.in_cells = true;
        for index in 0..self.few.len() {
            self.put_into_cells(self.few[index]);
        }
    }

    fn put_into_cells(&mut self, place: Place) {
        match self.largest {
            Some(largest) if largest.union(place).area() == largest.area() => return,
            Some(largest) if largest.area() >= place.area() => {}
            _ => self.largest = Some(place),
        }

        let Place { left, top, right, bottom } = place;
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

    /// Puts the rectangles of the cells into `places`, and one for neighbours with next to nothing
    /// between them, first along each row of cells, then with what is above.
    fn collect(&self, places: &mut Vec<Place>) {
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

/// Makes one of two of a few `places` with little between them, until there are no such two. Each is
/// where the first change in it was.
fn join_few(places: &mut Vec<Place>, limits: Limits) {
    let mut joined = true;
    while std::mem::take(&mut joined) {
        let mut one = 0;
        while one < places.len() {
            let mut other = one + 1;
            while other < places.len() {
                if limits.joins(places[one], places[other]) {
                    places[one] = places[one].union(places.remove(other));
                    joined = true;
                } else {
                    other += 1;
                }
            }
            one += 1;
        }
    }
}

/// The same for any number of `places`: each becomes one with the one before it that has the least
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

/// Has `places` in the order in which `changes` came, each by the first one it meets, and then
/// those that meet none, from the top to the bottom as they were.
fn order_by(changes: &[Place], places: &mut [Place]) {
    let mut ordered = 0;
    for change in changes {
        for at in ordered..places.len() {
            if places[at].meets(*change) {
                places[ordered..=at].rotate_right(1);
                ordered += 1;
            }
        }
    }
}

/// Makes `cell` hold `other` as well.
#[inline]
fn grow(cell: &mut InCell, other: InCell) {
    *cell = [cell[0].min(other[0]), cell[1].min(other[1]), cell[2].max(other[2]), cell[3].max(other[3])];
}

/// Tracks the dirty area as the places that changed.
pub(crate) struct ChangedPlaces {
    changes: RefCell<Changes>,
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
            changes: RefCell::default(),
            limits: Cell::new(Limits { most: FEW, clean: 1000.0, free: false }),
            places: RefCell::default(),
            rects: RefCell::default(),
            combined_rect: Cell::default(),
            region: platform_render.create_region(),
            random: VisualizeRandom::new(),
        }
    }

    /// Makes the rectangles of the frame as simple as the area they cover allows, and the one
    /// around them.
    fn publish(&self, rects: &mut Vec<LtrbRect>, bounds: LtrbRect) {
        let all = |rects: &[LtrbRect]| rects.iter().copied().reduce(|all, rect| all.union(rect)).unwrap_or_default();
        if rects.len() > FEW {
            // What two of many have in common counts twice: more is drawn then, never less.
            let (all, area) = (all(rects), |rect: &LtrbRect| rect.width() * rect.height());
            if rects.iter().map(area).sum::<f64>() >= UNION_SHARE * area(&all) {
                rects.clear();
                rects.push(all);
            }
        }
        if rects.len() <= FEW {
            simplify_dirty_rects(rects, bounds);
        }
        self.combined_rect.set(all(rects));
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
        self.changes.borrow_mut().add(rect, self.limits.get());
    }
}

impl IDirtyRectTracker for ChangedPlaces {
    fn limit_rects(&self, most: usize, clean: f64, free: bool) {
        self.limits.set(Limits { most: most.max(1), clean, free });
    }

    fn finalize_frame(&self, bounds: LtrbRect) {
        let (changes, mut places, mut rects) = (self.changes.borrow(), self.places.borrow_mut(), self.rects.borrow_mut());
        let mut limits = self.limits.get();
        places.clear();
        if changes.whole {
            places.push(Place::new(0, 0, changes.width, changes.height));
        } else if changes.in_cells {
            changes.collect(&mut places);
            join(&mut places, limits, 0);
        } else {
            places.extend_from_slice(&changes.few);
            join_few(&mut places, limits);
        }
        while places.len() > limits.most {
            limits = limits.looser();
            join(&mut places, limits, limits.most);
        }
        if changes.in_cells && places.len() <= FEW {
            order_by(&changes.few, &mut places);
        }
        rects.clear();
        rects.extend(places.iter().map(|place| place.rect().inflate(Thickness::uniform(1.0)).intersect_or_empty(bounds)));
        self.publish(&mut rects, bounds);
    }

    fn include(&self, rect: LtrbRect, bounds: LtrbRect) {
        let rect = rect.inflate(Thickness::uniform(1.0)).intersect_or_empty(bounds);
        if rect.is_zero_size() {
            return;
        }
        let mut rects = self.rects.borrow_mut();
        rects.push(pixel_rect_to_ltrb_rect_unscaled(pixel_rect_from_rect_unscaled(rect)));
        self.publish(&mut rects, bounds);
    }

    fn begin_draw(&self, ctx: &mut dyn IDrawingContextImpl) {
        ctx.push_clip_region(self.region());
    }

    fn end_draw(&self, ctx: &mut dyn IDrawingContextImpl) {
        ctx.pop_clip();
    }

    fn is_empty(&self) -> bool {
        self.changes.borrow().is_empty()
    }

    fn intersects(&self, rect: LtrbRect) -> bool {
        self.rects.borrow().iter().any(|drawn| drawn.intersects(rect))
    }

    fn initialize(&self, bounds: LtrbRect) {
        let size = |to: f64| (to.ceil() as i32).max(0);
        self.changes.borrow_mut().clear(size(bounds.right), size(bounds.bottom));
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

    /// Of more than [`SEPARATE_RECTS`] rectangles those near to each other become one, as in `MultiDirtyRectTracker` (#2496).
    fn separate_rects(&self, rects: &mut Vec<LtrbRect>) {
        let drawn = self.rects.borrow();
        if drawn.len() > SEPARATE_RECTS {
            let pixels: SmallVec<[LtrbPixelRect; FEW]> = drawn.iter().map(|rect| pixel_rect_from_rect_unscaled(*rect)).collect();
            return separate_pixel_region_rects(&PixelRegion::from_ltrb_rects(&pixels), SEPARATE_RECTS, rects);
        }
        rects.clear();
        rects.extend_from_slice(&drawn);
        separate_dirty_rects(rects);
    }

    /// On a target that takes any number of them the rectangles as they are: where two have pixels
    /// in common, both draw those, whole. As many as [`separate_rects`](Self::separate_rects) may
    /// give come in the order it has, the largest first.
    fn walk_rects(&self, rects: &mut Vec<LtrbRect>) {
        if !self.limits.get().free {
            return self.separate_rects(rects);
        }
        rects.clear();
        rects.extend(self.rects.borrow().iter().filter(|rect| !rect.is_zero_size()));
        if rects.len() <= SEPARATE_RECTS {
            let area = |rect: &LtrbRect| rect.width() * rect.height();
            rects.sort_by(|one, other| area(other).total_cmp(&area(one)));
        }
    }
}

#[cfg(test)]
#[path = "changed_places_tests.rs"]
mod tests;
