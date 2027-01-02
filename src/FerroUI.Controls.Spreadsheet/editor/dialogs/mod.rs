//! What the editor asks before it does something. A question is a card above the editor, so it is
//! the same in a window, on a phone and in a browser. A question about cells lets them be chosen in
//! the grid while it is open.

mod auditing;
mod cells;
mod charts;
pub(crate) mod conditional;
mod controls;
mod data;
mod format;
mod functions;
mod insert;
mod names;
pub(crate) mod page;
mod pivots;
pub(crate) mod quick_rules;
mod review;
mod scenarios;
mod sheets;
mod spelling;
mod tables;
mod validation;

use super::SpreadsheetEditor;
use crate::forms::{button, label, Form, Picker};
use crate::grid::{GridAnswer, GridQuestion};
use crate::session::this_year;
use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers, StandardCursorType};
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::media::FontWeight;
use ferroui_base::{IntoRef, ObjectType, Point, Ref, Thickness, WeakRef};
use ferroui_controls::{Border, Button, ComboBox, Control, Panel, ScrollViewer, StackPanel, TextBox, TopLevel};
use ferroui_spreadsheet_core::address::CellRef;
use ferroui_spreadsheet_core::input::parse_number;
use ferroui_spreadsheet_core::validation::ErrorStyle;
use ferroui_spreadsheet_core::{DateSystem, EditError, Expression, Formula, FormulaKind};
pub(super) use format::parent_row;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// What the button of an answer does: `true` closes the card.
pub(super) type Accept = Rc<dyn Fn(&SpreadsheetEditor) -> bool>;

/// A question that is open. Only the last one is shown; the others wait below it with what was typed.
pub(super) struct Dialog {
    id: u32,
    title: String,
    pub(super) card: Ref<StackPanel>,
    accept: Accept,
    /// What the button at the end does, and Escape.
    cancel: Option<Accept>,
    picker: Option<Rc<Picker>>,
    /// What had the focus before.
    focused: Option<WeakRef<InputElement>>,
}

/// A question: its card, and what its buttons do.
pub(super) struct Question<'a> {
    pub title: &'a str,
    pub form: Form,
    pub first: Option<Ref<InputElement>>,
    /// The buttons before the last one. The first is the usual one: Enter presses it.
    pub answers: Vec<(&'a str, Accept)>,
    /// The name of the last button, which changes nothing.
    pub cancel: &'a str,
    /// What is done when it is pressed.
    pub cancelled: Option<Accept>,
}

impl<'a> Question<'a> {
    pub fn new(title: &'a str, form: Form) -> Self {
        Self { title, form, first: None, answers: Vec::new(), cancel: "Cancel", cancelled: None }
    }

    /// The control that gets the focus.
    pub fn first(mut self, control: &impl IntoInput) -> Self {
        self.first = Some(control.to_input());
        self
    }

    pub fn answer(mut self, name: &'a str, accept: impl Fn(&SpreadsheetEditor) -> bool + 'static) -> Self {
        self.answers.push((name, Rc::new(accept)));
        self
    }
}

/// A control that can have the focus.
pub(super) trait IntoInput {
    fn to_input(&self) -> Ref<InputElement>;
}

impl<T: ObjectType> IntoInput for Ref<T>
where
    for<'a> &'a Ref<T>: IntoRef<InputElement>,
{
    fn to_input(&self) -> Ref<InputElement> {
        self.into_ref()
    }
}

impl SpreadsheetEditor {
    /// A form whose ranges can be chosen in the grid.
    fn picking_form(&self) -> Form {
        match self.session() {
            Some(session) => Form::with_picker(Picker::new(&session, self.grid())),
            None => Form::new(),
        }
    }

    /// Opens a question in place of the ones that are open.
    pub(super) fn ask(&self, question: Question<'_>) -> bool {
        self.close_dialogs();
        self.ask_above(question)
    }

    pub(super) fn close_dialogs(&self) {
        while self.has_dialog() {
            self.close_dialog();
        }
    }

