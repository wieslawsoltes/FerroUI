//! The rows of lists.

use super::values::Raised;
use super::{Change, FormItem};
use ferroui_visualbasic_runtime::{Array, Fault, Outcome, Value};

/// How many columns a row has that is added alone.
const COLUMNS: usize = 10;
/// The column for the numbers of `ItemData`, which a list of Visual Basic 6 does not show.
const ITEM_DATA: usize = 1;
/// The most rows of a list.
const MOST_ROWS: usize = 1 << 24;

/// The rows of a list, and which of them are selected.
#[derive(Clone, Debug, Default)]
pub struct Rows {
    rows: Vec<Vec<Value>>,
    /// As long as the rows.
    selected: Vec<bool>,
    /// The row with the focus, or the one that is chosen.
    pub(super) current: Option<usize>,
    pub(super) top: usize,
    /// What is above the rows of a `RowSource`.
    pub(super) heads: Vec<String>,
    /// Whether the rows are those of a `RowSource`, which a program cannot change.
    pub(super) is_bound: bool,
    /// The row that was added last.
    pub(super) newest: Option<usize>,
}

impl Rows {
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The row that is chosen or, in a list with several, the one with the focus.
    pub fn current(&self) -> Option<usize> {
        self.current
    }

    /// The heading of a column.
    pub fn head(&self, column: usize) -> &str {
        self.heads.get(column).map_or("", String::as_str)
    }

    /// The first row that is shown.
    pub fn top(&self) -> usize {
        self.top
    }

    pub fn is_selected(&self, row: usize) -> bool {
        self.selected.get(row).copied().unwrap_or(false)
    }

    /// The text of a row in a column.
    pub fn text(&self, row: usize, column: usize) -> String {
        let value = self.rows.get(row).and_then(|own| own.get(column));
        value.and_then(|value| value.to_str().ok()).unwrap_or_default()
    }

    fn value(&self, row: usize, column: usize) -> Value {
        self.rows.get(row).and_then(|own| own.get(column)).cloned().unwrap_or(Value::Null)
    }

    /// How many columns the rows have at most.
    pub fn columns(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// Whether these are the rows of a source already.
    pub(super) fn are(&self, rows: &[Vec<Value>]) -> bool {
        self.is_bound && self.rows == rows
    }

    pub(super) fn set(&mut self, rows: Vec<Vec<Value>>) {
        self.selected = vec![false; rows.len()];
        self.rows = rows;
        self.current = None;
        self.newest = None;
        self.top = 0;
    }

    pub(super) fn selected_none(&mut self) {
        self.selected.fill(false);
        self.current = None;
    }

    fn insert(&mut self, at: usize, value: Value) {
        let mut row = vec![Value::Null; COLUMNS];
        row[0] = value;
        self.rows.insert(at, row);
        self.selected.insert(at, false);
        self.newest = Some(at);
        if let Some(current) = self.current.filter(|current| *current >= at) {
            self.current = Some(current + 1);
        }
    }

    fn remove(&mut self, at: usize) {
        self.rows.remove(at);
        self.selected.remove(at);
        self.newest = None;
        self.current = match self.current {
            Some(current) if current == at => None,
            Some(current) if current > at => Some(current - 1),
            other => other,
        };
        self.top = self.top.min(self.rows.len().saturating_sub(1));
    }
}

/// An index of a program; `None` if it is none of a list.
fn index(value: &Value, count: usize) -> Option<usize> {
    usize::try_from(value.to_i32().ok()?).ok().filter(|at| *at < count)
}

/// The rows of an array: a list has one column.
fn rows_of(array: &Array, is_transposed: bool) -> Vec<Vec<Value>> {
    let bounds = &array.bounds;
    let Some(first) = bounds.first() else { return Vec::new() };
    let range = |at: usize| bounds.get(at).map_or(0..=0, |own| own.lowest..=own.highest());
    if bounds.len() == 1 {
        let cell = |at: i32| array.get(&[at]).unwrap_or(Value::Null);
        return (first.lowest..=first.highest()).map(|at| vec![cell(at)]).collect();
    }
    let (rows, columns) = if is_transposed { (range(1), range(0)) } else { (range(0), range(1)) };
    let cell = |row: i32, column: i32| {
        let place = if is_transposed { [column, row] } else { [row, column] };
        array.get(&place).unwrap_or(Value::Null)
    };
    rows.map(|row| columns.clone().map(|column| cell(row, column)).collect()).collect()
}

impl FormItem {
    fn change_rows<T>(&self, change: impl FnOnce(&mut Rows) -> T) -> T {
        let result = change(&mut self.0.rows.borrow_mut());
        self.tell(Change::Rows);
        result
    }

    /// An error if the rows are those of a `RowSource`.
    fn check_free(&self) -> Outcome<()> {
        if self.rows().is_bound {
            return Err(Fault::error(70));
        }
        Ok(())
    }

