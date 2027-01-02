//! The cells of a worksheet, kept by column.
//!
//! A column is a list of blocks of [`BLOCK_ROWS`] rows, and a block exists only where a cell was
//! written. In a block the kind of a value is one byte and its content eight, so a million numbers
//! take about nine megabytes, and a sum over a column reads memory in order. Texts, styles and
//! formulas have lists of their own that a block gets with the first cell that needs one.
//!
//! A clone shares its columns and blocks with the original until one of them writes to a block.
//! That is how an undo step keeps the worksheet from before an edit: it costs the blocks that the
//! edit changed.

use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::formula::Formula;
use crate::navigate::Direction;
use crate::value::{CellValue, ErrorKind};
use crate::worksheet::TextRun;
use std::sync::Arc;

/// The rows of a block.
pub const BLOCK_ROWS: usize = 256;

/// The number of a cell format in the style table of the workbook; 0 is the default format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StyleId(pub u32);

/// Everything a cell holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    /// The constant, or the last result of the formula.
    pub value: CellValue,
    pub formula: Option<Arc<Formula>>,
    pub style: StyleId,
    /// The formatted parts of a text.
    pub runs: Option<Arc<[TextRun]>>,
}

impl Cell {
    pub fn is_empty(&self) -> bool {
        self.value.is_empty() && self.formula.is_none() && self.style == StyleId::default()
    }
}

/// The value of a cell, borrowed from the worksheet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ValueView<'a> {
    #[default]
    Empty,
    Number(f64),
    Text(&'a Arc<str>),
    Boolean(bool),
    Error(ErrorKind),
}

impl ValueView<'_> {
    pub const fn is_empty(self) -> bool {
        matches!(self, Self::Empty)
    }

    pub fn to_value(self) -> CellValue {
        match self {
            Self::Empty => CellValue::Empty,
            Self::Number(number) => CellValue::Number(number),
            Self::Text(text) => CellValue::Text(text.clone()),
            Self::Boolean(value) => CellValue::Boolean(value),
            Self::Error(error) => CellValue::Error(error),
        }
    }
}

/// What a cell holds, borrowed from the worksheet.
#[derive(Clone, Copy, Debug, Default)]
pub struct CellView<'a> {
    pub value: ValueView<'a>,
    pub formula: Option<&'a Arc<Formula>>,
    pub style: StyleId,
    pub runs: Option<&'a Arc<[TextRun]>>,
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

#[derive(Clone, Debug)]
struct Text {
    text: Arc<str>,
    runs: Option<Arc<[TextRun]>>,
}

#[derive(Clone, Debug)]
struct Block {
    kinds: [Kind; BLOCK_ROWS],
    /// The bits of a number, the number of an error, or the place of a text in `texts`.
    contents: [u64; BLOCK_ROWS],
    texts: Vec<Text>,
    styles: Option<Box<[u32; BLOCK_ROWS]>>,
    formulas: Option<Box<[Option<Arc<Formula>>; BLOCK_ROWS]>>,
}

impl Default for Block {
    fn default() -> Self {
        Self { kinds: [Kind::Empty; BLOCK_ROWS], contents: [0; BLOCK_ROWS], texts: Vec::new(), styles: None, formulas: None }
    }
}

impl Block {
    fn style(&self, row: usize) -> StyleId {
        StyleId(self.styles.as_ref().map_or(0, |styles| styles[row]))
    }

    fn set_style(&mut self, row: usize, style: StyleId) {
        if style != StyleId::default() || self.styles.is_some() {
            self.styles.get_or_insert_with(|| Box::new([0; BLOCK_ROWS]))[row] = style.0;
        }
    }

    fn formula(&self, row: usize) -> Option<&Arc<Formula>> {
        self.formulas.as_ref()?[row].as_ref()
    }

    fn set_formula(&mut self, row: usize, formula: Option<Arc<Formula>>) {
        if formula.is_some() || self.formulas.is_some() {
            self.formulas.get_or_insert_with(|| Box::new([const { None }; BLOCK_ROWS]))[row] = formula;
        }
    }

