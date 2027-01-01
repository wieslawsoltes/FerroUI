//! Lining things up while they are dragged: with the other shapes, with guides and with a grid.

use super::Editor;
use crate::render::{LaidShape, LaidSheet};
use ferroui_geometry::{Point, Rect};
use ferroui_openxml::units::emu_to_pixels;
use std::rc::Rc;

/// What dragged shapes snap to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapOptions {
    /// To the edges and the middles of other shapes and of the slide, and to equal spaces.
    pub to_shapes: bool,
    pub to_guides: bool,
    /// The distance between the lines of the grid in pixels.
    pub grid: Option<f64>,
    /// How near something has to be, in pixels on the sheet.
    pub tolerance: f64,
}

impl Default for SnapOptions {
    fn default() -> Self {
        Self { to_shapes: true, to_guides: true, grid: None, tolerance: 6.0 }
    }
}

/// A line that shows what something is lined up with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SnapLine {
    /// Through edges or middles at the same place.
    Aligned { from: Point, to: Point },
    /// A space that is as wide as another one.
    Space { from: Point, to: Point },
}

/// How far something is moved to snap, and why.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap {
    pub x: f64,
    pub y: f64,
    pub lines: Vec<SnapLine>,
}

/// The places that the shapes of a sheet snap to. It is made once when a drag begins.
#[derive(Clone, Debug)]
pub struct Snapper {
    options: SnapOptions,
    sheet: Rect,
    others: Vec<Rect>,
    /// The places of vertical and of horizontal guides.
    guides: [Vec<f64>; 2],
}

/// A rectangle along one of the axes: from, to, and the same across it.
#[derive(Clone, Copy)]
struct Span {
    start: f64,
    end: f64,
    low: f64,
    high: f64,
}

impl Span {
    fn new(rect: Rect, is_vertical: bool) -> Self {
        match is_vertical {
            false => Self { start: rect.x, end: rect.right(), low: rect.y, high: rect.bottom() },
            true => Self { start: rect.y, end: rect.bottom(), low: rect.x, high: rect.right() },
        }
    }

    fn places(self) -> [f64; 3] {
        [self.start, (self.start + self.end) / 2.0, self.end]
    }

    fn is_beside(self, other: Self) -> bool {
        self.low < other.high && other.low < self.high
    }
}

fn point(along: f64, across: f64, is_vertical: bool) -> Point {
    if is_vertical {
        Point::new(across, along)
    } else {
        Point::new(along, across)
    }
}

impl Snapper {
    pub fn new(laid: &LaidSheet, dragged: &[u32], guides: &[crate::model::Guide], options: SnapOptions) -> Self {
        let size = laid.size;
        fn collect(shapes: &[Rc<LaidShape>], dragged: &[u32], others: &mut Vec<Rect>) {
            for laid in shapes.iter().filter(|laid| !laid.shape.is_hidden && !dragged.contains(&laid.shape.id)) {
                let mut is_around = false;
                laid.shape.visit(&mut |shape| is_around |= dragged.contains(&shape.id));
                if is_around {
                    // The shapes beside one in its group.
                    collect(&laid.children, dragged, others);
                } else {
                    others.push(laid.bounds());
                }
            }
        }
        let mut others = Vec::new();
        if options.to_shapes {
            collect(&laid.shapes, dragged, &mut others);
        }
        let places = |is_horizontal: bool| {
            let own = guides.iter().filter(|guide| options.to_guides && guide.is_horizontal == is_horizontal);
            own.map(|guide| emu_to_pixels(guide.position)).collect()
        };
        Self {
            options,
            sheet: Rect::new(0.0, 0.0, size.width, size.height),
            others,
            guides: [places(false), places(true)],
        }
    }

    /// Snaps something that is moved as a whole.
    pub fn moved(&self, bounds: Rect) -> Snap {
        let mut snap = Snap::default();
        for is_vertical in [false, true] {
            let span = Span::new(bounds, is_vertical);
            let offset = self.along(span, &span.places(), is_vertical, true, &mut snap.lines);
            *if is_vertical { &mut snap.y } else { &mut snap.x } = offset;
        }
        self.add_lines(bounds.translate(ferroui_geometry::Vector::new(snap.x, snap.y)), &mut snap.lines, [true; 3]);
        snap
    }