    /// Changes the rows from outside. Nothing is selected then.
    pub fn set_rows(&self, rows: Vec<Vec<Value>>, is_bound: bool) {
        self.change_rows(|own| {
            own.set(rows);
            own.is_bound = is_bound;
        });
    }

    /// `AddItem`
    pub(crate) fn add_row(&self, value: Value, at: Option<i32>) -> Outcome<()> {
        self.check_free()?;
        let count = self.rows().len();
        let at = match at {
            None if self.is_classic() && self.own("Sorted").to_bool().unwrap_or_default() => self.place_in_order(&value),
            None => count,
            Some(at) => usize::try_from(at).ok().filter(|at| *at <= count).ok_or_else(Fault::argument)?,
        };
        if count >= MOST_ROWS {
            return Err(Fault::error(7));
        }
        self.change_rows(|own| own.insert(at, value));
        Ok(())
    }

    /// Where a text belongs in a sorted list.
    fn place_in_order(&self, value: &Value) -> usize {
        let text = value.to_str().unwrap_or_default().to_lowercase();
        let rows = self.rows();
        let mut range = 0..rows.len();
        while !range.is_empty() {
            let middle = range.start + range.len() / 2;
            if rows.text(middle, 0).to_lowercase() <= text {
                range.start = middle + 1;
            } else {
                range.end = middle;
            }
        }
        range.start
    }

    /// `ItemData`: a number that a program gives a row.
    pub(crate) fn item_data(&self, row: &Value) -> Outcome<i32> {
        let rows = self.rows();
        let row = index(row, rows.len()).ok_or_else(|| Fault::error(381))?;
        Ok(rows.value(row, ITEM_DATA).to_i32().unwrap_or_default())
    }

    pub(crate) fn set_item_data(&self, row: &Value, number: i32) -> Outcome<()> {
        let row = index(row, self.rows().len()).ok_or_else(|| Fault::error(381))?;
        self.change_rows(|own| {
            let cells = &mut own.rows[row];
            cells.resize(cells.len().max(ITEM_DATA + 1), Value::Null);
            cells[ITEM_DATA] = Value::Long(number);
        });
        Ok(())
    }

    /// `RemoveItem`
    pub(crate) fn remove_row(&self, at: &Value) -> Outcome<()> {
        self.check_free()?;
        let at = index(at, self.rows().len()).ok_or_else(Fault::argument)?;
        self.change_rows(|own| own.remove(at));
        Ok(())
    }

    /// `Clear`
    pub(crate) fn clear_rows(&self) -> Outcome<()> {
        self.check_free()?;
        self.change_rows(|own| own.set(Vec::new()));
        if self.role() == "ComboBox" {
            self.put("Value", Value::text(""));
        }
        Ok(())
    }

    /// `List` and `Column`, whose indexes are the other way around.
    pub(crate) fn list(&self, row: &Value, column: &Value, is_column: bool) -> Outcome {
        let rows = self.rows();
        let count = usize::try_from(self.whole("ColumnCount")).unwrap_or(1).max(1);
        if row.is_missing() {
            if rows.is_empty() {
                return Ok(Value::Null);
            }
            // The whole list, or the column of the chosen row.
            if is_column && !column.is_missing() {
                let column = index(column, rows.columns().max(count)).ok_or_else(Fault::argument)?;
                return Ok(rows.current.map_or(Value::Null, |row| rows.value(row, column)));
            }
            let columns = rows.columns().max(count);
            let table = if is_column {
                Array::table(columns, rows.len(), |column, row| rows.value(row, column))
            } else {
                Array::table(rows.len(), columns, |row, column| rows.value(row, column))
            };
            return Ok(Value::Array(from_zero(table).into()));
        }
        let invalid = || Fault::described(381, "Could not get the List property. Invalid property array index.");
        let row = index(row, rows.len()).ok_or_else(invalid)?;
        let column = if column.is_missing() { 0 } else { index(column, rows.columns().max(count)).ok_or_else(invalid)? };
        Ok(rows.value(row, column))
    }

    pub(crate) fn set_list(&self, row: &Value, column: &Value, is_column: bool, value: Value) -> Outcome<()> {
        self.check_free()?;
        if row.is_missing() && column.is_missing() {
            let rows = match &value {
                Value::Array(array) => rows_of(array, is_column),
                value => vec![vec![value.clone()]],
            };
            self.set_rows(rows, false);
            return Ok(());
        }
        let invalid = || Fault::described(381, "Could not set the List property. Invalid property array index.");
        let count = self.rows().len();
        let row = if row.is_missing() { self.rows().current } else { index(row, count) }.ok_or_else(invalid)?;
        let column =
            if column.is_missing() { Some(0) } else { index(column, self.rows().columns().max(1)) }.ok_or_else(invalid)?;
        self.change_rows(|own| {
            if let Some(cell) = own.rows.get_mut(row).and_then(|own| own.get_mut(column)) {
                *cell = value;
            }
        });
        Ok(())
    }

