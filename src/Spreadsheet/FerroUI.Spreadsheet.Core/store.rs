//! The cells of a worksheet, kept by column.
//!
//! A column is a list of blocks of [`BLOCK_ROWS`] rows, and a block exists only where a cell was
//! written. In a block the kind of a value is one byte and its content eight, so a million numbers
//! take about nine megabytes, and a sum over a column reads memory in order. Styles and formulas
//! have arrays of their own that a block gets with the first cell that needs one.

use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::value::{CellValue, ErrorKind};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// The rows of a block.
pub const BLOCK_ROWS: usize = 256;

/// The number of a cell format in the style table of the workbook; 0 is the default format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StyleId(pub u32);

/// The number of a formula in the formula table of the worksheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FormulaId(pub u32);

/// The texts of the cells, each kept once.
#[derive(Debug, Default)]
struct TextPool {
    texts: Vec<Arc<str>>,
    numbers: FxHashMap<Arc<str>, u32>,
}

impl TextPool {
    fn number_of(&mut self, text: &Arc<str>) -> u32 {
        if let Some(&number) = self.numbers.get(text) {
            return number;
        }
        let number = u32::try_from(self.texts.len()).expect("fewer texts than cells of a worksheet");
        self.texts.push(text.clone());
        self.numbers.insert(text.clone(), number);
        number
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    Empty,
    Number,
    Text,
    Boolean,
    Error,
}

/// What a formula array holds for a cell without one.
const NO_FORMULA: u32 = u32::MAX;

#[derive(Debug)]
struct Block {
    kinds: [Kind; BLOCK_ROWS],
    contents: [u64; BLOCK_ROWS],
    styles: Option<Box<[u32; BLOCK_ROWS]>>,
    formulas: Option<Box<[u32; BLOCK_ROWS]>>,
}

impl Block {
    fn new() -> Box<Self> {
        Box::new(Self { kinds: [Kind::Empty; BLOCK_ROWS], contents: [0; BLOCK_ROWS], styles: None, formulas: None })
    }

    fn style(&self, row: usize) -> u32 {
        self.styles.as_ref().map_or(0, |styles| styles[row])
    }

    fn formula(&self, row: usize) -> Option<FormulaId> {
        let number = self.formulas.as_ref()?[row];
        (number != NO_FORMULA).then_some(FormulaId(number))
    }

    /// Whether the cell has a value or a formula; a format alone does not count.
    fn has_content(&self, row: usize) -> bool {
        self.kinds[row] != Kind::Empty || self.formula(row).is_some()
    }

    fn is_unused(&self) -> bool {
        (0..BLOCK_ROWS).all(|row| !self.has_content(row) && self.style(row) == 0)
    }
}

/// The cells of a worksheet.
#[derive(Debug, Default)]
pub struct CellStore {
    columns: Vec<Vec<Option<Box<Block>>>>,
    texts: TextPool,
}

const fn split(row: u32) -> (usize, usize) {
    (row as usize / BLOCK_ROWS, row as usize % BLOCK_ROWS)
}

impl CellStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn block(&self, cell: CellRef) -> Option<(&Block, usize)> {
        let (block, row) = split(cell.row);
        Some((self.columns.get(cell.column as usize)?.get(block)?.as_deref()?, row))
    }

    /// The block of the cell, made where there is none.
    fn block_mut(&mut self, cell: CellRef) -> (&mut Block, usize) {
        assert!(cell.row < MAX_ROWS && cell.column < MAX_COLUMNS, "the cell is outside of the worksheet");
        let (block, row) = split(cell.row);
        let column = cell.column as usize;
        if self.columns.len() <= column {
            self.columns.resize_with(column + 1, Vec::new);
        }
        let blocks = &mut self.columns[column];
        if blocks.len() <= block {
            blocks.resize_with(block + 1, || None);
        }
        (blocks[block].get_or_insert_with(Block::new), row)
    }

    fn read(&self, block: &Block, row: usize) -> CellValue {
        let content = block.contents[row];
        match block.kinds[row] {
            Kind::Empty => CellValue::Empty,
            Kind::Number => CellValue::Number(f64::from_bits(content)),
            Kind::Text => CellValue::Text(self.texts.texts[content as usize].clone()),
            Kind::Boolean => CellValue::Boolean(content != 0),
            Kind::Error => CellValue::Error(ErrorKind::ALL[content as usize]),
        }
    }

    pub fn value(&self, cell: CellRef) -> CellValue {
        self.block(cell).map_or(CellValue::Empty, |(block, row)| self.read(block, row))
    }

