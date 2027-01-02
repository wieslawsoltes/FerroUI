//! What is selected, and the frame around what was copied.

use super::{Extends, SpreadsheetGrid};
use crate::session::SpreadsheetSession;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use ferroui_spreadsheet_core::navigate::Direction;
use ferroui_spreadsheet_core::Worksheet;
use ferroui_spreadsheet_rendering::Frame;
use std::time::Duration;

/// How fast the dashes around copied cells move.
const MARCH: Duration = Duration::from_millis(90);

/// The corner of a range that is opposite to the active cell.
fn opposite(range: RangeRef, active: CellRef) -> CellRef {
    CellRef::new(
        if active.row == range.start.row { range.end.row } else { range.start.row },
        if active.column == range.start.column { range.end.column } else { range.start.column },
    )
}

/// A range between two cells, with all of the merged cells that it touches. Whole rows and columns
/// stay what they are.
pub(super) fn between(sheet: &Worksheet, one: CellRef, other: CellRef) -> RangeRef {
    let range = RangeRef::new(one, other);
    if range.is_whole_rows() || range.is_whole_columns() {
        range
    } else {
        sheet.expanded_to_merges(range)
    }
}

impl SpreadsheetGrid {
    /// Selects one cell, or the merged range it is in.
    pub fn select_cell(&self, cell: CellRef) {
        let Some(range) = self.read(|_, sheet| sheet.merge_at(cell).unwrap_or(RangeRef::cell(cell))) else {
            return;
        };
        self.set_selection(vec![range], range.start, None);
        self.show_range(RangeRef::cell(cell));
    }

    /// Selects a range. The active cell is its first one.
    pub fn select_range(&self, range: RangeRef) {
        let Some(range) = self.read(|_, sheet| between(sheet, range.start, range.end)) else {
            return;
        };
        self.set_selection(vec![range], range.start, None);
        self.show_range(range);
    }

    pub(super) fn set_selection(&self, ranges: Vec<RangeRef>, active: CellRef, end: Option<CellRef>) {
        self.anchor.set(end);
        let had_drawings = !std::mem::take(&mut *self.selected_drawings.borrow_mut()).is_empty();
        if let Some(session) = self.session() {
            session.select(&ranges, active);
        }
        if had_drawings {
            self.update_overlay();
            self.raise_state();
        }
    }

    /// The end of the last range that moves when the selection is extended.
    fn moving_end(&self, session: &SpreadsheetSession) -> CellRef {
        self.anchor.get().unwrap_or_else(|| {
            let active = session.active_cell();
            session.selection().last().map_or(active, |range| opposite(*range, active))
        })
    }

    /// Extends the last range from the active cell to another one.
    pub(super) fn extend_to(&self, cell: CellRef) {
        let Some(session) = self.session() else {
            return;
        };
        let active = session.active_cell();
        let Some(range) = self.read(|_, sheet| between(sheet, active, cell)) else {
            return;
        };
        let mut ranges = session.selection();
        match ranges.last_mut() {
            Some(last) => *last = range,
            None => ranges.push(range),
        }
        self.set_selection(ranges, active, Some(cell));
    }

    /// Moves the active cell, or the end of the selection with `extends`.
    pub(super) fn move_by_key(&self, direction: Direction, extends: bool, to_edge: bool) {
        let Some(session) = self.session() else {
            return;
        };
        let extends = extends || self.extends.get() == Extends::Last;
        if extends {
            let (active, end) = (session.active_cell(), self.moving_end(&session));
            let next = self.read(|_, sheet| {
                // The row or column of the active cell says where the data ends.
                let line = if direction.is_vertical() {
                    CellRef::new(end.row, active.column)
                } else {
                    CellRef::new(active.row, end.column)
                };
                let moved = |to: CellRef| {
                    if direction.is_vertical() {
                        CellRef::new(to.row, end.column)
                    } else {
                        CellRef::new(end.row, to.column)
                    }
                };
                if to_edge {
                    return moved(sheet.edge_from(line, direction));
                }
                let before = between(sheet, active, end);
                let mut next = moved(sheet.step_from(line, direction));
                // Past merged cells that the range holds as a whole already.
                while between(sheet, active, next) == before {
                    let further = moved(sheet.step_from(moved(next), direction));
                    if further == next {
                        break;
                    }
                    next = further;
                }
                next
            });
            let Some(next) = next else { return };
            self.extend_to(next);
            self.show_range(RangeRef::cell(if direction.is_vertical() {
                CellRef::new(next.row, active.column)
            } else {
                CellRef::new(active.row, next.column)
            }));
            return;
        }
        let active = session.active_cell();
        let next =
            self.read(|_, sheet| if to_edge { sheet.edge_from(active, direction) } else { sheet.step_from(active, direction) });
        if let Some(next) = next {
            self.tab_start.set(None);
            self.select_cell(next);
        }
    }

    /// Goes to a cell, or extends the selection to it.
    pub(super) fn go(&self, cell: CellRef, extends: bool) {
        if extends || self.extends.get() == Extends::Last {
            self.extend_to(cell);
            self.show_range(RangeRef::cell(cell));
        } else {
            self.tab_start.set(None);
            self.select_cell(cell);
        }
    }

    /// A page up, down, left or right, with the view.
    pub(super) fn page(&self, across: i32, down: i32, extends: bool) {
        let (Some(session), Some(view)) = (self.session(), self.layout()) else {
            return;
        };
        let extends = extends || self.extends.get() == Extends::Last;
        let from = if extends { self.moving_end(&session) } else { session.active_cell() };
        let cell = view.page(from, across, down);
        let length = |bands: &[ferroui_spreadsheet_rendering::Band]| bands.last().map_or(0, |band| band.length);
        if let Some((_, place)) = self.place() {
            self.scroll_to_pixels((
                place.scroll.0 + i64::from(across) * length(&view.columns),
                place.scroll.1 + i64::from(down) * length(&view.rows),
            ));
        }
        self.go(cell, extends);
    }

