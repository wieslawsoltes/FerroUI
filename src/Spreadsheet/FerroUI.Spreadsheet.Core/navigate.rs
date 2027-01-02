//! Where the keys go from a cell: to the next one that is seen, and to the edge of the data.

use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::calc::{evaluate_area, CalculationEnvironment};
use crate::formula::tokens::reference_of;
use crate::workbook::Workbook;
use crate::worksheet::{SheetId, Worksheet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    pub const fn is_vertical(self) -> bool {
        matches!(self, Self::Up | Self::Down)
    }

    pub const fn is_forward(self) -> bool {
        matches!(self, Self::Down | Self::Right)
    }

    /// The steps in rows and in columns.
    pub const fn step(self) -> (i64, i64) {
        match self {
            Self::Up => (-1, 0),
            Self::Down => (1, 0),
            Self::Left => (0, -1),
            Self::Right => (0, 1),
        }
    }
}

impl Workbook {
    /// The cells that a text names: a reference such as `B2:C4` or `Sheet2!A1`, a name of the
    /// workbook, or a table.
    pub fn place_named(&self, environment: &CalculationEnvironment, text: &str) -> Option<(SheetId, RangeRef)> {
        let (text, home) = (text.trim().trim_start_matches('='), self.active_sheet);
        let at = self.active().map_or(CellRef::new(0, 0), |sheet| sheet.view.active_cell);
        if let Some(reference) = reference_of(text) {
            return self.range_of(&reference, home);
        }
        let (scope, name) = match text.rsplit_once('!') {
            Some((sheet, name)) => (self.sheet_named(sheet.trim_matches('\''))?.id, name),
            None => (home, text),
        };
        if let Some(defined) = self.name_at(name, Some(scope)) {
            let area = evaluate_area(self, environment, &defined.expression, scope, at).ok()?;
            return Some((area.sheet, area.range));
        }
        let (sheet, table) = self.table_named(name)?;
        Some((sheet.id, table.data_range()?))
    }
}

impl Worksheet {
    fn is_cell_hidden(&self, cell: CellRef, direction: Direction) -> bool {
        if direction.is_vertical() {
            self.rows.get(cell.row).is_hidden
        } else {
            self.columns.get(cell.column).is_hidden
        }
    }

    /// The next cell in a direction that is not hidden, from the outside of a merged cell. At the
    /// edge of the worksheet it is the cell itself.
    pub fn step_from(&self, cell: CellRef, direction: Direction) -> CellRef {
        let (rows, columns) = direction.step();
        let mut from = cell;
        if let Some(merge) = self.merge_at(cell) {
            match direction {
                Direction::Up => from.row = merge.start.row,
                Direction::Down => from.row = merge.end.row,
                Direction::Left => from.column = merge.start.column,
                Direction::Right => from.column = merge.end.column,
            }
        }
        while let Some(next) = from.offset(rows, columns) {
            if !self.is_cell_hidden(next, direction) {
                return next;
            }
            from = next;
        }
        cell
    }

    /// Where Ctrl and an arrow key go: to the last cell with content before an empty one, over empty
    /// cells to the next one with content, or to the edge of the worksheet.
    pub fn edge_from(&self, cell: CellRef, direction: Direction) -> CellRef {
        let (rows, columns) = direction.step();
        let is_filled = |cell: CellRef| {
            let view = self.cells.view(cell);
            !view.value.is_empty() || view.formula.is_some()
        };
        let next = self.step_from(cell, direction);
        if next == cell {
            return cell;
        }
        let mut target = if is_filled(cell) && is_filled(next) {
            let gap = self.cells.nearest(next, direction, false);
            gap.and_then(|gap| gap.offset(-rows, -columns))
        } else {
            let before = next.offset(-rows, -columns).unwrap_or(cell);
            self.cells.nearest(before, direction, true)
        }
        .unwrap_or(match direction {
            Direction::Up => CellRef::new(0, cell.column),
            Direction::Down => CellRef::new(MAX_ROWS - 1, cell.column),
            Direction::Left => CellRef::new(cell.row, 0),
            Direction::Right => CellRef::new(cell.row, MAX_COLUMNS - 1),
        });
        if self.is_cell_hidden(target, direction) {
            let seen = self.step_from(target, direction);
            target = if self.is_cell_hidden(seen, direction) { next } else { seen };
        }
        target
    }

    /// The last cell with content or a format: where Ctrl+End goes.
    pub fn last_cell(&self) -> CellRef {
        self.cells.formatted_range().map_or(CellRef::new(0, 0), |range| range.end)
    }