    fn value(&self, row: usize) -> CellValue {
        let content = self.contents[row];
        match self.kinds[row] {
            Kind::Empty => CellValue::Empty,
            Kind::Number => CellValue::Number(f64::from_bits(content)),
            Kind::Text => CellValue::Text(self.texts[content as usize].text.clone()),
            Kind::Boolean => CellValue::Boolean(content != 0),
            Kind::Error => CellValue::Error(ErrorKind::ALL[content as usize]),
        }
    }

    fn set_value(&mut self, row: usize, value: &CellValue, runs: Option<Arc<[TextRun]>>) {
        let was_text = self.kinds[row] == Kind::Text;
        let (kind, content) = match value {
            CellValue::Text(text) => {
                let text = Text { text: text.clone(), runs };
                if was_text {
                    self.texts[self.contents[row] as usize] = text;
                    return;
                }
                self.texts.push(text);
                (Kind::Text, self.texts.len() as u64 - 1)
            }
            CellValue::Empty => (Kind::Empty, 0),
            CellValue::Number(number) => (Kind::Number, number.to_bits()),
            CellValue::Boolean(value) => (Kind::Boolean, u64::from(*value)),
            CellValue::Error(error) => (Kind::Error, *error as u64),
        };
        if was_text {
            self.remove_text(self.contents[row]);
        }
        self.kinds[row] = kind;
        self.contents[row] = content;
    }

    /// Removes a text; the last one takes its place.
    fn remove_text(&mut self, place: u64) {
        let last = self.texts.len() as u64 - 1;
        self.texts.swap_remove(place as usize);
        let moved = (0..BLOCK_ROWS).find(|&row| self.kinds[row] == Kind::Text && self.contents[row] == last);
        if let Some(row) = moved {
            self.contents[row] = place;
        }
    }

    fn cell(&self, row: usize) -> Cell {
        let runs = if self.kinds[row] == Kind::Text { self.texts[self.contents[row] as usize].runs.clone() } else { None };
        Cell { value: self.value(row), formula: self.formula(row).cloned(), style: self.style(row), runs }
    }

    fn set_cell(&mut self, row: usize, cell: Cell) {
        self.set_value(row, &cell.value, cell.runs);
        self.set_style(row, cell.style);
        self.set_formula(row, cell.formula);
    }

    fn view(&self, row: usize) -> CellView<'_> {
        let content = self.contents[row];
        let mut runs = None;
        let value = match self.kinds[row] {
            Kind::Empty => ValueView::Empty,
            Kind::Number => ValueView::Number(f64::from_bits(content)),
            Kind::Text => {
                let text = &self.texts[content as usize];
                runs = text.runs.as_ref();
                ValueView::Text(&text.text)
            }
            Kind::Boolean => ValueView::Boolean(content != 0),
            Kind::Error => ValueView::Error(ErrorKind::ALL[content as usize]),
        };
        CellView { value, runs, formula: self.formula(row), style: self.style(row) }
    }

    /// Whether the cell looks the same in another state of the block.
    fn is_same_cell(&self, other: &Self, row: usize) -> bool {
        let (a, b) = (self.view(row), other.view(row));
        let is_same_text = || match (a.value, b.value) {
            (ValueView::Text(a), ValueView::Text(b)) => Arc::ptr_eq(a, b) || a == b,
            (ValueView::Number(a), ValueView::Number(b)) => a.to_bits() == b.to_bits(),
            (a, b) => a == b,
        };
        a.style == b.style && a.formula.is_some() == b.formula.is_some() && a.runs == b.runs && is_same_text()
    }

    /// Whether the cell has a value or a formula; a format alone does not count.
    fn has_content(&self, row: usize) -> bool {
        self.kinds[row] != Kind::Empty || self.formula(row).is_some()
    }

    fn is_used(&self, row: usize) -> bool {
        self.has_content(row) || self.style(row) != StyleId::default()
    }

    fn is_unused(&self) -> bool {
        !(0..BLOCK_ROWS).any(|row| self.is_used(row))
    }
}

/// The blocks of a column, from the top.
type Column = Vec<Option<Arc<Block>>>;

