//! The rows of panes and dialogs: a label and a control, which reads its value from the editor and
//! changes it there.

use super::FormatSession;
use crate::{ColorButton, ColorPalette, PaletteColor};
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{Color, FontWeight, TextWrapping};
use ferroui_base::threading::DispatcherPriority;
use ferroui_base::utilities::Decimal;
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    Button, CheckBox, ComboBox, Control, Dock, DockPanel, Expander, NumericUpDown, StackPanel, TextBlock, TextBox,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The width of the labels.
const LABEL: f64 = 110.0;

/// Brings controls up to date with the editor, those of a column of rows in their order.
type Updates<E> = RefCell<Vec<Box<dyn Fn(&E)>>>;

/// Changes something to a color.
type SetColor<E> = Rc<dyn Fn(&mut E, PaletteColor)>;

/// What the rows of a pane have together.
struct FormState<S: FormatSession> {
    session: RefCell<Option<Rc<S>>>,
    /// The parts with a heading, by the text of it.
    sections: RefCell<Vec<(String, WeakRef<Expander>)>>,
    /// The controls are being brought up to date, so their changes are not the user's.
    is_updating: Cell<bool>,
}

/// A column of rows for what is selected in a session. Its clones are the same column.
pub struct Form<S: FormatSession> {
    state: Rc<FormState<S>>,
    updates: Rc<Updates<S::Editor>>,
    panel: Ref<StackPanel>,
}

impl<S: FormatSession> Clone for Form<S> {
    fn clone(&self) -> Self {
        Self { state: Rc::clone(&self.state), updates: Rc::clone(&self.updates), panel: self.panel.clone() }
    }
}

impl<S: FormatSession> Default for Form<S> {
    fn default() -> Self {
        Self::new()
    }
}

/// How a number is shown, and what it can be.
#[derive(Clone, Copy, Debug)]
pub struct Number {
    pub minimum: f64,
    pub maximum: f64,
    pub step: f64,
    /// A format such as `0.##"`.
    pub format: &'static str,
}

impl Number {
    /// Inches, for EMU.
    pub const INCHES: Self = Self { minimum: -500.0, maximum: 500.0, step: 0.1, format: "0.##\\\"" };
    /// Centimeters, for EMU.
    pub const CENTIMETERS: Self = Self { minimum: -1_270.0, maximum: 1_270.0, step: 0.1, format: "0.##' cm'" };
    pub const POINTS: Self = Self { minimum: 0.0, maximum: 1_584.0, step: 1.0, format: "0.## pt" };
    pub const PERCENT: Self = Self { minimum: 0.0, maximum: 100.0, step: 5.0, format: "0'%'" };
    pub const DEGREES: Self = Self { minimum: -3_600.0, maximum: 3_600.0, step: 5.0, format: "0.#'°'" };
    pub const SECONDS: Self = Self { minimum: 0.0, maximum: 3_600.0, step: 0.25, format: "00.00" };

    pub const fn from(self, minimum: f64, maximum: f64) -> Self {
        Self { minimum, maximum, ..self }
    }
}

/// A text beside or above a control.
pub fn label(text: &str) -> Ref<TextBlock> {
    let label = TextBlock::new();
    label.set_text(Some(text));
    label.set_vertical_alignment(VerticalAlignment::Center);
    label.set_text_wrapping(TextWrapping::Wrap);
    label
}

/// A button with a text.
pub fn button(text: &str, run: impl Fn() + 'static) -> Ref<Button> {
    let button = Button::new();
    button.set_content(Some(Rc::new(text.to_owned())));
    button.click(move |_, _| run());
    button
}

impl<S: FormatSession> Form<S> {
    pub fn new() -> Self {
        Self::part_of(Rc::new(FormState {
            session: RefCell::default(),
            sections: RefCell::default(),
            is_updating: Cell::new(false),
        }))
    }

    fn part_of(state: Rc<FormState<S>>) -> Self {
        let panel = StackPanel::new();
        panel.set_spacing(6.0);
        Self { state, updates: Rc::default(), panel }
    }

    pub fn panel(&self) -> &Ref<StackPanel> {
        &self.panel
    }

    pub fn session(&self) -> Option<Rc<S>> {
        self.state.session.borrow().clone()
    }

    pub fn set_session(&self, session: Option<&Rc<S>>) {
        *self.state.session.borrow_mut() = session.cloned();
        self.update();
    }

    /// Shows what the editor has now.
    pub fn update(&self) {
        Self::update_rows(&self.state, &self.updates);
    }

    fn update_rows(state: &FormState<S>, updates: &Updates<S::Editor>) {
        let Some(session) = state.session.borrow().clone() else { return };
        state.is_updating.set(true);
        session.read(|editor| Self::run(updates, editor));
        state.is_updating.set(false);
    }

    fn run(updates: &Updates<S::Editor>, editor: &S::Editor) {
        updates.borrow().iter().for_each(|update| update(editor));
    }

    /// Runs `update` when the editor has changed, as long as the rows of this form can be seen.
    pub fn on_update(&self, update: impl Fn(&S::Editor) + 'static) {
        self.updates.borrow_mut().push(Box::new(update));
    }

