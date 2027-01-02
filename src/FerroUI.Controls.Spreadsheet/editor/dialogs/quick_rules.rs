//! The short questions for conditional formats that a menu offers: one or two values, and a look.

use super::super::SpreadsheetEditor;
use super::conditional::{usual_look, PERIODS};
use super::format::{pick, picked};
use super::{operand_at, Question};
use crate::forms::{index_of, text_of, value_of, Form, Number};
use ferroui_base::Ref;
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::TextBox;
use ferroui_spreadsheet_core::conditional::{ConditionKind, ConditionalFormat, TextCondition, TimePeriod};
use ferroui_spreadsheet_core::style::{Border, BorderStyle, Color, Fill, StyleChange};
use ferroui_spreadsheet_core::validation::ComparisonOperator;
use ferroui_spreadsheet_core::EditError;
use std::rc::Rc;

/// A condition of the menus "Highlight Cells Rules" and "Top/Bottom Rules".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuickRule {
    Value(ComparisonOperator),
    Text,
    Date,
    Duplicates,
    Top { is_percent: bool, is_bottom: bool },
    Average { is_below: bool },
}

impl QuickRule {
    pub const HIGHLIGHT: [(&'static str, Self); 7] = [
        ("Greater Than…", Self::Value(ComparisonOperator::GreaterThan)),
        ("Less Than…", Self::Value(ComparisonOperator::LessThan)),
        ("Between…", Self::Value(ComparisonOperator::Between)),
        ("Equal To…", Self::Value(ComparisonOperator::Equal)),
        ("Text that Contains…", Self::Text),
        ("A Date Occurring…", Self::Date),
        ("Duplicate Values…", Self::Duplicates),
    ];

    pub const TOP_BOTTOM: [(&'static str, Self); 6] = [
        ("Top 10 Items…", Self::Top { is_percent: false, is_bottom: false }),
        ("Top 10%…", Self::Top { is_percent: true, is_bottom: false }),
        ("Bottom 10 Items…", Self::Top { is_percent: false, is_bottom: true }),
        ("Bottom 10%…", Self::Top { is_percent: true, is_bottom: true }),
        ("Above Average…", Self::Average { is_below: false }),
        ("Below Average…", Self::Average { is_below: true }),
    ];

    /// What the dialog is called, and what it says.
    fn words(self) -> (&'static str, &'static str) {
        use ComparisonOperator as O;
        match self {
            Self::Value(O::GreaterThan) => ("Greater Than", "Format cells that are greater than:"),
            Self::Value(O::LessThan) => ("Less Than", "Format cells that are less than:"),
            Self::Value(O::Between) => ("Between", "Format cells that are between:"),
            Self::Value(_) => ("Equal To", "Format cells that are equal to:"),
            Self::Text => ("Text That Contains", "Format cells that contain the text:"),
            Self::Date => ("A Date Occurring", "Format cells that contain a date occurring:"),
            Self::Duplicates => ("Duplicate Values", "Format cells that contain:"),
            Self::Top { is_bottom: false, .. } => ("Top Items", "Format cells that rank in the top:"),
            Self::Top { .. } => ("Bottom Items", "Format cells that rank in the bottom:"),
            Self::Average { is_below: false } => ("Above Average", "Format cells that are above the average."),
            Self::Average { .. } => ("Below Average", "Format cells that are below the average."),
        }
    }
}

/// The looks that the questions offer.
fn looks() -> [(&'static str, StyleChange); 6] {
    let look = |fill: Option<u32>, ink: Option<u32>| StyleChange {
        fill: fill.map(|color| Fill::solid(Color::rgb(color))),
        font_color: ink.map(Color::rgb),
        ..StyleChange::default()
    };
    let line = Some(Border::new(BorderStyle::Thin, Color::rgb(0x9C_00_06)));
    [
        ("Light Red Fill with Dark Red Text", usual_look()),
        ("Yellow Fill with Dark Yellow Text", look(Some(0xFF_EB_9C), Some(0x9C_57_00))),
        ("Green Fill with Dark Green Text", look(Some(0xC6_EF_CE), Some(0x00_61_00))),
        ("Light Red Fill", look(Some(0xFF_C7_CE), None)),
        ("Red Text", look(None, Some(0x9C_00_06))),
        ("Red Border", StyleChange { left: line, right: line, top: line, bottom: line, ..StyleChange::default() }),
    ]
}

type Read = Rc<dyn Fn() -> Result<ConditionKind, EditError>>;

impl SpreadsheetEditor {
    /// Asks for what a rule of a menu needs. The cells show the rule meanwhile.
    pub(crate) fn show_quick_rule(&self, rule: QuickRule) -> bool {
        let Some((session, sheet, ranges)) = self.target().filter(|_| !self.is_read_only()) else {
            return false;
        };
        let active = session.active_cell();
        let (dates, summary) = session.read_workbook(|workbook| (workbook.dates, workbook.summary(sheet, &ranges)));
        let bare = move |kind| ConditionalFormat {
            ranges: ranges.clone(),
            kind,
            style: StyleChange::default(),
            stop_if_true: false,
            is_pivot: false,
        };
        let origin = bare(ConditionKind::Duplicates).origin();
        let (title, text) = rule.words();
        let form = self.picking_form();
        form.note(text);
        let mut inputs: Vec<Ref<TextBox>> = Vec::new();
        let range = |form: &Form, name: &str, value: f64| {
            let text = if summary.numbers > 0 { value.to_string() } else { String::new() };
            form.range(name, &text)
        };
        let whole = |value: f64| if summary.maximum - summary.minimum > 10.0 { value.round() } else { value };
        let read: Read = match rule {
            QuickRule::Value(operator) => {
                let (low, high) = (summary.minimum, summary.maximum);
                let is_between = operator == ComparisonOperator::Between;
                let start = if is_between { low + (high - low) / 3.0 } else { f64::midpoint(low, high) };
                inputs.push(range(&form, "Value", whole(start)));
                if is_between {
                    inputs.push(range(&form, "and", whole(low + (high - low) / 1.5)));
                }
                let inputs = inputs.clone();
                Rc::new(move || {
                    let operand =
                        |index: usize| inputs.get(index).map(|input| operand_at(&text_of(input), active, origin, dates));
                    let first = operand(0).ok_or(EditError::NoData)??;
                    Ok(ConditionKind::Value { operator, first, second: operand(1).transpose()? })
                })
            }
            QuickRule::Text => {
                let own = session.read_sheet(|_, sheet| sheet.cells.value(active)).and_then(|value| match value {
                    ferroui_spreadsheet_core::CellValue::Text(text) => Some(text.to_string()),
                    _ => None,
                });
                let input = form.text("Text", &own.unwrap_or_default());
                inputs.push(input.clone());
                Rc::new(move || {
                    let text = text_of(&input);
                    let condition = TextCondition::Contains;
                    let kind = ConditionKind::Text { condition, text: text.as_str().into(), formula: None };
                    if text.is_empty() {
                        Err(EditError::NoData)
                    } else {
                        Ok(kind)
                    }
                })
            }
            QuickRule::Date => {
                let period = pick(&form, "Date is", &PERIODS, TimePeriod::Yesterday);
                Rc::new(move || Ok(ConditionKind::TimePeriod(picked(&period, &PERIODS).unwrap_or(TimePeriod::Yesterday))))
            }
            QuickRule::Duplicates => {
                let kind = form.choice("Values", &["Duplicate", "Unique"], 0);
                Rc::new(move || Ok(if index_of(&kind) == 1 { ConditionKind::Uniques } else { ConditionKind::Duplicates }))
            }
            QuickRule::Top { is_percent, is_bottom } => {
                let most = if is_percent { 100.0 } else { 1_000.0 };
                let name = if is_percent { "Percent" } else { "Items" };
                let rank = form.number(name, Number::COUNT.from(1.0, most), 10.0);
                Rc::new(move || {
                    let rank = value_of(&rank, 10.0).clamp(1.0, most) as u32;
                    Ok(ConditionKind::Top { rank, is_percent, is_bottom })
                })
            }
            QuickRule::Average { is_below } => {
                Rc::new(move || Ok(ConditionKind::Average { is_below, includes_equal: false, deviations: None }))
            }
        };
        let names: Vec<&str> = looks().iter().map(|(name, _)| *name).collect();
        let look = form.choice("Format with", &names, 0);
        let whole = Rc::new({
            let look = look.clone();
            move || -> Result<ConditionalFormat, EditError> {
                let style = looks().into_iter().nth(index_of(&look)).map(|(_, style)| style).unwrap_or_default();
                Ok(ConditionalFormat { style, ..bare(read()?) })
            }
        });
        let show = {
            let (weak, whole) = (self.to_ref().downgrade(), Rc::clone(&whole));
            move || {
                if let Some(this) = weak.upgrade() {
                    this.preview_rule(whole().ok().as_ref());
                }
            }
        };
        let show = Rc::new(show);
        for input in &inputs {
            let show = Rc::clone(&show);
            input.text_changed(move |_, _| show());
        }
        let on_look = Rc::clone(&show);
        look.selection_changed(move |_, _| on_look());
        let first = inputs.first().cloned();
        let mut question = Question::new(title, form).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let rule = match whole() {
                Ok(rule) => rule,
                Err(EditError::NoData) => {
                    session.tell("You must enter a value.");
                    return false;
                }
                Err(error) => {
                    session.report(&error);
                    return false;
                }
            };
            this.preview_rule(None);
            session.edit("Conditional Formatting", None, |workbook| workbook.add_conditional_format(sheet, rule)).is_some()
        });
        question.cancelled = Some(Rc::new(|this: &Self| {
            this.preview_rule(None);
            true
        }));
        if let Some(first) = first {
            question = question.first(&first);
        }
        let is_shown = self.ask(question);
        show();
        is_shown
    }

    /// Asks for the name of a style for cells that look like the active one, or with `changes` lets a
    /// style of the workbook have that look.
    pub fn show_cell_style(&self, changes: Option<&str>) -> bool {
        let Some(session) = self.session().filter(|_| !self.is_read_only()) else {
            return false;
        };
        let active = session.active_cell();
        let Some((style, free, parts)) = session.read_sheet(|workbook, sheet| {
            let known = |name: &str| workbook.styles.named.iter().any(|style| &*style.name == name);
            let free = (1..).map(|number| format!("Style {number}")).find(|name| !known(name)).unwrap_or_default();
            let parts = changes.and_then(|name| workbook.named_style(name)).map(|style| style.parts).unwrap_or_default();
            (ferroui_spreadsheet_core::CellStyle::clone(workbook.styles.get(sheet.style(active))), free, parts)
        }) else {
            return false;
        };
        let form = Form::new();
        let name = form.text("Style name", changes.unwrap_or(&free));
        form.heading("Style includes (by example)");
        let checks: [(&str, bool); 6] = [
            ("Number", parts.number_format),
            ("Alignment", parts.alignment),
            ("Font", parts.font),
            ("Border", parts.borders),
            ("Fill", parts.fill),
            ("Protection", parts.protection),
        ];
        let checks = checks.map(|(name, value)| form.check(name, value));
        let old = changes.map(str::to_owned);
        let title = if changes.is_some() { "Modify Style" } else { "New Cell Style" };
        self.ask(Question::new(title, form).first(&name.clone()).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let on = |index: usize| checks.get(index).is_some_and(|check| crate::forms::is_on(check as &ToggleButton));
            let parts = ferroui_spreadsheet_core::style::StyleParts {
                number_format: on(0),
                alignment: on(1),
                font: on(2),
                borders: on(3),
                fill: on(4),
                protection: on(5),
            };
            let name = text_of(&name);
            let done = session.edit("Cell Style", None, |workbook| {
                workbook.set_named_style(old.as_deref(), &name, style.clone(), parts)?;
                workbook.apply_named_style(
                    workbook.active_sheet,
                    &[ferroui_spreadsheet_core::RangeRef::cell(active)],
                    name.trim(),
                )
            });
            done.is_some()
        }))
    }
}
