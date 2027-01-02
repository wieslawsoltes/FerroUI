//! What cells hold, and merged cells.

use super::text::{constant, number, quoted, ranges_of};
use super::{formats, Scene, Statement};
use ferroui_spreadsheet_core::calc::can_be_array;
use ferroui_spreadsheet_core::{Cell, CellRef, CellValue, Formula, FormulaKind, RangeRef, TextRun, Workbook, Worksheet};
use std::sync::Arc;

/// So many statements are written for the cells of a step. Others are counted in a comment.
const MOST_STATEMENTS: usize = 1000;

/// Whether a cell has the same content and the same look in two workbooks. The result of a formula
/// does not count.
pub(super) fn is_same(old: (&Workbook, &Worksheet), new: (&Workbook, &Worksheet), at: CellRef) -> bool {
    let (a, b) = (old.1.cells.cell(at), new.1.cells.cell(at));
    has_same_content(&a, &b, at) && formats::is_same((old.0, a.style), (new.0, b.style))
}

fn is_same_formula(a: &Arc<Formula>, b: &Arc<Formula>, at: CellRef) -> bool {
    Arc::ptr_eq(a, b) || (a.kind == b.kind && a.at(at) == b.at(at))
}

fn has_same_content(a: &Cell, b: &Cell, at: CellRef) -> bool {
    match (&a.formula, &b.formula) {
        (Some(a), Some(b)) => is_same_formula(a, b, at),
        (None, None) => a.value == b.value && a.runs == b.runs,
        _ => false,
    }
}

/// What a statement puts into a cell.
#[derive(Clone, PartialEq)]
struct Content {
    /// The property that is set, such as `FormulaR1C1`.
    property: &'static str,
    text: String,
}

/// The input of a constant as Excel writes it: a text that is read again.
fn constant_of(cell: &Cell, workbook: &Workbook) -> Option<Content> {
    let typed = |text: String| Some(Content { property: "FormulaR1C1", text: quoted(&text) });
    match &cell.value {
        CellValue::Empty => None,
        CellValue::Number(value) => typed(value.to_string()),
        CellValue::Boolean(value) => typed(if *value { "TRUE" } else { "FALSE" }.to_owned()),
        CellValue::Text(text) => {
            let has_prefix = workbook.styles.get(cell.style).quote_prefix;
            let needs_prefix = has_prefix || must_be_text(text, workbook);
            typed(if needs_prefix { format!("'{text}") } else { text.to_string() })
        }
        other => typed(other.to_string()),
    }
}

