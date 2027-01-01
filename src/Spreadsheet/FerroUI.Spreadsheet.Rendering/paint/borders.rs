//! The lines at the edges of cells.
//!
//! Two cells share the line of pixels between them, which is the last one of the cell at the left or
//! above. Where both have a border there, the heavier one is drawn.

use super::{Tile, NONE};
use crate::cache::{Line, Paint};
use crate::canvas::Canvas;
use ferroui_geometry::Point;
use ferroui_spreadsheet_core::style::BorderStyle;

/// A straight piece of a border, in pixels of the worksheet.
struct Edge {
    line: Line,
    is_vertical: bool,
    /// Where the cells meet.
    at: i64,
    from: i64,
    to: i64,
    /// No fill lies under the line.
    is_on_paper: bool,
}

/// The thickness in grid lines and the lengths of dashes and gaps in the same unit.
fn shape(style: BorderStyle) -> (i64, &'static [i32]) {
    match style {
        BorderStyle::Hair => (1, &[1, 1]),
        BorderStyle::Dotted => (1, &[2, 2]),
        BorderStyle::Dashed => (1, &[3, 1]),
        BorderStyle::DashDot => (1, &[9, 3, 3, 3]),
        BorderStyle::DashDotDot => (1, &[9, 3, 3, 3, 3, 3]),
        BorderStyle::None | BorderStyle::Thin => (1, &[]),
        BorderStyle::Medium => (2, &[]),
        BorderStyle::MediumDashed => (2, &[9, 3]),
        BorderStyle::MediumDashDot | BorderStyle::SlantDashDot => (2, &[9, 3, 3, 3]),
        BorderStyle::MediumDashDotDot => (2, &[9, 3, 3, 3, 3, 3]),
        BorderStyle::Thick | BorderStyle::Double => (3, &[]),
    }
}

impl Tile<'_> {
    pub(super) fn draw_borders(&self, canvas: &mut dyn Canvas) {
        let has_borders = |slot: &super::Slot| slot.look.has_borders();
        if self.slots.iter().any(has_borders) {
            let mut edges = Vec::new();
            self.collect(true, &mut edges);
            self.collect(false, &mut edges);
            // The heavier lines lie over the others where they cross.
            edges.sort_by_key(|edge| edge.line.style);
            for edge in &edges {
                self.draw_edge(canvas, edge);
            }
        }
        self.each_cell(|_, slot, area| {
            let (line, up, down) = slot.look.diagonal;
            if !line.is_none() && (up || down) {
                self.draw_diagonals(canvas, line, up, down, area);
            }
        });
    }

    /// The border between two neighbours, where there is one.
    fn between(&self, first: (usize, usize), second: (usize, usize), is_vertical: bool) -> Line {
        let (a, b) = (self.slot(first.0, first.1), self.slot(second.0, second.1));
        if a.merge.is_some() && a.merge == b.merge {
            return Line::default();
        }
        let (a, b) = if is_vertical { (a.look.right, b.look.left) } else { (a.look.bottom, b.look.top) };
        if a.style > b.style { a } else { b }
    }

    /// The edges in one direction, each as long as it has one look.
    fn collect(&self, is_vertical: bool, edges: &mut Vec<Edge>) {
        let (across, along) = if is_vertical { (&self.columns[..], &self.rows[..]) } else { (&self.rows[..], &self.columns[..]) };
        for index in 0..across.len() - 1 {
            if across[index] == NONE && across[index + 1] == NONE {
                continue;
            }
            let at = match (is_vertical, across[index + 1] == NONE) {
                (true, false) => self.column_pixels(index + 1).0,
                (true, true) => self.column_pixels(index).1,
                (false, false) => self.row_pixels(index + 1).0,
                (false, true) => self.row_pixels(index).1,
            };
            let mut open: Option<Edge> = None;
            for (place, _) in along.iter().enumerate().filter(|(_, index)| **index != NONE) {
                let (first, second) =
                    if is_vertical { ((place, index), (place, index + 1)) } else { ((index, place), (index + 1, place)) };
                let line = self.between(first, second, is_vertical);
                let (from, to) = if is_vertical { self.row_pixels(place) } else { self.column_pixels(place) };
                if let Some(edge) = open.as_mut().filter(|edge| edge.line == line) {
                    edge.to = to;
                    continue;
                }
                edges.extend(open.take());
                if !line.is_none() {
                    let is_on_paper =
                        self.paint(first.0, first.1) == Paint::None && self.paint(second.0, second.1) == Paint::None;
                    open = Some(Edge { line, is_vertical, at, from: from - self.grid, to, is_on_paper });
                }
            }
            edges.extend(open);
        }
    }

    fn draw_edge(&self, canvas: &mut dyn Canvas, edge: &Edge) {
        let grid = self.grid;
        let cache = self.painter.cache;
        let area = |from: i64, to: i64| {
            let (from, to) = (edge.at + from * grid, edge.at + to * grid);
            self.space.cut(if edge.is_vertical { [from, edge.from, to, edge.to] } else { [edge.from, from, edge.to, to] })
        };
        let mut fill = |from: i64, to: i64, color: u32| {
            if let Some(area) = area(from, to) {
                canvas.fill(&cache.brush(color), self.space.rect(area));
            }
        };
        let (thickness, dashes) = shape(edge.line.style);
        match edge.line.style {
            BorderStyle::Double => {
                if edge.is_on_paper {
                    fill(-1, 0, cache.colors().paper);
                }
                fill(-2, -1, edge.line.color);
                fill(0, 1, edge.line.color);
            }
            BorderStyle::Thick => fill(-2, 1, edge.line.color),
            _ if dashes.is_empty() => fill(-thickness, 0, edge.line.color),
            _ => {
                let Some(area) = area(-thickness, 0) else { return };
                let dashes: Vec<i32> = dashes.iter().map(|dash| dash * grid as i32).collect();
                // All pieces of a line have their dashes where the whole line would have them.
                let (start, length) =
                    if edge.is_vertical { (area[1], area[3] - area[1]) } else { (area[0], area[2] - area[0]) };
                let period = i64::from(dashes.iter().sum::<i32>());
                let start = if edge.is_vertical || !self.space.is_mirrored { start } else { -(start + length) };
                let phase = start.rem_euclid(period) as i32;
                let pen = cache.pen(edge.line, (thickness * grid) as i32, &dashes, phase, self.space.unit);
                let target = self.space.rect(area);
                let (from, to) = if edge.is_vertical {
                    let x = target.x + target.width / 2.0;
                    (Point::new(x, target.y), Point::new(x, target.bottom()))
                } else {
                    let y = target.y + target.height / 2.0;
                    (Point::new(target.x, y), Point::new(target.right(), y))
                };
                canvas.line(&pen, from, to);
            }
        }
    }

    fn draw_diagonals(&self, canvas: &mut dyn Canvas, line: Line, up: bool, down: bool, area: [i64; 4]) {
        let inner = [area[0], area[1], area[2] - self.grid, area[3] - self.grid];
        let Some(visible) = self.space.cut(inner) else { return };
        let (thickness, dashes) = shape(line.style);
        let dashes: Vec<i32> = dashes.iter().map(|dash| dash * self.grid as i32).collect();
        let pen = self.painter.cache.pen(line, (thickness * self.grid) as i32, &dashes, 0, self.space.unit);
        let target = self.space.rect(inner);
        canvas.push_clip(self.space.rect(visible));
        if down {
            canvas.line(&pen, target.top_left(), target.bottom_right());
        }
        if up {
            canvas.line(&pen, target.bottom_left(), target.top_right());
        }
        canvas.pop();
    }
}
