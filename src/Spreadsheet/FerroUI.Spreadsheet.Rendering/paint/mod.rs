//! Draws a range of cells.
//!
//! A tile draws everything that is seen in its own pixels and nothing outside of them: also the
//! text that runs into it from a cell beside it, and its half of a border that it shares. So tiles
//! can be drawn in any order, moved about and kept.

mod borders;
mod conditional;
mod fills;
mod icons;
mod marks;
mod sparklines;
mod texts;

pub(crate) use icons::IconPart;
pub use marks::{expand_button, filter_button};

use crate::cache::{Appearance, Cache, Paint};
use crate::canvas::Canvas;
use crate::layout::SheetLayout;
use ferroui_geometry::Rect;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::conditional::{Look, Looks};
use ferroui_spreadsheet_core::page::PrintErrors;
use ferroui_spreadsheet_core::pivot::{PivotButton, TableLooks};
use ferroui_spreadsheet_core::worksheet::Worksheet;
use ferroui_spreadsheet_core::{StyleChange, Workbook};
use smallvec::SmallVec;
use std::cell::OnceCell;
use std::rc::Rc;

/// What is drawn besides the cells themselves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PaintOptions {
    pub grid_lines: bool,
    /// The buttons of filters.
    pub buttons: bool,
    /// The corners of cells with comments.
    pub comments: bool,
    /// Formulas instead of their values.
    pub formulas: bool,
    /// What is in the place of errors.
    pub errors: PrintErrors,
    /// The lines at the left and at the upper edge, which belong to the cells before the range. A
    /// tile beside another one has them from that.
    pub edges: (bool, bool),
}

/// Draws the cells of one worksheet.
pub struct SheetPainter<'a> {
    pub(crate) cache: &'a Cache,
    pub(crate) workbook: &'a Workbook,
    pub(crate) sheet: &'a Worksheet,
    pub(crate) layout: &'a SheetLayout,
    looks: &'a Looks<'a>,
    options: PaintOptions,
    problems: &'a [CellRef],
}

/// The place of no row or column.
const NONE: u32 = u32::MAX;

/// Device pixels of a tile on its canvas.
#[derive(Clone, Copy, Debug)]
struct Space {
    /// Left, top, right and bottom of what the tile draws, in pixels of the worksheet.
    bounds: [i64; 4],
    /// The pixels that are at the corner of the canvas: the left and top edge of the tile, or its
    /// right edge where the worksheet reads from the right.
    origin: (i64, i64),
    is_mirrored: bool,
    unit: f64,
}

impl Space {
    /// The left and right edge on the canvas of a piece between two columns of pixels.
    fn across(&self, left: i64, right: i64) -> (f64, f64) {
        let (left, right) = if self.is_mirrored {
            (self.origin.0 - right, self.origin.0 - left)
        } else {
            (left - self.origin.0, right - self.origin.0)
        };
        (left as f64 * self.unit, right as f64 * self.unit)
    }

    fn y(&self, y: i64) -> f64 {
        (y - self.origin.1) as f64 * self.unit
    }

    fn rect(&self, [left, top, right, bottom]: [i64; 4]) -> Rect {
        let (from, to) = self.across(left, right);
        Rect::new(from, self.y(top), to - from, (bottom - top) as f64 * self.unit)
    }

    /// The part of an area that the tile draws.
    fn cut(&self, [left, top, right, bottom]: [i64; 4]) -> Option<[i64; 4]> {
        let [first, above, last, below] = self.bounds;
        let area = [left.max(first), top.max(above), right.min(last), bottom.min(below)];
        (area[0] < area[2] && area[1] < area[3]).then_some(area)
    }
}

/// How a cell looks with its table and the conditional formats.
#[derive(Clone)]
struct Slot {
    look: Rc<Appearance>,
    /// The index of the merged range of the cell.
    merge: Option<u16>,
    conditional: Option<Rc<Look>>,
    /// A button that shows or hides what is inside of an item of a pivot table, and whether it is hidden.
    expand: Option<bool>,
}

impl Slot {
    /// The fill of the cell. A color scale covers the one of its format.
    fn paint(&self) -> Paint {
        match self.conditional.as_ref().and_then(|look| look.scale) {
            Some(color) => Paint::Solid(color),
            None => self.look.fill.clone(),
        }
    }
}

