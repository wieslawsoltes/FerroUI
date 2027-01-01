//! The caret, hits and selections in a laid out equation.

use super::parts::RowMark;
use super::MathLayout;
use crate::position::{Position, Range, Selection};
use ferroui_geometry::{Point, Rect};

/// A caret on the screen, in the coordinates of the layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    pub x: f64,
    pub top: f64,
    pub bottom: f64,
    /// The baseline of the text it is in.
    pub baseline: f64,
}

/// The places of the caret in one argument.
pub(crate) struct CaretRow {
    /// The start of the argument.
    position: Position,
    pub marks: Vec<Mark>,
}

/// The places on one line of it, or in one column.
pub(crate) struct Mark {
    first: usize,
    /// From the left edge of the layout.
    stops: Vec<f64>,
    baseline: f64,
    top: f64,
    bottom: f64,
}

impl CaretRow {
    pub fn new(position: Position) -> Self {
        Self {
            position,
            marks: Vec::new(),
        }
    }

    pub fn add(&mut self, mark: RowMark, x: f64, y: f64) {
        self.marks.push(Mark {
            first: mark.first,
            stops: mark.stops.into_iter().map(|stop| stop + x).collect(),
            baseline: y,
            top: y - mark.ascent,
            bottom: y + mark.descent,
        });
    }

    /// The line an offset is on. The place at the end of a line is the one at the start of the
    /// next.
    fn mark(&self, offset: usize) -> Option<&Mark> {
        self.marks
            .iter()
            .rev()
            .find(|mark| mark.first <= offset && offset <= mark.last())
            .or(self.marks.last())
    }
}

impl Mark {
    fn last(&self) -> usize {
        self.first + self.stops.len().saturating_sub(1)
    }

    fn x_of(&self, offset: usize) -> f64 {
        let index = offset
            .saturating_sub(self.first)
            .min(self.stops.len().saturating_sub(1));
        self.stops.get(index).copied().unwrap_or(0.0)
    }

    fn left(&self) -> f64 {
        self.stops.iter().copied().fold(f64::INFINITY, f64::min)
    }

    fn right(&self) -> f64 {
        self.stops.iter().copied().fold(f64::NEG_INFINITY, f64::max)
    }

    /// How far a point is away. What is over or under counts more than what is beside, since a
    /// row goes on to the sides.
    fn distance(&self, point: Point) -> f64 {
        let beyond = |value: f64, low: f64, high: f64| (low - value).max(value - high).max(0.0);
        beyond(point.x, self.left(), self.right()) + 2.0 * beyond(point.y, self.top, self.bottom)
    }

    fn nearest(&self, x: f64) -> usize {
        let distances = self.stops.iter().map(|stop| (stop - x).abs()).enumerate();
        self.first
            + distances
                .min_by(|(_, one), (_, other)| one.total_cmp(other))
                .map_or(0, |(index, _)| index)
    }
}

impl MathLayout {
    fn row(&self, position: &Position) -> Option<&CaretRow> {
        self.rows.iter().find(|row| {
            row.position.equation == position.equation
                && row.position.path == position.path
                && !row.marks.is_empty()
        })
    }

    /// The rows of the arguments of the object at a position.
    fn rows_of_object(&self, object: Position) -> impl Iterator<Item = &CaretRow> {
        self.rows.iter().filter(move |row| {
            let path = &row.position.path;
            row.position.equation == object.equation
                && path.len() == object.path.len() + 1
                && path[..object.path.len()] == object.path[..]
                && path.last().is_some_and(|step| step.offset == object.offset)
                && !row.marks.is_empty()
        })
    }

    /// Where the caret is for a position. `None` for one that is not shown.
    pub fn caret(&self, position: &Position) -> Option<Caret> {
        let mark = self.row(position)?.mark(position.offset)?;
        Some(Caret {
            x: mark.x_of(position.offset),
            top: mark.top,
            bottom: mark.bottom,
            baseline: mark.baseline,
        })
    }

    /// The position nearest to a point.
    pub fn hit(&self, point: Point) -> Position {
        let tops = self.rows.iter().filter(|row| row.position.path.is_empty());
        let all = tops.flat_map(|row| row.marks.iter().map(move |mark| (row, mark)));
        match nearest(all, point) {
            Some((row, mark)) => self.hit_in(row, mark, point),
            None => Position::default(),
        }
    }

