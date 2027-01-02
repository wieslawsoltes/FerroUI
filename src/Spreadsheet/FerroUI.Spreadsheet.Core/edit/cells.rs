//! Typing into cells, clearing and merging them.

use super::{check_count, EditError, Result, MOST_CELLS};
use crate::address::{CellRef, RangeRef};
use crate::date::DateSystem;
use crate::formula::{Formula, FormulaKind};
use crate::input::parse_input;
use crate::store::{Cell, StyleId};
use crate::style::{Color, FontScheme, HorizontalAlignment, StyleChange, Underline};
use crate::value::CellValue;
use crate::workbook::Workbook;
use crate::worksheet::{Hyperlink, RichText, SheetId};
use std::sync::Arc;

/// A text that is typed in.
#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    pub text: &'a str,
    /// The time as the number of a date, which completes a date without a year.
    pub now: f64,
}

/// What of cells is cleared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clear {
    pub contents: bool,
    pub formats: bool,
    pub comments: bool,
    pub hyperlinks: bool,
}

impl Clear {
    pub const ALL: Self = Self { contents: true, formats: true, comments: true, hyperlinks: true };
    pub const CONTENTS: Self = Self { contents: true, formats: false, comments: false, hyperlinks: false };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Merge {
    /// The range is one cell.
    Cells,
    /// The range is one cell with its content in the middle.
    Center,
    /// Each row of the range is one cell.
    Across,
    /// Nothing in the range is merged any more.
    None,
}

impl Workbook {
    /// The year of a time.
    pub(crate) fn year_of(&self, now: f64) -> i32 {
        let number = now.floor() as i64;
        DateSystem::Date1900.date(number).map_or(2000, |date| date.year)
    }

    /// Puts a text into cells as if it was typed: a formula that begins with `=`, a number, a date,
    /// or a text. With several cells it goes into all of them, and a formula is for the cell `active`.
    pub fn enter(&mut self, sheet: SheetId, ranges: &[RangeRef], active: CellRef, entry: Entry<'_>) -> Result {
        let count: u64 = ranges.iter().map(RangeRef::cell_count).sum();
        check_count(count)?;
        if let [range] = ranges {
            if range.is_single_cell() && self.enter_in_pivot(sheet, range.start, entry.text)? {
                return Ok(());
            }
        }
        for range in ranges {
            self.editable(sheet, *range)?;
            self.drop_pivots(sheet, *range);
        }
        let is_formula = self.put(sheet, ranges, active, entry)?;
        self.complete_tables(sheet, RangeRef::cell(active), is_formula)
    }

    /// The same for cells that may be changed, without what follows from it for tables. The result
    /// tells whether the text is a formula.
    pub(crate) fn put(&mut self, sheet: SheetId, ranges: &[RangeRef], active: CellRef, entry: Entry<'_>) -> Result<bool> {
        let style = self.styles.get(self.style_id(sheet, active)).clone();
        let is_text = &*style.number_format == "@";
        let formula = if is_text { None } else { formula_in(entry.text, active)? };
        if let Some(mut formula) = formula {
            self.link_formula(&mut formula);
            // A cell without a format looks like those the formula reads.
            let format = self.format_of(&formula.expression, sheet, 0).filter(|_| &*style.number_format == "General");
            if let Some(format) = format {
                let change = StyleChange { number_format: Some(format), ..Default::default() };
                self.format_cells(sheet, ranges, &change)?;
            }
            // The cells share the formula, relative to the active one.
            let formula = Arc::new(formula);
            let sheet = self.sheet_mut(sheet).ok_or(crate::WorkbookError::UnknownSheet)?;
            for range in ranges {
                for cell in range.cells() {
                    if is_covered(sheet, cell) {
                        continue;
                    }
                    sheet.cells.set_cell(cell, Cell { style: sheet.cells.style(cell), ..Cell::default() });
                    sheet.cells.set_formula(cell, Some(formula.clone()));
                }
            }
            return Ok(true);
        }
        let is_percent = self.styles.number_format(self.style_id(sheet, active)).code().contains('%');
        let digits = |text: &str| text.trim().bytes().all(|byte| byte.is_ascii_digit() || b"+-.,".contains(&byte));
        let typed = if is_text {
            crate::input::TypedValue { value: CellValue::text(entry.text), format: None }
        } else if is_percent && !entry.text.trim().is_empty() && digits(entry.text) {
            // A number in a cell with percentages is one.
            parse_input(&format!("{}%", entry.text.trim()), self.dates, self.year_of(entry.now))
        } else {
            parse_input(entry.text, self.dates, self.year_of(entry.now))
        };
        let is_quoted = !is_text && entry.text.starts_with('\'');
        let link = (!is_text && !is_quoted).then(|| link_in(entry.text)).flatten();
        for range in ranges {
            for cell in range.cells() {
                let id = self.style_id(sheet, cell);
                let style = self.styles.get(id);
                let mut change = StyleChange::default();
                if let Some(format) = typed.format.as_deref().filter(|_| &*style.number_format == "General") {
                    change.number_format = Some(format.into());
                }
                let mut new = if change.is_empty() { id } else { Arc::make_mut(&mut self.styles).changed(id, &change) };
                new = self.with_quote(new, is_quoted);
                let Some(sheet) = self.sheet_mut(sheet) else { continue };
                if is_covered(sheet, cell) {
                    continue;
                }
                // A cell that only has the format of its row or column still has none of its own.
                let own = if new == id { sheet.cells.style(cell) } else { new };
                sheet.cells.set_cell(cell, Cell { value: typed.value.clone(), style: own, ..Cell::default() });
            }
        }
        if let (Some(target), [range]) = (link, ranges) {
            if range.is_single_cell() {
                self.set_hyperlink(
                    sheet,
                    Hyperlink { range: *range, target: Some(target.into()), location: None, tooltip: None, display: None },
                )?;
            }
        }
        Ok(false)
    }