    /// Opens a question above the one that is open, which comes back after it.
    pub(super) fn ask_above(&self, question: Question<'_>) -> bool {
        self.close_filter_menu();
        let id = self.next_dialog.get();
        self.next_dialog.set(id.wrapping_add(1));
        let Question { title, form, first, answers, cancel, cancelled } = question;
        let panel = StackPanel::new();
        panel.set_spacing(12.0);
        panel.set_min_width(340.0);
        let heading = label(title);
        heading.set_font_size(18.0);
        heading.set_font_weight(FontWeight::SemiBold);
        let bar = Border::new();
        bar.set_background(Some(crate::util::brush(0)));
        bar.set_cursor(Some(ferroui_base::input::Cursor::new(StandardCursorType::SizeAll)));
        bar.set_child(Some(heading.into_ref()));
        self.let_move(&bar);
        panel.children().add(bar);
        let viewer = ScrollViewer::new();
        viewer.set_max_height(self.room_for_form());
        // The scroll bar is beside the form, over the edge of the card.
        viewer.set_margin(Thickness::new(0.0, 0.0, -12.0, 0.0));
        form.panel().set_margin(Thickness::new(0.0, 0.0, 12.0, 0.0));
        viewer.set_content(crate::forms::boxed(form.panel().clone()));
        panel.children().add(viewer);
        let buttons = StackPanel::new();
        buttons.set_orientation(Orientation::Horizontal);
        buttons.set_horizontal_alignment(HorizontalAlignment::Right);
        buttons.set_spacing(8.0);
        for (index, (name, accept)) in answers.iter().enumerate() {
            let (weak, accept) = (self.to_ref().downgrade(), Rc::clone(accept));
            let button = button(name, move || {
                if let Some(this) = weak.upgrade() {
                    this.finish(id, &accept);
                }
            });
            if index == 0 {
                button.classes().add("accent");
            }
            buttons.children().add(button);
        }
        let weak = self.to_ref().downgrade();
        buttons.children().add(button(cancel, move || {
            if let Some(this) = weak.upgrade() {
                this.cancel_dialog();
            }
        }));
        let usual = buttons.children().to_vec().first().map(IntoInput::to_input);
        panel.children().add(buttons);
        let weak = self.to_ref().downgrade();
        panel.add_handler(InputElement::key_down_event(), move |_, e: &KeyEventArgs| {
            let Some(this) = weak.upgrade() else { return };
            match e.key {
                Key::Escape => this.cancel_dialog(),
                Key::Enter if e.key_modifiers == KeyModifiers::NONE && !has_own_enter(&this) => this.accept_dialog(),
                _ => return,
            }
            e.set_handled(true);
        });

        let Some(place) = self.parts.borrow().dialog.clone() else {
            return false;
        };
        let focused = self.focused_control().map(|focused| focused.downgrade());
        if let Some(below) = self.dialogs.borrow().last() {
            below.card.set_is_visible(false);
        }
        self.dialogs.borrow_mut().push(Dialog {
            id,
            title: title.to_owned(),
            card: panel.clone(),
            accept: answers.first().map_or_else(|| Rc::new(|_: &Self| true) as Accept, |(_, accept)| Rc::clone(accept)),
            cancel: cancelled,
            picker: form.picker().cloned(),
            focused,
        });
        // A message has only its buttons.
        let first = first.or(usual);
        // The questions are in the window only when the place for them is measured.
        if let Some(first) = first {
            let weak = first.downgrade();
            first
                .attached_to_visual_tree(move |_| {
                    let Some(first) = weak.upgrade() else { return };
                    first.focus();
                    let Some(input) = first.cast::<TextBox>() else {
                        return;
                    };
                    if input.accepts_return() {
                        // What is in a text of several lines is continued.
                        input.set_caret_index(input.text().map_or(0, |text| text.encode_utf16().count() as i32));
                    } else {
                        input.select_all();
                    }
                })
                .detach();
        }
        let cards = match place.child().and_then(|child| child.cast::<Panel>()) {
            Some(cards) => cards,
            None => {
                let cards = Panel::new();
                place.set_child(Some(cards.clone().into_ref()));
                cards
            }
        };
        // What is not shown cannot get the focus, which the card gives as it comes into the window.
        self.show_host(true);
        cards.children().add(panel);
        true
    }

