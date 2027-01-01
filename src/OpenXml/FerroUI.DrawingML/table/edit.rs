//! Changes of tables: rows and columns, merged cells, lines and fills.

use super::{CellBorders, Table, TableCell, TableColumn, TableRow};
use crate::line::Line;
use std::ops::Range;
use std::sync::Arc;

/// Cells next to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CellRange {
    pub row: usize,
    pub column: usize,
    pub rows: usize,
    pub columns: usize,
}

impl CellRange {
    pub fn cell(row: usize, column: usize) -> Self {
        Self { row, column, rows: 1, columns: 1 }
    }

    /// The smallest range with two cells in it.
    pub fn between(a: (usize, usize), b: (usize, usize)) -> Self {
        let (row, column) = (a.0.min(b.0), a.1.min(b.1));
        Self { row, column, rows: a.0.max(b.0) - row + 1, columns: a.1.max(b.1) - column + 1 }
    }

    pub fn row_range(&self) -> Range<usize> {
        self.row..self.row + self.rows
    }

    pub fn column_range(&self) -> Range<usize> {
        self.column..self.column + self.columns
    }

    pub fn contains(&self, row: usize, column: usize) -> bool {
        self.row_range().contains(&row) && self.column_range().contains(&column)
    }

    pub fn is_single(&self) -> bool {
        self.rows == 1 && self.columns == 1
    }

    fn union(self, other: Self) -> Self {
        let end = |range: Self| (range.row + range.rows - 1, range.column + range.columns - 1);
        let (a, b) = (end(self), end(other));
        Self::between((self.row.min(other.row), self.column.min(other.column)), (a.0.max(b.0), a.1.max(b.1)))
    }

    fn intersects(self, other: Self) -> bool {
        self.row < other.row + other.rows
            && other.row < self.row + self.rows
            && self.column < other.column + other.columns
            && other.column < self.column + self.columns
    }
}

/// The lines of a range of cells that are changed together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BorderSides {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
    pub inside_horizontal: bool,
    pub inside_vertical: bool,
    pub falling: bool,
    pub rising: bool,
}

impl BorderSides {
    pub const OUTSIDE: Self = Self {
        left: true,
        right: true,
        top: true,
        bottom: true,
        inside_horizontal: false,
        inside_vertical: false,
        falling: false,
        rising: false,
    };
    pub const INSIDE: Self = Self {
        left: false,
        right: false,
        top: false,
        bottom: false,
        inside_horizontal: true,
        inside_vertical: true,
        ..Self::OUTSIDE
    };
    pub const ALL: Self = Self { inside_horizontal: true, inside_vertical: true, ..Self::OUTSIDE };
}

impl TableCell {
    /// An empty cell that looks like this one.
    fn emptied(&self) -> Self {
        let mut cell = Self {
            row_span: 1,
            column_span: 1,
            is_merged_left: false,
            is_merged_up: false,
            id: None,
            extensions: None,
            ..self.clone()
        };
        let text = cell.text_mut();
        text.delete(text.all());
        cell
    }
}

/// The part of `index` of `count` that a length is divided into.
fn share(length: usize, count: usize, index: usize) -> usize {
    index * length / count
}

impl Table {
    /// The range a cell is shown over, together with the cells that are merged with it.
    pub fn region(&self, row: usize, column: usize) -> CellRange {
        let (row, column) = self.anchor(row, column);
        let Some(cell) = self.cell(row, column) else { return CellRange::cell(row, column) };
        CellRange {
            row,
            column,
            rows: (cell.row_span as usize).clamp(1, self.rows.len() - row),
            columns: (cell.column_span as usize).clamp(1, self.columns.len() - column),
        }
    }

    /// The cell that is shown at a place: the place itself unless it is merged with another one.
    pub fn anchor(&self, row: usize, column: usize) -> (usize, usize) {
        let (mut up, mut left) = (row, column);
        while left > 0 && self.cell(row, left).is_some_and(|cell| cell.is_merged_left) {
            left -= 1;
        }
        while up > 0 && self.cell(up, left).is_some_and(|cell| cell.is_merged_up) {
            up -= 1;
        }
        // The spans decide where the flags of a file do not agree with them.
        let reaches = self
            .cell(up, left)
            .is_some_and(|cell| up + cell.row_span as usize > row && left + cell.column_span as usize > column);
        if reaches {
            (up, left)
        } else {
            (row, column)
        }
    }

