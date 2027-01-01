//! The rows of panes and dialogs: a label and a control, which reads its value from the editor and
//! changes it there.

use crate::session::PresentationSession;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_base::utilities::Decimal;
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    Button, CheckBox, ComboBox, Control, Dock, DockPanel, Expander, NumericUpDown, StackPanel, TextBlock, TextBox,
};
use ferroui_controls_office::{ColorButton, PaletteColor};
use ferroui_presentation::edit::Editor;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The width of the labels.
const LABEL: f64 = 110.0;

/// Brings a control up to date with the editor.
type Update = Box<dyn Fn(&Editor)>;

/// What the rows of a pane have together.
pub(crate) struct FormState {
    session: RefCell<Option<Rc<PresentationSession>>>,
    updates: RefCell<Vec<Update>>,
    /// The controls are being brought up to date, so their changes are not the user's.
    is_updating: Cell<bool>,
}

/// A column of rows.
#[derive(Clone)]
pub(crate) struct Form {
    state: Rc<FormState>,
    panel: Ref<StackPanel>,
}

/// How a number is shown.
#[derive(Clone, Copy)]
pub(crate) struct Number {
    pub minimum: f64,
    pub maximum: f64,
    pub step: f64,
    /// A format such as `0.##"`.
    pub format: &'static str,
}

impl Number {
    /// Inches, for EMU.
    pub const INCHES: Self = Self { minimum: -500.0, maximum: 500.0, step: 0.1, format: "0.##\"\\\"\"" };
    pub const POINTS: Self = Self { minimum: 0.0, maximum: 1_584.0, step: 1.0, format: "0.## pt" };
    pub const PERCENT: Self = Self { minimum: 0.0, maximum: 100.0, step: 5.0, format: "0'%'" };
    pub const DEGREES: Self = Self { minimum: -3_600.0, maximum: 3_600.0, step: 5.0, format: "0.#'°'" };
    pub const SECONDS: Self = Self { minimum: 0.0, maximum: 3_600.0, step: 0.25, format: "00.00" };

    pub const fn from(self, minimum: f64, maximum: f64) -> Self {
        Self { minimum, maximum, ..self }
    }
}

pub(crate) fn label(text: &str) -> Ref<TextBlock> {
    let label = TextBlock::new();
    label.set_text(Some(text));
    label.set_vertical_alignment(VerticalAlignment::Center);
    label.set_text_wrapping(TextWrapping::Wrap);
    label
}

pub(crate) fn button(text: &str, run: impl Fn() + 'static) -> Ref<Button> {
    let button = Button::new();
    button.set_content(Some(Rc::new(text.to_owned())));
    button.click(move |_, _| run());
    button
}

impl Form {
    pub fn new() -> Self {
        let panel = StackPanel::new();
        panel.set_spacing(6.0);
        let state =
            FormState { session: RefCell::default(), updates: RefCell::default(), is_updating: Cell::new(false) };
        Self { state: Rc::new(state), panel }
    }

    pub fn panel(&self) -> &Ref<StackPanel> {
        &self.panel
    }

    pub fn session(&self) -> Option<Rc<PresentationSession>> {
        self.state.session.borrow().clone()
    }

    pub fn set_session(&self, session: Option<&Rc<PresentationSession>>) {
        *self.state.session.borrow_mut() = session.cloned();
        self.update();
    }

    /// Shows what the editor has now.
    pub fn update(&self) {
        let Some(session) = self.session() else { return };
        self.state.is_updating.set(true);
        session.read(|editor| self.state.updates.borrow().iter().for_each(|update| update(editor)));
        self.state.is_updating.set(false);
    }

    pub fn on_update(&self, update: impl Fn(&Editor) + 'static) {
        self.state.updates.borrow_mut().push(Box::new(update));
    }

    /// Changes something for a control, unless it is the control that is brought up to date.
    fn edit(state: &Rc<FormState>, edit: impl FnOnce(&mut Editor)) {
        if state.is_updating.get() {
            return;
        }
        let session = state.session.borrow().clone();
        if let Some(session) = session {
            session.edit(edit);
        }
    }

    pub fn add(&self, control: impl ferroui_base::IntoRef<Control>) {
        self.panel.children().add(control.into_ref());
    }

    /// A part of the pane with a heading that opens and closes it. It is there while `is_shown`.
    pub fn section(&self, title: &str, is_open: bool, is_shown: impl Fn(&Editor) -> bool + 'static) -> Self {
        let part = Self { state: Rc::clone(&self.state), panel: StackPanel::new() };
        part.panel.set_spacing(6.0);
        let expander = Expander::new();
        expander.set_header(Some(Rc::new(title.to_owned())));
        expander.set_content(Some(Rc::new(part.panel.clone())));
        expander.set_is_expanded(is_open);
        expander.set_horizontal_alignment(HorizontalAlignment::Stretch);
        self.add(expander.clone());
        self.on_update(move |editor| expander.set_is_visible(is_shown(editor)));
        part
    }

