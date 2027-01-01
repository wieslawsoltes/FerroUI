//! The cells of a worksheet part (`sheetData`), which is most of what a large file has.

use crate::strings::{element_text, is_shared, read_rich_text, SharedStrings, StringNumbers};
use crate::text::{encode_text, parse_cell, parse_flag, push_integer, push_number, read_formula};
use ferroui_openxml::xml::{escape_text, Reader};
use ferroui_openxml::Result;
use ferroui_spreadsheet_core::calc::{can_be_array_with, legacy_form};
use ferroui_spreadsheet_core::formula::Spacing;
use ferroui_spreadsheet_core::worksheet::AxisEntry;
use ferroui_spreadsheet_core::{
    Cell, CellRef, CellValue, CellView, DateSystem, Expression, Formula, FormulaKind, RangeRef, StyleId, ValueView, Worksheet,
    MAX_COLUMNS, MAX_ROWS,
};
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// What the cells of a file refer to.
pub(crate) struct CellContext<'a> {
    pub strings: &'a SharedStrings,
    /// For each `cm` from 1 on, whether it marks the formula of a dynamic array.
    pub dynamic: &'a [bool],
    /// The default format as one that a cell has itself: it covers the format of its row.
    pub plain: StyleId,
    /// Whether the formula of a name can result in more than one value.
    pub is_array_name: &'a (dyn Fn(&str) -> bool + Sync),
    pub dates: DateSystem,
}

/// What cells have beside the model.
#[derive(Clone, Debug, Default)]
pub(crate) struct CellExtras {
    /// The `vm` of cells whose value stands for more, such as a picture in a cell, with that value.
    pub values: BTreeMap<CellRef, (u32, CellValue)>,
    pub uses_plain: bool,
}

/// The formulas that later cells can share.
#[derive(Default)]
struct Formulas {
    shared: FxHashMap<u32, Arc<Formula>>,
    /// The last formula of each column.
    above: Vec<Option<Arc<Formula>>>,
    left: Option<Arc<Formula>>,
}

impl Formulas {
    /// The formula, as the one of the cell above or to the left where it is a copy of it.
    fn share(&mut self, cell: CellRef, expression: Expression, kind: FormulaKind, spacing: Option<Arc<Spacing>>) -> Arc<Formula> {
        let is_same = |known: &Arc<Formula>| {
            let (rows, columns) = known.offset(cell);
            known.kind == kind && known.spacing == spacing && expression.is_copy_of(&known.expression, rows, columns)
        };
        let can_share = matches!(kind, FormulaKind::Single | FormulaKind::Dynamic);
        let above = self.above.get(cell.column as usize).and_then(Option::as_ref);
        let known = [above, self.left.as_ref()].into_iter().flatten().find(|known| can_share && is_same(known)).cloned();
        let formula = known.unwrap_or_else(|| Arc::new(Formula { expression, origin: cell, kind, spacing }));
        self.remember(cell, &formula);
        formula
    }

    fn remember(&mut self, cell: CellRef, formula: &Arc<Formula>) {
        let column = cell.column as usize;
        if self.above.len() <= column {
            self.above.resize(column + 1, None);
        }
        self.above[column] = Some(formula.clone());
        self.left = Some(formula.clone());
    }
}

