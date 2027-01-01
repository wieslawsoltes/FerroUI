//! Cell and range addresses in the A1 notation.
//!
//! Rows and columns count from zero in the model and from one (or from `A`) in text.

use std::fmt;
use std::str::FromStr;

/// The number of rows of a worksheet.
pub const MAX_ROWS: u32 = 1_048_576;
/// The number of columns of a worksheet (the last one is `XFD`).
pub const MAX_COLUMNS: u32 = 16_384;

/// The text is not an address of a cell or a range of a worksheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AddressError;

impl fmt::Display for AddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a cell or range address")
    }
}

impl std::error::Error for AddressError {}

/// The letters of a column: `A` for 0, `XFD` for the last one.
pub fn column_name(column: u32) -> String {
    let mut letters = [0u8; 7];
    let mut at = letters.len();
    let mut rest = u64::from(column) + 1;
    while rest > 0 {
        rest -= 1;
        at -= 1;
        letters[at] = b'A' + (rest % 26) as u8;
        rest /= 26;
    }
    letters[at..].iter().map(|&letter| char::from(letter)).collect()
}

/// The column that letters name, in either case; `None` beyond the last column of a worksheet.
pub fn parse_column_name(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 3 {
        return None;
    }
    let mut column = 0;
    for byte in text.bytes() {
        if !byte.is_ascii_alphabetic() {
            return None;
        }
        column = column * 26 + u32::from(byte.to_ascii_uppercase() - b'A') + 1;
    }
    (column <= MAX_COLUMNS).then(|| column - 1)
}

/// The row that digits name; `None` for 0, a leading zero, or a row beyond the last one.
fn parse_row(text: &str) -> Option<u32> {
    if text.len() > 7 || text.starts_with('0') || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let row: u32 = text.parse().ok()?;
    (1..=MAX_ROWS).contains(&row).then(|| row - 1)
}

/// The place of a cell in a worksheet. Cells are ordered by row, then by column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellRef {
    pub row: u32,
    pub column: u32,
}

impl CellRef {
    /// The cell of a range that is nearest to this one.
    pub fn clamped_to(self, range: RangeRef) -> Self {
        Self {
            row: self.row.clamp(range.start.row, range.end.row),
            column: self.column.clamp(range.start.column, range.end.column),
        }
    }

    pub const fn new(row: u32, column: u32) -> Self {
        Self { row, column }
    }

    /// The cell moved by rows and columns, or `None` where that is outside of the worksheet.
    pub fn offset(self, rows: i64, columns: i64) -> Option<Self> {
        let row = u32::try_from(i64::from(self.row).checked_add(rows)?).ok()?;
        let column = u32::try_from(i64::from(self.column).checked_add(columns)?).ok()?;
        (row < MAX_ROWS && column < MAX_COLUMNS).then_some(Self { row, column })
    }
}

impl fmt::Display for CellRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", column_name(self.column), self.row + 1)
    }
}

impl FromStr for CellRef {
    type Err = AddressError;

    /// Reads `B7` or `$B$7`.
    fn from_str(text: &str) -> Result<Self, AddressError> {
        let text = text.strip_prefix('$').unwrap_or(text);
        let letters = text.bytes().take_while(u8::is_ascii_alphabetic).count();
        let (column, row) = text.split_at(letters);
        let row = row.strip_prefix('$').unwrap_or(row);
        Ok(Self { row: parse_row(row).ok_or(AddressError)?, column: parse_column_name(column).ok_or(AddressError)? })
    }
}

/// A rectangle of cells, both corners included. `start` is the top left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RangeRef {
    pub start: CellRef,
    pub end: CellRef,
}

impl RangeRef {
    /// Every cell of a worksheet.
    pub const ALL: Self = Self { start: CellRef::new(0, 0), end: CellRef::new(MAX_ROWS - 1, MAX_COLUMNS - 1) };