    /// Sets the value; the format and the formula of the cell stay as they are.
    pub fn set_value(&mut self, cell: CellRef, value: &CellValue) {
        let (kind, content) = match value {
            CellValue::Empty => (Kind::Empty, 0),
            CellValue::Number(number) => (Kind::Number, number.to_bits()),
            CellValue::Text(text) => (Kind::Text, u64::from(self.texts.number_of(text))),
            CellValue::Boolean(value) => (Kind::Boolean, u64::from(*value)),
            CellValue::Error(error) => (Kind::Error, *error as u64),
        };
        if kind == Kind::Empty && self.block(cell).is_none() {
            return;
        }
        let (block, row) = self.block_mut(cell);
        block.kinds[row] = kind;
        block.contents[row] = content;
    }

    pub fn style(&self, cell: CellRef) -> StyleId {
        StyleId(self.block(cell).map_or(0, |(block, row)| block.style(row)))
    }

    pub fn set_style(&mut self, cell: CellRef, style: StyleId) {
        if style == StyleId::default() && self.block(cell).is_none_or(|(block, _)| block.styles.is_none()) {
            return;
        }
        let (block, row) = self.block_mut(cell);
        block.styles.get_or_insert_with(|| Box::new([0; BLOCK_ROWS]))[row] = style.0;
    }

    pub fn formula(&self, cell: CellRef) -> Option<FormulaId> {
        self.block(cell).and_then(|(block, row)| block.formula(row))
    }

    pub fn set_formula(&mut self, cell: CellRef, formula: Option<FormulaId>) {
        if formula.is_none() && self.block(cell).is_none_or(|(block, _)| block.formulas.is_none()) {
            return;
        }
        let (block, row) = self.block_mut(cell);
        block.formulas.get_or_insert_with(|| Box::new([NO_FORMULA; BLOCK_ROWS]))[row] =
            formula.map_or(NO_FORMULA, |formula| formula.0);
    }

    /// Removes the values, formulas and formats of a range, and the memory of blocks it empties.
    pub fn clear(&mut self, range: RangeRef) {
        let first = range.start.column as usize;
        let last = (range.end.column as usize + 1).min(self.columns.len());
        for blocks in self.columns.get_mut(first..last).unwrap_or_default() {
            for (index, slot) in blocks.iter_mut().enumerate() {
                let Some(rows) = rows_in_block(index, range.start.row, range.end.row) else { continue };
                let Some(block) = slot else { continue };
                for row in rows {
                    block.kinds[row] = Kind::Empty;
                    block.contents[row] = 0;
                    if let Some(styles) = &mut block.styles {
                        styles[row] = 0;
                    }
                    if let Some(formulas) = &mut block.formulas {
                        formulas[row] = NO_FORMULA;
                    }
                }
                if block.is_unused() {
                    *slot = None;
                }
            }
        }
    }

    /// Calls `visit` for the cells of a range that have a value or a formula, column by column.
    /// Parts of the worksheet that hold nothing cost nothing.
    pub fn for_each(&self, range: RangeRef, mut visit: impl FnMut(CellRef, CellValue)) {
        self.for_each_block(range, |column, first_row, block, rows| {
            for row in rows {
                if block.has_content(row) {
                    visit(CellRef::new(first_row + row as u32, column), self.read(block, row));
                }
            }
        });
    }

    /// Calls `visit` for the numbers of a range alone, which is what a sum over a range reads.
    pub fn for_each_number(&self, range: RangeRef, mut visit: impl FnMut(f64)) {
        self.for_each_block(range, |_, _, block, rows| {
            for row in rows {
                if block.kinds[row] == Kind::Number {
                    visit(f64::from_bits(block.contents[row]));
                }
            }
        });
    }

    fn for_each_block(&self, range: RangeRef, mut visit: impl FnMut(u32, u32, &Block, std::ops::Range<usize>)) {
        let first = range.start.column as usize;
        let last = (range.end.column as usize + 1).min(self.columns.len());
        for (at, blocks) in self.columns.get(first..last).unwrap_or_default().iter().enumerate() {
            let begin = split(range.start.row).0;
            let end = (split(range.end.row).0 + 1).min(blocks.len());
            for (index, slot) in blocks.get(begin..end).unwrap_or_default().iter().enumerate() {
                let index = begin + index;
                if let (Some(block), Some(rows)) = (slot, rows_in_block(index, range.start.row, range.end.row)) {
                    visit((first + at) as u32, (index * BLOCK_ROWS) as u32, block, rows);
                }
            }
        }
    }

    /// The smallest range that holds every cell with a value or a formula.
    pub fn used_range(&self) -> Option<RangeRef> {
        let mut used: Option<RangeRef> = None;
        let sheet = RangeRef::rows(0, MAX_ROWS - 1);
        self.for_each_block(sheet, |column, first_row, block, mut rows| {
            let Some(first) = rows.clone().find(|&row| block.has_content(row)) else { return };
            let last = rows.rfind(|&row| block.has_content(row)).unwrap_or(first);
            let cells =
                RangeRef::new(CellRef::new(first_row + first as u32, column), CellRef::new(first_row + last as u32, column));
            used = Some(used.map_or(cells, |used| used.union(&cells)));
        });
        used
    }
}