/// Reads the rows of the `sheetData` just started.
pub(crate) fn read_cells(reader: &mut Reader, sheet: &mut Worksheet, context: &CellContext) -> Result<CellExtras> {
    let mut extras = CellExtras::default();
    let mut formulas = Formulas::default();
    let rows = Arc::make_mut(&mut sheet.rows);
    let spills = Arc::make_mut(&mut sheet.spills);
    let default = AxisEntry { is_hidden: rows.is_hidden_by_default, ..Default::default() };
    let mut pending: Option<(u32, u32, AxisEntry)> = None;
    let mut next_row = 0;
    // The columns with a format, which a cell without one does not have.
    let formatted: Vec<(u32, u32)> =
        sheet.columns.spans().filter(|(_, _, entry)| entry.style.is_some()).map(|(first, last, _)| (first, last)).collect();
    let has_format = |column: u32| formatted.iter().any(|(first, last)| (*first..=*last).contains(&column));
    while let Some(child) = reader.next_child()? {
        if child.local != "row" {
            reader.skip_element()?;
            continue;
        }
        let number = |name: &str| reader.raw_attr(name).and_then(|value| value.trim().parse::<u32>().ok());
        let flag = |name: &str| reader.raw_attr(name).is_some_and(parse_flag);
        let row = number("r").and_then(|row| row.checked_sub(1)).unwrap_or(next_row);
        if row >= MAX_ROWS {
            reader.skip_element()?;
            continue;
        }
        next_row = row + 1;
        let style = number("s").filter(|_| flag("customFormat")).map(StyleId);
        let style = match style {
            Some(StyleId(0)) if !formatted.is_empty() => {
                extras.uses_plain = true;
                Some(context.plain)
            }
            style => style.filter(|style| *style != StyleId(0)),
        };
        let entry = AxisEntry {
            size: reader.raw_attr("ht").and_then(|height| height.parse().ok()).filter(|height: &f64| height.is_finite()),
            is_custom_size: flag("customHeight"),
            is_hidden: flag("hidden"),
            outline_level: number("outlineLevel").unwrap_or(0).min(7) as u8,
            is_collapsed: flag("collapsed"),
            style,
        };
        match &mut pending {
            Some((_, last, before)) if *last + 1 == row && *before == entry => *last = row,
            _ => {
                if let Some((first, last, entry)) = pending.take() {
                    rows.set(first, last, entry);
                }
                if entry != default {
                    pending = Some((row, row, entry));
                }
            }
        }
        formulas.left = None;
        let mut next_column = 0;
        while let Some(child) = reader.next_child()? {
            if child.local != "c" {
                reader.skip_element()?;
                continue;
            }
            let at = reader.raw_attr("r").and_then(parse_cell).unwrap_or(CellRef::new(row, next_column));
            if at.column >= MAX_COLUMNS {
                reader.skip_element()?;
                continue;
            }
            let at = CellRef::new(row, at.column);
            next_column = at.column + 1;
            let mut cell = read_cell(reader, at, context, &mut formulas, spills, &mut extras)?;
            if cell.style == StyleId(0) && (style.is_some() || has_format(at.column)) {
                cell.style = context.plain;
                extras.uses_plain = true;
            }
            sheet.cells.set_cell(at, cell);
        }
    }
    if let Some((first, last, entry)) = pending {
        rows.set(first, last, entry);
    }
    Ok(extras)
}

fn read_cell(
    reader: &mut Reader,
    at: CellRef,
    context: &CellContext,
    formulas: &mut Formulas,
    spills: &mut BTreeMap<CellRef, RangeRef>,
    extras: &mut CellExtras,
) -> Result<Cell> {
    let number = |name: &str| reader.raw_attr(name).and_then(|value| value.parse::<u32>().ok());
    let kind = reader.raw_attr("t").unwrap_or("n");
    let mut cell = Cell { style: StyleId(number("s").unwrap_or(0)), ..Default::default() };
    let is_dynamic = number("cm").is_some_and(|cm| {
        cm.checked_sub(1).and_then(|cm| context.dynamic.get(cm as usize)).copied().unwrap_or(false)
    });
    let value_metadata = number("vm");
    while let Some(child) = reader.next_child()? {
        match child.local {
            "v" if kind == "str" => cell.value = CellValue::Text(element_text(reader)?),
            "v" => {
                let text = reader.text_content()?;
                let text = text.trim();
                cell.value = match kind {
                    "s" => match text.parse::<usize>().ok().and_then(|number| context.strings.items.get(number)) {
                        Some(item) => {
                            cell.runs = item.runs.clone();
                            CellValue::Text(item.text.clone())
                        }
                        None => CellValue::Empty,
                    },
                    "b" => CellValue::Boolean(parse_flag(text)),
                    "e" => text.parse().map_or(CellValue::Empty, CellValue::Error),
                    "d" => parse_iso_date(text, context.dates).map_or_else(|| CellValue::text(text), CellValue::Number),
                    "inlineStr" => CellValue::text(text),
                    _ => match text.parse::<f64>() {
                        Ok(number) if number.is_finite() => CellValue::Number(number),
                        _ => CellValue::Empty,
                    },
                };
            }
            "f" => cell.formula = read_cell_formula(reader, at, context, is_dynamic, formulas, spills)?,
            "is" => {
                let text = read_rich_text(&reader.read_element()?);
                cell.value = CellValue::Text(text.text);
                cell.runs = text.runs;
            }
            _ => reader.skip_element()?,
        }
    }
    if let Some(vm) = value_metadata {
        extras.values.insert(at, (vm, cell.value.clone()));
    }
    Ok(cell)
}

