//! What may be entered into the selected cells.

use super::super::SpreadsheetEditor;
use super::{formula_at, formula_text, operand_at, operand_text, parent_row, Question};
use crate::forms::{index_of, is_on, text_of};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::validation::{ComparisonOperator, DataValidation, ErrorStyle, ValidationKind};
use ferroui_spreadsheet_core::{EditError, Expression};
use std::sync::Arc;

const KINDS: [(&str, ValidationKind); 8] = [
    ("Any value", ValidationKind::Any),
    ("Whole number", ValidationKind::WholeNumber),
    ("Decimal", ValidationKind::Decimal),
    ("List", ValidationKind::List),
    ("Date", ValidationKind::Date),
    ("Time", ValidationKind::Time),
    ("Text length", ValidationKind::TextLength),
    ("Custom", ValidationKind::Custom),
];

pub(super) const OPERATORS: [(&str, ComparisonOperator); 8] = [
    ("between", ComparisonOperator::Between),
    ("not between", ComparisonOperator::NotBetween),
    ("equal to", ComparisonOperator::Equal),
    ("not equal to", ComparisonOperator::NotEqual),
    ("greater than", ComparisonOperator::GreaterThan),
    ("less than", ComparisonOperator::LessThan),
    ("greater than or equal to", ComparisonOperator::GreaterThanOrEqual),
    ("less than or equal to", ComparisonOperator::LessThanOrEqual),
];

const STYLES: [(&str, ErrorStyle); 3] =
    [("Stop", ErrorStyle::Stop), ("Warning", ErrorStyle::Warning), ("Information", ErrorStyle::Information)];

pub(super) const fn has_second(operator: ComparisonOperator) -> bool {
    matches!(operator, ComparisonOperator::Between | ComparisonOperator::NotBetween)
}

fn position<T: PartialEq>(known: &[(&str, T)], value: &T) -> usize {
    known.iter().position(|(_, known)| known == value).unwrap_or(0)
}

/// The names of the two inputs of a kind; an empty one is not shown.
fn names(kind: ValidationKind, operator: ComparisonOperator) -> (&'static str, &'static str) {
    use ComparisonOperator as O;
    match kind {
        ValidationKind::Any => ("", ""),
        ValidationKind::List => ("Source", ""),
        ValidationKind::Custom => ("Formula", ""),
        ValidationKind::Date => match operator {
            O::Between | O::NotBetween => ("Start date", "End date"),
            O::GreaterThan | O::GreaterThanOrEqual => ("Start date", ""),
            O::LessThan | O::LessThanOrEqual => ("End date", ""),
            O::Equal | O::NotEqual => ("Date", ""),
        },
        ValidationKind::Time => match operator {
            O::Between | O::NotBetween => ("Start time", "End time"),
            O::GreaterThan | O::GreaterThanOrEqual => ("Start time", ""),
            O::LessThan | O::LessThanOrEqual => ("End time", ""),
            O::Equal | O::NotEqual => ("Time", ""),
        },
        _ => match operator {
            O::Between | O::NotBetween => ("Minimum", "Maximum"),
            O::GreaterThan | O::GreaterThanOrEqual => ("Minimum", ""),
            O::LessThan | O::LessThanOrEqual => ("Maximum", ""),
            O::Equal | O::NotEqual => ("Value", ""),
        },
    }
}

