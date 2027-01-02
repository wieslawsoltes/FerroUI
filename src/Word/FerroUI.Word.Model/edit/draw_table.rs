//! Tables that are drawn: lines that divide cells, and lines that are wiped away.

use super::selection::CellRange;
use super::table::{RowShape, NEAR};
use super::{Action, Editor, Selection, Side};
use crate::content::*;
use crate::props::*;
use crate::{Path, Position};
use std::sync::Arc;

/// A line that is drawn through cells of a table. Distances are in twips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawnLine {
    /// From top to bottom, this far from the side where the rows of the table start.
    Vertical { at: i32 },
    /// From one side to the other through a row.
    Horizontal {
        row: usize,
        /// From the top of the row.
        at: i32,
        /// How high the row is shown.
        height: i32,
    },
}

/// A cell by its place: the first and the last row, and the left and the right edge in twips.
type Place = ((usize, usize), (i32, i32));

/// The narrowest part of a cell that a line makes, in twips.
const LEAST: i32 = 120;

impl Table {
    /// The rows that a cell covers, which are several for a merged one.
    fn rows_of(&self, row: usize, cell: usize) -> (usize, usize) {
        let column = self.column_of(row, cell);
        let goes_on = |below: &usize| {
            let cells = &self.rows[*below].cells;
            (0..cells.len()).any(|cell| {
                cells[cell].props.continues_merge() && self.column_of(*below, cell) == column
            })
        };
        let count = match self.rows[row].cells[cell].props.vertical_merge {
            Some(_) => (row + 1..self.rows.len()).take_while(goes_on).count(),
            None => 0,
        };
        (row, row + count)
    }

    fn place_of(&self, (row, cell): (usize, usize)) -> Option<Place> {
        let span = self.rows.get(row)?.cells.get(cell)?.props.span();
        let column = self.column_of(row, cell);
        let edges = self.grid_edges();
        let sides = (edges[column], edges[column + span]);
        Some((self.rows_of(row, cell), sides))
    }
}

/// A line on a side of a cell where the table has none between its cells.
fn draw_border(cell: &mut Arc<Cell>, side: Side, line: Option<&Border>) {
    let Some(line) = line else { return };
    let props = Arc::make_mut(&mut Arc::make_mut(cell).props);
    let borders = Arc::make_mut(props.borders.get_or_insert_default());
    let slot = match side {
        Side::Top => &mut borders.top,
        Side::Bottom => &mut borders.bottom,
        Side::Left => &mut borders.left,
        _ => &mut borders.right,
    };
    *slot = Some(line.clone());
}

/// Divides the parts of cells in some rows at a place.
fn divide_columns(shapes: &mut [RowShape], places: &[Place], at: i32, line: Option<&Border>) {
    for (rows, sides) in places {
        if at - sides.0 < LEAST || sides.1 - at < LEAST {
            continue;
        }
        for shape in &mut shapes[rows.0..=rows.1] {
            let Some(cell) = shape.cell_over(at) else {
                continue;
            };
            let left = shape.left(cell);
            let (mut data, width) = shape.cells[cell].clone();
            let mut other = Arc::new(data.emptied());
            draw_border(&mut data, Side::Right, line);
            draw_border(&mut other, Side::Left, line);
            let parts = [(data, at - left), (other, left + width - at)];
            shape.cells.splice(cell..=cell, parts);
        }
    }
}

/// The height of the parts of a row, which keep the rule of it.
fn give_height(row: &mut Row, height: i32) {
    let props = Arc::make_mut(&mut row.props);
    props.height = Some(height.max(1));
    if props.height_rule.is_none_or(|rule| rule == LineRule::Auto) {
        props.height_rule = Some(LineRule::AtLeast);
    }
}