fn read_cell_formula(
    reader: &mut Reader,
    at: CellRef,
    context: &CellContext,
    is_dynamic: bool,
    formulas: &mut Formulas,
    spills: &mut BTreeMap<CellRef, RangeRef>,
) -> Result<Option<Arc<Formula>>> {
    let kind = reader.raw_attr("t").unwrap_or("normal");
    let range = reader.raw_attr("ref").and_then(|range| range.parse::<RangeRef>().ok());
    let group = reader.raw_attr("si").and_then(|group| group.parse::<u32>().ok());
    let cell = |name: &str| reader.raw_attr(name).and_then(parse_cell);
    if kind == "dataTable" {
        let flag = |name: &str| reader.raw_attr(name).is_some_and(parse_flag);
        let (first, second) = (cell("r1"), cell("r2"));
        let (row_input, column_input) = match (flag("dt2D"), flag("dtr")) {
            (true, _) => (first, second),
            (false, true) => (first, None),
            (false, false) => (None, first),
        };
        reader.skip_element()?;
        let Some(range) = range.filter(|range| range.start == at) else { return Ok(None) };
        spills.insert(at, range);
        let kind = FormulaKind::DataTable { range, row_input, column_input };
        return Ok(Some(Arc::new(Formula::new(Expression::Missing, at, kind))));
    }
    let text = reader.text_content()?;
    let text = text.trim();
    let text = text.strip_prefix('=').unwrap_or(text);
    if kind == "shared" {
        if let (true, Some(known)) = (text.is_empty(), group.and_then(|group| formulas.shared.get(&group))) {
            let known = known.clone();
            formulas.remember(at, &known);
            return Ok(Some(known));
        }
    }
    if text.is_empty() {
        return Ok(None);
    }
    let text = crate::text::decode_text(text);
    let expression = read_formula(&text);
    let spacing = Spacing::of(&text, &expression);
    if let ("array", Some(range)) = (kind, range) {
        let range = if range.contains(at) { range } else { RangeRef::cell(at) };
        let range = RangeRef::new(at, range.end);
        if range.cell_count() > 1 || !is_dynamic {
            spills.insert(at, range);
        }
        let kind = if is_dynamic { FormulaKind::Dynamic } else { FormulaKind::Array(range) };
        return Ok(Some(Arc::new(Formula { expression, origin: at, kind, spacing })));
    }
    // Without an array it is calculated with one value of each range, where it has ranges.
    let is_single = can_be_array_with(&expression, context.is_array_name);
    let plain = if is_single { FormulaKind::Single } else { FormulaKind::Dynamic };
    let formula = formulas.share(at, expression, plain, spacing);
    if let ("shared", Some(group)) = (kind, group) {
        formulas.shared.insert(group, formula.clone());
    }
    Ok(Some(formula))
}