    /// Rows that are there while `is_shown`.
    pub fn group(&self, is_shown: impl Fn(&Editor) -> bool + 'static) -> Self {
        let part = Self { state: Rc::clone(&self.state), panel: StackPanel::new() };
        part.panel.set_spacing(6.0);
        self.add(part.panel.clone());
        let panel = part.panel.clone();
        self.on_update(move |editor| panel.set_is_visible(is_shown(editor)));
        part
    }

    pub fn heading(&self, text: &str) {
        let heading = label(text);
        heading.set_font_weight(FontWeight::SemiBold);
        heading.set_margin(Thickness::new(0.0, 6.0, 0.0, 0.0));
        self.add(heading);
    }

    /// A control with its label in front of it.
    pub fn row(&self, text: &str, control: impl ferroui_base::IntoRef<Control>) {
        let row = DockPanel::new();
        let label = label(text);
        label.set_width(LABEL);
        DockPanel::set_dock(&label, Dock::Left);
        row.children().add(label);
        let control = control.into_ref();
        AutomationProperties::set_name(&control, Some(text));
        row.children().add(control);
        self.add(row);
    }

    pub fn number(
        &self,
        text: &str,
        kind: Number,
        get: impl Fn(&Editor) -> Option<f64> + 'static,
        set: impl Fn(&mut Editor, f64) + 'static,
    ) {
        let number = NumericUpDown::new();
        number.set_minimum(Decimal::from_f64(kind.minimum));
        number.set_maximum(Decimal::from_f64(kind.maximum));
        number.set_increment(Decimal::from_f64(kind.step));
        number.set_format_string(kind.format);
        number.set_clip_value_to_min_max(true);
        number.set_min_width(90.0);
        let state = Rc::clone(&self.state);
        number.value_changed(move |_, e| {
            if let Some(value) = e.new_value() {
                Self::edit(&state, |editor| set(editor, value.to_f64()));
            }
        });
        self.row(text, number.clone());
        // The digits that are shown are enough.
        let round = |value: f64| (value * 100.0).round() / 100.0;
        self.on_update(move |editor| {
            let value = get(editor).map(round);
            if number.value().map(|value| round(value.to_f64())) != value {
                number.set_numeric_value(value.map(Decimal::from_f64));
            }
        });
    }

    /// A number that is taken from elsewhere while its box is empty.
    pub fn automatic_number(
        &self,
        text: &str,
        get: impl Fn(&Editor) -> Option<f64> + 'static,
        set: impl Fn(&mut Editor, Option<f64>) + 'static,
    ) {
        let input = self.text(
            text,
            1,
            move |editor| get(editor).map(|value| value.to_string()).unwrap_or_default(),
            move |editor, text| match text.trim() {
                "" => set(editor, None),
                text => {
                    if let Some(value) = text.replace(',', ".").parse().ok().filter(|value: &f64| value.is_finite()) {
                        set(editor, Some(value));
                    }
                }
            },
        );
        input.set_placeholder_text(Some("Auto"));
    }

    /// One of the names that there are for what is selected. Without any, the row is hidden.
    pub fn choice_of(
        &self,
        text: &str,
        get: impl Fn(&Editor) -> (Vec<String>, Option<usize>) + 'static,
        set: impl Fn(&mut Editor, usize) + 'static,
    ) {
        let get = Rc::new(get);
        let (count, selected) = (Rc::clone(&get), Rc::clone(&get));
        let part = self.group(move |editor| !count(editor).0.is_empty());
        let names: RefCell<Vec<String>> = RefCell::default();
        let choice = Rc::new(RefCell::new(None::<Ref<ComboBox>>));
        let own = Rc::clone(&choice);
        part.on_update(move |editor| {
            let (new, _) = get(editor);
            if let Some(choice) = own.borrow().as_ref().filter(|_| *names.borrow() != new) {
                choice.items().clear();
                for name in &new {
                    choice.items().add(Some(Rc::new(name.clone())));
                }
                *names.borrow_mut() = new;
            }
        });
        *choice.borrow_mut() = Some(part.choice(text, &[], move |editor| selected(editor).1, set));
    }

    pub fn check(
        &self,
        text: &str,
        get: impl Fn(&Editor) -> Option<bool> + 'static,
        set: impl Fn(&mut Editor, bool) + 'static,
    ) {
        let check = CheckBox::new();
        check.set_content(Some(Rc::new(text.to_owned())));
        let state = Rc::clone(&self.state);
        check.is_checked_changed(move |sender, _| {
            let Some(check) = sender.downcast_ref::<CheckBox>() else { return };
            if let Some(value) = check.is_checked() {
                Self::edit(&state, |editor| set(editor, value));
            }
        });
        self.add(check.clone());
        self.on_update(move |editor| {
            let value = get(editor);
            if check.is_checked() != value {
                check.set_is_checked(value);
            }
        });
    }

