//! Sorting the rows or columns of a range.

use super::{EditError, Result};
use crate::address::{CellRef, RangeRef};
use crate::calc::compare_texts;
use crate::filter::{AutoFilter, SortBy, SortKey, SortState};
use crate::store::{Cell, StyleId};
use crate::style::{Color, Fill, PatternType};
use crate::value::CellValue;
use crate::workbook::Workbook;
use crate::worksheet::SheetId;
use std::cmp::Ordering;
use std::sync::Arc;

/// What a row is compared by, for one key.
#[derive(Clone, Debug)]
enum Rank {
    /// Cells with the color that is sought are first.
    Flag(bool),
    Number(f64),
    Text(Arc<str>),
    /// The place in a list.
    Listed(usize),
    Boolean(bool),
    Error,
    /// Always last, in whatever direction.
    Blank,
}

impl Rank {
    const fn group(&self) -> u8 {
        match self {
            Self::Flag(_) | Self::Listed(_) => 0,
            Self::Number(_) => 1,
            Self::Text(_) => 2,
            Self::Boolean(_) => 3,
            Self::Error => 4,
            Self::Blank => 5,
        }
    }

    fn compare(&self, other: &Self, is_descending: bool, case_sensitive: bool) -> Ordering {
        let order = match (self, other) {
            (Self::Blank, Self::Blank) | (Self::Error, Self::Error) => Ordering::Equal,
            // The blanks stay at the end.
            (Self::Blank, _) => return Ordering::Greater,
            (_, Self::Blank) => return Ordering::Less,
            (Self::Flag(a), Self::Flag(b)) => b.cmp(a),
            (Self::Listed(a), Self::Listed(b)) => a.cmp(b),
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Text(a), Self::Text(b)) => compare_texts(a, b).then_with(|| {
                // Small letters come before capitals.
                if case_sensitive {
                    b.cmp(a)
                } else {
                    Ordering::Equal
                }
            }),
            (Self::Boolean(a), Self::Boolean(b)) => a.cmp(b),
            _ => self.group().cmp(&other.group()),
        };
        if is_descending {
            order.reverse()
        } else {
            order
        }
    }
}

impl Workbook {
    /// Sorts the cells of `state.range`, which has no headers in it. Rows with equal keys keep
    /// their order, and rows that a filter hides stay where they are.
    pub fn sort(&mut self, id: SheetId, state: &SortState) -> Result {
        let sheet = self.allowed(id, |protection| protection.sort)?;
        let mut range = state.range;
        if state.keys.is_empty() {
            return Err(EditError::NoData);
        }
        // Empty rows at the end need not move.
        let used = sheet.cells.used_range_in(range).ok_or(EditError::NoData)?;
        if state.by_columns {
            range.end.column = used.end.column;
        } else {
            range.end.row = used.end.row;
        }
        self.editable(id, range)?;
        let sheet = self.sheet(id).ok_or(EditError::NoData)?;
        if sheet.merges.iter().any(|merge| merge.intersection(&range).is_some()) {
            return Err(EditError::Merged);
        }
        let mut has_array = false;
        sheet.cells.for_each_formula(range, |cell, formula| has_array |= formula.fixed_range(cell).is_some());
        if has_array {
            return Err(EditError::PartOfArray);
        }
        let first = if state.by_columns { range.start.column } else { range.start.row };
        let last = if state.by_columns { range.end.column } else { range.end.row };
        let lines: Vec<u32> = (first..=last).filter(|line| state.by_columns || !sheet.is_filtered_out(*line)).collect();
        let ranks: Vec<Vec<Rank>> = state.keys.iter().map(|key| self.ranks(id, key, &lines, state.by_columns)).collect();
        let mut order: Vec<u32> = (0..lines.len() as u32).collect();
        order.sort_by(|a, b| {
            state.keys.iter().zip(&ranks).fold(Ordering::Equal, |order, (key, ranks)| {
                order.then_with(|| {
                    let (a, b) = (&ranks[*a as usize], &ranks[*b as usize]);
                    a.compare(b, key.is_descending, state.case_sensitive)
                })
            })
        });
        self.keep_sort(id, state);
        if order.iter().enumerate().all(|(new, old)| new as u32 == *old) {
            return Ok(());
        }
        let sheet = self.sheet_mut(id).ok_or(EditError::NoData)?;
        let across = if state.by_columns { range.start.row..=range.end.row } else { range.start.column..=range.end.column };
        let place = |line: u32, other: u32| {
            if state.by_columns {
                CellRef::new(other, line)
            } else {
                CellRef::new(line, other)
            }
        };
        for other in across {
            let cells: Vec<Cell> = lines.iter().map(|line| sheet.cells.cell(place(*line, other))).collect();
            if cells.iter().all(Cell::is_empty) {
                continue;
            }
            for (new, old) in order.iter().enumerate() {
                if new as u32 != *old {
                    // A formula is relative to its cell, so it reads the row it is in now.
                    sheet.cells.set_cell(place(lines[new], other), cells[*old as usize].clone());
                }
            }
        }
        // Notes and links go with their cells.
        let mut moved = rustc_hash::FxHashMap::default();
        for (new, old) in order.iter().enumerate() {
            moved.insert(lines[*old as usize], lines[new]);
        }
        let target = |cell: CellRef| {
            let (line, other) = if state.by_columns { (cell.column, cell.row) } else { (cell.row, cell.column) };
            if range.contains(cell) {
                moved.get(&line).map_or(cell, |line| place(*line, other))
            } else {
                cell
            }
        };
        if sheet.comments.keys().any(|cell| range.contains(*cell)) {
            let comments = std::mem::take(Arc::make_mut(&mut sheet.comments));
            sheet.comments = Arc::new(comments.into_iter().map(|(cell, comment)| (target(cell), comment)).collect());
        }
        if sheet.hyperlinks.iter().any(|link| range.contains_range(&link.range)) {
            for link in Arc::make_mut(&mut sheet.hyperlinks).iter_mut().filter(|link| link.range.is_single_cell()) {
                link.range = RangeRef::cell(target(link.range.start));
            }
        }
        Ok(())
    }