/// The serial number of a date such as `2026-03-01T12:30:00`.
pub(crate) fn parse_iso_date(text: &str, dates: DateSystem) -> Option<f64> {
    let text = text.strip_suffix('Z').unwrap_or(text);
    let (date, time) = match text.split_once('T') {
        Some((date, time)) => (Some(date), Some(time)),
        None if text.contains(':') => (None, Some(text)),
        None => (Some(text), None),
    };
    let day = match date {
        Some(date) => {
            let mut parts = date.splitn(3, '-').map(str::parse::<i32>);
            let (year, month, day) = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?);
            dates.day(year, month, day)? as f64
        }
        None => 0.0,
    };
    let Some(time) = time else { return Some(day) };
    let mut seconds = 0.0;
    for (part, unit) in time.splitn(3, ':').zip([3600.0, 60.0, 1.0]) {
        seconds += part.parse::<f64>().ok()? * unit;
    }
    Some(day + seconds / 86_400.0)
}

/// Cells that are written with one shared formula.
struct Group {
    range: RangeRef,
    count: u32,
    is_sharable: bool,
    /// The number in the file, once the first of its cells was written.
    number: Option<u32>,
}

/// Whether every reader takes a formula as a shared one: it names no other worksheet, table or name.
fn is_sharable(formula: &Formula) -> bool {
    if !matches!(formula.kind, FormulaKind::Single | FormulaKind::Dynamic) {
        return false;
    }
    let mut is_simple = true;
    formula.expression.visit(&mut |part| {
        is_simple &= match part {
            Expression::Reference(reference) => reference.sheet.is_none(),
            Expression::Number(_)
            | Expression::Text(_)
            | Expression::Boolean(_)
            | Expression::Missing
            | Expression::Unary(..)
            | Expression::Binary(..)
            | Expression::Percent(_)
            | Expression::Parentheses(_)
            | Expression::Call { .. } => true,
            _ => false,
        };
    });
    is_simple
}

pub(crate) struct CellWriter<'a> {
    pub strings: &'a StringNumbers,
    /// The `cm` of dynamic arrays, and whether there are any.
    pub dynamic: u32,
    pub uses_dynamic: &'a AtomicBool,
    pub values: &'a BTreeMap<CellRef, (u32, CellValue)>,
    /// Whether the formula of a name can result in more than one value.
    pub is_array_name: &'a (dyn Fn(&str) -> bool + Sync),
}