    /// `Selected`
    pub(crate) fn is_row_selected(&self, row: &Value) -> Outcome<bool> {
        let rows = self.rows();
        let row = index(row, rows.len()).ok_or_else(Fault::argument)?;
        Ok(if self.whole("MultiSelect") == 0 { rows.current == Some(row) } else { rows.is_selected(row) })
    }

    /// Selects a row or not as a program does.
    pub(crate) fn set_selected(&self, row: &Value, is_selected: bool) -> Outcome<Vec<Raised>> {
        let row = index(row, self.rows().len()).ok_or_else(Fault::argument)?;
        if self.whole("MultiSelect") == 0 {
            return Ok(if is_selected || self.rows().current == Some(row) {
                self.choose(is_selected.then_some(row))
            } else {
                Vec::new()
            });
        }
        let is_changed = self.select_row(row, is_selected);
        Ok(if is_changed { vec![Raised::new(self, "Change")] } else { Vec::new() })
    }

    /// Selects a row or not. Says whether that changed anything.
    pub(crate) fn select_row(&self, row: usize, is_selected: bool) -> bool {
        if self.whole("MultiSelect") == 0 {
            let current = self.rows().current;
            let wanted = if is_selected { Some(row) } else { current.filter(|own| *own != row) };
            return wanted != current && self.choose_row(wanted);
        }
        let was_selected = self.rows().is_selected(row);
        if was_selected == is_selected || row >= self.rows().len() {
            return false;
        }
        self.change_rows(|own| own.selected[row] = is_selected);
        true
    }

    /// Chooses a row: `ListIndex`. Says whether it is another one.
    pub(crate) fn choose_row(&self, row: Option<usize>) -> bool {
        if self.rows().current == row {
            return false;
        }
        let is_single = self.whole("MultiSelect") == 0;
        self.change_rows(|own| {
            own.current = row;
            if is_single {
                own.selected.fill(false);
                if let Some(own) = row.and_then(|row| own.selected.get_mut(row)) {
                    *own = true;
                }
            }
        });
        true
    }

    /// Scrolls the list so that this row is the first one.
    pub fn scroll_rows(&self, top: usize) {
        if self.rows().top != top {
            self.change_rows(|own| own.top = top.min(own.rows.len().saturating_sub(1)));
        }
    }

    /// The value that a row has for the program.
    pub(super) fn bound_value(&self, row: usize) -> Value {
        match self.whole("BoundColumn") {
            0 => Value::Long(row as i32),
            column => self.rows().value(row, usize::try_from(column - 1).unwrap_or(0)),
        }
    }

    /// The column whose text stands for a row: the one that `TextColumn` has, or the first that is
    /// not hidden.
    pub fn text_column(&self) -> Option<usize> {
        match self.whole("TextColumn") {
            0 => None,
            column if column > 0 => Some(column as usize - 1),
            _ => Some(self.column_widths().iter().position(|width| *width != Some(0.0)).unwrap_or(0)),
        }
    }

    /// The text that stands for a row.
    pub fn row_text(&self, row: usize) -> String {
        self.text_column().map_or_else(|| row.to_string(), |column| self.rows().text(row, column))
    }

    /// The widths of the columns, with `None` where the control chooses them.
    pub fn column_widths(&self) -> Vec<Option<f64>> {
        let count = usize::try_from(self.whole("ColumnCount")).unwrap_or_else(|_| self.rows().columns()).clamp(1, 255);
        let text = self.text("ColumnWidths");
        let mut widths: Vec<Option<f64>> = text.split([';', ',']).map(crate::office::parse_length).collect();
        widths.resize(count, None);
        widths
    }

    /// The row whose value is this one.
    pub(super) fn row_of_value(&self, value: &Value) -> Option<usize> {
        if self.whole("BoundColumn") == 0 {
            return index(value, self.rows().len());
        }
        let text = value.to_str().ok()?;
        (0..self.rows().len()).find(|row| self.bound_value(*row).to_str().is_ok_and(|own| own == text))
    }

    pub(super) fn row_of_text(&self, text: &str) -> Option<usize> {
        (0..self.rows().len()).find(|row| self.row_text(*row) == text)
    }

    /// The first row whose text begins with another one, for what the user types.
    pub fn row_with(&self, beginning: &str) -> Option<usize> {
        let beginning = beginning.to_lowercase();
        (0..self.rows().len()).find(|row| self.row_text(*row).to_lowercase().starts_with(&beginning))
    }
}

/// A table whose indexes begin with zero, as those of controls do.
fn from_zero(mut table: Array) -> Array {
    for bound in &mut table.bounds {
        bound.lowest = 0;
    }
    table
}