    /// The rectangle between two opposite corners, in any order.
    pub fn new(a: CellRef, b: CellRef) -> Self {
        Self {
            start: CellRef::new(a.row.min(b.row), a.column.min(b.column)),
            end: CellRef::new(a.row.max(b.row), a.column.max(b.column)),
        }
    }

    pub const fn cell(cell: CellRef) -> Self {
        Self { start: cell, end: cell }
    }

    /// Whole rows, both included.
    pub fn rows(first: u32, last: u32) -> Self {
        Self::new(CellRef::new(first, 0), CellRef::new(last, MAX_COLUMNS - 1))
    }

    /// Whole columns, both included.
    pub fn columns(first: u32, last: u32) -> Self {
        Self::new(CellRef::new(0, first), CellRef::new(MAX_ROWS - 1, last))
    }

    pub const fn row_count(&self) -> u32 {
        self.end.row - self.start.row + 1
    }

    pub const fn column_count(&self) -> u32 {
        self.end.column - self.start.column + 1
    }

    pub const fn cell_count(&self) -> u64 {
        self.row_count() as u64 * self.column_count() as u64
    }

    pub const fn is_single_cell(&self) -> bool {
        self.start.row == self.end.row && self.start.column == self.end.column
    }

    /// Whether the range holds every column of its rows.
    pub const fn is_whole_rows(&self) -> bool {
        self.start.column == 0 && self.end.column == MAX_COLUMNS - 1
    }

    /// Whether the range holds every row of its columns.
    pub const fn is_whole_columns(&self) -> bool {
        self.start.row == 0 && self.end.row == MAX_ROWS - 1
    }

    pub const fn contains(&self, cell: CellRef) -> bool {
        cell.row >= self.start.row
            && cell.row <= self.end.row
            && cell.column >= self.start.column
            && cell.column <= self.end.column
    }

    pub const fn contains_range(&self, other: &Self) -> bool {
        self.contains(other.start) && self.contains(other.end)
    }

    pub const fn intersects(&self, other: &Self) -> bool {
        self.start.row <= other.end.row
            && other.start.row <= self.end.row
            && self.start.column <= other.end.column
            && other.start.column <= self.end.column
    }

    /// The cells both ranges hold.
    pub fn intersection(&self, other: &Self) -> Option<Self> {
        let start = CellRef::new(self.start.row.max(other.start.row), self.start.column.max(other.start.column));
        let end = CellRef::new(self.end.row.min(other.end.row), self.end.column.min(other.end.column));
        (start.row <= end.row && start.column <= end.column).then_some(Self { start, end })
    }

    /// The smallest range that holds both.
    pub fn union(&self, other: &Self) -> Self {
        Self {
            start: CellRef::new(self.start.row.min(other.start.row), self.start.column.min(other.start.column)),
            end: CellRef::new(self.end.row.max(other.end.row), self.end.column.max(other.end.column)),
        }
    }

    /// The cells of the range, row by row.
    pub fn cells(self) -> impl Iterator<Item = CellRef> {
        (self.start.row..=self.end.row)
            .flat_map(move |row| (self.start.column..=self.end.column).map(move |column| CellRef::new(row, column)))
    }
}

impl fmt::Display for RangeRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The whole worksheet is written as rows, as Excel writes it.
        if self.is_whole_rows() {
            write!(f, "{}:{}", self.start.row + 1, self.end.row + 1)
        } else if self.is_whole_columns() {
            write!(f, "{}:{}", column_name(self.start.column), column_name(self.end.column))
        } else if self.is_single_cell() {
            self.start.fmt(f)
        } else {
            write!(f, "{}:{}", self.start, self.end)
        }
    }
}

impl FromStr for RangeRef {
    type Err = AddressError;