impl Table {
    /// Divides the cells at these places by a line through a row. The other cells of the row go
    /// through both parts of it.
    fn divide_row(
        &mut self,
        places: &[Place],
        row: usize,
        (at, height): (i32, i32),
        line: Option<&Border>,
    ) {
        let edges = self.grid_edges();
        let is_divided = |table: &Self, cell: usize| {
            let column = table.column_of(row, cell);
            let left = edges[column];
            places
                .iter()
                .any(|(rows, sides)| (rows.0..=rows.1).contains(&row) && sides.0 == left)
        };
        let count = self.rows[row].cells.len();
        let divided: Vec<bool> = (0..count).map(|cell| is_divided(self, cell)).collect();
        let goes_on: Vec<bool> = (0..count)
            .map(|cell| self.rows_of(row, cell).1 > row)
            .collect();
        let mut upper = (*self.rows[row]).clone();
        let mut lower = Row {
            cells: Vec::new(),
            ..upper.clone()
        };
        Arc::make_mut(&mut lower.props).header = None;
        for cell in 0..count {
            let merge = upper.cells[cell].props.vertical_merge;
            let mut below = upper.cells[cell].emptied();
            let above = Arc::make_mut(&mut upper.cells[cell]);
            if divided[cell] {
                above.set_merge(merge.filter(|merge| *merge == CellMerge::Continue));
                below.set_merge(goes_on[cell].then_some(CellMerge::Restart));
            } else {
                above.set_merge(merge.or(Some(CellMerge::Restart)));
                below.set_merge(Some(CellMerge::Continue));
            }
            let mut below = Arc::new(below);
            if divided[cell] {
                draw_border(&mut upper.cells[cell], Side::Bottom, line);
                draw_border(&mut below, Side::Top, line);
            }
            lower.cells.push(below);
        }
        give_height(&mut upper, at);
        give_height(&mut lower, height - at);
        self.rows[row] = Arc::new(upper);
        self.rows.insert(row + 1, Arc::new(lower));
    }

    /// Ends the merged cells at these places above a row.
    fn end_merges(&mut self, places: &[Place], row: usize, line: Option<&Border>) {
        let edges = self.grid_edges();
        for (rows, sides) in places {
            if !(rows.0 + 1..=rows.1).contains(&row) {
                continue;
            }
            let cell_at = |table: &Self, row: usize| {
                let mut cells = 0..table.rows[row].cells.len();
                cells.find(|cell| edges[table.column_of(row, *cell)] == sides.0)
            };
            let (Some(above), Some(below)) = (cell_at(self, row - 1), cell_at(self, row)) else {
                continue;
            };
            let upper = &mut Arc::make_mut(&mut self.rows[row - 1]).cells[above];
            if row - 1 == rows.0 {
                Arc::make_mut(upper).set_merge(None);
            }
            draw_border(upper, Side::Bottom, line);
            let lower = &mut Arc::make_mut(&mut self.rows[row]).cells[below];
            Arc::make_mut(lower).set_merge((row < rows.1).then_some(CellMerge::Restart));
            draw_border(lower, Side::Top, line);
        }
    }
}

impl Editor {
    /// Puts a table with one cell of a size in twips before the paragraph of a place. It begins
    /// `indent` behind the edge of the text.
    pub fn draw_table(&mut self, at: &Position, indent: i32, width: i32, height: i32) -> bool {
        self.select(Selection::at(at.with_offset(0)));
        if !self.can_edit_selection() {
            return false;
        }
        self.change(Action::InsertTable, |editor| {
            editor.insert_table(1, 1);
            let Some(cells) = editor.selected_cells() else {
                return;
            };
            editor.update_table(cells.story, &cells.table, |table| {
                let widths = [width.max(LEAST)];
                let drawn = Self::table_of(&table.props, widths, height);
                table.grid = drawn.grid;
                table.rows[0] = drawn.rows[0].clone();
                let props = Arc::make_mut(&mut table.props);
                props.indent = (indent != 0).then_some(Measure::Twips(indent));
                props.layout = Some(TableLayout::Fixed);
            });
        });
        true
    }

    fn table_of(props: &Arc<TableProps>, widths: [i32; 1], height: i32) -> Table {
        let mut table = Table::new(1, &widths);
        table.props = props.clone();
        give_height(Arc::make_mut(&mut table.rows[0]), height);
        table
    }