    /// A range with all of the merged cells it touches.
    pub fn expand(&self, mut range: CellRange) -> CellRange {
        loop {
            let mut larger = range;
            for row in range.row_range() {
                for column in range.column_range() {
                    larger = larger.union(self.region(row, column));
                }
            }
            if larger == range {
                return range;
            }
            range = larger;
        }
    }

    /// The ranges that are merged.
    fn merged(&self) -> Vec<CellRange> {
        let places = (0..self.rows.len()).flat_map(|row| (0..self.columns.len()).map(move |column| (row, column)));
        places
            .filter(|(row, column)| self.cell(*row, *column).is_some_and(|cell| !cell.is_merged()))
            .map(|(row, column)| self.region(row, column))
            .filter(|range| !range.is_single())
            .collect()
    }

    /// Sets which cells are merged, and no others.
    fn set_merged(&mut self, ranges: &[CellRange]) {
        for (row, line) in self.rows.iter_mut().enumerate() {
            for column in 0..self.columns.len() {
                let range = ranges.iter().find(|range| range.contains(row, column) && !range.is_single());
                let (mut spans, mut flags) = ((1, 1), (false, false));
                if let Some(range) = range {
                    flags = (column > range.column, row > range.row);
                    // The cells at the top and at the left have the span too.
                    spans.0 = if flags.1 { 1 } else { range.rows as u32 };
                    spans.1 = if flags.0 { 1 } else { range.columns as u32 };
                }
                let cell = &line.cells[column];
                let now = ((cell.row_span, cell.column_span), (cell.is_merged_left, cell.is_merged_up));
                if now != (spans, flags) {
                    let cell = Arc::make_mut(&mut Arc::make_mut(line).cells[column]);
                    (cell.row_span, cell.column_span) = spans;
                    (cell.is_merged_left, cell.is_merged_up) = flags;
                }
            }
        }
    }

    pub fn cell_mut(&mut self, row: usize, column: usize) -> Option<&mut TableCell> {
        let row = self.rows.get_mut(row)?;
        Arc::make_mut(row).cells.get_mut(column).map(Arc::make_mut)
    }

    /// Changes every cell of a range. Cells that are not shown are changed as well, so that the
    /// lines around a merged cell stay the same when it is split.
    pub fn change_cells(&mut self, range: CellRange, mut change: impl FnMut(usize, usize, &mut TableCell)) {
        for row in range.row_range() {
            for column in range.column_range() {
                if let Some(cell) = self.cell_mut(row, column) {
                    change(row, column, cell);
                }
            }
        }
    }

    /// Inserts rows in front of the one at `at`, which look like the one at `like`.
    pub fn insert_rows(&mut self, at: usize, count: usize, like: usize) {
        let at = at.min(self.rows.len());
        let mut merged = self.merged();
        let Some(model) = self.rows.get(like) else { return };
        let cells = (0..self.columns.len()).map(|column| {
            let (row, column) = self.anchor(like, column);
            Arc::new(self.rows[row].cells[column].emptied())
        });
        let row = Arc::new(TableRow { height: model.height, cells: cells.collect(), extensions: None });
        for range in &mut merged {
            if range.row >= at {
                range.row += count;
            } else if range.row + range.rows > at {
                range.rows += count;
            }
        }
        self.rows.splice(at..at, std::iter::repeat_n(row, count));
        self.set_merged(&merged);
    }

    /// Inserts columns in front of the one at `at`, which look like the one at `like`.
    pub fn insert_columns(&mut self, at: usize, count: usize, like: usize) {
        let at = at.min(self.columns.len());
        let mut merged = self.merged();
        let Some(width) = self.columns.get(like).map(|column| column.width) else { return };
        let models: Vec<Arc<TableCell>> = (0..self.rows.len())
            .map(|row| {
                let (row, column) = self.anchor(row, like);
                Arc::new(self.rows[row].cells[column].emptied())
            })
            .collect();
        for range in &mut merged {
            if range.column >= at {
                range.column += count;
            } else if range.column + range.columns > at {
                range.columns += count;
            }
        }
        self.columns.splice(at..at, std::iter::repeat_n(TableColumn { width, extensions: None }, count));
        for (row, model) in self.rows.iter_mut().zip(models) {
            Arc::make_mut(row).cells.splice(at..at, std::iter::repeat_n(model, count));
        }
        self.set_merged(&merged);
    }