/// The cells of a tile.
struct Tile<'a> {
    painter: &'a SheetPainter<'a>,
    range: RangeRef,
    space: Space,
    /// The thickness of a grid line in device pixels.
    grid: i64,
    /// The visible rows and columns, with the one before the tile and the one behind it, or
    /// [`NONE`] at the edge of the worksheet.
    rows: SmallVec<[u32; 40]>,
    columns: SmallVec<[u32; 24]>,
    /// Row by row.
    slots: Vec<Slot>,
    /// The merged ranges that reach into the tile, each with the look of its first cell.
    merges: SmallVec<[(RangeRef, OnceCell<Slot>); 4]>,
}

impl<'a> SheetPainter<'a> {
    /// `looks` are those of the worksheet.
    pub fn new(
        cache: &'a Cache,
        workbook: &'a Workbook,
        sheet: &'a Worksheet,
        layout: &'a SheetLayout,
        looks: &'a Looks<'a>,
    ) -> Self {
        cache.prepare(workbook, layout.scale);
        let options = PaintOptions {
            grid_lines: sheet.view.show_grid_lines,
            buttons: true,
            comments: true,
            formulas: sheet.view.show_formulas,
            errors: PrintErrors::Displayed,
            edges: (false, false),
        };
        Self { cache, workbook, sheet, layout, looks, options, problems: &[] }
    }

    /// The cells that get a corner for a mistake.
    #[must_use]
    pub const fn with_problems(mut self, cells: &'a [CellRef]) -> Self {
        self.problems = cells;
        self
    }

    #[must_use]
    pub fn with_options(mut self, options: PaintOptions) -> Self {
        self.options = options;
        self
    }

    pub fn options(&self) -> PaintOptions {
        self.options
    }

    /// Draws a range. The left and top edge of its first cell is the origin of the canvas; where the
    /// worksheet reads from the right, its left edge is that of the last cell.
    pub fn paint(&self, range: RangeRef, canvas: &mut dyn Canvas) {
        let Some(tile) = Tile::new(self, range) else { return };
        tile.draw_grid(canvas);
        let texts = tile.texts();
        texts.draw_paper(&tile, canvas);
        tile.draw_fills(canvas);
        tile.draw_bars(canvas);
        tile.draw_sparklines(canvas);
        tile.draw_borders(canvas);
        texts.draw(&tile, canvas);
        tile.draw_icons(canvas);
        tile.draw_marks(canvas);
    }

    /// How a cell looks.
    fn slot(&self, cell: CellRef, tables: &TableLooks<'_>) -> Slot {
        let style = self.sheet.style(cell);
        let beneath = tables.at(cell);
        let pivot = tables.pivot_at(cell).filter(|_| self.options.buttons);
        let expand = pivot.and_then(|table| match table.button_at(cell)? {
            PivotButton::Expand { is_collapsed, .. } => Some(is_collapsed),
            _ => None,
        });
        if self.looks.is_empty() {
            return Slot {
                look: self.cache.changed_look(style, beneath, StyleChange::default()),
                merge: None,
                conditional: None,
                expand,
            };
        }
        let mut look = self.looks.at(cell);
        if self.cache.is_black_and_white {
            (look.scale, look.bar) = (None, None);
        }
        let above = std::mem::take(&mut look.style);
        let has_more = look.scale.is_some() || look.bar.is_some() || look.icon.is_some() || look.hides_value;
        let conditional = has_more.then(|| Rc::new(look));
        Slot { look: self.cache.changed_look(style, beneath, above), merge: None, conditional, expand }
    }

    fn slot_alone(&self, cell: CellRef) -> Slot {
        self.slot(cell, &self.workbook.table_looks(self.sheet, RangeRef::cell(cell)))
    }

    /// The thickness of a thin line in device pixels.
    pub(crate) fn line(&self) -> i64 {
        (self.layout.scale.density.round() as i64).max(1)
    }
}