impl CellWriter<'_> {
    /// Writes the rows of a worksheet.
    pub fn write(&self, sheet: &Worksheet, out: &mut Vec<u8>) {
        let mut groups: FxHashMap<*const Formula, Group> = FxHashMap::default();
        sheet.cells.for_each_formula(RangeRef::ALL, |cell, formula| {
            if Arc::strong_count(formula) > 1 {
                groups
                    .entry(Arc::as_ptr(formula))
                    .and_modify(|group| {
                        group.range = group.range.union(&RangeRef::cell(cell));
                        group.count += 1;
                    })
                    .or_insert_with(|| {
                        let is_sharable = is_sharable(formula);
                        Group { range: RangeRef::cell(cell), count: 1, is_sharable, number: None }
                    });
            }
        });
        // The text of a shared formula is at the first cell of its range.
        groups.retain(|&formula, group| {
            let first = sheet.cells.formula(group.range.start);
            group.count > 1 && group.is_sharable && first.is_some_and(|first| Arc::as_ptr(first) == formula)
        });
        let mut next_group = 0;
        let mut entries = sheet.rows.spans().map(|(first, last, entry)| (first, last, *entry)).peekable();
        // The first row that is not written yet, and whether a row is open.
        let mut next_row = 0;
        let mut open: Option<u32> = None;
        sheet.cells.for_each_by_row(RangeRef::ALL, |at, cell| {
            if open != Some(at.row) {
                if open.is_some() {
                    out.extend_from_slice(b"</row>");
                }
                let entry = write_rows(out, &mut entries, next_row, Some(at.row));
                start_row(out, at.row, &entry.unwrap_or_default());
                out.push(b'>');
                open = Some(at.row);
                next_row = at.row + 1;
            }
            self.write_cell(out, sheet, at, &cell, &mut groups, &mut next_group);
        });
        if open.is_some() {
            out.extend_from_slice(b"</row>");
        }
        write_rows(out, &mut entries, next_row, None);
    }

    fn write_cell(
        &self,
        out: &mut Vec<u8>,
        sheet: &Worksheet,
        at: CellRef,
        cell: &CellView<'_>,
        groups: &mut FxHashMap<*const Formula, Group>,
        next_group: &mut u32,
    ) {
        out.extend_from_slice(b"<c r=\"");
        push_cell(out, at);
        out.push(b'"');
        if cell.style != StyleId(0) {
            attribute(out, b"s", cell.style.0);
        }
        let has_formula = cell.formula.is_some();
        let kind: &[u8] = match &cell.value {
            ValueView::Text(_) if is_shared(&cell.value, has_formula) => b" t=\"s\"",
            ValueView::Text(_) => b" t=\"str\"",
            ValueView::Boolean(_) => b" t=\"b\"",
            ValueView::Error(_) => b" t=\"e\"",
            ValueView::Number(_) | ValueView::Empty => b"",
        };
        out.extend_from_slice(kind);
        let dynamic = cell.formula.filter(|formula| formula.kind == FormulaKind::Dynamic && self.is_array(sheet, at, formula));
        if dynamic.is_some() {
            self.uses_dynamic.store(true, Ordering::Relaxed);
            attribute(out, b"cm", self.dynamic);
        }
        if let Some((vm, _)) = self.values.get(&at).filter(|(_, value)| *value == cell.value.to_value()) {
            attribute(out, b"vm", *vm);
        }
        if !has_formula && matches!(cell.value, ValueView::Empty) {
            out.extend_from_slice(b"/>");
            return;
        }
        out.push(b'>');
        if let Some(formula) = cell.formula {
            self.write_formula(out, sheet, at, formula, dynamic.is_some(), groups, next_group);
        }
        match cell.value {
            ValueView::Empty => {}
            ValueView::Number(number) => {
                out.extend_from_slice(b"<v>");
                push_number(out, number);
                out.extend_from_slice(b"</v>");
            }
            ValueView::Text(text) => {
                out.extend_from_slice(b"<v>");
                if has_formula {
                    escape_text(out, &encode_text(text));
                } else {
                    push_integer(out, u64::from(self.strings.get(text, cell.runs)));
                }
                out.extend_from_slice(b"</v>");
            }
            ValueView::Boolean(value) => out.extend_from_slice(if value { b"<v>1</v>" } else { b"<v>0</v>" }),
            ValueView::Error(error) => {
                out.extend_from_slice(b"<v>");
                escape_text(out, error.text());
                out.extend_from_slice(b"</v>");
            }
        }
        out.extend_from_slice(b"</c>");
    }

    fn is_array(&self, sheet: &Worksheet, at: CellRef, formula: &Formula) -> bool {
        sheet.spills.contains_key(&at) || can_be_array_with(&formula.expression, self.is_array_name)
    }

    #[allow(clippy::too_many_arguments)] // What the cells of a worksheet share is borrowed in several parts.
    fn write_formula(
        &self,
        out: &mut Vec<u8>,
        sheet: &Worksheet,
        at: CellRef,
        formula: &Arc<Formula>,
        is_dynamic: bool,
        groups: &mut FxHashMap<*const Formula, Group>,
        next_group: &mut u32,
    ) {
        let text = |out: &mut Vec<u8>, expression: &Expression| {
            escape_text(out, &encode_text(&formula.with_spacing(expression.to_file_text())));
            out.extend_from_slice(b"</f>");
        };
        let array = match formula.kind {
            FormulaKind::DataTable { range, row_input, column_input } => {
                out.extend_from_slice(b"<f t=\"dataTable\" ref=\"");
                push_range(out, range);
                out.push(b'"');
                let (first, second) = if row_input.is_some() { (row_input, column_input) } else { (column_input, None) };
                if row_input.is_some() && column_input.is_some() {
                    out.extend_from_slice(b" dt2D=\"1\" dtr=\"1\"");
                } else if row_input.is_some() {
                    out.extend_from_slice(b" dtr=\"1\"");
                }
                for (name, input) in [(b" r1=\"", first), (b" r2=\"", second)] {
                    if let Some(input) = input {
                        out.extend_from_slice(name);
                        push_cell(out, input);
                        out.push(b'"');
                    }
                }
                out.extend_from_slice(b"/>");
                return;
            }
            FormulaKind::Array(range) => Some(range),
            _ if is_dynamic => Some(sheet.spills.get(&at).copied().unwrap_or(RangeRef::cell(at))),
            _ => None,
        };
        if let Some(range) = array {
            out.extend_from_slice(b"<f t=\"array\" ref=\"");
            push_range(out, range);
            out.extend_from_slice(b"\">");
            return text(out, &formula.at(at));
        }
        if let Some(group) = groups.get_mut(&Arc::as_ptr(formula)) {
            if let Some(number) = group.number {
                out.extend_from_slice(b"<f t=\"shared\"");
                attribute(out, b"si", number);
                out.extend_from_slice(b"/>");
                return;
            }
            group.number = Some(*next_group);
            out.extend_from_slice(b"<f t=\"shared\" ref=\"");
            push_range(out, group.range);
            out.push(b'"');
            attribute(out, b"si", *next_group);
            out.push(b'>');
            *next_group += 1;
            let expression = formula.at(at);
            return text(out, &legacy_form(&expression).unwrap_or(expression));
        }
        out.extend_from_slice(b"<f>");
        let expression = formula.at(at);
        text(out, &legacy_form(&expression).unwrap_or(expression));
    }
}