    /// Removes rows. Returns whether any are left.
    pub fn delete_rows(&mut self, rows: Range<usize>) -> bool {
        let rows = rows.start.min(self.rows.len())..rows.end.min(self.rows.len());
        if rows.is_empty() {
            return !self.rows.is_empty();
        }
        let mut merged = self.merged();
        // The text of a merged cell that loses its first row is kept.
        for range in &merged {
            if rows.contains(&range.row) && range.row + range.rows > rows.end {
                let cell = Arc::clone(&self.rows[range.row].cells[range.column]);
                Arc::make_mut(&mut self.rows[rows.end]).cells[range.column] = cell;
            }
        }
        for range in &mut merged {
            (range.row, range.rows) = cut(range.row_range(), &rows);
        }
        self.rows.drain(rows);
        merged.retain(|range| range.rows > 0);
        self.set_merged(&merged);
        !self.rows.is_empty()
    }

    /// Removes columns. Returns whether any are left.
    pub fn delete_columns(&mut self, columns: Range<usize>) -> bool {
        let columns = columns.start.min(self.columns.len())..columns.end.min(self.columns.len());
        if columns.is_empty() {
            return !self.columns.is_empty();
        }
        let mut merged = self.merged();
        for range in &merged {
            if columns.contains(&range.column) && range.column + range.columns > columns.end {
                let row = Arc::make_mut(&mut self.rows[range.row]);
                row.cells[columns.end] = Arc::clone(&row.cells[range.column]);
            }
        }
        for range in &mut merged {
            (range.column, range.columns) = cut(range.column_range(), &columns);
        }
        self.columns.drain(columns.clone());
        for row in &mut self.rows {
            Arc::make_mut(row).cells.drain(columns.clone());
        }
        merged.retain(|range| range.columns > 0);
        self.set_merged(&merged);
        !self.columns.is_empty()
    }

    /// Makes one cell out of a range. Their texts follow each other in it.
    pub fn merge(&mut self, range: CellRange) {
        let range = self.expand(range);
        if range.is_single() {
            return;
        }
        let mut paragraphs = Vec::new();
        for row in range.row_range() {
            for column in range.column_range() {
                let Some(cell) = self.cell(row, column).filter(|cell| !cell.is_merged()) else { continue };
                if let Some(text) = cell.text.as_ref().filter(|text| !text.is_empty()) {
                    paragraphs.extend(text.paragraphs.iter().cloned());
                }
            }
        }
        self.change_cells(range, |row, column, cell| {
            if (row, column) != (range.row, range.column) && cell.text.as_ref().is_some_and(|text| !text.is_empty()) {
                let text = cell.text_mut();
                text.delete(text.all());
            }
        });
        if let (Some(cell), false) = (self.cell_mut(range.row, range.column), paragraphs.is_empty()) {
            cell.text_mut().paragraphs = paragraphs;
        }
        let mut merged = self.merged();
        merged.retain(|other| !other.intersects(range));
        merged.push(range);
        self.set_merged(&merged);
    }