    /// Draws a line through cells, which divides each of them in two. What is in a cell stays in
    /// its first part. A line near the edge of a row divides merged cells there.
    pub fn divide_cells(
        &mut self,
        story: StoryId,
        table: &Path,
        cells: &[(usize, usize)],
        line: DrawnLine,
    ) -> bool {
        let Some(found) = self.document.story(story).and_then(|all| all.table(table)) else {
            return false;
        };
        let places: Vec<Place> = cells.iter().filter_map(|at| found.place_of(*at)).collect();
        let fits = match line {
            DrawnLine::Vertical { at } => places
                .iter()
                .any(|(_, sides)| at - sides.0 >= LEAST && sides.1 - at >= LEAST),
            DrawnLine::Horizontal { row, .. } => {
                row < found.rows.len() && found.rows.len() < 32_000 && !places.is_empty()
            }
        };
        if !fits || !self.can_edit_table(story, table) {
            return false;
        }
        // Where the table draws nothing between its cells, the line is one of the cells.
        let props = found.props.clone();
        let borders = self.resolver().table(&props).borders;
        let inside = borders.and_then(|borders| match line {
            DrawnLine::Vertical { .. } => borders.inside_v.clone(),
            DrawnLine::Horizontal { .. } => borders.inside_h.clone(),
        });
        let is_drawn = inside.is_some_and(|border| border.is_visible());
        let single = (!is_drawn).then(|| Border::single(4, Color::Auto));
        let border = single.as_ref();
        self.change(Action::Table, |editor| {
            editor.update_table(story, table, |table| match line {
                DrawnLine::Vertical { at } => {
                    let mut shapes = table.shapes();
                    divide_columns(&mut shapes, &places, at, border);
                    table.set_shapes(shapes);
                }
                // Near the edge of a row the line is that edge.
                DrawnLine::Horizontal { row, at, .. } if at < LEAST => {
                    table.end_merges(&places, row, border);
                }
                DrawnLine::Horizontal { row, at, height } if height - at < LEAST => {
                    table.end_merges(&places, row + 1, border);
                }
                DrawnLine::Horizontal { row, at, height } => {
                    table.divide_row(&places, row, (at, height), border);
                }
            });
            if let Some((row, cell)) = cells.first() {
                editor.caret_in_cell(story, table, *row, *cell);
            }
        });
        true
    }

    /// Wipes away the lines between cells: the cells of each group become one, unless they are no
    /// rectangle together.
    pub fn join_cells(
        &mut self,
        story: StoryId,
        table: &Path,
        groups: &[Vec<(usize, usize)>],
    ) -> bool {
        let Some(found) = self.document.story(story).and_then(|all| all.table(table)) else {
            return false;
        };
        let mut joined: Vec<Vec<Place>> = Vec::new();
        for group in groups {
            let places = group.iter().filter_map(|at| found.place_of(*at));
            joined.push(places.collect());
        }
        joined.retain(|places| places.len() > 1);
        if joined.is_empty() || !self.can_edit_table(story, table) {
            return false;
        }
        // From the bottom to the top, as rows that have become one are taken away.
        joined.sort_by_key(|places| {
            let first = places.iter().map(|(rows, _)| rows.0).min();
            std::cmp::Reverse(first)
        });
        self.change(Action::Table, |editor| {
            for places in joined {
                let Some(range) = editor.range_of(story, table, &places) else {
                    continue;
                };
                let cells = editor
                    .document
                    .story(story)
                    .and_then(|all| all.table(table));
                let is_rectangle = cells.is_some_and(|table| {
                    let edges = table.grid_edges();
                    let mut cells = range.cells(table).into_iter();
                    cells.all(|(row, cell)| {
                        let left = edges[table.column_of(row, cell)];
                        places.iter().any(|(rows, sides)| {
                            (rows.0..=rows.1).contains(&row) && (sides.0 - left).abs() <= NEAR
                        })
                    })
                });
                if is_rectangle {
                    editor.merge(&range);
                }
                editor.caret_in_cell_at(&range);
            }
        });
        true
    }

    /// The rows and the columns that some cells are in.
    fn range_of(&self, story: StoryId, table: &Path, places: &[Place]) -> Option<CellRange> {
        let edges = self.document.story(story)?.table(table)?.grid_edges();
        let column = |x: i32| {
            let edges = edges.iter().enumerate();
            let nearest = edges.min_by_key(|(_, edge)| (**edge - x).abs());
            nearest.map(|(index, _)| index)
        };
        let rows = (
            places.iter().map(|(rows, _)| rows.0).min()?,
            places.iter().map(|(rows, _)| rows.1).max()?,
        );
        let left = places.iter().map(|(_, sides)| sides.0).min()?;
        let right = places.iter().map(|(_, sides)| sides.1).max()?;
        Some(CellRange {
            story,
            table: table.clone(),
            rows,
            columns: (column(left)?, column(right)?),
        })
    }
}