    /// Changes something for a control, unless it is the control that is brought up to date.
    fn edit(state: &Rc<FormState<S>>, edit: impl FnOnce(&mut S::Editor)) {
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
    pub fn section(&self, title: &str, is_open: bool, is_shown: impl Fn(&S::Editor) -> bool + 'static) -> Self {
        let part = Self::part_of(Rc::clone(&self.state));
        let expander = Expander::new();
        expander.set_header(Some(Rc::new(title.to_owned())));
        expander.set_content(Some(Rc::new(part.panel.clone())));
        expander.set_is_expanded(is_open);
        expander.set_horizontal_alignment(HorizontalAlignment::Stretch);
        expander.set_horizontal_content_alignment(HorizontalAlignment::Stretch);
        // The rows of a part that is closed are brought up to date when it opens.
        let (state, updates) = (Rc::clone(&self.state), Rc::clone(&part.updates));
        expander.expanded(move |_, _| Self::update_rows(&state, &updates));
        self.add(expander.clone());
        self.state.sections.borrow_mut().push((title.to_owned(), expander.downgrade()));
        let updates = Rc::clone(&part.updates);
        self.on_update(move |editor| {
            let is_shown = is_shown(editor);
            expander.set_is_visible(is_shown);
            if is_shown && expander.is_expanded() {
                Self::run(&updates, editor);
            }
        });
        part
    }

    /// Opens a part by its heading, closes the others, and scrolls to it. Returns whether it is there
    /// for what is selected.
    pub fn show_section(&self, title: &str) -> bool {
        let sections: Vec<_> = self.state.sections.borrow().clone();
        let sections: Vec<_> = sections.iter().filter_map(|(name, part)| Some((name, part.upgrade()?))).collect();
        let Some((_, shown)) = sections.iter().find(|(name, part)| *name == title && part.is_visible()) else {
            return false;
        };
        for (_, part) in &sections {
            part.set_is_expanded(Ref::ptr_eq(part, shown));
        }
        // It has its place after the next layout.
        let part = shown.downgrade();
        let scroll = move || {
            if let Some(part) = part.upgrade() {
                part.bring_into_view();
            }
        };
        ferroui_base::threading::Dispatcher::ui_thread().post_local(scroll, DispatcherPriority::BACKGROUND);
        true
    }

    /// Rows that are there while `is_shown`.
    pub fn group(&self, is_shown: impl Fn(&S::Editor) -> bool + 'static) -> Self {
        let part = Self::part_of(Rc::clone(&self.state));
        self.add(part.panel.clone());
        let (panel, updates) = (part.panel.clone(), Rc::clone(&part.updates));
        self.on_update(move |editor| {
            let is_shown = is_shown(editor);
            panel.set_is_visible(is_shown);
            if is_shown {
                Self::run(&updates, editor);
            }
        });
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
        get: impl Fn(&S::Editor) -> Option<f64> + 'static,
        set: impl Fn(&mut S::Editor, f64) + 'static,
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
        get: impl Fn(&S::Editor) -> Option<f64> + 'static,
        set: impl Fn(&mut S::Editor, Option<f64>) + 'static,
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
        get: impl Fn(&S::Editor) -> (Vec<String>, Option<usize>) + 'static,
        set: impl Fn(&mut S::Editor, usize) + 'static,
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
        get: impl Fn(&S::Editor) -> Option<bool> + 'static,
        set: impl Fn(&mut S::Editor, bool) + 'static,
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
        get: impl Fn(&S::Editor) -> Option<usize> + 'static,
        set: impl Fn(&mut S::Editor, usize) + 'static,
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

    /// A color with its palette. While the pointer is over a color, the document shows it.
    pub fn color(
        &self,
        text: &str,
        none: Option<&str>,
        get: impl Fn(&S::Editor) -> Option<PaletteColor> + 'static,
        set: impl Fn(&mut S::Editor, PaletteColor) + 'static,
    ) {
        let button = ColorButton::new();
        button.palette().set_none(none);
        button.set_horizontal_alignment(HorizontalAlignment::Left);
        let set: SetColor<S::Editor> = Rc::new(set);
        connect_palette(button.palette(), &self.state, &set);
        self.row(text, button.clone());
        self.on_update(move |editor| {
            S::set_scheme(editor, button.palette());
            button.set_color(get(editor));
        });
    }

    /// A line of text, which is taken with Enter and when the box loses the focus.
    pub fn text(
        &self,
        text: &str,
        lines: i32,
        get: impl Fn(&S::Editor) -> String + 'static,
        set: impl Fn(&mut S::Editor, &str) + 'static,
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
    pub fn action(&self, text: &str, run: impl Fn(&mut S::Editor) + 'static) {
        let state = Rc::clone(&self.state);
        let button = button(text, move || Self::edit(&state, |editor| run(editor)));
        self.add(button);
    }
}

fn connect_palette<S: FormatSession>(palette: &Ref<ColorPalette>, state: &Rc<FormState<S>>, set: &SetColor<S::Editor>) {
    if S::HAS_EYEDROPPER {
        palette.set_has_eyedropper(true);
        let (own, weak) = (Rc::clone(state), palette.downgrade());
        let pick = move || {
            let session = own.session.borrow().clone();
            let (Some(palette), Some(session)) = (weak.upgrade(), session) else { return };
            session.preview(None);
            // The palette stays alive until the color is there.
            let take = move |color: Option<Color>| {
                if let Some(color) = color {
                    palette.pick(PaletteColor::of_color(color));
                }
            };
            session.pick_color(Rc::new(take));
        };
        palette.eyedropper_requested(pick).detach();
    }
    let (own, change) = (Rc::clone(state), Rc::clone(set));
    palette.picked(move |color| Form::edit(&own, |editor| change(editor, color))).detach();
    let (own, change) = (Rc::clone(state), Rc::clone(set));
    palette
        .previewed(move |color| {
            let Some(session) = own.session.borrow().clone() else { return };
            match color {
                Some(color) => session.preview(Some(&|editor: &mut S::Editor| change(editor, color))),
                None => session.preview(None),
            }
        })
        .detach();
}