    /// Selects the whole rows or columns of the selection.
    pub(super) fn select_lines(&self, is_rows: bool) {
        let Some(session) = self.session() else {
            return;
        };
        let ranges = session.selection().into_iter().map(|range| {
            if is_rows {
                RangeRef::rows(range.start.row, range.end.row)
            } else {
                RangeRef::columns(range.start.column, range.end.column)
            }
        });
        self.set_selection(ranges.collect(), session.active_cell(), None);
    }

    /// Selects the data around the active cell, or everything when that is selected already.
    pub fn select_all(&self) {
        if self.select_all_in_shape() {
            return;
        }
        let Some(session) = self.session() else {
            return;
        };
        let (active, selection) = (session.active_cell(), session.selection());
        let region = self.read(|_, sheet| sheet.region_at(active)).filter(|region| !region.is_single_cell());
        match region {
            Some(region) if selection != [region] => self.set_selection(vec![region], active, None),
            _ => self.set_selection(vec![RangeRef::ALL], active, None),
        }
    }

    /// Moves to the next cell after Enter or Tab: in the selection when it is more than a cell.
    pub(super) fn advance(&self, direction: Direction) {
        let Some(session) = self.session() else {
            return;
        };
        let (selection, mut active) = (session.selection(), session.active_cell());
        let is_alone = selection.len() == 1
            && self.read(|_, sheet| selection[0].is_single_cell() || sheet.merge_at(active) == Some(selection[0])) == Some(true);
        if !is_alone {
            if let Some(next) = self.read(|_, sheet| sheet.next_in_selection(&selection, active, direction)) {
                self.set_selection(selection, next, self.anchor.get());
                self.show_range(RangeRef::cell(next));
            }
            return;
        }
        let start = self.tab_start.get();
        if direction.is_vertical() {
            // Enter after some Tabs begins the next row where they began.
            if let Some(column) = start {
                active.column = column;
            }
        }
        if let Some(next) = self.read(|_, sheet| sheet.step_from(active, direction)) {
            self.select_cell(next);
        }
        self.tab_start.set(if direction.is_vertical() { None } else { Some(start.unwrap_or(active.column)) });
    }

    /// Goes around the corners of the selection: Ctrl+period.
    pub(super) fn next_corner(&self) {
        let Some(session) = self.session() else {
            return;
        };
        let (selection, active) = (session.selection(), session.active_cell());
        let Some(range) = selection.last() else {
            return;
        };
        let corners = [
            range.start,
            CellRef::new(range.start.row, range.end.column),
            range.end,
            CellRef::new(range.end.row, range.start.column),
        ];
        let next = corners.iter().position(|corner| *corner == active).map_or(0, |at| (at + 1) % 4);
        let next = (next..next + 4).map(|at| corners[at % 4]).find(|corner| *corner != active).unwrap_or(active);
        self.set_selection(selection, next, None);
        self.show_range(RangeRef::cell(next));
    }

    /// Goes to the end of the data, or to its beginning.
    pub(super) fn go_to_end(&self, is_start: bool, extends: bool) {
        let cell = self.read(|_, sheet| {
            if is_start {
                let (rows, columns) = sheet.view.frozen;
                let first = CellRef::new(rows.min(MAX_ROWS - 1), columns.min(MAX_COLUMNS - 1));
                let row =
                    if sheet.rows.get(first.row).is_hidden { sheet.step_from(first, Direction::Down).row } else { first.row };
                let column = if sheet.columns.get(first.column).is_hidden {
                    sheet.step_from(first, Direction::Right).column
                } else {
                    first.column
                };
                CellRef::new(row, column)
            } else {
                sheet.last_cell()
            }
        });
        if let Some(cell) = cell {
            self.go(cell, extends);
        }
    }

    // What was copied

    /// The frame around cells that were copied.
    pub(super) fn copied_frames(&self, session: &SpreadsheetSession) -> Vec<Frame> {
        let Some(copied) = session.copied_cells().filter(|copied| copied.sheet == session.active_sheet()) else {
            return Vec::new();
        };
        let frame = |range: &RangeRef| Frame {
            range: *range,
            color: self.accent(),
            fill: None,
            thickness: 2.0,
            dashes: Some(self.march.get()),
            has_handles: false,
        };
        copied.ranges.iter().map(frame).collect()
    }

    /// Moves the dashes while there are some.
    pub(super) fn update_marches(&self) {
        let is_copied = self.session().is_some_and(|session| session.copied_cells().is_some());
        if is_copied || self.pointed_cells().is_some() {
            self.start_marching();
        } else {
            *self.marches.borrow_mut() = None;
        }
    }

    pub(super) fn start_marching(&self) {
        if self.marches.borrow().is_some() {
            return;
        }
        let weak = self.to_ref().downgrade();
        let step = move || {
            let Some(this) = weak.upgrade() else {
                return false;
            };
            this.march.set(this.march.get().wrapping_add(1));
            let is_copied = this
                .session()
                .is_some_and(|session| session.copied_cells().is_some_and(|copied| copied.sheet == session.active_sheet()));
            if (is_copied || this.pointed_cells().is_some()) && this.is_effectively_visible() {
                this.update_scene();
            }
            true
        };
        *self.marches.borrow_mut() = Some(DispatcherTimer::run(step, MARCH, DispatcherPriority::BACKGROUND));
    }
}