impl<'a> Tile<'a> {
    fn new(painter: &'a SheetPainter<'a>, range: RangeRef) -> Option<Self> {
        let layout = painter.layout;
        let [left, top, right, bottom] = layout.pixels(range);
        if left >= right || top >= bottom {
            return None;
        }
        let grid = painter.line();
        // The lines at the left and the top of the worksheet lie outside of it.
        let edge = |at: i64, is_drawn: bool| if at == 0 || is_drawn { at - grid } else { at };
        let edges = painter.options.edges;
        let space = Space {
            bounds: [edge(left, edges.0), edge(top, edges.1), right, bottom],
            origin: (if layout.is_mirrored { right } else { left }, top),
            is_mirrored: layout.is_mirrored,
            unit: layout.scale.unit(),
        };
        let visible = |track: &crate::layout::Track, first: u32, last: u32, found: &mut dyn FnMut(u32)| {
            found(track.previous_visible(first).unwrap_or(NONE));
            let mut next = if track.size(first) > 0 { Some(first) } else { track.next_visible(first) };
            while let Some(index) = next.filter(|index| *index <= last) {
                found(index);
                next = track.next_visible(index);
            }
            found(next.unwrap_or(NONE));
        };
        let (mut rows, mut columns) = (SmallVec::new(), SmallVec::new());
        visible(&layout.rows, range.start.row, range.end.row, &mut |row| rows.push(row));
        visible(&layout.columns, range.start.column, range.end.column, &mut |column| columns.push(column));
        let mut tile = Self { painter, range, space, grid, rows, columns, slots: Vec::new(), merges: SmallVec::new() };
        let known = |index: u32, other: u32| if index == NONE { other } else { index };
        let around = RangeRef::new(
            CellRef::new(known(tile.rows[0], range.start.row), known(tile.columns[0], range.start.column)),
            CellRef::new(
                known(tile.rows[tile.rows.len() - 1], range.end.row),
                known(tile.columns[tile.columns.len() - 1], range.end.column),
            ),
        );
        let sheet = painter.sheet;
        tile.merges =
            sheet.merges.iter().filter(|merge| merge.intersects(&around)).map(|merge| (*merge, OnceCell::new())).collect();
        let tables = painter.workbook.table_looks(sheet, around);
        let outside = Slot { look: painter.cache.outside(), merge: None, conditional: None, expand: None };
        tile.slots.reserve(tile.rows.len() * tile.columns.len());
        for &row in &tile.rows {
            for &column in &tile.columns {
                if row == NONE || column == NONE {
                    tile.slots.push(outside.clone());
                    continue;
                }
                let cell = CellRef::new(row, column);
                let mut slot = painter.slot(cell, &tables);
                slot.merge = tile.merges.iter().position(|(merge, _)| merge.contains(cell)).map(|at| at as u16);
                tile.slots.push(slot);
            }
        }
        Some(tile)
    }

    /// The slot at a place of `rows` and `columns`.
    fn slot(&self, row: usize, column: usize) -> &Slot {
        &self.slots[row * self.columns.len() + column]
    }

    /// The first cell of a merged range, whose look the range has.
    fn merged(&self, index: u16) -> (RangeRef, &Slot) {
        let (range, slot) = &self.merges[usize::from(index)];
        (*range, slot.get_or_init(|| self.painter.slot_alone(range.start)))
    }

    /// The fill of a cell or of its merged range.
    fn paint(&self, row: usize, column: usize) -> Paint {
        let slot = self.slot(row, column);
        slot.merge.map_or_else(|| slot.paint(), |merge| self.merged(merge).1.paint())
    }

    /// The visible rows of the tile itself, as places in `rows`.
    fn own_rows(&self) -> std::ops::Range<usize> {
        1..self.rows.len() - 1
    }

    fn own_columns(&self) -> std::ops::Range<usize> {
        1..self.columns.len() - 1
    }

    /// The pixels of a row, with its grid line.
    fn row_pixels(&self, row: usize) -> (i64, i64) {
        let (track, row) = (&self.painter.layout.rows, self.rows[row]);
        (track.start(row), track.end_of(row))
    }

    fn column_pixels(&self, column: usize) -> (i64, i64) {
        let (track, column) = (&self.painter.layout.columns, self.columns[column]);
        (track.start(column), track.end_of(column))
    }

    /// The pixels of a cell or of its merged range.
    fn cell_pixels(&self, row: usize, column: usize) -> [i64; 4] {
        match self.slot(row, column).merge {
            Some(merge) => self.painter.layout.pixels(self.merges[usize::from(merge)].0),
            None => {
                let ((top, bottom), (left, right)) = (self.row_pixels(row), self.column_pixels(column));
                [left, top, right, bottom]
            }
        }
    }

    /// The cells of the tile that a merged range does not cover, and its merged ranges, each once:
    /// with the first cell, its look and the pixels.
    fn each_cell(&self, mut visit: impl FnMut(CellRef, &Slot, [i64; 4])) {
        for row in self.own_rows() {
            for column in self.own_columns() {
                let slot = self.slot(row, column);
                if slot.merge.is_none() {
                    visit(CellRef::new(self.rows[row], self.columns[column]), slot, self.cell_pixels(row, column));
                }
            }
        }
        for index in 0..self.merges.len() {
            let (range, slot) = self.merged(index as u16);
            if range.intersects(&self.range) {
                visit(range.start, slot, self.painter.layout.pixels(range));
            }
        }
    }
}