    /// Divides a cell into rows and columns. The grid gets new lines where there are not enough of
    /// them, and the cells beside it are merged over those.
    pub fn split(&mut self, row: usize, column: usize, rows: usize, columns: usize) {
        let (rows, columns) = (rows.max(1), columns.max(1));
        let mut range = self.region(row, column);
        let more = columns.saturating_sub(range.columns);
        if more > 0 {
            let last = range.column + range.columns - 1;
            // Every row gets the new columns as a part of the cell that was there.
            let mut merged = self.merged();
            merged.retain(|other| !other.contains(range.row, range.column));
            let beside = (0..self.rows.len()).filter(|row| !range.row_range().contains(row));
            let beside: Vec<CellRange> =
                beside.map(|row| self.region(row, last)).filter(CellRange::is_single).collect();
            merged.extend(beside);
            self.set_merged(&[]);
            let width = self.columns[last].width;
            self.insert_columns(last + 1, more, last);
            let parts = more as i64 + 1;
            for (index, column) in self.columns[last..=last + more].iter_mut().enumerate() {
                column.width = width * (index as i64 + 1) / parts - width * index as i64 / parts;
            }
            for other in &mut merged {
                if other.column > last {
                    other.column += more;
                } else if other.column + other.columns > last {
                    other.columns += more;
                }
            }
            range.columns += more;
            merged.push(range);
            self.set_merged(&merged);
        }
        let more = rows.saturating_sub(range.rows);
        if more > 0 {
            let last = range.row + range.rows - 1;
            let mut merged = self.merged();
            merged.retain(|other| !other.contains(range.row, range.column));
            let beside = (0..self.columns.len()).filter(|column| !range.column_range().contains(column));
            let beside: Vec<CellRange> =
                beside.map(|column| self.region(last, column)).filter(CellRange::is_single).collect();
            merged.extend(beside);
            self.set_merged(&[]);
            let height = self.rows[last].height;
            self.insert_rows(last + 1, more, last);
            let parts = more as i64 + 1;
            for (index, row) in self.rows[last..=last + more].iter_mut().enumerate() {
                Arc::make_mut(row).height = height * (index as i64 + 1) / parts - height * index as i64 / parts;
            }
            for other in &mut merged {
                if other.row > last {
                    other.row += more;
                } else if other.row + other.rows > last {
                    other.rows += more;
                }
            }
            range.rows += more;
            merged.push(range);
            self.set_merged(&merged);
        }
        let mut merged = self.merged();
        merged.retain(|other| !other.contains(range.row, range.column));
        for row in 0..rows {
            let (top, bottom) = (share(range.rows, rows, row), share(range.rows, rows, row + 1));
            for column in 0..columns {
                let (left, right) = (share(range.columns, columns, column), share(range.columns, columns, column + 1));
                merged.push(CellRange {
                    row: range.row + top,
                    column: range.column + left,
                    rows: bottom - top,
                    columns: right - left,
                });
            }
        }
        self.set_merged(&merged);
    }

    /// Sets lines of a range; `None` gives them back to the style. The cells beside the range get
    /// the same line, as it is one line for both.
    pub fn set_borders(&mut self, range: CellRange, sides: BorderSides, line: Option<&Line>) {
        let range = self.expand(range);
        let (bottom, right) = (range.row + range.rows, range.column + range.columns);
        let set = |slot: &mut Option<Line>, is_set: bool| {
            if is_set {
                *slot = line.cloned();
            }
        };
        self.change_cells(range, |row, column, cell| {
            let borders: &mut CellBorders = &mut cell.properties_mut().borders;
            set(&mut borders.left, if column == range.column { sides.left } else { sides.inside_vertical });
            set(&mut borders.right, if column + 1 == right { sides.right } else { sides.inside_vertical });
            set(&mut borders.top, if row == range.row { sides.top } else { sides.inside_horizontal });
            set(&mut borders.bottom, if row + 1 == bottom { sides.bottom } else { sides.inside_horizontal });
            set(&mut borders.falling, sides.falling);
            set(&mut borders.rising, sides.rising);
        });
        for row in range.row_range() {
            if let Some(cell) = range.column.checked_sub(1).and_then(|column| self.cell_mut(row, column)) {
                set(&mut cell.properties_mut().borders.right, sides.left);
            }
            if let Some(cell) = self.cell_mut(row, right) {
                set(&mut cell.properties_mut().borders.left, sides.right);
            }
        }
        for column in range.column_range() {
            if let Some(cell) = range.row.checked_sub(1).and_then(|row| self.cell_mut(row, column)) {
                set(&mut cell.properties_mut().borders.bottom, sides.top);
            }
            if let Some(cell) = self.cell_mut(bottom, column) {
                set(&mut cell.properties_mut().borders.top, sides.bottom);
            }
        }
    }