/// The cells of a worksheet.
#[derive(Clone, Debug, Default)]
pub struct CellStore {
    columns: Vec<Arc<Column>>,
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
            self.columns.resize_with(column + 1, Arc::default);
        }
        let blocks = Arc::make_mut(&mut self.columns[column]);
        if blocks.len() <= block {
            blocks.resize_with(block + 1, || None);
        }
        (Arc::make_mut(blocks[block].get_or_insert_with(Arc::default)), row)
    }

    /// A cell without a copy of what it holds.
    pub fn view(&self, cell: CellRef) -> CellView<'_> {
        self.block(cell).map_or(CellView::default(), |(block, row)| block.view(row))
    }

    pub fn value(&self, cell: CellRef) -> CellValue {
        self.block(cell).map_or(CellValue::Empty, |(block, row)| block.value(row))
    }

    /// Sets the value; the format and the formula of the cell stay as they are.
    pub fn set_value(&mut self, cell: CellRef, value: &CellValue) {
        if !value.is_empty() || self.block(cell).is_some_and(|(block, row)| block.kinds[row] != Kind::Empty) {
            let (block, row) = self.block_mut(cell);
            block.set_value(row, value, None);
        }
    }

    pub fn style(&self, cell: CellRef) -> StyleId {
        self.block(cell).map_or(StyleId::default(), |(block, row)| block.style(row))
    }

    pub fn set_style(&mut self, cell: CellRef, style: StyleId) {
        if self.style(cell) != style {
            let (block, row) = self.block_mut(cell);
            block.set_style(row, style);
        }
    }

    pub fn formula(&self, cell: CellRef) -> Option<&Arc<Formula>> {
        self.block(cell).and_then(|(block, row)| block.formula(row))
    }

    pub fn set_formula(&mut self, cell: CellRef, formula: Option<Arc<Formula>>) {
        if formula.is_some() || self.formula(cell).is_some() {
            let (block, row) = self.block_mut(cell);
            block.set_formula(row, formula);
        }
    }

    pub fn cell(&self, cell: CellRef) -> Cell {
        self.block(cell).map_or_else(Cell::default, |(block, row)| block.cell(row))
    }

    pub fn set_cell(&mut self, cell: CellRef, content: Cell) {
        if !content.is_empty() || self.block(cell).is_some_and(|(block, row)| block.is_used(row)) {
            let (block, row) = self.block_mut(cell);
            block.set_cell(row, content);
        }
    }

    /// Calls `change` for the blocks of a range, and frees those that it empties.
    fn change_blocks(&mut self, range: RangeRef, mut change: impl FnMut(&mut Block, std::ops::Range<usize>)) {
        let first = range.start.column as usize;
        let last = (range.end.column as usize + 1).min(self.columns.len());
        for blocks in self.columns.get_mut(first..last).unwrap_or_default() {
            if blocks.iter().all(Option::is_none) {
                continue;
            }
            for (index, slot) in Arc::make_mut(blocks).iter_mut().enumerate() {
                let (Some(rows), Some(block)) = (rows_in_block(index, range.start.row, range.end.row), slot.as_mut()) else {
                    continue;
                };
                if rows.len() == BLOCK_ROWS || rows.clone().any(|row| block.is_used(row)) {
                    let block = Arc::make_mut(block);
                    change(block, rows);
                    if block.is_unused() {
                        *slot = None;
                    }
                }
            }
        }
    }

    /// Removes the values, formulas and formats of a range, and the memory of blocks it empties.
    pub fn clear(&mut self, range: RangeRef) {
        self.change_blocks(range, |block, rows| {
            if rows.len() == BLOCK_ROWS {
                *block = Block::default();
            } else {
                rows.for_each(|row| block.set_cell(row, Cell::default()));
            }
        });
    }

    /// Removes the values and formulas of a range; the formats stay.
    pub fn clear_contents(&mut self, range: RangeRef) {
        self.change_blocks(range, |block, rows| {
            for row in rows {
                block.set_value(row, &CellValue::Empty, None);
                block.set_formula(row, None);
            }
        });
    }

    /// Replaces the format of every cell of a range that has a value, a formula or a format.
    pub fn map_styles(&mut self, range: RangeRef, mut map: impl FnMut(StyleId) -> StyleId) {
        self.change_blocks(range, |block, rows| {
            for row in rows {
                if block.is_used(row) {
                    block.set_style(row, map(block.style(row)));
                }
            }
        });
    }

    /// Replaces the formulas for which `map` has a new one.
    pub fn map_formulas(&mut self, mut map: impl FnMut(CellRef, &Arc<Formula>) -> Option<Arc<Formula>>) {
        for column in 0..self.columns.len() {
            for index in 0..self.columns[column].len() {
                let Some(block) = &self.columns[column][index] else {
                    continue;
                };
                let Some(formulas) = &block.formulas else {
                    continue;
                };
                let first_row = (index * BLOCK_ROWS) as u32;
                let mut changed = None;
                for (row, formula) in formulas.iter().enumerate() {
                    let at = CellRef::new(first_row + row as u32, column as u32);
                    if let Some(formula) = formula.as_ref().and_then(|formula| map(at, formula)) {
                        changed.get_or_insert_with(|| formulas.clone())[row] = Some(formula);
                    }
                }
                if let (Some(_), Some(block)) = (&changed, &mut Arc::make_mut(&mut self.columns[column])[index]) {
                    Arc::make_mut(block).formulas = changed;
                }
            }
        }
    }

    /// Moves the cells of a range with everything they hold. What was at the new place is lost, and
    /// what would leave the worksheet, too.
    pub fn move_range(&mut self, range: RangeRef, rows: i64, columns: i64) {
        if rows == 0 && range.is_whole_columns() {
            let first = range.start.column as usize;
            let last = (range.end.column as usize + 1).min(self.columns.len());
            let moved: Vec<_> = self.columns.get_mut(first..last).unwrap_or_default().iter_mut().map(std::mem::take).collect();
            let target = first as i64 + columns;
            self.clear_target(range, 0, columns);
            for (at, column) in moved.into_iter().enumerate() {
                let Ok(at) = usize::try_from(target + at as i64) else {
                    continue;
                };
                if at >= MAX_COLUMNS as usize || column.iter().all(Option::is_none) {
                    continue;
                }
                if self.columns.len() <= at {
                    self.columns.resize_with(at + 1, Arc::default);
                }
                self.columns[at] = column;
            }
            return;
        }
        let mut moved = Vec::new();
        self.for_each_block(range, |column, first_row, block, rows| {
            for row in rows {
                if block.is_used(row) {
                    moved.push((CellRef::new(first_row + row as u32, column), block.cell(row)));
                }
            }
        });
        self.clear(range);
        self.clear_target(range, rows, columns);
        for (cell, content) in moved {
            if let Some(cell) = cell.offset(rows, columns) {
                self.set_cell(cell, content);
            }
        }
    }

    fn clear_target(&mut self, range: RangeRef, rows: i64, columns: i64) {
        let limit = |index: u32, by: i64, limit: u32| (i64::from(index) + by).clamp(-1, i64::from(limit));
        let first = (limit(range.start.row, rows, MAX_ROWS), limit(range.start.column, columns, MAX_COLUMNS));
        let last = (limit(range.end.row, rows, MAX_ROWS), limit(range.end.column, columns, MAX_COLUMNS));
        if last.0 < 0 || last.1 < 0 || first.0 >= i64::from(MAX_ROWS) || first.1 >= i64::from(MAX_COLUMNS) {
            return;
        }
        let corner = |row: i64, column: i64| {
            CellRef::new(row.clamp(0, i64::from(MAX_ROWS) - 1) as u32, column.clamp(0, i64::from(MAX_COLUMNS) - 1) as u32)
        };
        self.clear(RangeRef::new(corner(first.0, first.1), corner(last.0, last.1)));
    }

    /// Calls `visit` for the cells of a range that have a value or a formula, column by column.
    /// Parts of the worksheet that hold nothing cost nothing.
    pub fn for_each(&self, range: RangeRef, mut visit: impl FnMut(CellRef, CellValue)) {
        self.for_each_block(range, |column, first_row, block, rows| {
            for row in rows {
                if block.has_content(row) {
                    visit(CellRef::new(first_row + row as u32, column), block.value(row));
                }
            }
        });
    }

    /// Calls `visit` for the cells of a range that have a value, a formula or a format.
    pub fn for_each_cell(&self, range: RangeRef, mut visit: impl FnMut(CellRef, Cell)) {
        self.for_each_block(range, |column, first_row, block, rows| {
            for row in rows {
                if block.is_used(row) {
                    visit(CellRef::new(first_row + row as u32, column), block.cell(row));
                }
            }
        });
    }

    pub fn for_each_formula(&self, range: RangeRef, mut visit: impl FnMut(CellRef, &Arc<Formula>)) {
        self.for_each_block(range, |column, first_row, block, rows| {
            if block.formulas.is_some() {
                for row in rows {
                    if let Some(formula) = block.formula(row) {
                        visit(CellRef::new(first_row + row as u32, column), formula);
                    }
                }
            }
        });
    }

    /// Calls `visit` for the numbers of a range alone, which is what a sum over a range reads. An
    /// error in the range is the result.
    pub fn for_each_number(&self, range: RangeRef, mut visit: impl FnMut(f64)) -> Result<(), ErrorKind> {
        let mut result = Ok(());
        self.for_each_block(range, |_, _, block, rows| {
            for row in rows {
                match block.kinds[row] {
                    Kind::Number => visit(f64::from_bits(block.contents[row])),
                    Kind::Error if result.is_ok() => result = Err(ErrorKind::ALL[block.contents[row] as usize]),
                    _ => {}
                }
            }
        });
        result
    }

    /// Calls `visit` for the cells of a range that have a value, a formula or a format, row by row,
    /// without a copy of what they hold.
    pub fn for_each_by_row(&self, range: RangeRef, mut visit: impl FnMut(CellRef, CellView<'_>)) {
        let first = range.start.column as usize;
        let last = (range.end.column as usize + 1).min(self.columns.len());
        // A cell far to the right has empty columns before it, which are not looked at for each block.
        let columns: Vec<_> = (first as u32..)
            .zip(self.columns.get(first..last).unwrap_or_default())
            .filter(|(_, blocks)| !blocks.is_empty())
            .collect();
        let count = columns.iter().map(|(_, blocks)| blocks.len()).max().unwrap_or(0);
        let mut blocks = Vec::with_capacity(columns.len());
        for index in split(range.start.row).0..(split(range.end.row).0 + 1).min(count) {
            let Some(rows) = rows_in_block(index, range.start.row, range.end.row) else {
                continue;
            };
            blocks.clear();
            blocks.extend(columns.iter().filter_map(|(at, column)| Some((*at, column.get(index)?.as_deref()?))));
            if blocks.is_empty() {
                continue;
            }
            for row in rows {
                let at = (index * BLOCK_ROWS + row) as u32;
                for &(column, block) in &blocks {
                    if block.is_used(row) {
                        visit(CellRef::new(at, column), block.view(row));
                    }
                }
            }
        }
    }

    /// Calls `visit` for the texts of a range: with the fonts of its parts, and whether a formula
    /// results in it.
    pub fn for_each_text<'a>(
        &'a self,
        range: RangeRef,
        mut visit: impl FnMut(CellRef, &'a Arc<str>, Option<&'a Arc<[TextRun]>>, bool),
    ) {
        self.for_each_block(range, |column, first_row, block, rows| {
            if block.texts.is_empty() {
                return;
            }
            for row in rows {
                if block.kinds[row] == Kind::Text {
                    let text = &block.texts[block.contents[row] as usize];
                    let cell = CellRef::new(first_row + row as u32, column);
                    visit(cell, &text.text, text.runs.as_ref(), block.formula(row).is_some());
                }
            }
        });
    }

    fn for_each_block<'a>(&'a self, range: RangeRef, mut visit: impl FnMut(u32, u32, &'a Block, std::ops::Range<usize>)) {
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

    /// Calls `visit` with the cells of each block in which this store and `other` may differ. Two
    /// stores of which one began as a clone of the other are compared without reading their cells.
    pub fn for_each_difference(&self, other: &Self, mut visit: impl FnMut(RangeRef)) {
        for column in 0..self.columns.len().max(other.columns.len()) {
            let (a, b) = (self.columns.get(column), other.columns.get(column));
            if matches!((a, b), (Some(a), Some(b)) if Arc::ptr_eq(a, b)) {
                continue;
            }
            let rows = a.map_or(0, |a| a.len()).max(b.map_or(0, |b| b.len()));
            for index in 0..rows {
                let block = |blocks: Option<&Arc<Column>>| blocks.and_then(|blocks| blocks.get(index)?.as_ref().map(Arc::as_ptr));
                if block(a) != block(b) {
                    let first = (index * BLOCK_ROWS) as u32;
                    let last = (first + BLOCK_ROWS as u32).min(MAX_ROWS) - 1;
                    visit(RangeRef::new(CellRef::new(first, column as u32), CellRef::new(last, column as u32)));
                }
            }
        }
    }

    /// Calls `visit` for each cell whose content is not the one in `before`: with the formula it had,
    /// the one it has, and whether the value is another one. Shared blocks are not looked at.
    pub fn for_each_change(
        &self,
        before: &Self,
        mut visit: impl FnMut(CellRef, Option<&Arc<Formula>>, Option<&Arc<Formula>>, bool),
    ) {
        let empty = Block::default();
        self.for_each_difference(before, |range| {
            let old = before.block(range.start).map_or(&empty, |(block, _)| block);
            let new = self.block(range.start).map_or(&empty, |(block, _)| block);
            for row in 0..BLOCK_ROWS {
                let has_new_value = match (old.kinds[row], new.kinds[row]) {
                    (Kind::Text, Kind::Text) => {
                        let (a, b) = (&old.texts[old.contents[row] as usize], &new.texts[new.contents[row] as usize]);
                        !Arc::ptr_eq(&a.text, &b.text) && a.text != b.text
                    }
                    (a, b) => a != b || old.contents[row] != new.contents[row],
                };
                let (was, is) = (old.formula(row), new.formula(row));
                let is_same_formula = match (was, is) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                };
                if has_new_value || !is_same_formula {
                    visit(CellRef::new(range.start.row + row as u32, range.start.column), was, is, has_new_value);
                }
            }
        });
    }

    fn bounds(&self, range: RangeRef, counts: impl Fn(&Block, usize) -> bool) -> Option<RangeRef> {
        let mut used: Option<RangeRef> = None;
        self.for_each_block(range, |column, first_row, block, mut rows| {
            let Some(first) = rows.clone().find(|&row| counts(block, row)) else {
                return;
            };
            let last = rows.rfind(|&row| counts(block, row)).unwrap_or(first);
            let cells =
                RangeRef::new(CellRef::new(first_row + first as u32, column), CellRef::new(first_row + last as u32, column));
            used = Some(used.map_or(cells, |used| used.union(&cells)));
        });
        used
    }

    /// The nearest cell with a value or a formula in the same row, to the right or to the left.
    pub fn next_in_row(&self, cell: CellRef, is_to_the_right: bool) -> Option<CellRef> {
        let (block, row) = split(cell.row);
        let is_used = |column: &usize| {
            self.columns[*column].get(block).and_then(Option::as_deref).is_some_and(|block| block.has_content(row))
        };
        let (at, count) = (cell.column as usize, self.columns.len());
        let column = if is_to_the_right { (at + 1..count).find(is_used) } else { (0..at.min(count)).rev().find(is_used) };
        column.map(|column| CellRef::new(cell.row, column as u32))
    }

    /// The nearest cell behind `cell` in a direction that has a value or a formula, or that has
    /// none. `None` where the worksheet ends before.
    pub fn nearest(&self, cell: CellRef, direction: Direction, is_filled: bool) -> Option<CellRef> {
        let is_forward = direction.is_forward();
        if !direction.is_vertical() {
            if is_filled {
                return self.next_in_row(cell, is_forward);
            }
            let (block, row) = split(cell.row);
            let is_empty = |column: &u32| {
                let blocks = self.columns.get(*column as usize);
                !blocks.and_then(|blocks| blocks.get(block)?.as_deref()).is_some_and(|block| block.has_content(row))
            };
            let column =
                if is_forward { (cell.column + 1..MAX_COLUMNS).find(is_empty) } else { (0..cell.column).rev().find(is_empty) };
            return column.map(|column| CellRef::new(cell.row, column));
        }
        let blocks = self.columns.get(cell.column as usize).map_or(&[][..], |blocks| &blocks[..]);
        let (rows, count) = (MAX_ROWS as usize, blocks.len() * BLOCK_ROWS);
        let find = |index: usize, rows: std::ops::Range<usize>| {
            let block = blocks.get(index).and_then(Option::as_deref);
            let is_found = |row: &usize| block.is_some_and(|block| block.has_content(*row)) == is_filled;
            if block.is_none() && is_filled {
                return None;
            }
            let mut rows = rows;
            let row = if is_forward { rows.find(is_found) } else { rows.rev().find(is_found) };
            row.map(|row| CellRef::new((index * BLOCK_ROWS + row) as u32, cell.column))
        };
        let (block, row) = split(cell.row);
        if is_forward {
            let last = if is_filled { count } else { (count + 1).min(rows) };
            let own = find(block, row + 1..BLOCK_ROWS);
            own.or_else(|| {
                (block + 1..last.div_ceil(BLOCK_ROWS).max(block + 2).min(rows / BLOCK_ROWS))
                    .find_map(|index| find(index, 0..BLOCK_ROWS))
            })
        } else {
            let own = find(block, 0..row);
            let first = if is_filled { block.min(blocks.len()) } else { block };
            own.or_else(|| (0..first).rev().find_map(|index| find(index, 0..BLOCK_ROWS)))
        }
    }

    /// Whether two stores have the very same cells in a range. Stores of which one began as a clone
    /// of the other are compared without reading what they share.
    pub fn is_same_in(&self, other: &Self, range: RangeRef) -> bool {
        let last = range.end.column.min(self.columns.len().max(other.columns.len()) as u32);
        (range.start.column..=last).all(|column| {
            let (a, b) = (self.columns.get(column as usize), other.columns.get(column as usize));
            if matches!((a, b), (Some(a), Some(b)) if Arc::ptr_eq(a, b)) {
                return true;
            }
            let count = a.map_or(0, |a| a.len()).max(b.map_or(0, |b| b.len()));
            (0..count).all(|index| {
                let Some(rows) = rows_in_block(index, range.start.row, range.end.row) else {
                    return true;
                };
                let block = |blocks: Option<&'_ Arc<Column>>| blocks.and_then(|blocks| blocks.get(index)?.clone());
                match (block(a), block(b)) {
                    (None, None) => true,
                    (Some(a), Some(b)) if Arc::ptr_eq(&a, &b) => true,
                    (a, b) => {
                        let empty = Block::default();
                        let (a, b) = (a.as_deref().unwrap_or(&empty), b.as_deref().unwrap_or(&empty));
                        let mut rows = rows;
                        rows.all(|row| a.is_same_cell(b, row))
                    }
                }
            })
        })
    }

    /// The smallest range that holds every cell with a value or a formula.
    pub fn used_range(&self) -> Option<RangeRef> {
        self.used_range_in(RangeRef::ALL)
    }

    /// The smallest range that holds every cell of `range` with a value or a formula.
    pub fn used_range_in(&self, range: RangeRef) -> Option<RangeRef> {
        self.bounds(range, Block::has_content)
    }

    /// The smallest range that holds every cell with a value, a formula or a format.
    pub fn formatted_range(&self) -> Option<RangeRef> {
        self.bounds(RangeRef::ALL, Block::is_used)
    }

    /// The smallest range that holds every cell with one of the formats that `counts` names.
    pub fn range_with_styles(&self, mut counts: impl FnMut(StyleId) -> bool) -> Option<RangeRef> {
        // Neighbours have the same format in most cases.
        let last = std::cell::Cell::new((StyleId::default(), counts(StyleId::default())));
        let counts = std::cell::RefCell::new(counts);
        self.bounds(RangeRef::ALL, |block, row| {
            let style = block.style(row);
            if last.get().0 != style {
                last.set((style, (counts.borrow_mut())(style)));
            }
            last.get().1
        })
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
    fn texts_that_are_replaced_free_their_place() {
        let mut store = CellStore::new();
        for round in 0..3 {
            for row in 0..200 {
                store.set_value(CellRef::new(row, 0), &CellValue::text(format!("text {row} {round}")));
            }
            for row in (0..200).step_by(3) {
                store.set_value(CellRef::new(row, 0), &CellValue::Number(1.0));
            }
        }
        assert_eq!(store.columns[0][0].as_ref().unwrap().texts.len(), 133);
        assert_eq!(store.value(cell("A5")), CellValue::from("text 4 2"));
        assert_eq!(store.value(cell("A200")), CellValue::from("text 199 2"));
    }

    #[test]
    fn a_clone_shares_what_neither_changed() {
        let mut store = CellStore::new();
        for row in 0..1000 {
            store.set_value(CellRef::new(row, 0), &CellValue::Number(1.0));
            store.set_value(CellRef::new(row, 1), &CellValue::Number(2.0));
        }
        let before = store.clone();
        store.set_value(cell("A300"), &CellValue::Number(5.0));
        store.set_value(cell("D1"), &CellValue::Number(5.0));
        assert_eq!(before.value(cell("A300")), CellValue::Number(1.0));
        let mut differences = Vec::new();
        store.for_each_difference(&before, |range| differences.push(range.to_string()));
        assert_eq!(differences, ["A257:A512", "D1:D256"]);
    }

    #[test]
    fn a_moved_range_takes_everything_with_it() {
        let mut store = CellStore::new();
        store.set_style(cell("A1"), StyleId(3));
        store.set_value(cell("A2"), &CellValue::from("two"));
        store.set_value(cell("B3"), &CellValue::Number(3.0));
        store.move_range(range("A1:B2"), 1, 1);
        assert_eq!((store.style(cell("A1")), store.style(cell("B2"))), (StyleId(0), StyleId(3)));
        assert_eq!((store.value(cell("A2")), store.value(cell("B3"))), (CellValue::Empty, CellValue::from("two")));
        store.move_range(range("B:B"), 0, 2);
        assert_eq!((store.style(cell("D2")), store.value(cell("D3"))), (StyleId(3), CellValue::from("two")));
        assert_eq!(store.used_range(), Some(range("D3:D3")));
        store.move_range(range("D:D"), 0, -4);
        assert_eq!(store.formatted_range(), None);
    }

    #[test]
    fn value_style_and_formula_of_a_cell_are_independent() {
        let mut store = CellStore::new();
        store.set_style(cell("B2"), StyleId(7));
        let formula = Arc::new(Formula::parse("1+1", cell("B2")).unwrap());
        store.set_formula(cell("B2"), Some(formula.clone()));
        store.set_value(cell("B2"), &CellValue::Number(4.0));
        store.set_value(cell("B2"), &CellValue::Empty);
        assert_eq!((store.style(cell("B2")), store.formula(cell("B2"))), (StyleId(7), Some(&formula)));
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
        store.for_each_number(range("A:A"), |number| sum += number).unwrap();
        assert_eq!(sum, 20.0);
        assert_eq!((store.style(cell("B10")), store.style(cell("B11"))), (StyleId(1), StyleId(0)));
        assert!(store.columns[0][1].is_none() && store.columns[1][2].is_none());
        store.clear(range("1:1048576"));
        assert!(store.columns.iter().flat_map(|column| column.iter()).all(Option::is_none));
    }

    #[test]
    fn a_range_is_visited_column_by_column_without_its_empty_cells() {
        let mut store = CellStore::new();
        for text in ["A1", "A300", "B2", "C3", "D4"] {
            store.set_value(cell(text), &CellValue::from(text));
        }
        store.set_style(cell("B3"), StyleId(1));
        store.set_formula(cell("B4"), Some(Arc::new(Formula::parse("1", cell("B4")).unwrap())));
        let mut visited = Vec::new();
        store.for_each(range("A2:C400"), |cell, _| visited.push(cell.to_string()));
        assert_eq!(visited, ["A300", "B2", "B4", "C3"]);
        assert_eq!(store.used_range(), Some(range("A1:D300")));
    }
}