    /// Snaps the edges of something that gets another size. `x` and `y` say which ones are dragged:
    /// -1 the left or the upper one, 1 the right or the lower one, and 0 none.
    pub fn resized(&self, bounds: Rect, x: i8, y: i8) -> Snap {
        let mut snap = Snap::default();
        for (is_vertical, side) in [(false, x), (true, y)] {
            let span = Span::new(bounds, is_vertical);
            let place = match side {
                0 => continue,
                1.. => span.end,
                _ => span.start,
            };
            let offset = self.along(span, &[place], is_vertical, false, &mut snap.lines);
            *if is_vertical { &mut snap.y } else { &mut snap.x } = offset;
        }
        let (left, top) = (if x < 0 { snap.x } else { 0.0 }, if y < 0 { snap.y } else { 0.0 });
        let (right, bottom) = (if x > 0 { snap.x } else { 0.0 }, if y > 0 { snap.y } else { 0.0 });
        let bounds = Rect::new(
            bounds.x + left,
            bounds.y + top,
            (bounds.width + right - left).max(0.0),
            (bounds.height + bottom - top).max(0.0),
        );
        self.add_lines(bounds, &mut snap.lines, [true, false, true]);
        snap
    }

    /// How far a span has to move for one of its places to be at one that is known.
    fn along(
        &self,
        span: Span,
        places: &[f64],
        is_vertical: bool,
        with_spaces: bool,
        lines: &mut Vec<SnapLine>,
    ) -> f64 {
        let mut best: Option<f64> = None;
        let mut offer = |offset: f64| {
            if offset.abs() <= self.options.tolerance && best.is_none_or(|best| offset.abs() < best.abs()) {
                best = Some(offset);
            }
        };
        if self.options.to_shapes {
            for known in self.others.iter().chain([&self.sheet]) {
                for target in Span::new(*known, is_vertical).places() {
                    places.iter().for_each(|place| offer(target - place));
                }
            }
        }
        for target in &self.guides[usize::from(is_vertical)] {
            places.iter().for_each(|place| offer(target - place));
        }
        if let Some(best) = best {
            return best;
        }
        if let Some((offset, spaces)) = self.spaces(span, is_vertical).filter(|_| with_spaces) {
            lines.extend(spaces);
            return offset;
        }
        let Some(grid) = self.options.grid.filter(|grid| *grid > 0.0) else { return 0.0 };
        let first = places[0];
        (first / grid).round() * grid - first
    }

    /// Equal spaces to the neighbors: between two of them, or as between two others.
    fn spaces(&self, span: Span, is_vertical: bool) -> Option<(f64, Vec<SnapLine>)> {
        if !self.options.to_shapes {
            return None;
        }
        let mut row: Vec<Span> = self.others.iter().map(|other| Span::new(*other, is_vertical)).collect();
        row.retain(|other| other.is_beside(span));
        row.sort_by(|one, two| one.start.total_cmp(&two.start));
        let before = row.iter().rev().find(|other| other.end <= span.start + self.options.tolerance);
        let after = row.iter().find(|other| other.start >= span.end - self.options.tolerance);
        let length = span.end - span.start;
        let mut offers: Vec<(f64, [(f64, f64); 2])> = Vec::new();
        if let (Some(before), Some(after)) = (before, after) {
            let space = (after.start - before.end - length) / 2.0;
            let start = before.end + space;
            offers.push((start - span.start, [(before.end, start), (start + length, after.start)]));
        }
        for pair in row.windows(2) {
            let space = pair[1].start - pair[0].end;
            if space <= 0.0 {
                continue;
            }
            if before.is_some_and(|before| before.start == pair[1].start) {
                let start = pair[1].end + space;
                offers.push((start - span.start, [(pair[0].end, pair[1].start), (pair[1].end, start)]));
            }
            if after.is_some_and(|after| after.start == pair[0].start) {
                let end = pair[0].start - space;
                offers.push((end - span.end, [(end, pair[0].start), (pair[0].end, pair[1].start)]));
            }
        }
        offers.retain(|(offset, spaces)| {
            offset.abs() <= self.options.tolerance && spaces.iter().all(|(from, to)| to - from > 0.5)
        });
        let (offset, spaces) = offers.into_iter().min_by(|one, two| one.0.abs().total_cmp(&two.0.abs()))?;
        let across = (span.low + span.high) / 2.0;
        let line = |(from, to): (f64, f64)| SnapLine::Space {
            from: point(from, across, is_vertical),
            to: point(to, across, is_vertical),
        };
        Some((offset, spaces.map(line).to_vec()))
    }