    /// The number format that fits the result of a formula, where it is another than `General`.
    fn format_of(&self, expression: &crate::Expression, sheet: SheetId, depth: u32) -> Option<Arc<str>> {
        use crate::formula::{BinaryOperator, Expression};
        if depth > 32 {
            return None;
        }
        let of = |expression: &Expression| self.format_of(expression, sheet, depth + 1);
        let is_date = |format: &Arc<str>| crate::NumberFormat::parse(format).is_date();
        match expression {
            Expression::Reference(reference) => {
                let sheet = match &reference.sheet {
                    None => sheet,
                    Some(prefix) if prefix.workbook.is_none() => self.sheet_named(&prefix.first)?.id,
                    Some(_) => return None,
                };
                let format = self.styles.get(self.style_id(sheet, reference.area.range().start)).number_format.clone();
                (!matches!(&*format, "General" | "@")).then_some(format)
            }
            Expression::Parentheses(inner) | Expression::Unary(_, inner) => of(inner),
            Expression::Binary(operator, left, right) => {
                let (a, b) = (of(left), of(right));
                match operator {
                    // The days between two dates are no date.
                    BinaryOperator::Subtract if a.as_ref().is_some_and(is_date) && b.as_ref().is_some_and(is_date) => None,
                    BinaryOperator::Add | BinaryOperator::Subtract => a.or(b),
                    BinaryOperator::Multiply | BinaryOperator::Divide => {
                        let all = [a, b];
                        let is_plain = |format: &&Arc<str>| !format.contains('%') && !is_date(format);
                        let known = || all.iter().flatten();
                        let is_ratio = *operator == BinaryOperator::Divide && known().filter(is_plain).count() == 2;
                        known().find(is_plain).or_else(|| known().find(|format| !is_date(format))).filter(|_| !is_ratio).cloned()
                    }
                    _ => None,
                }
            }
            Expression::Call { name, arguments } => match &**name {
                "TODAY" | "DATE" => Some("m/d/yyyy".into()),
                "NOW" => Some("m/d/yyyy h:mm".into()),
                "TIME" => Some("h:mm AM/PM".into()),
                "PMT" | "IPMT" | "PPMT" | "PV" | "FV" | "NPV" | "SLN" | "SYD" | "DB" | "DDB" | "VDB" => {
                    Some("$#,##0.00_);[Red]($#,##0.00)".into())
                }
                "IRR" | "MIRR" | "RATE" => Some("0%".into()),
                "SUM" | "AVERAGE" | "MIN" | "MAX" | "ROUND" | "ROUNDUP" | "ROUNDDOWN" | "ABS" | "MEDIAN" | "MODE" | "SUMIF"
                | "LARGE" | "SMALL" | "PRODUCT" => arguments.first().and_then(of),
                "IF" | "SUBTOTAL" => arguments.get(1).and_then(of),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn with_quote(&mut self, id: StyleId, is_quoted: bool) -> StyleId {
        if self.styles.get(id).quote_prefix == is_quoted {
            return id;
        }
        let mut style = crate::style::CellStyle::clone(self.styles.get(id));
        style.quote_prefix = is_quoted;
        Arc::make_mut(&mut self.styles).add(style)
    }

    /// Puts a text with the fonts of its parts into a cell.
    pub fn enter_rich(&mut self, sheet: SheetId, cell: CellRef, text: &RichText) -> Result {
        let sheet = self.editable(sheet, RangeRef::cell(cell))?;
        let style = sheet.cells.style(cell);
        let value = CellValue::text(text.text.clone());
        sheet.cells.set_cell(cell, Cell { value, style, runs: text.runs.clone(), ..Cell::default() });
        Ok(())
    }

    /// Puts one formula for an array into a range: Ctrl+Shift+Enter.
    pub fn enter_array(&mut self, sheet: SheetId, range: RangeRef, text: &str) -> Result {
        check_count(range.cell_count())?;
        let mut formula = Formula::parse(text, range.start)?;
        formula.kind = FormulaKind::Array(range);
        self.link_formula(&mut formula);
        let sheet = self.editable(sheet, range)?;
        if sheet.merges.iter().any(|merge| merge.intersection(&range).is_some()) {
            return Err(EditError::Merged);
        }
        if sheet.tables.iter().any(|table| table.range.intersection(&range).is_some()) && !range.is_single_cell() {
            return Err(EditError::Overlap);
        }
        sheet.cells.clear_contents(range);
        sheet.cells.set_formula(range.start, Some(Arc::new(formula)));
        Ok(())
    }

    /// The text in the formula bar for a cell.
    pub fn input_text(&self, sheet: SheetId, cell: CellRef) -> String {
        let Some(worksheet) = self.sheet(sheet) else { return String::new() };
        if let Some(formula) = worksheet.cells.formula(cell) {
            if let Some(expression) = self.with_link_names(&formula.expression) {
                return format!("={}", Formula { expression, ..Formula::clone(formula) }.text(cell));
            }
            return format!("={}", formula.text(cell));
        }
        let value = worksheet.cells.value(cell);
        let style = self.styles.get(worksheet.style(cell));
        match &value {
            CellValue::Number(number) => self.number_as_typed(*number, worksheet.style(cell)),
            CellValue::Text(text) if style.quote_prefix => format!("'{text}"),
            value => value.to_string(),
        }
    }

    /// A number as it is edited: a date as a date, a percentage as one, and others with all digits.
    fn number_as_typed(&self, number: f64, style: StyleId) -> String {
        let format = self.styles.number_format(style);
        if format.is_date() {
            let has_day = number >= 1.0;
            let has_time = number.fract() != 0.0;
            let code = match (has_day, has_time) {
                (true, true) => "m/d/yyyy h:mm:ss AM/PM",
                (true, false) => "m/d/yyyy",
                (false, _) => "h:mm:ss AM/PM",
            };
            let text = crate::NumberFormat::parse(code).format(&CellValue::Number(number), self.dates).text;
            return text;
        }
        let text = crate::calc::number_text(number);
        if format.code().contains('%') && number.is_finite() {
            return format!("{}%", crate::calc::number_text(crate::calc::round_to_15_digits(number * 100.0)));
        }
        text
    }

    /// The text that a cell shows in a column that is wide enough.
    pub fn shown_text(&self, sheet: SheetId, cell: CellRef) -> String {
        let Some(sheet) = self.sheet(sheet) else { return String::new() };
        let value = sheet.cells.value(cell);
        if matches!(value, CellValue::Empty) {
            return String::new();
        }
        self.styles.number_format(sheet.style(cell)).format(&value, self.dates).text
    }

    /// Clears cells.
    pub fn clear(&mut self, sheet: SheetId, ranges: &[RangeRef], what: Clear) -> Result {
        for range in ranges {
            if what.formats {
                self.allowed(sheet, |protection| protection.format_cells)?;
            }
            let sheet = if what.contents {
                self.editable(sheet, *range)?;
                self.drop_pivots(sheet, *range);
                self.sheet_mut(sheet).ok_or(crate::WorkbookError::UnknownSheet)?
            } else {
                self.sheet_mut(sheet).ok_or(crate::WorkbookError::UnknownSheet)?
            };
            if what.contents && what.formats {
                sheet.cells.clear(*range);
            } else if what.contents {
                sheet.cells.clear_contents(*range);
            } else if what.formats {
                sheet.cells.map_styles(*range, |_| StyleId::default());
            }
            if what.formats {
                if range.is_whole_columns() {
                    Arc::make_mut(&mut sheet.columns).change(range.start.column, range.end.column, |entry| entry.style = None);
                }
                if range.is_whole_rows() {
                    Arc::make_mut(&mut sheet.rows).change(range.start.row, range.end.row, |entry| entry.style = None);
                }
                super::ranged::cut_out(&mut sheet.conditional_formats, *range);
                // Cells in the middle of a formatted row or column need a format to have none.
                let merges = sheet.merges.iter().any(|merge| range.contains_range(merge));
                if merges {
                    Arc::make_mut(&mut sheet.merges).retain(|merge| !range.contains_range(merge));
                }
            }
            if what.comments && !sheet.comments.is_empty() {
                Arc::make_mut(&mut sheet.comments).retain(|cell, _| !range.contains(*cell));
            }
            if what.hyperlinks && sheet.hyperlinks.iter().any(|link| range.contains_range(&link.range)) {
                Arc::make_mut(&mut sheet.hyperlinks).retain(|link| !range.contains_range(&link.range));
            }
        }
        Ok(())
    }

    /// Merges the cells of a range, or takes them apart. The first content stays.
    pub fn merge(&mut self, sheet: SheetId, range: RangeRef, merge: Merge) -> Result {
        self.allowed(sheet, |protection| protection.format_cells)?;
        let worksheet = self.editable(sheet, range)?;
        let tables = &worksheet.tables;
        if merge != Merge::None && tables.iter().any(|table| table.range.intersection(&range).is_some()) {
            return Err(EditError::Overlap);
        }
        let range = worksheet.expanded_to_merges(range);
        Arc::make_mut(&mut worksheet.merges).retain(|known| !range.contains_range(known));
        if merge == Merge::None {
            return Ok(());
        }
        let parts: Vec<RangeRef> = if merge == Merge::Across {
            let used = worksheet.cells.used_range().map_or(0, |used| used.end.row);
            let last = range.end.row.min(used.max(range.start.row + 10_000));
            let row = |row| RangeRef::new(CellRef::new(row, range.start.column), CellRef::new(row, range.end.column));
            (range.start.row..=last).map(row).collect()
        } else {
            vec![range]
        };
        for part in parts.iter().filter(|part| !part.is_single_cell()) {
            let mut first = None;
            worksheet.cells.for_each_by_row(*part, |cell, content| {
                let has_content = content.formula.is_some() || !matches!(content.value.to_value(), CellValue::Empty);
                if first.is_none() && has_content {
                    first = Some(cell);
                }
            });
            let content = first.map(|cell| (cell, worksheet.cells.cell(cell)));
            let style = worksheet.style(part.start);
            worksheet.cells.clear_contents(*part);
            if let Some((from, mut content)) = content {
                if from != part.start {
                    content.formula =
                        content.formula.map(|formula| Arc::new(Formula::new(formula.at(from), part.start, formula.kind)));
                }
                content.style = style;
                worksheet.cells.set_cell(part.start, content);
            }
            Arc::make_mut(&mut worksheet.merges).push(*part);
        }
        // All cells of a merged one look like the first. The borders at its edges stay.
        let change =
            StyleChange { horizontal: (merge == Merge::Center).then_some(HorizontalAlignment::Center), ..Default::default() };
        for part in parts {
            let style = self.style_id(sheet, part.start);
            let style = Arc::make_mut(&mut self.styles).changed(style, &change);
            self.fill_style(sheet, part, style);
        }
        Ok(())
    }

    /// Gives the cells of a merged range the style of the first, with their own borders.
    fn fill_style(&mut self, sheet: SheetId, range: RangeRef, style: StyleId) {
        if range.cell_count() > MOST_CELLS {
            return;
        }
        let model = self.styles.get(style).clone();
        for cell in range.cells() {
            let own = self.styles.get(self.style_id(sheet, cell)).borders;
            let id = if own == model.borders {
                style
            } else {
                let style = crate::style::CellStyle { borders: own, ..crate::style::CellStyle::clone(&model) };
                Arc::make_mut(&mut self.styles).add(style)
            };
            if let Some(sheet) = self.sheet_mut(sheet) {
                sheet.cells.set_style(cell, id);
            }
        }
    }

    /// Adds a link, in the place of those in its range. Its cells look like a link.
    pub fn set_hyperlink(&mut self, sheet: SheetId, link: Hyperlink) -> Result {
        self.allowed(sheet, |protection| protection.insert_hyperlinks)?;
        let range = link.range;
        let worksheet = self.sheet_mut(sheet).ok_or(crate::WorkbookError::UnknownSheet)?;
        let links = Arc::make_mut(&mut worksheet.hyperlinks);
        links.retain(|known| !range.contains_range(&known.range));
        links.push(link);
        let look = StyleChange {
            font_color: Some(Color::theme(10, 0.0)),
            underline: Some(Underline::Single),
            font_scheme: Some(FontScheme::Minor),
            ..Default::default()
        };
        self.format_cells(sheet, &[range], &look)
    }

    /// Takes links away with the look of a link.
    pub fn remove_hyperlinks(&mut self, sheet: SheetId, ranges: &[RangeRef]) -> Result {
        self.allowed(sheet, |protection| protection.insert_hyperlinks)?;
        let worksheet = self.sheet_mut(sheet).ok_or(crate::WorkbookError::UnknownSheet)?;
        let is_in = |link: &Hyperlink| ranges.iter().any(|range| range.intersection(&link.range).is_some());
        let removed: Vec<RangeRef> = worksheet.hyperlinks.iter().filter(|link| is_in(link)).map(|link| link.range).collect();
        Arc::make_mut(&mut worksheet.hyperlinks).retain(|link| !is_in(link));
        let look = StyleChange { font_color: Some(Color::theme(1, 0.0)), underline: Some(Underline::None), ..Default::default() };
        self.format_cells(sheet, &removed, &look)
    }
}

/// Whether a cell is under a merged one, where it has no content.
pub(super) fn is_covered(sheet: &crate::Worksheet, cell: CellRef) -> bool {
    !sheet.merges.is_empty() && sheet.merge_at(cell).is_some_and(|merge| merge.start != cell)
}

/// The formula in a typed text. `+` and `-` begin one, too, unless a number follows.
fn formula_in(text: &str, cell: CellRef) -> Result<Option<Formula>> {
    let trimmed = text.trim_start();
    if let Some(rest) = trimmed.strip_prefix('=') {
        // A lone `=` is a text.
        return if rest.trim().is_empty() { Ok(None) } else { Ok(Some(Formula::parse(trimmed, cell)?)) };
    }
    let Some(rest) = trimmed.strip_prefix(['+', '-', '@']) else { return Ok(None) };
    if rest.trim().is_empty() || crate::input::parse_number(trimmed, DateSystem::Date1900, 2000).is_some() {
        return Ok(None);
    }
    let text = if trimmed.starts_with('-') { trimmed } else { rest };
    // Where it is no formula, it is a text such as `- item`.
    Ok(Formula::parse(&format!("={text}"), cell)
        .ok()
        .filter(|formula| !matches!(formula.expression, crate::Expression::Name { .. }) && !trimmed.starts_with("- ")))
}

/// The address in a typed text that is one.
fn link_in(text: &str) -> Option<String> {
    let text = text.trim();
    if text.len() > 2_000 || text.contains(char::is_whitespace) {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let is_url = ["http://", "https://", "ftp://", "mailto:", "file://"]
        .iter()
        .any(|scheme| lower.starts_with(scheme) && lower.len() > scheme.len());
    if is_url {
        return Some(text.to_owned());
    }
    if lower.starts_with("www.") && lower.len() > 5 {
        return Some(format!("http://{text}"));
    }
    let (name, host) = text.split_once('@')?;
    let is_plain =
        |text: &str| !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'));
    let has_dot = host.contains('.') && !host.starts_with('.') && !host.ends_with('.');
    (is_plain(name) && is_plain(host) && has_dot).then(|| format!("mailto:{text}"))
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    #[test]
    fn a_typed_text_is_what_it_looks_like() {
        let document = document(&[
            ("A1", "12.5"),
            ("A2", "3/14/2026"),
            ("A3", "25%"),
            ("A4", "'007"),
            ("A5", "=A1*2"),
            ("A6", "+A1+1"),
            ("A7", "-A1"),
            ("A8", "- item"),
            ("A9", "="),
        ]);
        assert_eq!(shown_all(&document, "A1:A9"), ["12.5", "3/14/2026", "25%", "007", "25", "13.5", "-12.5", "- item", "="]);
        assert_eq!(
            ["A1", "A2", "A3", "A4", "A5", "A6", "A7"].map(|at| typed(&document, at)),
            ["12.5", "3/14/2026", "25%", "'007", "=A1*2", "=A1+1", "=-A1"],
        );
    }

    #[test]
    fn a_formula_looks_like_what_it_reads() {
        let document = document(&[
            ("A1", "50%"),
            ("A2", "$2.50"),
            ("A3", "1/5/2026"),
            ("B1", "=A1*2"),
            ("B2", "=A1*A2"),
            ("B3", "=A3+1"),
            ("B4", "=A3-A3"),
            ("B5", "=SUM(A2:A2)"),
            ("B6", "=LEN(A2)"),
        ]);
        assert_eq!(shown_all(&document, "B1:B6"), ["100%", "$1.25 ", "1/6/2026", "0", "$2.50 ", "3"]);
    }

    #[test]
    fn a_number_in_a_cell_with_percentages_is_one() {
        let mut document = document(&[("A1", "5%")]);
        type_in(&mut document, "A1", "40").unwrap();
        assert_eq!((shown(&document, "A1"), typed(&document, "A1")), ("40%".into(), "40%".into()));
    }

    #[test]
    fn several_cells_get_the_formula_for_their_place() {
        let mut document = document(&[("A1", "1"), ("A2", "2"), ("A3", "3")]);
        type_in(&mut document, "B1:B3", "=A1*10").unwrap();
        assert_eq!(shown_all(&document, "B1:B3"), ["10", "20", "30"]);
        assert_eq!(typed(&document, "B3"), "=A3*10");
    }

    #[test]
    fn an_array_changes_only_as_a_whole() {
        let mut document = document(&[("A1", "1"), ("A2", "2")]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.enter_array(sheet, range("B1:B2"), "=A1:A2*2")).unwrap();
        assert_eq!(shown_all(&document, "B1:B2"), ["2", "4"]);
        assert_eq!(type_in(&mut document, "B2", "7"), Err(EditError::PartOfArray));
        document.edit("", |workbook| workbook.clear(sheet, &[range("B1:B3")], Clear::CONTENTS)).unwrap();
        assert_eq!(shown_all(&document, "B1:B2"), ["", ""]);
    }

    #[test]
    fn merged_cells_keep_the_first_content() {
        let mut document = document(&[("B1", "=C5"), ("B2", "x"), ("C5", "9")]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.merge(sheet, range("A1:B2"), Merge::Center)).unwrap();
        assert_eq!(
            (typed(&document, "A1"), shown(&document, "A1"), shown(&document, "B2")),
            ("=C5".into(), "9".into(), String::new())
        );
        let style = document.workbook().style_id(sheet, cell("B2"));
        assert_eq!(document.workbook().styles.get(style).alignment.horizontal, HorizontalAlignment::Center);
        document.edit("", |workbook| workbook.merge(sheet, range("A1"), Merge::None)).unwrap();
        assert!(document.workbook().sheet(sheet).unwrap().merges.is_empty());
        document.edit("", |workbook| workbook.merge(sheet, range("D1:E3"), Merge::Across)).unwrap();
        assert_eq!(document.workbook().sheet(sheet).unwrap().merges.len(), 3);
    }

    #[test]
    fn addresses_become_links() {
        let document = document(&[("A1", "www.example.org"), ("A2", "someone@example.org"), ("A3", "a@b")]);
        let links = &document.workbook().active().unwrap().hyperlinks;
        let targets: Vec<_> = links.iter().map(|link| link.target.as_deref().unwrap()).collect();
        assert_eq!(targets, ["http://www.example.org", "mailto:someone@example.org"]);
    }
}