/// The rows of the block at `index` that are between two rows of the worksheet, counted in the block.
fn rows_in_block(index: usize, first_row: u32, last_row: u32) -> Option<std::ops::Range<usize>> {
    let begin = index * BLOCK_ROWS;
    let first = (first_row as usize).max(begin);
    let end = (last_row as usize + 1).min(begin + BLOCK_ROWS);
    (first < end).then(|| first - begin..end - begin)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(text: &str) -> CellRef {
        text.parse().unwrap()
    }

    fn range(text: &str) -> RangeRef {
        text.parse().unwrap()
    }

    #[test]
    fn every_kind_of_value_is_read_back() {
        let mut store = CellStore::new();
        let values = [
            CellValue::Number(-0.1),
            CellValue::from("text"),
            CellValue::Boolean(true),
            CellValue::Boolean(false),
            CellValue::Error(ErrorKind::Calculation),
        ];
        for (row, value) in values.iter().enumerate() {
            store.set_value(CellRef::new(row as u32 * 300, 2), value);
        }
        for (row, value) in values.iter().enumerate() {
            assert_eq!(&store.value(CellRef::new(row as u32 * 300, 2)), value);
        }
        assert_eq!(store.value(cell("XFD1048576")), CellValue::Empty);
        store.set_value(cell("C1"), &CellValue::Empty);
        assert_eq!(store.value(cell("C1")), CellValue::Empty);
    }

    #[test]
    fn the_same_text_is_kept_once() {
        let mut store = CellStore::new();
        for row in 0..1000 {
            store.set_value(CellRef::new(row, 0), &CellValue::text(format!("text {}", row % 3)));
        }
        assert_eq!(store.texts.texts.len(), 3);
        assert_eq!(store.value(cell("A5")), CellValue::from("text 1"));
    }

    #[test]
    fn value_style_and_formula_of_a_cell_are_independent() {
        let mut store = CellStore::new();
        store.set_style(cell("B2"), StyleId(7));
        store.set_formula(cell("B2"), Some(FormulaId(0)));
        store.set_value(cell("B2"), &CellValue::Number(4.0));
        store.set_value(cell("B2"), &CellValue::Empty);
        assert_eq!((store.style(cell("B2")), store.formula(cell("B2"))), (StyleId(7), Some(FormulaId(0))));
        assert_eq!((store.style(cell("B3")), store.formula(cell("B3"))), (StyleId(0), None));
        store.set_formula(cell("B2"), None);
        assert_eq!(store.formula(cell("B2")), None);
    }

    #[test]
    fn writing_nothing_takes_no_memory() {
        let mut store = CellStore::new();
        store.set_value(cell("XFD1048576"), &CellValue::Empty);
        store.set_style(cell("XFD1048576"), StyleId(0));
        store.set_formula(cell("XFD1048576"), None);
        assert!(store.columns.is_empty());
        assert_eq!(store.used_range(), None);
    }

    #[test]
    fn clearing_a_range_keeps_its_neighbours_and_frees_empty_blocks() {
        let mut store = CellStore::new();
        for row in 0..1000 {
            store.set_value(CellRef::new(row, 0), &CellValue::Number(1.0));
            store.set_style(CellRef::new(row, 1), StyleId(1));
        }
        store.clear(range("A11:B990"));
        let mut sum = 0.0;
        store.for_each_number(range("A:A"), |number| sum += number);
        assert_eq!(sum, 20.0);
        assert_eq!((store.style(cell("B10")), store.style(cell("B11"))), (StyleId(1), StyleId(0)));
        assert!(store.columns[0][1].is_none() && store.columns[1][2].is_none());
        store.clear(range("1:1048576"));
        assert!(store.columns.iter().flatten().all(Option::is_none));
    }

    #[test]
    fn a_range_is_visited_column_by_column_without_its_empty_cells() {
        let mut store = CellStore::new();
        for text in ["A1", "A300", "B2", "C3", "D4"] {
            store.set_value(cell(text), &CellValue::from(text));
        }
        store.set_style(cell("B3"), StyleId(1));
        store.set_formula(cell("B4"), Some(FormulaId(1)));
        let mut visited = Vec::new();
        store.for_each(range("A2:C400"), |cell, _| visited.push(cell.to_string()));
        assert_eq!(visited, ["A300", "B2", "B4", "C3"]);
        assert_eq!(store.used_range(), Some(range("A1:D300")));
    }
}