/// Writes the rows without cells before `end`, and gives the entry of the row `end`.
fn write_rows(
    out: &mut Vec<u8>,
    entries: &mut std::iter::Peekable<impl Iterator<Item = (u32, u32, AxisEntry)>>,
    begin: u32,
    end: Option<u32>,
) -> Option<AxisEntry> {
    while let Some(&(first, last, entry)) = entries.peek() {
        let limit = end.map_or(last + 1, |end| end.min(last + 1));
        for row in first.max(begin)..limit {
            start_row(out, row, &entry);
            out.extend_from_slice(b"/>");
        }
        match end {
            Some(end) if end <= last => return (first <= end).then_some(entry),
            _ => entries.next(),
        };
    }
    None
}

fn start_row(out: &mut Vec<u8>, row: u32, entry: &AxisEntry) {
    out.extend_from_slice(b"<row");
    attribute(out, b"r", row + 1);
    if let Some(style) = entry.style {
        attribute(out, b"s", style.0);
        out.extend_from_slice(b" customFormat=\"1\"");
    }
    if let Some(height) = entry.size {
        out.extend_from_slice(b" ht=\"");
        push_number(out, height);
        out.push(b'"');
    }
    if entry.is_hidden {
        out.extend_from_slice(b" hidden=\"1\"");
    }
    if entry.is_custom_size {
        out.extend_from_slice(b" customHeight=\"1\"");
    }
    if entry.outline_level != 0 {
        attribute(out, b"outlineLevel", u32::from(entry.outline_level));
    }
    if entry.is_collapsed {
        out.extend_from_slice(b" collapsed=\"1\"");
    }
}

fn attribute(out: &mut Vec<u8>, name: &[u8], value: u32) {
    out.push(b' ');
    out.extend_from_slice(name);
    out.extend_from_slice(b"=\"");
    push_integer(out, u64::from(value));
    out.push(b'"');
}

fn push_cell(out: &mut Vec<u8>, cell: CellRef) {
    let mut letters = [0u8; 3];
    let mut at = letters.len();
    let mut column = cell.column + 1;
    while column > 0 && at > 0 {
        at -= 1;
        letters[at] = b'A' + ((column - 1) % 26) as u8;
        column = (column - 1) / 26;
    }
    out.extend_from_slice(&letters[at..]);
    push_integer(out, u64::from(cell.row) + 1);
}

fn push_range(out: &mut Vec<u8>, range: RangeRef) {
    push_cell(out, range.start);
    if !range.is_single_cell() {
        out.push(b':');
        push_cell(out, range.end);
    }
}
