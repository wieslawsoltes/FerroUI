//! Links: formulas that read the cells of other workbooks.

use super::{EditError, Result};
use crate::address::RangeRef;
use crate::formula::{Expression, Formula, SheetPrefix};
use crate::store::CellStore;
use crate::value::{CellValue, ErrorKind};
use crate::workbook::{is_same_name, ExternalWorkbook, Workbook};
use crate::worksheet::SheetId;
use std::cell::RefCell;
use std::sync::Arc;

/// The name of the file at the end of a path or an address.
fn file_name(target: &str) -> &str {
    target.rsplit(['/', '\\']).next().unwrap_or(target)
}

/// The position of the link that a prefix has by its number.
fn link_of(prefix: &SheetPrefix) -> Option<usize> {
    prefix.workbook.as_ref()?.parse::<usize>().ok()?.checked_sub(1)
}

fn numbered(prefix: &SheetPrefix, at: usize) -> SheetPrefix {
    SheetPrefix { workbook: Some((at + 1).to_string().into()), ..prefix.clone() }
}

impl ExternalWorkbook {
    /// The path or address as a person writes it.
    pub fn shown_target(&self) -> String {
        let text = self.target.strip_prefix("file:///").unwrap_or(&self.target);
        let mut bytes = Vec::with_capacity(text.len());
        let mut rest = text.as_bytes();
        while let Some((&byte, after)) = rest.split_first() {
            let code = (byte == b'%').then(|| after.get(..2)).flatten();
            let code = code.and_then(|code| u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok());
            bytes.push(code.unwrap_or(byte));
            rest = if code.is_some() { &after[2..] } else { after };
        }
        String::from_utf8(bytes).unwrap_or_else(|_| text.to_owned())
    }

    fn sheet_mut(&mut self, name: &str) -> &mut CellStore {
        let at = self.sheets.iter().position(|(known, _)| is_same_name(known, name)).unwrap_or_else(|| {
            self.sheets.push((name.into(), CellStore::new()));
            self.sheets.len() - 1
        });
        &mut self.sheets[at].1
    }
}

impl Workbook {
    /// The place of the link to a workbook in [`Workbook::external`]. It is a new one where no
    /// formula has read that workbook before.
    pub fn link_to(&mut self, target: &str) -> usize {
        let is_path = file_name(target) != target;
        let is_same = |known: &ExternalWorkbook| {
            let shown = known.shown_target();
            is_same_name(if is_path { &shown } else { file_name(&shown) }, target)
        };
        self.external.iter().position(is_same).unwrap_or_else(|| {
            Arc::make_mut(&mut self.external).push(ExternalWorkbook { target: target.into(), ..Default::default() });
            self.external.len() - 1
        })
    }

    /// Writes the numbers of links into a formula that names other workbooks: `[Book2.xlsx]Sheet1!A1`.
    pub(super) fn link_formula(&mut self, formula: &mut Formula) {
        let mut names = Vec::new();
        formula.expression.visit(&mut |part| {
            let (Expression::Reference(crate::formula::Reference { sheet, .. }) | Expression::Name { sheet, .. }) = part else {
                return;
            };
            names.extend(sheet.as_ref().filter(|prefix| prefix.workbook.is_some() && link_of(prefix).is_none()).cloned());
        });
        if names.is_empty() {
            return;
        }
        for prefix in &names {
            let at = self.link_to(prefix.workbook.as_deref().unwrap_or_default());
            let link = &mut Arc::make_mut(&mut self.external)[at];
            for name in std::iter::once(&prefix.first).chain(&prefix.last).filter(|name| !name.is_empty()) {
                link.sheet_mut(name);
            }
        }
        formula.expression = formula.expression.map_sheets(&mut |prefix| {
            if prefix.workbook.is_none() || link_of(prefix).is_some() {
                return Some(prefix.clone());
            }
            Some(numbered(prefix, self.link_to(prefix.workbook.as_deref().unwrap_or_default())))
        });
    }

    /// A formula with the names of other workbooks in place of the numbers of their links. `None`
    /// where it has none.
    pub fn with_link_names(&self, expression: &Expression) -> Option<Expression> {
        if self.external.is_empty() {
            return None;
        }
        let mut is_changed = false;
        let named = expression.map_sheets(&mut |prefix| {
            let Some(link) = link_of(prefix).and_then(|at| self.external.get(at)).filter(|link| !link.target.is_empty()) else {
                return Some(prefix.clone());
            };
            is_changed = true;
            Some(SheetPrefix { workbook: Some(link.shown_target().into()), ..prefix.clone() })
        });
        is_changed.then_some(named)
    }

    /// Gives a link another workbook.
    pub fn change_link(&mut self, at: usize, target: &str) -> Result {
        let link = Arc::make_mut(&mut self.external).get_mut(at).ok_or(EditError::NoData)?;
        link.target = target.into();
        Ok(())
    }