    pub fn set_column_width(&mut self, column: usize, width: i64) {
        if let Some(column) = self.columns.get_mut(column) {
            column.width = width.max(0);
        }
    }

    pub fn set_row_height(&mut self, row: usize, height: i64) {
        if let Some(row) = self.rows.get_mut(row) {
            Arc::make_mut(row).height = height.max(0);
        }
    }

    /// Gives columns the same width.
    pub fn distribute_columns(&mut self, columns: Range<usize>) {
        let Some(columns) = self.columns.get_mut(columns).filter(|columns| !columns.is_empty()) else { return };
        let width = columns.iter().map(|column| column.width).sum::<i64>() / columns.len() as i64;
        columns.iter_mut().for_each(|column| column.width = width);
    }

    /// Gives rows the same height. `heights` are those of the layout in EMU, which can be larger
    /// than the ones of the table.
    pub fn distribute_rows(&mut self, rows: Range<usize>, heights: &[i64]) {
        let Some(heights) = heights.get(rows.clone()).filter(|heights| !heights.is_empty()) else { return };
        let height = heights.iter().sum::<i64>() / heights.len() as i64;
        for row in rows {
            self.set_row_height(row, height);
        }
    }

    /// Makes the table larger or smaller as a whole.
    pub fn resize(&mut self, width: i64, height: i64) {
        let scale = |value: i64, from: i64, to: i64| {
            if from > 0 {
                (i128::from(value) * i128::from(to.max(0)) / i128::from(from)) as i64
            } else {
                value
            }
        };
        let (old_width, old_height) = (self.width(), self.height());
        for column in &mut self.columns {
            column.width = scale(column.width, old_width, width);
        }
        for row in 0..self.rows.len() {
            self.set_row_height(row, scale(self.rows[row].height, old_height, height));
        }
    }

    /// A part of the table as a table of its own.
    pub fn slice(&self, range: CellRange) -> Table {
        let range = self.expand(range);
        let merged = self.merged().into_iter().filter(|other| other.intersects(range)).map(|other| CellRange {
            row: other.row - range.row,
            column: other.column - range.column,
            ..other
        });
        let merged: Vec<CellRange> = merged.collect();
        let rows = self.rows[range.row_range()].iter().map(|row| {
            Arc::new(TableRow { height: row.height, cells: row.cells[range.column_range()].to_vec(), extensions: None })
        });
        let columns = self.columns[range.column_range()].iter();
        let mut table = Table {
            properties: self.properties.clone(),
            columns: columns.map(|column| TableColumn { width: column.width, extensions: None }).collect(),
            rows: rows.collect(),
        };
        table.set_merged(&merged);
        table
    }

    /// Puts the cells of another table over the ones from a cell on. The table gets the rows and
    /// columns it lacks for them.
    pub fn paste(&mut self, row: usize, column: usize, cells: &Table) -> CellRange {
        let range = CellRange { row, column, rows: cells.rows.len(), columns: cells.columns.len() };
        let (rows, columns) = (self.rows.len(), self.columns.len());
        if range.rows == 0 || range.columns == 0 || rows == 0 || columns == 0 {
            return CellRange { rows: 1, columns: 1, ..range };
        }
        self.insert_rows(rows, (row + range.rows).saturating_sub(rows), rows - 1);
        self.insert_columns(columns, (column + range.columns).saturating_sub(columns), columns - 1);
        let mut merged = self.merged();
        merged.retain(|other| !other.intersects(range));
        merged.extend(cells.merged().into_iter().map(|other| CellRange {
            row: other.row + row,
            column: other.column + column,
            ..other
        }));
        for (index, line) in cells.rows.iter().enumerate() {
            Arc::make_mut(&mut self.rows[row + index]).cells[range.column_range()].clone_from_slice(&line.cells);
        }
        self.set_merged(&merged);
        range
    }
}

/// What is left of a range when another one is taken out: its start and its length.
fn cut(range: Range<usize>, out: &Range<usize>) -> (usize, usize) {
    let before = |index: usize| index.min(out.start) + index.saturating_sub(out.end);
    let (start, end) = (before(range.start), before(range.end));
    (start, end - start)
}