    /// One of several names.
    pub fn choice(
        &self,
        text: &str,
        names: &[&str],
        get: impl Fn(&Editor) -> Option<usize> + 'static,
        set: impl Fn(&mut Editor, usize) + 'static,
    ) -> Ref<ComboBox> {
        let choice = ComboBox::new();
        for name in names {
            choice.items().add(Some(Rc::new((*name).to_owned())));
        }
        choice.set_horizontal_alignment(HorizontalAlignment::Stretch);
        let state = Rc::clone(&self.state);
        choice.selection_changed(move |sender, _| {
            let Some(index) = sender.downcast_ref::<ComboBox>().map(|choice| choice.selected_index()) else { return };
            if let Ok(index) = usize::try_from(index) {
                Self::edit(&state, |editor| set(editor, index));
            }
        });
        if text.is_empty() {
            self.add(choice.clone());
        } else {
            self.row(text, choice.clone());
        }
        let own = choice.clone();
        self.on_update(move |editor| {
            let index = get(editor).map_or(-1, |index| index as i32);
            if own.selected_index() != index {
                own.set_selected_index(index);
            }
        });
        choice
    }

    /// A color with its palette. While the pointer is over a color, the slide shows it.
    pub fn color(
        &self,
        text: &str,
        none: Option<&str>,
        get: impl Fn(&Editor) -> Option<PaletteColor> + 'static,
        set: impl Fn(&mut Editor, PaletteColor) + 'static,
    ) {
        let button = ColorButton::new();
        button.palette().set_none(none);
        button.set_horizontal_alignment(HorizontalAlignment::Left);
        #[allow(clippy::type_complexity)]
        let set: Rc<dyn Fn(&mut Editor, PaletteColor)> = Rc::new(set);
        connect_palette(button.palette(), &self.state, &set);
        self.row(text, button.clone());
        self.on_update(move |editor| {
            let context = editor.laid().context.clone();
            button.palette().set_scheme(&context.theme.colors, &context.colors);
            button.set_color(get(editor));
        });
    }

    /// A line of text, which is taken with Enter and when the box loses the focus.
    pub fn text(
        &self,
        text: &str,
        lines: i32,
        get: impl Fn(&Editor) -> String + 'static,
        set: impl Fn(&mut Editor, &str) + 'static,
    ) -> Ref<TextBox> {
        let input = TextBox::new();
        if lines > 1 {
            input.set_accepts_return(true);
            input.set_text_wrapping(TextWrapping::Wrap);
            input.set_min_lines(lines);
        }
        let state = Rc::clone(&self.state);
        let weak: WeakRef<TextBox> = input.downgrade();
        let take = Rc::new(move || {
            if let Some(input) = weak.upgrade() {
                let text = input.text().unwrap_or_default();
                Self::edit(&state, |editor| set(editor, &text));
            }
        });
        let on_focus = Rc::clone(&take);
        input.add_handler(ferroui_base::input::InputElement::lost_focus_event(), move |_, _| on_focus());
        if lines <= 1 {
            input.add_handler(ferroui_base::input::InputElement::key_down_event(), move |_, e| {
                if e.key == ferroui_base::input::Key::Enter {
                    take();
                }
            });
        }
        if text.is_empty() {
            self.add(input.clone());
        } else {
            self.row(text, input.clone());
        }
        let own = input.clone();
        self.on_update(move |editor| {
            let text = get(editor);
            if !own.is_focused() && own.text().unwrap_or_default() != text {
                own.set_text(Some(&text));
            }
        });
        input
    }

    /// A button that changes something.
    pub fn action(&self, text: &str, run: impl Fn(&mut Editor) + 'static) {
        let state = Rc::clone(&self.state);
        let button = button(text, move || Self::edit(&state, |editor| run(editor)));
        self.add(button);
    }
}

#[allow(clippy::type_complexity)]
fn connect_palette(
    palette: &Ref<ferroui_controls_office::ColorPalette>,
    state: &Rc<FormState>,
    set: &Rc<dyn Fn(&mut Editor, PaletteColor)>,
) {
    let own = Rc::clone(state);
    crate::flyouts::connect_eyedropper(palette, move || own.session.borrow().clone());
    let (own, change) = (Rc::clone(state), Rc::clone(set));
    palette.picked(move |color| Form::edit(&own, |editor| change(editor, color))).detach();
    let (own, change) = (Rc::clone(state), Rc::clone(set));
    palette
        .previewed(move |color| {
            let Some(session) = own.session.borrow().clone() else { return };
            match color {
                Some(color) => session.preview(Some(&|editor: &mut Editor| change(editor, color))),
                None => session.preview(None),
            }
        })
        .detach();
}