    /// Replaces the formulas with a link by their values, and forgets the link.
    pub fn break_link(&mut self, at: usize) -> Result {
        if at >= self.external.len() {
            return Err(EditError::NoData);
        }
        let reads = |expression: &Expression| {
            let mut is_found = false;
            expression.visit(&mut |part| {
                if let Expression::Reference(crate::formula::Reference { sheet: Some(prefix), .. })
                | Expression::Name { sheet: Some(prefix), .. } = part
                {
                    is_found |= link_of(prefix) == Some(at);
                }
            });
            is_found
        };
        let ids: Vec<SheetId> = self.sheets().map(|sheet| sheet.id).collect();
        for id in ids {
            let mut found = Vec::new();
            if let Some(sheet) = self.sheet(id) {
                sheet.cells.for_each_formula(RangeRef::ALL, |cell, formula| {
                    if reads(&formula.expression) {
                        found.push(cell);
                    }
                });
            }
            if let Some(sheet) = self.sheet_mut(id).filter(|_| !found.is_empty()) {
                let mut spills = crate::worksheet::Worksheet::clone(sheet).spills;
                for cell in &found {
                    sheet.cells.set_formula(*cell, None);
                    Arc::make_mut(&mut spills).remove(cell);
                }
                sheet.spills = spills;
            }
        }
        // The numbers of the links behind it move. What still reads it, such as a name, has an error.
        self.map_formulas(|expression, _| {
            let mut is_changed = false;
            let new = expression.map_sheets(&mut |prefix| match link_of(prefix) {
                Some(own) if own == at => {
                    is_changed = true;
                    None
                }
                Some(own) if own > at => {
                    is_changed = true;
                    Some(numbered(prefix, own - 1))
                }
                _ => Some(prefix.clone()),
            });
            is_changed.then_some(new)
        });
        Arc::make_mut(&mut self.external).remove(at);
        Ok(())
    }

    /// Reads the cells of a linked workbook again that formulas use.
    pub fn update_link(&mut self, at: usize, from: &Self) -> Result {
        let wanted: RefCell<Vec<(Arc<str>, RangeRef)>> = RefCell::default();
        self.clone().map_formulas(|expression, _| {
            expression.for_each_reference(&mut |reference| {
                let Some(prefix) = reference.sheet.as_ref().filter(|prefix| link_of(prefix) == Some(at)) else { return };
                let mut wanted = wanted.borrow_mut();
                let own = (prefix.first.clone(), reference.area.range());
                if !wanted.contains(&own) {
                    wanted.push(own);
                }
            });
            None
        });
        let link = Arc::make_mut(&mut self.external).get_mut(at).ok_or(EditError::NoData)?;
        for (_, cells) in &mut link.sheets {
            *cells = CellStore::new();
        }
        // A shared formula states its first cell, and reads others for the cells behind it.
        for (name, range) in wanted.into_inner() {
            let cells = link.sheet_mut(&name);
            let Some(source) = from.sheet_named(&name) else {
                cells.set_value(range.start, &CellValue::Error(ErrorKind::Reference));
                continue;
            };
            let Some(used) = source.cells.used_range_in(range) else { continue };
            source.cells.for_each_by_row(used, |cell, view| cells.set_value(cell, &view.value.to_value()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;
    use crate::edit::Entry;
    use crate::CellRef;

    #[test]
    fn formulas_read_other_workbooks() {
        let mut other = Workbook::default();
        let sheet = other.active_sheet;
        for (cell, text) in [("A1", "5"), ("A2", "7"), ("B9", "1")] {
            let cell: CellRef = cell.parse().unwrap();
            other.enter(sheet, &[RangeRef::cell(cell)], cell, Entry { text, now: 0.0 }).unwrap();
        }
        let mut document = document(&[
            ("A1", "=SUM([Budget 2027.xlsx]Sheet1!A1:A5)*2"),
            ("A2", "='C:\\Data\\[Old.xlsx]Plan'!C3"),
            ("A3", "=A1+1"),
        ]);
        let sheet = document.workbook().active_sheet;
        let text = |document: &super::super::Document, at: &str| document.workbook().input_text(sheet, at.parse().unwrap());
        let value = |document: &super::super::Document, at: &str| {
            document.workbook().sheet(sheet).unwrap().cells.value(at.parse().unwrap()).to_string()
        };
        assert_eq!(
            document.workbook().external.iter().map(|link| &*link.target).collect::<Vec<_>>(),
            ["Budget 2027.xlsx", "C:\\Data\\Old.xlsx"]
        );
        assert_eq!(text(&document, "A1"), "=SUM('[Budget 2027.xlsx]Sheet1'!A1:A5)*2");
        assert_eq!(text(&document, "A2"), "='C:\\Data\\[Old.xlsx]Plan'!C3");
        assert_eq!(
            document.workbook().sheet(sheet).unwrap().cells.formula("A1".parse().unwrap()).unwrap().expression.to_string(),
            "SUM([1]Sheet1!A1:A5)*2"
        );
        document.edit("", |workbook| workbook.update_link(0, &other)).unwrap();
        assert_eq!((value(&document, "A1"), value(&document, "A3")), ("24".into(), "25".into()));
        document.edit("", |workbook| workbook.change_link(1, "New.xlsx")).unwrap();
        assert_eq!(text(&document, "A2"), "=[New.xlsx]Plan!C3");
        document.edit("", |workbook| workbook.break_link(0)).unwrap();
        assert_eq!(
            (text(&document, "A1"), text(&document, "A2"), text(&document, "A3")),
            ("24".into(), "=[New.xlsx]Plan!C3".into(), "=A1+1".into())
        );
        assert_eq!(document.workbook().external.len(), 1);
        document.undo();
        assert_eq!(
            (document.workbook().external.len(), text(&document, "A1")),
            (2, "=SUM('[Budget 2027.xlsx]Sheet1'!A1:A5)*2".into())
        );
    }
}