    /// Shows what is around the cards, or hides it when no question is open.
    fn show_host(&self, is_new: bool) {
        let host = self.parts.borrow().dialog_host.clone();
        let Some(host) = host else { return };
        let dialogs = self.dialogs.borrow();
        host.set_is_visible(!dialogs.is_empty());
        let (Some(dialog), Some(host)) = (dialogs.last(), host.cast::<Border>()) else {
            return;
        };
        // The cells can be used while their ranges are asked for.
        host.set_background(if dialog.picker.is_some() { None } else { Some(crate::util::brush(0x6000_0000)) });
        if let Some(card) = host.child().filter(|_| is_new) {
            card.set_margin(Thickness::uniform(16.0));
        }
    }

    /// How high the questions are before they scroll.
    fn room_for_form(&self) -> f64 {
        (self.bounds().height - 190.0).clamp(160.0, 560.0)
    }

    fn focused_control(&self) -> Option<Ref<InputElement>> {
        TopLevel::get_top_level(Some(self))?.focus_manager().get_focused_element()
    }

    /// Lets the card be dragged by its heading, away from the cells it is about.
    fn let_move(&self, heading: &Ref<Border>) {
        let start: Rc<Cell<Option<(Point, Thickness)>>> = Rc::default();
        let weak = self.to_ref().downgrade();
        let card = move || {
            weak.upgrade().and_then(|this| this.parts.borrow().dialog.as_ref()?.parent()?.cast::<Border>()).zip(weak.upgrade())
        };
        let card = Rc::new(card);
        let (begin, find) = (Rc::clone(&start), Rc::clone(&card));
        heading.pointer_pressed(move |_, e| {
            let Some((card, this)) = find() else { return };
            begin.set(Some((e.get_position(Some(&*this)), card.margin())));
            e.set_handled(true);
        });
        let (begin, find) = (Rc::clone(&start), Rc::clone(&card));
        heading.pointer_moved(move |_, e| {
            let (Some((from, margin)), Some((card, this))) = (begin.get(), find()) else {
                return;
            };
            let by = e.get_position(Some(&*this)) - from;
            // A margin on one side moves what is in the middle half as far.
            let (x, y) = (by.x * 2.0, by.y * 2.0);
            card.set_margin(Thickness::new(margin.left + x, margin.top + y, margin.right - x, margin.bottom - y));
        });
        heading.pointer_released(move |_, _| start.set(None));
    }

    fn finish(&self, id: u32, accept: &Accept) {
        self.is_accepted.set(true);
        if accept(self) {
            self.close(id);
        }
        self.is_accepted.set(false);
    }

    /// Does what the open question asks for, as its first button does.
    pub fn accept_dialog(&self) {
        let open = self.dialogs.borrow().last().map(|dialog| (dialog.id, Rc::clone(&dialog.accept)));
        if let Some((id, accept)) = open {
            self.finish(id, &accept);
        }
    }

    /// Whether the editor asks something.
    pub fn has_dialog(&self) -> bool {
        !self.dialogs.borrow().is_empty()
    }

    /// The heading of the open question.
    pub fn dialog_title(&self) -> Option<String> {
        self.dialogs.borrow().last().map(|dialog| dialog.title.clone())
    }

    fn cancel_dialog(&self) {
        let cancel = self.dialogs.borrow().last().and_then(|dialog| dialog.cancel.clone());
        self.close_dialog();
        if let Some(cancel) = cancel {
            cancel(self);
        }
    }

    /// Closes the open question without doing anything.
    pub fn close_dialog(&self) {
        let open = self.dialogs.borrow().last().map(|dialog| dialog.id);
        if let Some(id) = open {
            self.close(id);
        }
    }

    fn close(&self, id: u32) {
        let (dialog, was_shown) = {
            let mut dialogs = self.dialogs.borrow_mut();
            let Some(index) = dialogs.iter().position(|dialog| dialog.id == id) else {
                return;
            };
            let was_shown = index + 1 == dialogs.len();
            (dialogs.remove(index), was_shown)
        };
        let cards = self.parts.borrow().dialog.as_ref().and_then(|place| place.child()?.cast::<Panel>());
        if let Some(cards) = cards {
            let card: Ref<Control> = dialog.card.clone().into_ref();
            cards.children().remove(&card);
        }
        if let Some(picker) = dialog.picker {
            picker.end();
        }
        #[cfg(feature = "macros")]
        if !self.has_dialog() {
            self.dialogs_closed(self.is_accepted.get());
        }
        if !was_shown {
            return;
        }
        if let Some(below) = self.dialogs.borrow().last() {
            below.card.set_is_visible(true);
        }
        self.show_host(false);
        match dialog.focused.and_then(|focused| focused.upgrade()) {
            Some(focused) => {
                focused.focus();
            }
            None => self.focus_cells(),
        }
    }