    /// Reads `B7`, `A1:C9`, `A:C` or `2:5`, each part with or without `$`.
    fn from_str(text: &str) -> Result<Self, AddressError> {
        let Some((first, last)) = text.split_once(':') else {
            return Ok(Self::cell(text.parse()?));
        };
        if let (Ok(first), Ok(last)) = (first.parse::<CellRef>(), last.parse::<CellRef>()) {
            return Ok(Self::new(first, last));
        }
        let (first, last) = (first.strip_prefix('$').unwrap_or(first), last.strip_prefix('$').unwrap_or(last));
        if let (Some(first), Some(last)) = (parse_column_name(first), parse_column_name(last)) {
            return Ok(Self::columns(first.min(last), first.max(last)));
        }
        match (parse_row(first), parse_row(last)) {
            (Some(first), Some(last)) => Ok(Self::rows(first.min(last), first.max(last))),
            _ => Err(AddressError),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_names_round_trip_over_the_whole_worksheet() {
        for column in 0..MAX_COLUMNS {
            assert_eq!(parse_column_name(&column_name(column)), Some(column));
        }
        assert_eq!(column_name(0), "A");
        assert_eq!(column_name(25), "Z");
        assert_eq!(column_name(26), "AA");
        assert_eq!(column_name(701), "ZZ");
        assert_eq!(column_name(702), "AAA");
        assert_eq!(column_name(MAX_COLUMNS - 1), "XFD");
        assert_eq!(parse_column_name("XFE"), None);
        assert_eq!(parse_column_name("xfd"), Some(MAX_COLUMNS - 1));
        assert_eq!(parse_column_name(""), None);
    }

    #[test]
    fn cells_are_read_with_and_without_dollar_signs() {
        assert_eq!("B7".parse(), Ok(CellRef::new(6, 1)));
        assert_eq!("$b$7".parse(), Ok(CellRef::new(6, 1)));
        assert_eq!("XFD1048576".parse(), Ok(CellRef::new(MAX_ROWS - 1, MAX_COLUMNS - 1)));
        for text in ["", "7", "B", "B0", "B07", "B1048577", "XFE1", "B-1", "B7x", "$$B7", "É1"] {
            assert_eq!(text.parse::<CellRef>(), Err(AddressError), "{text}");
        }
    }

    #[test]
    fn ranges_are_normalized_and_written_as_excel_writes_them() {
        for (text, written) in [
            ("A1:C9", "A1:C9"),
            ("C9:A1", "A1:C9"),
            ("C1:A9", "A1:C9"),
            ("$B$2", "B2"),
            ("B2:B2", "B2"),
            ("C:A", "A:C"),
            ("$2:$5", "2:5"),
            ("1:1048576", "1:1048576"),
        ] {
            assert_eq!(text.parse::<RangeRef>().unwrap().to_string(), written, "{text}");
        }
        for text in ["A1:", ":A1", "A:1", "A1:B", "A1:B2:C3"] {
            assert!(text.parse::<RangeRef>().is_err(), "{text}");
        }
    }

    #[test]
    fn ranges_intersect_and_unite() {
        let range = |text: &str| text.parse::<RangeRef>().unwrap();
        assert_eq!(range("A1:C3").intersection(&range("B2:D4")), Some(range("B2:C3")));
        assert_eq!(range("A1:B2").intersection(&range("C3")), None);
        assert_eq!(range("B:B").intersection(&range("3:3")), Some(range("B3")));
        assert_eq!(range("A1").union(&range("C3")), range("A1:C3"));
        assert!(range("A:C").contains_range(&range("B2:C9")));
        assert_eq!(range("A1:B2").cells().map(|cell| cell.to_string()).collect::<Vec<_>>(), ["A1", "B1", "A2", "B2"]);
        assert_eq!(range("A:XFD").cell_count(), u64::from(MAX_ROWS) * u64::from(MAX_COLUMNS));
    }

    #[test]
    fn an_offset_stays_inside_the_worksheet() {
        let cell = CellRef::new(1, 1);
        assert_eq!(cell.offset(-1, 2), Some(CellRef::new(0, 3)));
        assert_eq!(cell.offset(-2, 0), None);
        assert_eq!(cell.offset(i64::from(MAX_ROWS), 0), None);
        assert_eq!(cell.offset(i64::MAX, 0), None);
    }
}
