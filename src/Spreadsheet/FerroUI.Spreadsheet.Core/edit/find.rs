//! Finding and replacing text.

use super::{EditError, Entry, Result};
use crate::address::{CellRef, RangeRef};
use crate::calc::Pattern;
use crate::store::StyleId;
use crate::store::{CellView, ValueView};
use crate::style::StyleChange;
use crate::workbook::Workbook;
use crate::worksheet::{SheetId, Worksheet};
use rustc_hash::FxHashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LookIn {
    /// What the formula bar shows.
    #[default]
    Formulas,
    /// What the cells show.
    Values,
    /// The notes and comments.
    Comments,
}

/// What is looked for. `?` stands for one character, `*` for any number of them, and `~` before
/// one of these means the character itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindOptions {
    pub text: Arc<str>,
    pub match_case: bool,
    /// The cell has nothing else.
    pub whole_cell: bool,
    pub look_in: LookIn,
    /// Down the columns instead of along the rows.
    pub by_columns: bool,
    /// What the format of the cell has to have. Without a text, cells without a value are found, too.
    pub format: Option<Arc<StyleChange>>,
    /// What a replacement does to the format of the cell.
    pub new_format: Option<Arc<StyleChange>>,
}

/// A cell in which the text is, and what it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub sheet: SheetId,
    pub cell: CellRef,
    /// The value that is shown, and the formula, where there is one.
    pub value: String,
    pub formula: Option<String>,
}

struct Finder {
    pattern: Option<Pattern>,
    whole_cell: bool,
    look_in: LookIn,
    format: Option<Arc<StyleChange>>,
    /// Whether the formats that were looked at are the sought one.
    known: FxHashMap<StyleId, bool>,
}

impl Finder {
    fn new(options: &FindOptions) -> Self {
        let pattern = if options.match_case { Pattern::exact(&options.text) } else { Pattern::new(&options.text) };
        Self {
            pattern: (!options.text.is_empty()).then_some(pattern),
            whole_cell: options.whole_cell,
            look_in: options.look_in,
            format: options.format.clone(),
            known: FxHashMap::default(),
        }
    }

    fn is_formatted(&mut self, workbook: &Workbook, style: StyleId) -> bool {
        let Some(format) = &self.format else { return true };
        *self.known.entry(style).or_insert_with(|| format.is_in(workbook.styles.get(style)))
    }

    fn is_in(&self, text: &str) -> bool {
        let Some(pattern) = &self.pattern else { return true };
        if self.whole_cell {
            pattern.matches(text)
        } else {
            pattern.find(text, 0).is_some()
        }
    }

    fn is_at(&self, workbook: &Workbook, sheet: SheetId, cell: CellRef, view: &CellView<'_>) -> bool {
        match self.look_in {
            LookIn::Comments => false,
            LookIn::Formulas if view.formula.is_some() => self.is_in(&workbook.input_text(sheet, cell)),
            _ => match view.value {
                ValueView::Empty => self.pattern.is_none() && self.format.is_some(),
                ValueView::Text(text) => self.is_in(text),
                _ if self.look_in == LookIn::Values => self.is_in(&workbook.shown_text(sheet, cell)),
                _ => self.is_in(&workbook.input_text(sheet, cell)),
            },
        }
    }
}

impl Workbook {
    /// All cells of a range, or of the whole worksheet, in which the text is.
    pub fn find_all(&self, id: SheetId, range: Option<RangeRef>, options: &FindOptions) -> Vec<Found> {
        let mut cells = Vec::new();
        let Some(sheet) = self.sheet(id) else { return Vec::new() };
        let mut finder = Finder::new(options);
        let range = range.unwrap_or(RangeRef::ALL);
        if options.look_in == LookIn::Comments {
            let is_in = |comment: &crate::worksheet::Comment| {
                finder.is_in(&comment.text.text) || comment.thread.iter().any(|entry| finder.is_in(&entry.text))
            };
            let found = sheet.comments.iter().filter(|(cell, comment)| range.contains(**cell) && is_in(comment));
            cells.extend(found.map(|(cell, _)| *cell));
            cells.retain(|cell| finder.is_formatted(self, sheet.style(*cell)));
        } else {
            sheet.cells.for_each_by_row(range, |cell, view| {
                if finder.is_formatted(self, view.style) && finder.is_at(self, id, cell, &view) {
                    cells.push(cell);
                }
            });
        }
        if options.by_columns {
            cells.sort_by_key(|cell| (cell.column, cell.row));
        }
        cells.into_iter().map(|cell| self.found(sheet, cell)).collect()
    }

    fn found(&self, sheet: &Worksheet, cell: CellRef) -> Found {
        let formula = sheet.cells.formula(cell).map(|_| self.input_text(sheet.id, cell));
        Found { sheet: sheet.id, cell, value: self.shown_text(sheet.id, cell), formula }
    }

    /// The next cell after `from` in which the text is, or the one before it. It goes on at the
    /// other end of the range.
    pub fn find_next(
        &self,
        id: SheetId,
        range: Option<RangeRef>,
        from: CellRef,
        is_backwards: bool,
        options: &FindOptions,
    ) -> Option<CellRef> {
        let key = |cell: CellRef| if options.by_columns { (cell.column, cell.row) } else { (cell.row, cell.column) };
        let mut cells: Vec<_> = self.find_all(id, range, options).into_iter().map(|found| found.cell).collect();
        if is_backwards {
            cells.reverse();
            return cells.iter().find(|cell| key(**cell) < key(from)).or(cells.first()).copied();
        }
        cells.iter().find(|cell| key(**cell) > key(from)).or(cells.first()).copied()
    }