impl SpreadsheetEditor {
    /// Opens the dialog for what may be entered into the selected cells.
    pub fn show_validation(&self) -> bool {
        let Some((session, _, ranges)) = self.target() else {
            return false;
        };
        let active = session.active_cell();
        let origin = ranges.first().map_or(active, |range| range.start);
        let known = session.read_sheet(|_, sheet| {
            sheet.validations.iter().find(|known| known.ranges.iter().any(|range| range.contains(active))).cloned()
        });
        let known = known.flatten().unwrap_or_default();
        let from = known.ranges.first().map_or(origin, |range| range.start);
        let dates = session.read_workbook(|workbook| workbook.dates);
        // Dates show as the cell would show them.
        let shown = |operand: &Option<Arc<Expression>>| match (operand.as_deref(), known.kind) {
            (None, _) => String::new(),
            (Some(Expression::Number(number)), ValidationKind::Date | ValidationKind::Time) => {
                let code = if known.kind == ValidationKind::Date { "m/d/yyyy" } else { "h:mm:ss AM/PM" };
                ferroui_spreadsheet_core::NumberFormat::parse(code).format(&(*number).into(), dates).text
            }
            (Some(Expression::Text(list)), ValidationKind::List) => list.to_string(),
            (Some(operand), ValidationKind::Custom) => {
                format!("={}", formula_text(operand, from, active))
            }
            (Some(operand), _) => operand_text(operand, from, active),
        };

        let form = self.picking_form();
        let settings = form.part();
        let kind = settings.choice("Allow", &KINDS.map(|(name, _)| name), position(&KINDS, &known.kind));
        let operator = settings.choice("Data", &OPERATORS.map(|(name, _)| name), position(&OPERATORS, &known.operator));
        let first = settings.range("Minimum", &shown(&known.formula1));
        let second = settings.range("Maximum", &shown(&known.formula2));
        let blank = settings.check("Ignore blank", known.allow_blank);
        let drop_down = settings.check("In-cell dropdown", known.show_drop_down);
        let message = form.part();
        let show_message = message.check("Show input message when cell is selected", known.show_input_message);
        let prompt_title = message.text("Title", &known.prompt_title);
        let prompt = message.lines("Input message", &known.prompt, 90.0);
        let alert = form.part();
        let show_error = alert.check("Show error alert after invalid data is entered", known.show_error_message);
        let style = alert.choice("Style", &STYLES.map(|(name, _)| name), position(&STYLES, &known.error_style));
        let error_title = alert.text("Title", &known.error_title);
        let error = alert.lines("Error message", &known.error, 90.0);
        prompt_title.set_max_length(32);
        prompt.set_max_length(255);
        error_title.set_max_length(32);
        error.set_max_length(255);
        form.tabs(&[("Settings", &settings), ("Input Message", &message), ("Error Alert", &alert)]);

        let arrange = {
            let rows = [parent_row(&operator), parent_row(&first), parent_row(&second)];
            let (kind, operator) = (kind.downgrade(), operator.downgrade());
            let (blank, drop_down) = (blank.clone(), drop_down.clone());
            move || {
                let (Some(kind), Some(operator)) = (kind.upgrade(), operator.upgrade()) else {
                    return;
                };
                let (kind, operator) = (KINDS[index_of(&kind)].1, OPERATORS[index_of(&operator)].1);
                let (one, two) = names(kind, operator);
                let compares = !matches!(kind, ValidationKind::Any | ValidationKind::List | ValidationKind::Custom);
                rows[0].set_is_visible(compares);
                crate::forms::rename_row(&rows[1], one);
                crate::forms::rename_row(&rows[2], two);
                blank.set_is_visible(kind != ValidationKind::Any);
                drop_down.set_is_visible(kind == ValidationKind::List);
            }
        };
        arrange();
        let arrange = std::rc::Rc::new(arrange);
        for choice in [&kind, &operator] {
            let arrange = std::rc::Rc::clone(&arrange);
            choice.selection_changed(move |_, _| arrange());
        }

        let read = move || -> Result<Option<DataValidation>, EditError> {
            let (kind, operator) = (KINDS[index_of(&kind)].1, OPERATORS[index_of(&operator)].1);
            let (one, two) = names(kind, operator);
            let operand = |name: &str, input: &ferroui_controls::TextBox| -> Result<Option<Arc<Expression>>, EditError> {
                if name.is_empty() {
                    return Ok(None);
                }
                let text = text_of(input);
                Ok(Some(match kind {
                    ValidationKind::List => list_source(&text, active, origin)?,
                    ValidationKind::Custom => formula_at(&text, active, origin)?,
                    _ => match operand_at(&text, active, origin, dates)? {
                        operand if matches!(*operand, Expression::Text(_)) => {
                            return Err(EditError::Invalid("The limits have to be numbers, dates, times or formulas."))
                        }
                        operand => operand,
                    },
                }))
            };
            let validation = DataValidation {
                ranges: Vec::new(),
                kind,
                operator,
                formula1: operand(one, &first)?,
                formula2: operand(two, &second)?,
                allow_blank: is_on(&blank),
                show_drop_down: is_on(&drop_down),
                show_input_message: is_on(&show_message),
                show_error_message: is_on(&show_error),
                error_style: STYLES[index_of(&style)].1,
                prompt_title: text_of(&prompt_title).into(),
                prompt: text_of(&prompt).into(),
                error_title: text_of(&error_title).into(),
                error: text_of(&error).into(),
                input_method: known.input_method.clone(),
            };
            let is_plain = kind == ValidationKind::Any && validation.prompt.is_empty() && validation.prompt_title.is_empty();
            Ok((!is_plain).then_some(validation))
        };
        let question = Question::new("Data Validation", form)
            .answer("OK", move |this| match read() {
                Ok(validation) => this.set_validation(&ranges, validation),
                Err(EditError::NoData) => {
                    this.tell("Data Validation", "You must enter a value.");
                    false
                }
                Err(error) => {
                    this.tell("Data Validation", &error.to_string());
                    false
                }
            })
            .answer("Clear All", |this| {
                let Some((_, _, ranges)) = this.target() else {
                    return true;
                };
                this.set_validation(&ranges, None)
            });
        self.ask(question)
    }

    /// Sets what may be entered into some cells of the worksheet.
    fn set_validation(&self, ranges: &[RangeRef], validation: Option<DataValidation>) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let sheet = session.active_sheet();
        session.edit("Data Validation", None, |workbook| workbook.set_validation(sheet, ranges, validation)).is_some()
    }
}

/// The items of a list: their texts with commas between them, or cells.
fn list_source(text: &str, active: CellRef, origin: CellRef) -> Result<Arc<Expression>, EditError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(EditError::NoData);
    }
    if text.starts_with('=') {
        return formula_at(text, active, origin);
    }
    let items: Vec<&str> = text.split(',').map(str::trim).collect();
    Ok(Arc::new(Expression::Text(items.join(",").into())))
}
