//! `Range.Validation`

use super::{formula_argument, formula_value, OPERATORS};
use crate::excel::failed;
use crate::format::{number_of, of_number};
use crate::range::Range;
use ferroui_spreadsheet_core::validation::{DataValidation, ErrorStyle, ValidationKind};
use ferroui_spreadsheet_core::Expression;
use ferroui_visualbasic_runtime::{Call, ClassBuilder, HostObject, Library, Object, Outcome, Value};
use std::sync::Arc;

/// `Validation`: what may be entered into cells.
struct Validation(Range);

impl HostObject for Validation {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Validation")
    }
}

pub(crate) const KINDS: [(ValidationKind, i32); 8] = [
    (ValidationKind::Any, 0),
    (ValidationKind::WholeNumber, 1),
    (ValidationKind::Decimal, 2),
    (ValidationKind::List, 3),
    (ValidationKind::Date, 4),
    (ValidationKind::Time, 5),
    (ValidationKind::TextLength, 6),
    (ValidationKind::Custom, 7),
];

pub(crate) const STYLES: [(ErrorStyle, i32); 3] = [(ErrorStyle::Stop, 1), (ErrorStyle::Warning, 2), (ErrorStyle::Information, 3)];

/// `XlIMEMode`, as files name them.
pub(crate) const INPUT_METHODS: [(&str, i32); 11] = [
    ("noControl", 0),
    ("on", 1),
    ("off", 2),
    ("disabled", 3),
    ("hiragana", 4),
    ("fullKatakana", 5),
    ("halfKatakana", 6),
    ("fullAlpha", 7),
    ("halfAlpha", 8),
    ("fullHangul", 9),
    ("halfHangul", 10),
];

impl Validation {
    fn read(&self) -> Outcome<Option<DataValidation>> {
        let cell = self.0.corner()?;
        self.0.read_sheet(|_, sheet| sheet.validation_at(cell).cloned())
    }

    fn known(&self) -> Outcome<DataValidation> {
        self.read()?.ok_or_else(|| failed("Application-defined or object-defined error"))
    }

    fn write(&self, validation: Option<DataValidation>) -> Outcome<()> {
        let (areas, sheet) = (self.0.areas()?, self.0.sheet);
        self.0.excel.change(&self.0.book, |workbook| workbook.set_validation(sheet, &areas, validation))
    }

    fn change(&self, change: impl FnOnce(&mut DataValidation)) -> Outcome<()> {
        let mut validation = self.known()?;
        // What the formulas mean stays the same for these cells.
        let (old, new) = (validation.ranges.first().map(|range| range.start), self.0.corner()?);
        if let Some((rows, columns)) = old.map(|old| super::steps(old, new)).filter(|steps| *steps != (0, 0)) {
            for formula in [&mut validation.formula1, &mut validation.formula2].into_iter().flatten() {
                *formula = Arc::new(formula.copied_by(rows, columns));
            }
        }
        change(&mut validation);
        self.write(Some(validation))
    }

    /// Takes the arguments from `first` on: the type, the style, the operator and the formulas.
    fn fill_in(&self, call: &mut Call<'_>, validation: &mut DataValidation) -> Outcome<()> {
        let origin = self.0.corner()?;
        if call.has(0) {
            validation.kind = of_number(&KINDS, call.long(0)?)?;
        }
        if call.has(1) {
            validation.error_style = of_number(&STYLES, call.long(1)?)?;
        }
        if call.has(2) {
            validation.operator = of_number(&OPERATORS, call.long(2)?)?;
        }
        if call.has(3) {
            let mut formula = formula_argument(call, 3, &self.0.excel, origin)?;
            // A list of one number is still a list of texts.
            if let (ValidationKind::List, Expression::Number(_)) = (validation.kind, &*formula) {
                formula = Arc::new(Expression::Text(call.string(3)?.into()));
            }
            validation.formula1 = Some(formula);
        }
        if call.has(4) {
            validation.formula2 = Some(formula_argument(call, 4, &self.0.excel, origin)?);
        }
        if validation.kind != ValidationKind::Any && validation.formula1.is_none() {
            return Err(failed("Application-defined or object-defined error"));
        }
        Ok(())
    }
}

/// A flag of a validation.
type Flag = (&'static str, &'static str, fn(&mut DataValidation) -> &mut bool);

const FLAGS: [Flag; 4] = [
    ("IgnoreBlank As Boolean", "IgnoreBlank(Value As Boolean)", |own| &mut own.allow_blank),
    ("InCellDropdown As Boolean", "InCellDropdown(Value As Boolean)", |own| &mut own.show_drop_down),
    ("ShowInput As Boolean", "ShowInput(Value As Boolean)", |own| &mut own.show_input_message),
    ("ShowError As Boolean", "ShowError(Value As Boolean)", |own| &mut own.show_error_message),
];

