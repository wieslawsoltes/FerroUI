//! Tables: old files have a group of rectangles for the cells and of lines for their borders.

use super::art::{property, ArtShape, Chain};
use super::geometry::form;
use super::look::{fill, has_fill, line, IS_FILLED};
use super::shapes::{body_properties, Base, Space};
use super::source::SheetWriter;
use crate::model::Shape;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::table::{CellProperties, Table, TableCell, TableColumn, TableRow};
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::transform::EmuRect;
use std::sync::Arc;

/// Edges that are closer than this, in EMU, are the same.
const SAME: i64 = 3_200;
/// More than a table can have.
const MOST_EDGES: usize = 1_000;

/// The places of the edges, each one once.
fn edges(mut places: Vec<i64>) -> Vec<i64> {
    places.sort_unstable();
    places.dedup_by(|next, kept| *next - *kept <= SAME);
    places
}

/// The number of an edge.
fn edge(edges: &[i64], place: i64) -> usize {
    let after = edges.partition_point(|edge| *edge < place);
    let is_before = after > 0 && edges.get(after).is_none_or(|next| place - edges[after - 1] < next - place);
    if is_before {
        after - 1
    } else {
        after
    }
}

/// The rows and columns of a cell.
struct Cell {
    rows: std::ops::Range<usize>,
    columns: std::ops::Range<usize>,
    bounds: EmuRect,
    cell: TableCell,
}

impl SheetWriter<'_, '_> {
    /// The table of a group.
    pub fn table(&mut self, art: &ArtShape<'_>, space: Space, base: &Base<'_>) -> Option<Shape> {
        let is_line = |shape: &ArtShape<'_>| shape.form == form::LINE || shape.is_connector();
        let cells: Vec<(&ArtShape<'_>, EmuRect)> = art
            .children
            .iter()
            .filter(|shape| !is_line(shape) && !shape.is_group())
            .filter_map(|shape| Some((shape, space.rectangle(shape.anchor?))))
            .filter(|(_, bounds)| bounds.width > SAME && bounds.height > SAME)
            .collect();
        let columns = edges(cells.iter().flat_map(|(_, bounds)| [bounds.x, bounds.x + bounds.width]).collect());
        let rows = edges(cells.iter().flat_map(|(_, bounds)| [bounds.y, bounds.y + bounds.height]).collect());
        if columns.len() < 2 || rows.len() < 2 || columns.len() > MOST_EDGES || rows.len() > MOST_EDGES {
            return None;
        }
        let mut placed: Vec<Cell> = Vec::new();
        for (shape, bounds) in cells {
            let (left, right) = (edge(&columns, bounds.x), edge(&columns, bounds.x + bounds.width));
            let (top, bottom) = (edge(&rows, bounds.y), edge(&rows, bounds.y + bounds.height));
            let cell = self.cell(shape, base);
            placed.push(Cell { rows: top..bottom.max(top + 1), columns: left..right.max(left + 1), bounds, cell });
        }
        for shape in art.children.iter().filter(|shape| is_line(shape)) {
            let Some(bounds) = shape.anchor.map(|anchor| space.rectangle(anchor)) else { continue };
            let chain = Chain { own: &shape.properties, master: None };
            set_border(&mut placed, bounds, shape.flips(), &line(chain));
        }
        let mut grid: Vec<Vec<TableCell>> = vec![vec![TableCell::default(); columns.len() - 1]; rows.len() - 1];
        let mut is_used = vec![vec![false; columns.len() - 1]; rows.len() - 1];
        for Cell { rows, columns, mut cell, .. } in placed {
            let is_free = rows.clone().all(|row| {
                columns.clone().all(|column| is_used.get(row).and_then(|row| row.get(column)) == Some(&false))
            });
            if !is_free {
                continue;
            }
            (cell.row_span, cell.column_span) = (rows.len() as u32, columns.len() as u32);
            for row in rows.clone() {
                for column in columns.clone() {
                    is_used[row][column] = true;
                    // Only the first cell says over how many it goes.
                    let covered = TableCell {
                        is_merged_up: row > rows.start,
                        is_merged_left: column > columns.start,
                        ..TableCell::default()
                    };
                    let is_first = row == rows.start && column == columns.start;
                    grid[row][column] = if is_first { cell.clone() } else { covered };
                }
            }
        }
        let table = Table {
            columns: columns
                .windows(2)
                .map(|edges| TableColumn { width: edges[1] - edges[0], extensions: None })
                .collect(),
            rows: grid
                .into_iter()
                .zip(rows.windows(2))
                .map(|(cells, edges)| {
                    let height = edges[1] - edges[0];
                    Arc::new(TableRow { height, cells: cells.into_iter().map(Arc::new).collect(), extensions: None })
                })
                .collect(),
            ..Table::default()
        };
        Some(Shape::table(table, columns[0], rows[0]))
    }

    fn cell(&mut self, shape: &ArtShape<'_>, base: &Base<'_>) -> TableCell {
        let chain = Chain { own: &shape.properties, master: None };
        let text = self.text(shape, None, base).unwrap_or_default();
        let place = body_properties(chain, false);
        let is_filled = chain.flag(property::FILL_FLAGS, IS_FILLED).unwrap_or(true) && has_fill(chain.own);
        let properties = CellProperties {
            left: place.left,
            right: place.right,
            top: place.top,
            bottom: place.bottom,
            vertical: place.vertical,
            anchor: place.anchor,
            is_centered: place.is_centered,
            fill: Some(if is_filled { fill(chain, self) } else { Fill::None }),
            ..CellProperties::default()
        };
        // The text of a cell has no style of its own, and no place.
        let text = TextBody { properties: Arc::default(), ..text };
        TableCell { text: Some(Arc::new(text)), properties: Some(Arc::new(properties)), ..TableCell::default() }
    }
}

/// Gives a line to the cells beside it.
fn set_border(cells: &mut [Cell], line_bounds: EmuRect, flips: (bool, bool), line: &Line) {
    let (left, top) = (line_bounds.x, line_bounds.y);
    let (right, bottom) = (left + line_bounds.width, top + line_bounds.height);
    let near = |one: i64, two: i64| (one - two).abs() <= 2 * SAME;
    // More than half of the side of a cell has to be at the line.
    let covers = |start: i64, end: i64, from: i64, length: i64| 2 * (end.min(from + length) - start.max(from)) > length;
    for Cell { bounds, cell, .. } in cells {
        let borders = &mut cell.properties_mut().borders;
        let (cell_right, cell_bottom) = (bounds.x + bounds.width, bounds.y + bounds.height);
        if line_bounds.width <= SAME {
            if covers(top, bottom, bounds.y, bounds.height) {
                if near(left, bounds.x) {
                    borders.left = Some(line.clone());
                }
                if near(left, cell_right) {
                    borders.right = Some(line.clone());
                }
            }
        } else if line_bounds.height <= SAME {
            if covers(left, right, bounds.x, bounds.width) {
                if near(top, bounds.y) {
                    borders.top = Some(line.clone());
                }
                if near(top, cell_bottom) {
                    borders.bottom = Some(line.clone());
                }
            }
        } else if near(left, bounds.x) && near(top, bounds.y) && near(right, cell_right) && near(bottom, cell_bottom) {
            if flips.0 == flips.1 {
                borders.falling = Some(line.clone());
            } else {
                borders.rising = Some(line.clone());
            }
        }
    }
}
