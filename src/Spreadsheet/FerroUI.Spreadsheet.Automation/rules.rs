//! Rules for cells: data validation and conditional formats.

mod bars;
mod conditions;
mod icons;
mod validation;

use crate::excel::failed;
use crate::format::{color_number, color_of_number, theme_color, with_tint};
use crate::range::Range;
use crate::workbook::WorkbookObject;
use crate::{Book, Excel};
use ferroui_spreadsheet_core::validation::ComparisonOperator;
use ferroui_spreadsheet_core::{parse_formula, CellRef, Color, DateSystem, Expression};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, HostObject, Library, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

pub(crate) use icons::Icon;

/// What the recorder of macros writes the same statements with.
pub(crate) mod recorded {
    pub(crate) use super::conditions::PERIODS;
    pub(crate) use super::icons::{number_of_icon, number_of_set};
    pub(crate) use super::validation::{INPUT_METHODS, KINDS, STYLES};
    pub(crate) use super::OPERATORS;
}

/// `XlFormatConditionOperator`, which validations use, too.
pub(crate) const OPERATORS: [(ComparisonOperator, i32); 8] = [
    (ComparisonOperator::Between, 1),
    (ComparisonOperator::NotBetween, 2),
    (ComparisonOperator::Equal, 3),
    (ComparisonOperator::NotEqual, 4),
    (ComparisonOperator::GreaterThan, 5),
    (ComparisonOperator::LessThan, 6),
    (ComparisonOperator::GreaterThanOrEqual, 7),
    (ComparisonOperator::LessThanOrEqual, 8),
];

/// The cell that relative references in the formulas of rules start from: the active one.
fn active_cell(excel: &Excel) -> Outcome<CellRef> {
    let book = excel.active_book()?;
    excel.read(&book, |workbook| workbook.sheet(workbook.active_sheet).map_or(CellRef::new(0, 0), |sheet| sheet.view.active_cell))
}

fn steps(from: CellRef, to: CellRef) -> (i64, i64) {
    (i64::from(to.row) - i64::from(from.row), i64::from(to.column) - i64::from(from.column))
}

/// The formula of an argument, as it is for the first cell of the rule.
fn formula_argument(call: &mut Call<'_>, at: usize, excel: &Excel, origin: CellRef) -> Outcome<Arc<Expression>> {
    let value = match call.argument(at) {
        // A range is one that the rule refers to.
        Value::Object(Some(object)) => match object.downcast::<Range>() {
            Some(range) => Value::text(format!("={}", range.address()?)),
            None => call.plain(at)?,
        },
        _ => call.plain(at)?,
    };
    let text = match &value {
        Value::String(text) => text.to_str(),
        Value::Date(day) => return Ok(Arc::new(Expression::Number(*day))),
        Value::Boolean(flag) => return Ok(Arc::new(Expression::Boolean(*flag))),
        other => return Ok(Arc::new(Expression::Number(other.to_f64()?))),
    };
    let trimmed = text.trim();
    if trimmed.starts_with('=') {
        let (rows, columns) = steps(active_cell(excel)?, origin);
        return Ok(Arc::new(parse_formula(trimmed).map_err(failed)?.copied_by(rows, columns)));
    }
    let number = ferroui_spreadsheet_core::input::parse_number(trimmed, DateSystem::Date1900, call.machine.year());
    Ok(Arc::new(match number {
        Some((number, _)) => Expression::Number(number),
        None => Expression::Text(text.into()),
    }))
}

/// A formula of a rule as `Formula1` gives it.
fn formula_value(excel: &Excel, formula: &Expression, origin: CellRef) -> Outcome {
    Ok(Value::text(match formula {
        Expression::Number(number) => number.to_string(),
        Expression::Text(text) => text.to_string(),
        other => {
            let (rows, columns) = steps(origin, active_cell(excel)?);
            format!("={}", other.copied_by(rows, columns))
        }
    }))
}

// ---- Colors ----

/// `FormatColor`: a color of a color scale or of a data bar.
pub(crate) struct FormatColor {
    excel: Excel,
    book: Rc<dyn Book>,
    read: Box<dyn Fn() -> Outcome<Color>>,
    write: Box<dyn Fn(Color) -> Outcome<()>>,
}

impl FormatColor {
    pub(crate) fn new(
        range: &Range,
        read: impl Fn() -> Outcome<Color> + 'static,
        write: impl Fn(Color) -> Outcome<()> + 'static,
    ) -> Self {
        Self { excel: range.excel.clone(), book: range.book.clone(), read: Box::new(read), write: Box::new(write) }
    }
}

impl HostObject for FormatColor {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "FormatColor")
    }
}

pub(crate) fn add_to_range(class: &mut ClassBuilder<'_, Range>) {
    validation::add_to_range(class);
    conditions::add_to_range(class);
}

pub(crate) fn add_to_workbook(class: &mut ClassBuilder<'_, WorkbookObject>) {
    icons::add_to_workbook(class);
}

pub(crate) fn add(library: &mut Library) {
    validation::add(library);
    conditions::add(library);
    bars::add(library);
    icons::add(library);
    library.class::<FormatColor>("FormatColor", |class| {
        class
            .get("Color As Variant", |_, this| {
                let color = (this.read)()?;
                let argb = this.excel.read(&this.book, |workbook| workbook.palette.resolve(color))?;
                Ok(Value::Double(f64::from(argb.map_or(0, color_number))))
            })
            .is_default()
            .set("Color(Value)", |call, this| (this.write)(color_of_number(call.number(0)? as i64 as i32)))
            .get("ThemeColor As Variant", |_, this| {
                Ok(match (this.read)()? {
                    Color::Theme { index, .. } => Value::Long(i32::from(index) + 1),
                    _ => Value::Empty,
                })
            })
            .set("ThemeColor(Value)", |call, this| (this.write)(theme_color(call.long(0)?)?))
            .get("TintAndShade As Variant", |_, this| {
                Ok(match (this.read)()? {
                    Color::Theme { tint, .. } | Color::Indexed { tint, .. } => Value::Double(tint.0),
                    _ => Value::Double(0.0),
                })
            })
            .set("TintAndShade(Value)", |call, this| {
                let by = call.number(0)?;
                (this.write)(with_tint((this.read)()?, by))
            });
    });
}