/// A text of a validation.
type Text = (&'static str, &'static str, fn(&mut DataValidation) -> &mut Arc<str>);

const TEXTS: [Text; 4] = [
    ("InputTitle As String", "InputTitle(Value As String)", |own| &mut own.prompt_title),
    ("InputMessage As String", "InputMessage(Value As String)", |own| &mut own.prompt),
    ("ErrorTitle As String", "ErrorTitle(Value As String)", |own| &mut own.error_title),
    ("ErrorMessage As String", "ErrorMessage(Value As String)", |own| &mut own.error),
];

const ADD: &str = "Add(Type As XlDVType, [AlertStyle], [Operator], [Formula1], [Formula2])";
const MODIFY: &str = "Modify([Type], [AlertStyle], [Operator], [Formula1], [Formula2])";

pub(super) fn add_to_range(class: &mut ClassBuilder<'_, Range>) {
    class.get("Validation As Validation", |_, this| Ok(Object::new(Validation(this.clone())).into()));
}

pub(super) fn add(library: &mut Library) {
    use ferroui_visualbasic_runtime::{CallKind, Fault};
    fn this<T>(call: &Call<'_>, work: impl FnOnce(&Validation) -> Outcome<T>) -> Outcome<T> {
        let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
        work(object.downcast::<Validation>().ok_or_else(|| Fault::error(438))?)
    }
    library.class::<Validation>("Validation", |class| {
        crate::common(class, |this| &this.0.excel, |this| Object::new(this.0.clone()));
        for (read, write, flag) in FLAGS {
            class.member(CallKind::Get, read, move |call| Ok(Value::Boolean(*flag(&mut this(call, |own| own.known())?))));
            class.member(CallKind::Let, write, move |call| {
                let is_on = call.flag(0)?;
                this(call, |own| own.change(|validation| *flag(validation) = is_on))?;
                Ok(Value::Empty)
            });
        }
        for (read, write, text) in TEXTS {
            class.member(CallKind::Get, read, move |call| Ok(Value::text(&**text(&mut this(call, |own| own.known())?))));
            class.member(CallKind::Let, write, move |call| {
                let new = call.string(0)?;
                this(call, |own| own.change(|validation| *text(validation) = new.into()))?;
                Ok(Value::Empty)
            });
        }
        class
            .method(ADD, |call, this| {
                if this.read()?.is_some() {
                    return Err(failed("Application-defined or object-defined error"));
                }
                let mut validation = DataValidation {
                    show_error_message: true,
                    show_input_message: true,
                    allow_blank: true,
                    show_drop_down: true,
                    ..Default::default()
                };
                this.fill_in(call, &mut validation)?;
                this.write(Some(validation))
            })
            .method(MODIFY, |call, this| {
                let mut validation = this.known()?;
                this.fill_in(call, &mut validation)?;
                this.write(Some(validation))
            })
            .method("Delete", |_, this| this.write(None))
            .get("Type As Long", |_, this| Ok(number_of(&KINDS, this.known()?.kind)))
            .get("AlertStyle As Long", |_, this| Ok(number_of(&STYLES, this.known()?.error_style)))
            .get("Operator As Long", |_, this| Ok(number_of(&OPERATORS, this.known()?.operator)))
            .get("Formula1 As String", |_, this| this.formula(|own| own.formula1.clone()))
            .get("Formula2 As String", |_, this| this.formula(|own| own.formula2.clone()))
            .get("IMEMode As Long", |_, this| {
                let mode = this.known()?.input_method;
                let known = INPUT_METHODS.iter().find(|(name, _)| mode.as_deref() == Some(name));
                Ok(Value::Long(known.map_or(0, |(_, number)| *number)))
            })
            .set("IMEMode(Value As Long)", |call, this| {
                let number = call.long(0)?;
                let (name, _) = INPUT_METHODS.iter().find(|(_, own)| *own == number).ok_or_else(Fault::argument)?;
                this.change(|own| own.input_method = (number != 0).then(|| (*name).into()))
            })
            .get("Value As Boolean", |call, this| {
                let (areas, sheet) = (this.0.areas()?, this.0.sheet);
                let environment = crate::reference::environment_of(&this.0.excel, &this.0.book)?;
                this.0.excel.settled(call.machine, &this.0.book, |workbook| {
                    let broken = workbook.invalid_cells(sheet, &environment, usize::MAX);
                    Value::Boolean(!broken.iter().any(|cell| areas.iter().any(|area| area.contains(*cell))))
                })
            });
    });
}

impl Validation {
    fn formula(&self, formula: impl FnOnce(&DataValidation) -> Option<Arc<Expression>>) -> Outcome {
        let validation = self.known()?;
        let origin = validation.ranges.first().map_or(self.0.corner()?, |range| range.start);
        match formula(&validation) {
            Some(formula) => formula_value(&self.0.excel, &formula, origin),
            None => Ok(Value::text("")),
        }
    }
}