    fn ranks(&self, id: SheetId, key: &SortKey, lines: &[u32], by_columns: bool) -> Vec<Rank> {
        let Some(sheet) = self.sheet(id) else {
            return Vec::new();
        };
        let place = |line: u32| {
            if by_columns {
                CellRef::new(key.range.start.row, line)
            } else {
                CellRef::new(line, key.range.start.column)
            }
        };
        let list: Option<Vec<String>> =
            key.custom_list.as_ref().map(|list| list.split(',').map(|item| item.trim().to_lowercase()).collect());
        let looks = matches!(key.by, SortBy::Icon(_))
            .then(|| crate::conditional::Looks::new(self, &crate::calc::CalculationEnvironment::default(), id));
        let rank = |line: &u32| {
            let cell = place(*line);
            match &key.by {
                SortBy::CellColor(color) => {
                    return Rank::Flag(self.fill_color(sheet.style(cell)) == self.palette.resolve(*color))
                }
                SortBy::FontColor(color) => {
                    let own = self.palette.resolve(self.styles.get(sheet.style(cell)).font.color);
                    return Rank::Flag(own == self.palette.resolve(*color));
                }
                SortBy::Icon(icon) => {
                    return Rank::Flag(looks.as_ref().is_some_and(|looks| looks.at(cell).icon == *icon));
                }
                SortBy::Value => {}
            }
            match sheet.cells.value(cell) {
                CellValue::Empty => Rank::Blank,
                CellValue::Number(number) => Rank::Number(number),
                CellValue::Text(text) => {
                    let lower = list.as_ref().map(|_| text.trim().to_lowercase());
                    match list.as_ref().zip(lower).and_then(|(list, text)| list.iter().position(|item| *item == text)) {
                        Some(at) => Rank::Listed(at),
                        None => Rank::Text(text),
                    }
                }
                CellValue::Boolean(value) => Rank::Boolean(value),
                CellValue::Error(_) => Rank::Error,
            }
        };
        lines.iter().map(rank).collect()
    }

    /// The color a cell is filled with, if it is one.
    pub(crate) fn fill_color(&self, style: StyleId) -> Option<u32> {
        match &self.styles.get(style).fill {
            Fill::Pattern { pattern: PatternType::None, .. } | Fill::Gradient(_) => None,
            Fill::Pattern { foreground, .. } => self.palette.resolve(*foreground),
        }
    }

    /// Notes at the filter of a list how the list was sorted last.
    fn keep_sort(&mut self, id: SheetId, state: &SortState) {
        let Some(sheet) = self.sheet_mut(id) else {
            return;
        };
        let is_for = |filter: &AutoFilter| {
            let (own, sorted) = (filter.range, state.range);
            own.start.row + 1 == sorted.start.row
                && (own.start.column, own.end.column) == (sorted.start.column, sorted.end.column)
        };
        if sheet.auto_filter.as_deref().is_some_and(is_for) {
            if let Some(filter) = &mut sheet.auto_filter {
                Arc::make_mut(filter).sort = Some(state.clone());
            }
        } else if sheet.tables.iter().any(|table| table.filter.as_ref().is_some_and(is_for)) {
            for table in Arc::make_mut(&mut sheet.tables) {
                if let Some(filter) = table.filter.as_mut().filter(|filter| is_for(filter)) {
                    filter.sort = Some(state.clone());
                }
            }
        }
    }

