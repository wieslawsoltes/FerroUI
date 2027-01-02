//! Questions about form controls: their values, and the cells they are linked with.

use super::super::SpreadsheetEditor;
use super::Question;
use crate::forms::{is_on, text_of, value_of, Number};
use crate::session::SpreadsheetSession;
use ferroui_base::Ref;
use ferroui_controls::TextBox;
use ferroui_spreadsheet_core::control::{CheckState, ControlKind, FormControl, ListSelection};
use ferroui_spreadsheet_core::formula::{parse_formula, Expression};
use std::sync::Arc;

const TITLE: &str = "Format Control";
const STATES: [CheckState; 3] = [CheckState::Off, CheckState::On, CheckState::Mixed];
const SELECTIONS: [ListSelection; 3] = [ListSelection::Single, ListSelection::Multiple, ListSelection::Extended];

fn shown(formula: Option<&Arc<Expression>>) -> String {
    formula.map(|formula| formula.to_string()).unwrap_or_default()
}

/// The cells that a field names: `Ok(None)` where it is empty, and an error where they are none.
fn cells_in(session: &SpreadsheetSession, input: &TextBox) -> Result<Option<Arc<Expression>>, ()> {
    let text = text_of(input);
    let text = text.trim().trim_start_matches('=').trim();
    if text.is_empty() {
        return Ok(None);
    }
    let (sheet, range) = session.range_named(text).ok_or(())?;
    let mut formula = parse_formula(text).map_err(drop)?;
    // References are absolute, and names stay.
    if let Expression::Reference(reference) = &mut formula {
        let absolute = session.read_workbook(|workbook| workbook.absolute_reference(sheet, range)).ok_or(())?;
        reference.area = absolute.area;
    }
    Ok(Some(Arc::new(formula)))
}

impl SpreadsheetEditor {
    /// Asks for the values of the selected form controls, which are of one kind.
    pub fn show_format_control(&self) -> bool {
        let controls = self.grid().selected_controls();
        let Some((_, control)) = controls.first().cloned() else { return false };
        let kind = control.kind;
        if self.is_read_only() || controls.iter().any(|(_, other)| other.kind != kind) {
            return false;
        }
        let ids: Vec<u32> = controls.iter().map(|(id, _)| *id).collect();
        let is_one = ids.len() == 1;
        let form = self.picking_form().with_labels(130.0);
        let text = (kind.has_text() && is_one).then(|| form.lines("Text", &control.text, 44.0));
        let mut first: Option<Ref<TextBox>> = text.clone();
        let states = matches!(kind, ControlKind::CheckBox | ControlKind::OptionButton).then(|| {
            form.heading("Value");
            let now = STATES.iter().position(|state| *state == control.state).unwrap_or(0);
            let count = if kind == ControlKind::CheckBox { 3 } else { 2 };
            form.radio(&["Unchecked", "Checked", "Mixed"][..count], now.min(count - 1))
        });
        let limits = kind.has_limits().then(|| {
            let number = |name: &str, value: u32| {
                form.number(name, Number::COUNT.from(0.0, f64::from(FormControl::LARGEST)), f64::from(value))
            };
            let value = number("Current value", control.value);
            let (low, high) = (number("Minimum value", control.minimum), number("Maximum value", control.maximum));
            let step = number("Incremental change", control.step);
            let page = (kind == ControlKind::ScrollBar).then(|| number("Page change", control.page));
            let lies = (kind == ControlKind::ScrollBar).then(|| form.check("Horizontal", control.is_horizontal));
            (value, low, high, step, page, lies)
        });
        let source_name = match kind {
            ControlKind::Label => Some("Text from cell"),
            kind if kind.has_items() => Some("Input range"),
            _ => None,
        };
        let source = source_name.map(|name| form.range(name, &shown(control.source.as_ref())));
        let link = kind.has_link().then(|| form.range("Cell link", &shown(control.link.as_ref())));
        if first.is_none() {
            first = source.clone().or_else(|| link.clone());
        }
        let lines = (kind == ControlKind::DropDown)
            .then(|| form.number("Drop down lines", Number::COUNT.from(1.0, 1_000.0), f64::from(control.lines)));
        let selection = (kind == ControlKind::ListBox).then(|| {
            form.heading("Selection type");
            let now = SELECTIONS.iter().position(|selection| *selection == control.selection).unwrap_or(0);
            form.radio(&["Single", "Multi", "Extend"], now)
        });
        let depth = kind.has_depth().then(|| form.check("3-D shading", control.has_depth));
        let macro_name = form.text("Macro", &control.macro_name);
        form.note("The name of a macro is kept in the file. It runs in Excel, not here.");
        let question = Question::new(TITLE, form);
        let question = match &first {
            Some(first) => question.first(first),
            None => question,
        };
        self.ask(question.answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let mut changed = FormControl::clone(&control);
            for (input, formula) in [(&source, &mut changed.source), (&link, &mut changed.link)] {
                let Some(input) = input else { continue };
                match cells_in(&session, input) {
                    Ok(cells) => *formula = cells,
                    Err(()) => {
                        this.tell(TITLE, "The reference is not valid.");
                        return false;
                    }
                }
            }
            if let Some(states) = &states {
                changed.state = STATES[states.index().min(2)];
            }
            if let Some((value, low, high, step, page, lies)) = &limits {
                let number = |input, usual: u32| value_of(input, f64::from(usual)).round() as u32;
                (changed.minimum, changed.maximum) = (number(low, control.minimum), number(high, control.maximum));
                if changed.minimum > changed.maximum {
                    this.tell(TITLE, "The maximum has to be larger than the minimum.");
                    return false;
                }
                changed.value = changed.clamp(value_of(value, f64::from(control.value)));
                changed.step = number(step, control.step);
                changed.page = page.as_ref().map_or(control.page, |page| number(page, control.page));
                changed.is_horizontal = lies.as_ref().map_or(control.is_horizontal, |lies| is_on(lies));
            }
            if let Some(lines) = &lines {
                changed.lines = value_of(lines, f64::from(control.lines)).round() as u32;
            }
            if let Some(selection) = &selection {
                changed.selection = SELECTIONS[selection.index().min(2)];
            }
            if let Some(depth) = &depth {
                changed.has_depth = is_on(depth);
            }
            if let Some(text) = &text {
                changed.text = text_of(text).replace("\r\n", "\n").into();
            }
            changed.macro_name = text_of(&macro_name).trim().into();
            let (sheet, environment) = (session.active_sheet(), session.environment());
            let done = session.edit(TITLE, None, |workbook| {
                workbook.change_controls(sheet, &ids, |known| {
                    // Several have texts of their own.
                    let text = if is_one { changed.text.clone() } else { known.text.clone() };
                    *known = FormControl { text, font: known.font.clone(), ..changed.clone() };
                })?;
                // The linked cell gets the value that was asked for.
                let id = ids[0];
                let is_changed = (changed.state, changed.value) != (control.state, control.value);
                if is_changed || changed.link != control.link && (changed.state != CheckState::Off || kind.has_limits()) {
                    workbook.link_control(sheet, id, &environment)?;
                }
                Ok(())
            });
            done.is_some()
        }))
    }
}