    /// The position nearest to a point in a row, or in an object of it that the point is on.
    fn hit_in(&self, row: &CaretRow, mark: &Mark, point: Point) -> Position {
        let (mut row, mut mark) = (row, mark);
        loop {
            let place = row.position.at(mark.nearest(point.x));
            // The object that the point is over, when it is no character.
            let over = mark
                .stops
                .windows(2)
                .position(|edges| edges[0] <= point.x && point.x < edges[1]);
            let Some(index) = over else { return place };
            let (left, right) = (mark.stops[index], mark.stops[index + 1]);
            let edge = (right - left).min(4.0) * 0.25;
            if point.x < left + edge || point.x > right - edge {
                return place;
            }
            let object = row.position.at(mark.first + index);
            let inner = self
                .rows_of_object(object)
                .flat_map(|row| row.marks.iter().map(move |mark| (row, mark)));
            match nearest(inner, point) {
                Some(found) => (row, mark) = found,
                None => return place,
            }
        }
    }

    /// The rectangles of a selection, one for each line.
    pub fn selection(&self, selection: &Selection) -> Vec<Rect> {
        self.range(&selection.range())
    }

    /// The rectangles of a part of an argument.
    pub fn range(&self, range: &Range) -> Vec<Rect> {
        let Some(row) = self.row(&range.start).filter(|_| !range.is_empty()) else {
            return Vec::new();
        };
        let covered = row.marks.iter().filter(|mark| {
            mark.first < range.end && range.start.offset < mark.last().max(mark.first + 1)
        });
        covered
            .map(|mark| {
                let (start, end) = (mark.x_of(range.start.offset), mark.x_of(range.end));
                Rect::new(
                    start.min(end),
                    mark.top,
                    (end - start).abs(),
                    mark.bottom - mark.top,
                )
            })
            .collect()
    }

    /// The position over this one, nearest to `x`: a numerator over its denominator, the row of
    /// a matrix before this one, the line before. `None` when the caret leaves the equation.
    pub fn above(&self, position: &Position, x: f64) -> Option<Position> {
        self.vertical(position, x, false)
    }

    /// The position under this one, nearest to `x`.
    pub fn below(&self, position: &Position, x: f64) -> Option<Position> {
        self.vertical(position, x, true)
    }

    fn vertical(&self, position: &Position, x: f64, is_down: bool) -> Option<Position> {
        let mut at = position.clone();
        loop {
            let own = self.row(&at)?.mark(at.offset)?;
            let outer = at.outside();
            // What the caret can go to: the other arguments of the object it is in, and at the
            // end the other lines.
            let is_beyond = |mark: &Mark| {
                let step = (own.bottom - own.top).min(mark.bottom - mark.top) * 0.1;
                if is_down {
                    mark.baseline > own.baseline + step
                } else {
                    mark.baseline < own.baseline - step
                }
            };
            let pick = |rows: &mut dyn Iterator<Item = &'_ CaretRow>| {
                let marks = rows.flat_map(|row| {
                    row.marks
                        .iter()
                        .map(move |mark| (row.position.clone(), mark))
                });
                let beyond = marks.filter(|(_, mark)| is_beyond(mark));
                let found = beyond.min_by(|(_, one), (_, other)| {
                    let key = |mark: &Mark| {
                        let beside = (mark.left() - x).max(x - mark.right()).max(0.0);
                        (mark.baseline - own.baseline).abs() * 2.0 + beside
                    };
                    key(one).total_cmp(&key(other))
                });
                found.map(|(position, mark)| {
                    (
                        position,
                        Point::new(x, mark.baseline - 0.1 * (mark.baseline - mark.top)),
                    )
                })
            };
            let found = match &outer {
                Some((object, _)) => pick(&mut self.rows_of_object(object.clone())),
                None => pick(&mut self.rows.iter().filter(|row| row.position.path.is_empty())),
            };
            if let Some((start, point)) = found {
                let row = self.row(&start)?;
                let (row, mark) = nearest(row.marks.iter().map(|mark| (row, mark)), point)?;
                return Some(self.hit_in(row, mark, point));
            }
            at = outer?.0;
        }
    }
}

fn nearest<'l>(
    all: impl Iterator<Item = (&'l CaretRow, &'l Mark)>,
    point: Point,
) -> Option<(&'l CaretRow, &'l Mark)> {
    all.min_by(|(_, one), (_, other)| one.distance(point).total_cmp(&other.distance(point)))
}
