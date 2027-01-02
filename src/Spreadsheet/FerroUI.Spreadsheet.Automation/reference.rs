//! The texts that name cells: `A1:B5`, `Sheet2!C:C`, a name, a column of a table.

use crate::excel::failed;
use crate::{Book, Excel};
use ferroui_spreadsheet_core::calc::{self, areas_of};
use ferroui_spreadsheet_core::formula::{parse_r1c1, r1c1_to_a1, Area};
use ferroui_spreadsheet_core::{parse_formula, CalculationEnvironment, CellRef, Expression, RangeRef, SheetId, Workbook};
use ferroui_visualbasic_runtime::Outcome;
use std::fmt::Write as _;
use std::rc::Rc;

/// The cells that a text names, in one worksheet.
pub(crate) fn cells_named(
    excel: &Excel,
    book: &Rc<dyn Book>,
    sheet: SheetId,
    text: &str,
) -> Outcome<Option<(SheetId, Vec<RangeRef>)>> {
    // The plain case first: loops ask for cells again and again.
    if let Ok(range) = text.parse::<RangeRef>() {
        return Ok(Some((sheet, vec![range])));
    }
    let environment = environment_of(excel, book)?;
    excel.read(book, |workbook| cells_in(workbook, &environment, sheet, text))
}

/// The same with a workbook at hand.
pub(crate) fn cells_in(
    workbook: &Workbook,
    environment: &CalculationEnvironment,
    sheet: SheetId,
    text: &str,
) -> Option<(SheetId, Vec<RangeRef>)> {
    let expression = parse_formula(text).ok()?;
    let areas = areas_of(workbook, environment, &expression, sheet)?;
    let sheet = areas.first()?.sheet;
    areas.iter().all(|area| area.sheet == sheet).then(|| (sheet, areas.iter().map(|area| area.range).collect()))
}

pub(crate) fn environment_of(excel: &Excel, book: &Rc<dyn Book>) -> Outcome<CalculationEnvironment> {
    if let Some(own) = &*excel.0.evaluating.borrow() {
        return Ok(own.environment.clone());
    }
    excel.with(book, |document| document.environment.clone())
}

/// What a formula results in, for the first cell of a worksheet.
pub(crate) fn evaluate(excel: &Excel, book: &Rc<dyn Book>, sheet: SheetId, text: &str) -> Outcome<calc::Value> {
    let environment = environment_of(excel, book)?;
    let Ok(expression) = parse_formula(text) else {
        return Ok(ferroui_spreadsheet_core::ErrorKind::Value.into());
    };
    excel.read(book, |workbook| calc::evaluate_value(workbook, &environment, &expression, (sheet, CellRef::new(0, 0))))
}

/// How an address is written.
#[derive(Clone, Copy)]
pub(crate) struct AddressStyle {
    pub is_row_absolute: bool,
    pub is_column_absolute: bool,
    pub is_r1c1: bool,
    /// The cell that relative parts of `R1C1` count from.
    pub from: CellRef,
}

impl Default for AddressStyle {
    fn default() -> Self {
        Self { is_row_absolute: true, is_column_absolute: true, is_r1c1: false, from: CellRef::new(0, 0) }
    }
}

/// The address of ranges, such as `$A$1:$B$5,$D$1`.
pub(crate) fn address_of(ranges: &[RangeRef], style: AddressStyle) -> String {
    let mut text = String::new();
    for (at, range) in ranges.iter().enumerate() {
        if at > 0 {
            text.push(',');
        }
        let mut area = Area::absolute(*range);
        let mark = |parts: &mut [(&mut bool, bool)]| parts.iter_mut().for_each(|(mark, value)| **mark = *value);
        let (row_mark, column_mark) = (style.is_row_absolute, style.is_column_absolute);
        match &mut area {
            Area::Cell { row, column } => {
                mark(&mut [(&mut row.is_absolute, row_mark), (&mut column.is_absolute, column_mark)]);
            }
            Area::Range { first, last } => mark(&mut [
                (&mut first.0.is_absolute, row_mark),
                (&mut first.1.is_absolute, column_mark),
                (&mut last.0.is_absolute, row_mark),
                (&mut last.1.is_absolute, column_mark),
            ]),
            Area::Rows(first, last) => mark(&mut [(&mut first.is_absolute, row_mark), (&mut last.is_absolute, row_mark)]),
            Area::Columns(first, last) => {
                mark(&mut [(&mut first.is_absolute, column_mark), (&mut last.is_absolute, column_mark)]);
            }
        }
        if style.is_r1c1 {
            text.push_str(&area.to_r1c1(style.from));
        } else {
            let _ = write!(text, "{area}");
        }
    }
    text
}

/// A formula that a macro gives a cell, with references in one notation or the other.
pub(crate) fn formula_text(text: &str, cell: CellRef, is_r1c1: bool) -> String {
    if is_r1c1 && text.trim_start().starts_with('=') {
        r1c1_to_a1(text, cell)
    } else {
        text.to_owned()
    }
}

/// The formula of a rule or of a name. A text without `=` is a constant.
pub(crate) fn rule_formula(text: &str) -> Outcome<Expression> {
    let trimmed = text.trim();
    if trimmed.starts_with('=') {
        return parse_formula(trimmed).map_err(failed);
    }
    if let Ok(number) = trimmed.parse::<f64>() {
        return Ok(Expression::Number(number));
    }
    Ok(Expression::Text(text.into()))
}

/// The cells of an address in either notation, where it is no name or formula.
pub(crate) fn plain_cells(text: &str, cell: CellRef) -> Option<RangeRef> {
    let text = text.trim().trim_start_matches('=');
    text.replace('$', "").parse().ok().or_else(|| parse_r1c1(text, cell))
}