/// Whether a text would become something else when it is typed.
fn must_be_text(text: &str, workbook: &Workbook) -> bool {
    if text.is_empty() || text.starts_with(['=', '\'']) {
        return true;
    }
    let first = text.chars().next().unwrap_or_default();
    let is_plain = first.is_alphabetic() && !text.eq_ignore_ascii_case("true") && !text.eq_ignore_ascii_case("false");
    if is_plain && !text.bytes().any(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let input = ferroui_spreadsheet_core::input::parse_input(text, workbook.dates, 2026);
    !matches!(input.value, CellValue::Text(_))
}

fn content_of(cell: &Cell, at: CellRef, workbook: &Workbook) -> Option<Content> {
    let Some(formula) = &cell.formula else { return constant_of(cell, workbook) };
    let expression = workbook.with_link_names(&formula.expression);
    let expression = match expression {
        Some(expression) => Formula { expression, ..Formula::clone(formula) }.at(at),
        None => formula.at(at),
    };
    let is_old = formula.kind == FormulaKind::Single || !can_be_array(&expression);
    let property = if is_old { "FormulaR1C1" } else { "Formula2R1C1" };
    Some(Content { property, text: quoted(&format!("={}", expression.to_r1c1(at))) })
}

/// What cells have got, lost or changed.
pub(super) fn contents(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for new in scene.goal.sheets() {
        let Some(old) = scene.state.sheet(new.id).filter(|old| !std::ptr::eq(*old, new)) else { continue };
        sheet_contents(scene, old, new, &mut statements);
    }
    statements
}

fn sheet_contents(scene: &Scene<'_>, old: &Worksheet, new: &Worksheet, statements: &mut Vec<Statement>) {
    let mut cleared = Vec::new();
    let mut changed: Vec<(Option<Content>, Vec<CellRef>)> = Vec::new();
    let mut arrays = Vec::new();
    let mut styled = Vec::new();
    let pivots: Vec<RangeRef> = new.pivots.iter().map(|pivot| pivot.whole_range()).collect();
    let mut rest = 0_u64;
    new.cells.for_each_difference(&old.cells, |block| {
        for at in block.cells() {
            let (was, is) = (old.cells.cell(at), new.cells.cell(at));
            if has_same_content(&was, &is, at) {
                continue;
            }
            // The cells of pivot tables and arrays have their values from there.
            let is_filled = is.formula.is_none()
                && (new.spill_at(at).is_some_and(|(anchor, _)| anchor != at) || is_in_array(new, at))
                || pivots.iter().any(|range| range.contains(at));
            if is_filled {
                continue;
            }
            if let Some(range) = is.formula.as_ref().and_then(|formula| formula.fixed_range(at)) {
                arrays.push((range, at, is));
                continue;
            }
            if let Some(runs) = is.runs.clone() {
                styled.push((at, runs));
                if was.formula.is_none() && was.value == is.value {
                    continue;
                }
            }
            let Some(content) = content_of(&is, at, scene.goal) else {
                cleared.push(at);
                continue;
            };
            // Cells below each other often have the same.
            let known = changed.iter().enumerate().rev().take(8).find(|(_, (known, _))| known.as_ref() == Some(&content));
            match known.map(|(place, _)| place) {
                Some(place) => changed[place].1.push(at),
                None if changed.len() < MOST_STATEMENTS => changed.push((Some(content), vec![at])),
                None => rest += 1,
            }
        }
    });
    if !cleared.is_empty() {
        let ranges = ranges_of(cleared);
        // The selection may reach over cells that were empty before.
        let selected = scene.selected(old);
        let is_all = new.id == scene.state.active_sheet
            && ranges.iter().all(|range| selected.iter().any(|own| own.contains_range(range)))
            && selected.iter().all(|range| new.cells.used_range_in(*range).is_none());
        let places = if is_all { vec![selected] } else { super::text::chunks(&ranges) };
        statements.extend(places.iter().map(|ranges| vec![format!("{}.ClearContents", scene.places.selection(new.id, ranges))]));
    }
    // In the order of a reader, as the cells were typed.
    changed.sort_by_key(|(_, cells)| cells.iter().map(|cell| (cell.row, cell.column)).min());
    for (content, cells) in changed {
        let Some(content) = content else { continue };
        for ranges in super::text::chunks(&ranges_of(cells)) {
            let place = scene.places.cells(new.id, &ranges);
            statements.push(vec![format!("{place}.{} = {}", content.property, content.text)]);
        }
    }
    for (range, at, cell) in arrays {
        let place = scene.places.selection(new.id, &[range]);
        let Some(formula) = &cell.formula else { continue };
        let statement = match table_inputs(scene, formula) {
            Some(inputs) => format!("{}.Table {inputs}", scene.places.cells(new.id, &[range])),
            None => format!("{place}.FormulaArray = {}", quoted(&format!("={}", formula.at(at).to_r1c1(at)))),
        };
        statements.push(vec![statement]);
    }
    for (at, runs) in styled {
        statements.extend(run_formats(scene, new, at, &runs));
    }
    if rest > 0 {
        statements.push(vec![format!("' {rest} more cells of {} got other contents.", new.name)]);
    }
}

/// Whether a cell has its value from an array with a fixed size.
fn is_in_array(sheet: &Worksheet, cell: CellRef) -> bool {
    let mut is_in = false;
    // Arrays are small and begin at most so far away.
    let start = CellRef::new(cell.row.saturating_sub(4096), cell.column.saturating_sub(256));
    sheet.cells.for_each_formula(RangeRef::new(start, cell), |at, formula| {
        is_in |= at != cell && formula.fixed_range(at).is_some_and(|range| range.contains(cell));
    });
    is_in
}

/// The input cells of a data table as arguments.
fn table_inputs(scene: &Scene<'_>, formula: &Formula) -> Option<String> {
    let FormulaKind::DataTable { row_input, column_input, .. } = &formula.kind else { return None };
    let mut inputs = Vec::new();
    for (name, cell) in [("RowInput", row_input), ("ColumnInput", column_input)] {
        if let Some(cell) = cell {
            inputs.push(format!("{name}:={}", scene.places.range(&[RangeRef::cell(*cell)])));
        }
    }
    Some(inputs.join(", "))
}

/// The fonts of parts of a text.
fn run_formats(scene: &Scene<'_>, sheet: &Worksheet, at: CellRef, runs: &[TextRun]) -> Vec<Statement> {
    let cell = scene.places.cells(sheet.id, &[RangeRef::cell(at)]);
    let own = scene.goal.styles.get(sheet.style(at)).clone();
    let CellValue::Text(text) = sheet.cells.value(at) else { return Vec::new() };
    let mut statements = Vec::new();
    let (mut start, mut place) = (1, 0);
    for run in runs {
        let end = place + run.length as usize;
        let length = text.get(place..end).map_or(0, |part| part.encode_utf16().count());
        place = end;
        if let Some(font) = &run.font {
            let properties = formats::font_properties(&own.font, font);
            let object = format!("{cell}.Characters(Start:={start}, Length:={length}).Font");
            let lines = super::text::block(&object, &properties);
            if !lines.is_empty() {
                statements.push(lines);
            }
        }
        start += length;
    }
    statements
}

/// Cells that are no longer merged, which comes before their contents.
pub(super) fn merges_off(scene: &Scene<'_>) -> Vec<Statement> {
    merges_between(scene, |old, new| {
        let gone = old.merges.iter().filter(|range| !new.merges.contains(range)).copied();
        (gone.collect(), "UnMerge")
    })
}

pub(super) fn merges(scene: &Scene<'_>) -> Vec<Statement> {
    merges_between(scene, |old, new| {
        let added = new.merges.iter().filter(|range| !old.merges.contains(range)).copied();
        (added.collect(), "Merge")
    })
}

fn merges_between(
    scene: &Scene<'_>,
    between: impl Fn(&Worksheet, &Worksheet) -> (Vec<RangeRef>, &'static str),
) -> Vec<Statement> {
    let mut statements = Vec::new();
    for new in scene.goal.sheets() {
        let Some(old) = scene.state.sheet(new.id).filter(|old| !Arc::ptr_eq(&old.merges, &new.merges)) else { continue };
        let (ranges, member) = between(old, new);
        for range in ranges.iter().take(MOST_STATEMENTS) {
            statements.push(vec![format!("{}.{member}", scene.places.selection(new.id, &[*range]))]);
        }
    }
    statements
}

/// The size of a row or a column as an argument.
pub(super) fn size(value: f64) -> String {
    number((value * 100.0).round() / 100.0)
}

/// The constant for a kind of underline.
pub(super) fn underline(value: i32) -> String {
    constant("XlUnderlineStyle", value)
}