    /// The colors that cells of a range are filled with, and those of their texts: what a menu
    /// offers to sort and filter by.
    pub fn colors_in(&self, id: SheetId, range: RangeRef) -> (Vec<Color>, Vec<Color>) {
        let (mut fills, mut fonts) = (Vec::new(), Vec::new());
        let Some(sheet) = self.sheet(id) else {
            return (fills, fonts);
        };
        let mut known = rustc_hash::FxHashSet::default();
        sheet.cells.for_each_cell(range, |cell, _| {
            let style = sheet.style(cell);
            if !known.insert(style) || known.len() > 10_000 {
                return;
            }
            let add = |list: &mut Vec<Color>, color: Option<u32>| {
                let color = color.map_or(Color::Automatic, Color::Argb);
                if !list.contains(&color) && list.len() < 64 {
                    list.push(color);
                }
            };
            add(&mut fills, self.fill_color(style));
            add(&mut fonts, self.palette.resolve(self.styles.get(style).font.color));
        });
        (fills, fonts)
    }

    /// Whether the first row of a range looks like headers: texts above something else, or in
    /// another format.
    pub fn has_headers(&self, id: SheetId, range: RangeRef) -> bool {
        let Some(sheet) = self.sheet(id).filter(|_| range.row_count() > 1) else {
            return false;
        };
        let columns = || range.start.column..=range.end.column.min(range.start.column + 255);
        let value = |row: u32, column: u32| sheet.cells.value(CellRef::new(row, column));
        let (first, second) = (range.start.row, range.start.row + 1);
        let mut texts = columns().map(|column| value(first, column));
        if !texts.all(|value| matches!(value, CellValue::Text(_) | CellValue::Empty)) {
            return false;
        }
        columns().any(|column| {
            let is_text = matches!(value(first, column), CellValue::Text(_));
            let (a, b) = (CellRef::new(first, column), CellRef::new(second, column));
            let (a, b) = (self.styles.get(sheet.style(a)), self.styles.get(sheet.style(b)));
            is_text
                && (!matches!(value(second, column), CellValue::Text(_) | CellValue::Empty)
                    || a.font.bold != b.font.bold
                    || a.fill != b.fill)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    fn key(at: &str, is_descending: bool) -> SortKey {
        SortKey { range: range(at), by: SortBy::Value, is_descending, custom_list: None }
    }

    fn state(at: &str, keys: Vec<SortKey>) -> SortState {
        SortState { range: range(at), keys, case_sensitive: false, by_columns: false }
    }

    #[test]
    fn kinds_of_values_have_an_order() {
        let mut document = document(&[("A1", "b"), ("A2", "TRUE"), ("A3", "10"), ("A5", "#N/A"), ("A6", "A"), ("A7", "9")]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.sort(sheet, &state("A1:A7", vec![key("A1:A7", false)]))).unwrap();
        assert_eq!(shown_all(&document, "A1:A7"), ["9", "10", "A", "b", "TRUE", "#N/A", ""]);
        document.edit("", |workbook| workbook.sort(sheet, &state("A1:A7", vec![key("A1:A7", true)]))).unwrap();
        assert_eq!(shown_all(&document, "A1:A7"), ["#N/A", "TRUE", "b", "A", "10", "9", ""]);
    }

    #[test]
    fn whole_rows_move_with_their_formulas_and_notes() {
        let mut document = document(&[
            ("A1", "x"),
            ("B1", "3"),
            ("C1", "=B1*2"),
            ("A2", "y"),
            ("B2", "1"),
            ("C2", "=B2*2"),
            ("A3", "x"),
            ("B3", "2"),
            ("C3", "=B3*2"),
        ]);
        let sheet = document.workbook().active_sheet;
        document
            .edit("", |workbook| {
                let sheet = workbook.sheet_mut(sheet).ok_or(EditError::NoData)?;
                Arc::make_mut(&mut sheet.comments).insert(cell("B2"), Default::default());
                Ok(())
            })
            .unwrap();
        let keys = vec![key("A1:A3", true), key("B1:B3", false)];
        document.edit("", |workbook| workbook.sort(sheet, &state("A1:C3", keys))).unwrap();
        assert_eq!(shown_all(&document, "A1:C3"), ["y", "1", "2", "x", "2", "4", "x", "3", "6"]);
        assert_eq!(typed(&document, "C1"), "=B1*2");
        assert!(document.workbook().sheet(sheet).unwrap().comments.contains_key(&cell("B1")));
    }

    #[test]
    fn a_list_gives_the_order() {
        let mut document = document(&[("A1", "Wed"), ("A2", "Other"), ("A3", "Mon")]);
        let sheet = document.workbook().active_sheet;
        let key = SortKey { custom_list: Some("Mon,Tue,Wed".into()), ..key("A1:A3", false) };
        document.edit("", |workbook| workbook.sort(sheet, &state("A1:A3", vec![key]))).unwrap();
        assert_eq!(shown_all(&document, "A1:A3"), ["Mon", "Wed", "Other"]);
    }

    #[test]
    fn headers_are_recognized() {
        let document = document(&[("A1", "Name"), ("B1", "Count"), ("A2", "x"), ("B2", "1")]);
        let sheet = document.workbook().active_sheet;
        assert!(document.workbook().has_headers(sheet, range("A1:B2")));
        assert!(!document.workbook().has_headers(sheet, range("A2:B3")));
    }
}