    /// The lines through everything that the bounds are in line with. `places` are the start, the
    /// middle and the end of the bounds.
    fn add_lines(&self, bounds: Rect, lines: &mut Vec<SnapLine>, places: [bool; 3]) {
        const NEAR: f64 = 0.05;
        for is_vertical in [false, true] {
            let span = Span::new(bounds, is_vertical);
            for place in span.places().into_iter().zip(places).filter(|(_, counts)| *counts).map(|(place, _)| place) {
                let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
                let mut is_found = false;
                for known in self.others.iter().chain(self.options.to_shapes.then_some(&self.sheet)) {
                    let other = Span::new(*known, is_vertical);
                    let is_middle_only = *known == self.sheet;
                    let hits = other
                        .places()
                        .into_iter()
                        .enumerate()
                        .any(|(index, target)| (target - place).abs() < NEAR && (!is_middle_only || index == 1));
                    if hits {
                        is_found = true;
                        (low, high) = (low.min(other.low), high.max(other.high));
                    }
                }
                if is_found {
                    lines.push(SnapLine::Aligned {
                        from: point(place, low.min(span.low), is_vertical),
                        to: point(place, high.max(span.high), is_vertical),
                    });
                }
            }
        }
    }
}

impl Editor {
    /// What the selected shapes snap to while they are dragged.
    pub fn snapper(&self, options: SnapOptions) -> Snapper {
        Snapper::new(&self.laid(), &self.selection().shapes, &self.document().guides(), options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapper(others: &[[f64; 4]], guides: [Vec<f64>; 2], grid: Option<f64>) -> Snapper {
        Snapper {
            options: SnapOptions { grid, ..SnapOptions::default() },
            sheet: Rect::new(0.0, 0.0, 1_280.0, 720.0),
            others: others.iter().map(|[x, y, width, height]| Rect::new(*x, *y, *width, *height)).collect(),
            guides,
        }
    }

    #[test]
    fn edges_and_middles_snap() {
        let snapper = snapper(&[[100.0, 100.0, 200.0, 100.0]], [vec![], vec![]], None);
        let snap = snapper.moved(Rect::new(103.0, 400.0, 50.0, 50.0));
        assert_eq!((snap.x, snap.y), (-3.0, 0.0));
        let line = SnapLine::Aligned { from: Point::new(100.0, 100.0), to: Point::new(100.0, 450.0) };
        assert_eq!(snap.lines, [line]);
        // The middle of the slide.
        let snap = snapper.moved(Rect::new(618.0, 338.0, 50.0, 50.0));
        assert_eq!((snap.x, snap.y), (-3.0, -3.0));
        assert_eq!(snapper.moved(Rect::new(500.0, 500.0, 50.0, 50.0)), Snap::default());
        let snap = snapper.resized(Rect::new(400.0, 300.0, 50.0, 53.0), 1, 1);
        assert_eq!((snap.x, snap.y), (0.0, 0.0));
        let snap = snapper.resized(Rect::new(150.0, 300.0, 147.0, 57.0), 1, 1);
        assert_eq!((snap.x, snap.y), (3.0, 3.0));
    }

    #[test]
    fn spaces_become_equal() {
        let row = [[100.0, 100.0, 50.0, 50.0], [200.0, 110.0, 50.0, 50.0]];
        let snap = snapper(&row, [vec![], vec![]], None).moved(Rect::new(303.0, 130.0, 53.0, 33.0));
        assert_eq!(snap.x, -3.0);
        let spaces = snap.lines.iter().filter(|line| matches!(line, SnapLine::Space { .. })).count();
        assert_eq!(spaces, 2);
        // Between two of them.
        let row = [[100.0, 100.0, 50.0, 50.0], [400.0, 110.0, 50.0, 50.0]];
        let snap = snapper(&row, [vec![], vec![]], None).moved(Rect::new(258.0, 123.0, 40.0, 11.0));
        assert_eq!(snap.x, -3.0);
    }

    #[test]
    fn guides_come_before_the_grid() {
        let snapper = snapper(&[], [vec![333.0], vec![]], Some(8.0));
        assert_eq!(snapper.moved(Rect::new(330.0, 101.0, 20.0, 20.0)).x, 3.0);
        let snap = snapper.moved(Rect::new(401.0, 101.0, 20.0, 20.0));
        assert_eq!((snap.x, snap.y), (-1.0, 3.0));
    }
}