    /// Replaces the text in a cell. The result is typed in again, so a number can come out of it.
    pub fn replace_in(&mut self, id: SheetId, cell: CellRef, options: &FindOptions, new: &str, now: f64) -> Result<bool> {
        let mut finder = Finder::new(options);
        let style = self.sheet(id).map(|sheet| sheet.style(cell)).unwrap_or_default();
        if !finder.is_formatted(self, style) {
            return Ok(false);
        }
        let change = |workbook: &mut Self| match &options.new_format {
            Some(format) => workbook.format(id, &[RangeRef::cell(cell)], format),
            None => Ok(()),
        };
        let Some(pattern) = &finder.pattern else {
            change(self)?;
            return Ok(options.new_format.is_some());
        };
        let old = self.input_text(id, cell);
        let text = if options.whole_cell {
            if !pattern.matches(&old) {
                return Ok(false);
            }
            new.to_owned()
        } else {
            let characters: Vec<char> = old.chars().collect();
            let mut result = String::new();
            let mut at = 0;
            while let Some((start, end)) = pattern.find_span(&old, at) {
                result.extend(&characters[at..start]);
                result.push_str(new);
                if end == start {
                    break;
                }
                at = end;
            }
            if at == 0 {
                return Ok(false);
            }
            result.extend(&characters[at..]);
            result
        };
        // A new number format is there before the text is read, as it can be one for texts.
        change(self)?;
        if text != old {
            self.enter(id, &[RangeRef::cell(cell)], cell, Entry { text: &text, now })?;
        }
        Ok(true)
    }

    /// Replaces the text in all cells of a range, and tells in how many it was.
    pub fn replace_all(
        &mut self,
        id: SheetId,
        range: Option<RangeRef>,
        options: &FindOptions,
        new: &str,
        now: f64,
    ) -> Result<usize> {
        let options = FindOptions { look_in: LookIn::Formulas, ..options.clone() };
        let found = self.find_all(id, range, &options);
        if found.is_empty() {
            return Err(EditError::NoData);
        }
        let mut count = 0;
        for found in found {
            count += usize::from(self.replace_in(id, found.cell, &options, new, now)?);
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    fn options(text: &str) -> FindOptions {
        FindOptions { text: text.into(), ..Default::default() }
    }

    #[test]
    fn cells_are_found_by_what_they_have() {
        let document = document(&[("A1", "Apple"), ("B1", "pineapple"), ("A2", "=1+1"), ("C3", "50%"), ("B2", "2")]);
        let (workbook, sheet) = (document.workbook(), document.workbook().active_sheet);
        let find = |options: FindOptions| -> Vec<String> {
            workbook.find_all(sheet, None, &options).iter().map(|found| found.cell.to_string()).collect()
        };
        assert_eq!(find(options("apple")), ["A1", "B1"]);
        assert_eq!(find(FindOptions { match_case: true, ..options("apple") }), ["B1"]);
        assert_eq!(find(FindOptions { whole_cell: true, ..options("a*e") }), ["A1"]);
        assert_eq!(find(options("1+")), ["A2"]);
        assert_eq!(find(FindOptions { look_in: LookIn::Values, ..options("2") }), ["A2", "B2"]);
        assert_eq!(find(options("50%")), ["C3"]);
        let next =
            |from: &str, back| workbook.find_next(sheet, None, cell(from), back, &options("apple")).map(|cell| cell.to_string());
        assert_eq!(
            (next("A1", false), next("B1", false), next("A1", true)),
            (Some("B1".into()), Some("A1".into()), Some("B1".into()))
        );
    }

    #[test]
    fn formats_are_found_and_replaced() {
        let mut document = document(&[("A1", "1"), ("A2", "2"), ("A3", "12")]);
        let sheet = document.workbook().active_sheet;
        let bold = StyleChange { bold: Some(true), ..Default::default() };
        let cells: Vec<RangeRef> = ["A2", "A3", "C7"].iter().map(|own| RangeRef::cell(cell(own))).collect();
        document.edit("", |workbook| workbook.format(sheet, &cells, &bold)).unwrap();
        let find = |document: &crate::Document, options: &FindOptions| -> Vec<String> {
            document.workbook().find_all(sheet, None, options).iter().map(|found| found.cell.to_string()).collect()
        };
        let is_bold = FindOptions { format: Some(Arc::new(bold.clone())), ..options("1") };
        assert_eq!(find(&document, &is_bold), ["A3"]);
        assert_eq!(find(&document, &FindOptions { text: "".into(), ..is_bold.clone() }), ["A2", "A3", "C7"]);
        let italic = Arc::new(StyleChange { italic: Some(true), ..Default::default() });
        let new = FindOptions { new_format: Some(italic.clone()), ..is_bold };
        assert_eq!(document.edit("", |workbook| workbook.replace_all(sheet, None, &new, "5", 0.0)), Ok(1));
        assert_eq!(typed(&document, "A3"), "52");
        assert_eq!(find(&document, &FindOptions { format: Some(italic), ..options("") }), ["A3"]);
    }

    #[test]
    fn replaced_text_is_typed_in() {
        let mut document = document(&[("A1", "x1"), ("A2", "=B1+B1"), ("A3", "xx5x")]);
        let sheet = document.workbook().active_sheet;
        let count = document.edit("", |workbook| workbook.replace_all(sheet, None, &options("x"), "", 0.0)).unwrap();
        assert_eq!((count, shown(&document, "A1"), shown(&document, "A3")), (2, "1".into(), "5".into()));
        document.edit("", |workbook| workbook.replace_all(sheet, None, &options("b"), "C", 0.0)).unwrap();
        assert_eq!(typed(&document, "A2"), "=C1+C1");
        let none = document.edit("", |workbook| workbook.replace_all(sheet, None, &options("zz"), "", 0.0));
        assert_eq!(none, Err(EditError::NoData));
    }
}