    /// The next cell of the selected ranges after the active one, for Enter and Tab. The cells of a
    /// range are in the order of `direction`.
    pub fn next_in_selection(&self, selection: &[RangeRef], active: CellRef, direction: Direction) -> CellRef {
        let is_alone = match selection {
            [] => true,
            [one] => one.is_single_cell() || self.merge_at(active) == Some(*one),
            _ => false,
        };
        if is_alone {
            return self.step_from(active, direction);
        }
        let count = selection.len();
        let mut at = selection.iter().rposition(|range| range.contains(active)).unwrap_or(count - 1);
        let mut cell = active;
        let is_forward = direction.is_forward();
        // A selection of hidden cells alone has no other cell.
        for _ in 0..=count * 2 {
            let range = selection[at];
            let first = if is_forward { range.start } else { range.end };
            // Along the direction, and then to the next line.
            let along = self.step_from(cell, direction);
            let is_inside = |cell: CellRef| range.contains(cell);
            if along != cell && is_inside(along) {
                return along;
            }
            let across = match direction {
                Direction::Down => Direction::Right,
                Direction::Up => Direction::Left,
                Direction::Right => Direction::Down,
                Direction::Left => Direction::Up,
            };
            let line =
                if direction.is_vertical() { CellRef::new(first.row, cell.column) } else { CellRef::new(cell.row, first.column) };
            let next = self.step_from(line, across);
            if next != line && is_inside(next) {
                return next;
            }
            at = if is_forward { (at + 1) % count } else { (at + count - 1) % count };
            let range = selection[at];
            let start = if is_forward { range.start } else { range.end };
            if !self.rows.get(start.row).is_hidden && !self.columns.get(start.column).is_hidden {
                return self.merge_at(start).map_or(start, |merge| merge.start);
            }
            cell = start;
        }
        active
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CellValue, SheetId};
    use std::sync::Arc;

    fn cell(text: &str) -> CellRef {
        text.parse().unwrap()
    }

    fn sheet() -> Worksheet {
        let mut sheet = Worksheet::new(SheetId(1), "a");
        for at in ["B2", "B3", "B4", "B600", "D4", "E4"] {
            sheet.cells.set_value(cell(at), &CellValue::Number(1.0));
        }
        sheet
    }

    #[test]
    fn goes_to_the_edges_of_the_data() {
        let sheet = sheet();
        let edge = |at: &str, direction| sheet.edge_from(cell(at), direction).to_string();
        assert_eq!(edge("B1", Direction::Down), "B2");
        assert_eq!(edge("B2", Direction::Down), "B4");
        assert_eq!(edge("B4", Direction::Down), "B600");
        assert_eq!(edge("B600", Direction::Down), "B1048576");
        assert_eq!(edge("B600", Direction::Up), "B4");
        assert_eq!(edge("B3", Direction::Up), "B2");
        assert_eq!(edge("B2", Direction::Up), "B1");
        assert_eq!(edge("B4", Direction::Right), "D4");
        assert_eq!(edge("D4", Direction::Right), "E4");
        assert_eq!(edge("E4", Direction::Right), "XFD4");
        assert_eq!(edge("A4", Direction::Right), "B4");
    }

    #[test]
    fn skips_hidden_rows_and_merged_cells() {
        let mut sheet = sheet();
        Arc::make_mut(&mut sheet.rows).change(4, 5, |row| row.is_hidden = true);
        assert_eq!(sheet.step_from(cell("A4"), Direction::Down).to_string(), "A7");
        assert_eq!(sheet.step_from(cell("A7"), Direction::Up).to_string(), "A4");
        Arc::make_mut(&mut sheet.merges).push("C7:E9".parse().unwrap());
        assert_eq!(sheet.step_from(cell("C7"), Direction::Down).to_string(), "C10");
        assert_eq!(sheet.step_from(cell("C7"), Direction::Right).to_string(), "F7");
        assert_eq!(sheet.step_from(cell("A1"), Direction::Up).to_string(), "A1");
    }

    #[test]
    fn goes_around_in_the_selection() {
        let sheet = sheet();
        let selection = ["A1:B2".parse().unwrap(), "D5".parse().unwrap()];
        let mut at = cell("A1");
        let mut seen = Vec::new();
        for _ in 0..5 {
            at = sheet.next_in_selection(&selection, at, Direction::Down);
            seen.push(at.to_string());
        }
        assert_eq!(seen, ["A2", "B1", "B2", "D5", "A1"]);
        for _ in 0..2 {
            at = sheet.next_in_selection(&selection, at, Direction::Left);
        }
        assert_eq!(at.to_string(), "B2");
    }
}