    /// Ends choosing cells: what was selected meanwhile stays selected.
    fn keep_selection(&self) {
        if let Some(dialog) = self.dialogs.borrow().last() {
            if let Some(picker) = &dialog.picker {
                picker.forget();
            }
        }
    }

    /// Says something. A question that is open comes back after it.
    pub(super) fn tell(&self, title: &str, text: &str) {
        let form = Form::new();
        form.note(text);
        self.ask_above(Question { cancel: "OK", ..Question::new(title, form) });
    }

    /// Asks before something is done.
    pub(super) fn confirm(&self, title: &str, text: &str, accept: &str, run: impl Fn() + 'static) {
        let form = Form::new();
        form.note(text);
        self.ask_above(Question::new(title, form).answer(accept, move |_| {
            run();
            true
        }));
    }

    /// Asks what happens to a value that its cell does not take.
    pub(super) fn ask_about_entry(&self, question: GridQuestion) {
        let form = Form::new();
        let more = match question.style {
            ErrorStyle::Warning => "\n\nDo you want to continue?",
            ErrorStyle::Stop | ErrorStyle::Information => "",
        };
        form.note(&format!("{}{more}", question.text));
        let with = |answer: GridAnswer| -> Accept {
            let give = Rc::clone(&question.answer);
            Rc::new(move |this: &Self| {
                this.close_dialog();
                give(answer);
                false
            })
        };
        let answers = match question.style {
            ErrorStyle::Stop => vec![("Retry", with(GridAnswer::Retry))],
            ErrorStyle::Warning => vec![("Yes", with(GridAnswer::Accept)), ("No", with(GridAnswer::Retry))],
            ErrorStyle::Information => vec![("OK", with(GridAnswer::Accept))],
        };
        let give = question.answer;
        let cancelled: Accept = Rc::new(move |_: &Self| {
            give(GridAnswer::Cancel);
            true
        });
        self.ask(Question { answers, cancelled: Some(cancelled), ..Question::new(&question.title, form) });
    }
}

/// Whether Enter is for the control that has the focus: a button, an open list or a text with lines.
fn has_own_enter(editor: &SpreadsheetEditor) -> bool {
    let Some(focused) = editor.focused_control() else {
        return false;
    };
    focused.clone().cast::<Button>().is_some()
        || focused.clone().cast::<ComboBox>().is_some_and(|choice| choice.is_drop_down_open())
        || focused.cast::<TextBox>().is_some_and(|input| input.accepts_return())
}

/// A formula that is typed while `active` is the active cell, as the cell at `origin` has it.
fn formula_at(text: &str, active: CellRef, origin: CellRef) -> Result<Arc<Expression>, EditError> {
    Ok(Arc::new(Formula::parse(text, active)?.at(origin)))
}

/// The text of a formula that belongs to `origin`, as `active` would have it.
fn formula_text(formula: &Expression, origin: CellRef, active: CellRef) -> String {
    Formula::new(formula.clone(), origin, FormulaKind::Single).at(active).to_string()
}

/// A formula, or what a user writes for a constant: a number, a date or a text.
fn operand_at(text: &str, active: CellRef, origin: CellRef, dates: DateSystem) -> Result<Arc<Expression>, EditError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(EditError::NoData);
    }
    if trimmed.starts_with('=') {
        return formula_at(trimmed, active, origin);
    }
    if let Some((number, _)) = parse_number(trimmed, dates, this_year()) {
        return Ok(Arc::new(Expression::Number(number)));
    }
    Ok(Arc::new(Expression::Text(trimmed.trim_matches('"').into())))
}

/// How an input shows an operand: constants as they were typed, and anything else as a formula.
fn operand_text(operand: &Expression, origin: CellRef, active: CellRef) -> String {
    match operand {
        Expression::Number(number) => number.to_string(),
        Expression::Text(text) => text.to_string(),
        other => format!("={}", formula_text(other, origin, active)),
    }
}
