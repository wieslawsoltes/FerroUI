//! What dialogs and panes are made of: names beside things to change.
//!
//! A [`Form`] belongs to one dialog. Its fields tell it when one of them is changed, and it has
//! the only closures that know them all, so that nothing is left over when the dialog closes.

use super::measure::Unit;
use super::{DialogButtons, WordDialog};
use crate::colors::Colors;
use crate::commands::WordCommand;
use crate::session::WordSession;
use crate::word_editor::WordEditor;
use ferroui_base::input::InputElement;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::{DrawingContext, FontWeight, TextWrapping};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{BoxedValue, Rect, Ref, Thickness, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::templates::FuncDataTemplate;
use ferroui_controls::{
    Button, ButtonSpinner, CheckBox, ColumnDefinitions, ComboBox, Control, Grid, ItemsSource,
    ListBox, Panel, RadioButton, RowDefinitions, ScrollViewer, SpinDirection, StackPanel,
    TabControl, TabItem, TextBlock, TextBox,
};
use ferroui_controls_office::{ColorButton, FontBox, FontSizeBox, PaletteColor, LANGUAGES};
use ferroui_word_model::{Color, Str};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub(crate) type View = Ref<Control>;
type Action = Rc<dyn Fn()>;

/// The fields of a dialog.
pub(crate) struct Form {
    pub editor: WeakRef<WordEditor>,
    pub session: Rc<WordSession>,
    pub metric: bool,
    pub colors: Rc<Colors>,
    changed: RefCell<Option<Action>>,
    actions: RefCell<Vec<Action>>,
    /// What the first button does, among the actions.
    accept: Cell<Option<usize>>,
    other: RefCell<Option<Box<dyn Fn() -> bool>>>,
    /// The fields are set by the dialog and not by the user.
    is_quiet: Cell<bool>,
    dialog: RefCell<Option<WeakRef<WordDialog>>>,
    /// The first button can be used.
    is_allowed: Cell<bool>,
    /// The field that has the focus when the dialog opens, when it is not the first one.
    first: RefCell<Option<Ref<TextBox>>>,
    groups: Cell<u32>,
}

impl Form {
    pub fn new(editor: &Ref<WordEditor>, session: &Rc<WordSession>) -> Rc<Self> {
        Rc::new(Self {
            editor: editor.downgrade(),
            session: session.clone(),
            metric: editor.is_metric(),
            colors: Rc::new(Colors::of(session)),
            changed: RefCell::default(),
            actions: RefCell::default(),
            accept: Cell::new(None),
            other: RefCell::default(),
            is_quiet: Cell::new(false),
            dialog: RefCell::default(),
            is_allowed: Cell::new(true),
            first: RefCell::default(),
            groups: Cell::new(0),
        })
    }

    /// Calls something whenever a field is changed, and once at the start.
    pub fn on_change(&self, changed: impl Fn() + 'static) {
        *self.changed.borrow_mut() = Some(Rc::new(changed));
        self.tell();
    }

    pub fn tell(&self) {
        if self.is_quiet.get() {
            return;
        }
        let changed = self.changed.borrow().clone();
        if let Some(changed) = changed {
            self.is_quiet.set(true);
            changed();
            self.is_quiet.set(false);
        }
    }

    /// Changes several fields as one change.
    pub fn quietly(&self, change: impl FnOnce()) {
        let was = self.is_quiet.replace(true);
        change();
        self.is_quiet.set(was);
        self.tell();
    }

    fn act(&self, action: usize) {
        let action = self.actions.borrow().get(action).cloned();
        if let Some(action) = action {
            action();
        }
    }

    /// Lets go of everything that knows the fields.
    pub fn clear(&self) {
        self.changed.borrow_mut().take();
        self.actions.borrow_mut().clear();
    }

    /// A length of the document in inches or centimeters.
    pub fn twips(&self, least: f64, most: f64) -> Unit {
        Unit::length(self.metric, 1440.0, least, most)
    }

    pub fn emus(&self, least: f64, most: f64) -> Unit {
        Unit::length(self.metric, 914_400.0, least, most)
    }

    /// Opens the dialog. `done` is called for the first button and says whether the dialog can be
    /// closed.
    pub fn show(
        self: &Rc<Self>,
        title: &str,
        view: View,
        buttons: DialogButtons<'_>,
        done: impl Fn() -> bool + 'static,
    ) -> bool {
        let Some(editor) = self.editor.upgrade() else {
            return false;
        };
        let dialog = WordDialog::new();
        dialog.set_up(title, view, buttons);
        // The closure with the fields is in the form, which is cleared when the dialog closes.
        let result: Rc<Cell<bool>> = Rc::default();
        let said = Rc::clone(&result);
        let accept = self.keep(move || said.set(done()));
        self.accept.set(Some(accept));
        let form = Rc::downgrade(self);
        dialog
            .primary_button_click(move |args| {
                let Some(form) = form.upgrade() else { return };
                form.act(accept);
                args.set_cancel(!result.get());
            })
            .detach();
        if let Some(other) = self.other.borrow_mut().take() {
            let said: Rc<Cell<bool>> = Rc::default();
            let result = Rc::clone(&said);
            let other = self.keep(move || said.set(other()));
            let form = Rc::downgrade(self);
            dialog
                .secondary_button_click(move |args| {
                    let Some(form) = form.upgrade() else { return };
                    form.act(other);
                    args.set_cancel(!result.get());
                })
                .detach();
        }
        dialog.set_is_primary_button_enabled(self.is_allowed.get());
        *self.dialog.borrow_mut() = Some(dialog.downgrade());
        let form = Rc::clone(self);
        dialog.closed(move |_| form.clear()).detach();
        if let Some(first) = self.first.take() {
            dialog
                .opened(move || {
                    first.focus();
                    first.select_all();
                })
                .detach();
        }
        dialog.open(&editor)
    }

    /// Opens the dialog with the focus on this field.
    pub fn start_with(&self, field: &Ref<TextBox>) {
        *self.first.borrow_mut() = Some(field.clone());
    }

    /// What the second button does; it is called before [`Form::show`].
    pub fn on_other(&self, done: impl Fn() -> bool + 'static) {
        *self.other.borrow_mut() = Some(Box::new(done));
    }

    /// Whether the first button can be used: not before all that it needs is there.
    pub fn allow(&self, is_allowed: bool) {
        self.is_allowed.set(is_allowed);
        let dialog = self.dialog.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(dialog) = dialog {
            dialog.set_is_primary_button_enabled(is_allowed);
        }
    }

    fn keep(&self, action: impl Fn() + 'static) -> usize {
        let mut actions = self.actions.borrow_mut();
        actions.push(Rc::new(action));
        actions.len() - 1
    }

    /// Closes the dialog without a change.
    pub fn close(&self) {
        let dialog = self.dialog.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(dialog) = dialog {
            dialog.hide();
        }
    }

    /// Takes what was changed, closes the dialog and opens another one.
    pub fn go_on_with(&self, command: WordCommand) {
        if let Some(accept) = self.accept.get() {
            self.act(accept);
        }
        self.change_to(command);
    }

    /// Opens another dialog in place of this one, without a change.
    pub fn change_to(&self, command: WordCommand) {
        let editor = self.editor.clone();
        self.close();
        ferroui_base::threading::Dispatcher::ui_thread().post_local(
            move || {
                if let Some(editor) = editor.upgrade() {
                    editor.run(command);
                }
            },
            ferroui_base::threading::DispatcherPriority::INPUT,
        );
    }

    // ----- Fields -----

    pub fn button(self: &Rc<Self>, name: &str, action: impl Fn() + 'static) -> Ref<Button> {
        let button = Button::new();
        button.set_content(Some(boxed(name)));
        let (form, action) = (Rc::downgrade(self), self.keep(action));
        button.click(move |_, _| {
            if let Some(form) = form.upgrade() {
                form.act(action);
            }
        });
        button
    }

    /// A box to tick. `None` is for several things that differ, and stays as long as nobody
    /// clicks.
    pub fn check(self: &Rc<Self>, name: &str, value: Option<bool>) -> Check {
        let view = CheckBox::new();
        view.set_content(Some(boxed(name)));
        view.set_is_checked(value);
        let form = Rc::downgrade(self);
        view.is_checked_changed(move |_, _| {
            if let Some(form) = form.upgrade() {
                form.tell();
            }
        });
        Check { view, start: value }
    }

    /// One of several names.
    pub fn choice<T: Clone + PartialEq + 'static>(
        self: &Rc<Self>,
        options: &[(T, &str)],
        value: Option<&T>,
    ) -> Choice<T> {
        let view = ComboBox::new();
        view.set_items_source(Some(ItemsSource::from_strs(
            options.iter().map(|(_, name)| *name),
        )));
        self.choice_of(view, options.iter().map(|(value, _)| value.clone()), value)
    }

    /// One of the languages a text can be in. One that is not in the list has its tag as its name.
    pub fn language(self: &Rc<Self>, value: Option<&str>) -> Choice<Str> {
        let is_known = |tag: &str| LANGUAGES.iter().any(|(known, _)| *known == tag);
        let other = value.filter(|tag| !is_known(tag)).map(|tag| (tag, tag));
        let options: Vec<(Str, &str)> = other
            .into_iter()
            .chain(LANGUAGES)
            .map(|(tag, name)| (tag.into(), name))
            .collect();
        self.choice(&options, value.map(Str::from).as_ref())
    }

    /// One of several pictures, such as lines.
    pub fn picture_choice<T: Clone + PartialEq + 'static>(
        self: &Rc<Self>,
        options: Vec<(T, String)>,
        value: Option<&T>,
        draw: impl Fn(&T, &mut DrawingContext, Rect) + 'static,
    ) -> Choice<T> {
        let view = ComboBox::new();
        let values: Rc<[(T, String)]> = options.into();
        let indices = (0..values.len()).map(|index| Rc::new(index) as BoxedValue);
        view.set_items_source(Some(ItemsSource::from_values(
            indices.collect::<Vec<BoxedValue>>(),
        )));
        let (own, draw) = (Rc::clone(&values), Rc::new(draw));
        let template = FuncDataTemplate::for_type::<usize>(
            move |index, _| {
                let index = *index;
                let (own, draw) = (Rc::clone(&own), Rc::clone(&draw));
                let name = own.get(index)?.1.clone();
                if name.starts_with('(') {
                    return Some(text(&name));
                }
                let drawn = super::Drawn::new();
                drawn.set_width(140.0);
                drawn.set_height(16.0);
                drawn.set_draw(move |context, area| {
                    if let Some((value, _)) = own.get(index) {
                        draw(value, context, area);
                    }
                });
                AutomationProperties::set_name(&drawn, Some(&name));
                Some(drawn.upcast::<Control>())
            },
            false,
        );
        view.set_item_template(Some(template));
        self.choice_of(view, values.iter().map(|(value, _)| value.clone()), value)
    }

    fn choice_of<T: Clone + PartialEq + 'static>(
        self: &Rc<Self>,
        view: Ref<ComboBox>,
        values: impl Iterator<Item = T>,
        value: Option<&T>,
    ) -> Choice<T> {
        let values: Rc<[T]> = values.collect();
        view.set_horizontal_alignment(HorizontalAlignment::Stretch);
        let choice = Choice {
            view,
            values,
            start: value.cloned(),
        };
        choice.set(value);
        let form = Rc::downgrade(self);
        choice.view.selection_changed(move |_, _| {
            if let Some(form) = form.upgrade() {
                form.tell();
            }
        });
        choice
    }

    /// One of several names that are all seen.
    pub fn radio<T: Clone + PartialEq + 'static>(
        self: &Rc<Self>,
        options: &[(T, &str)],
        value: Option<&T>,
    ) -> Radio<T> {
        self.groups.set(self.groups.get() + 1);
        let group = format!("form {:p} {}", Rc::as_ptr(self), self.groups.get());
        let buttons = options.iter().map(|(option, name)| {
            let button = RadioButton::new();
            button.set_group_name(Some(group.clone()));
            button.set_padding(Thickness::new(8.0, 0.0, 4.0, 0.0));
            button.set_content(Some(boxed(name)));
            button.set_is_checked(Some(value == Some(option)));
            let form = Rc::downgrade(self);
            button.is_checked_changed(move |sender, _| {
                let is_checked = sender
                    .downcast_ref::<RadioButton>()
                    .is_some_and(|button| button.is_checked() == Some(true));
                if let (true, Some(form)) = (is_checked, form.upgrade()) {
                    form.tell();
                }
            });
            (option.clone(), button)
        });
        let buttons: Vec<(T, Ref<RadioButton>)> = buttons.collect();
        // The focus begins at the one that is on, as with the Tab key.
        let own: Vec<_> = buttons.iter().map(|(_, button)| button.clone()).collect();
        later(move || {
            let chosen = own.iter().find(|button| button.is_checked() == Some(true));
            if let (true, Some(chosen)) = (own.iter().any(|button| button.is_focused()), chosen) {
                chosen.focus();
            }
        });
        Radio {
            options: buttons,
            start: value.cloned(),
        }
    }

    /// A number with a unit and two arrows. `word` is something else it can be, such as "Auto".
    pub fn number(
        self: &Rc<Self>,
        unit: Unit,
        value: Option<f64>,
        word: Option<&'static str>,
    ) -> Number {
        let text = TextBox::new();
        text.set_border_thickness(Thickness::uniform(0.0));
        text.set_min_width(48.0);
        text.set_min_height(0.0);
        text.set_text_wrapping(TextWrapping::NoWrap);
        text.set_padding(Thickness::new(6.0, 4.0, 2.0, 4.0));
        let view = ButtonSpinner::new();
        view.set_padding(Thickness::default());
        view.set_content(Some(Rc::new(text.clone())));
        view.set_min_width(96.0);
        // The keys go to the text, where the arrows change the number too.
        view.set_focusable(false);
        view.set_is_tab_stop(false);
        let number = Number {
            view,
            text,
            known: Rc::new(Cell::new(value)),
            is_word: Rc::new(Cell::new(false)),
            start: value,
            start_word: false,
            unit,
            word,
        };
        number.write();
        let (form, own) = (Rc::downgrade(self), number.weak());
        number.text.text_changed(move |_, _| {
            let Some((form, own)) = form.upgrade().zip(own.upgrade()) else {
                return;
            };
            if own.read() {
                form.tell();
            }
        });
        let own = number.weak();
        number
            .text
            .add_handler(InputElement::lost_focus_event(), move |_, _| {
                if let Some(own) = own.upgrade() {
                    own.write();
                }
            });
        let (form, own) = (Rc::downgrade(self), number.weak());
        number.view.spin(move |_, e| {
            let Some((form, own)) = form.upgrade().zip(own.upgrade()) else {
                return;
            };
            own.spin(e.direction() == SpinDirection::Increase);
            form.tell();
            e.set_handled(true);
        });
        number
    }

    /// A text with some that are often used to choose from.
    pub fn editable(self: &Rc<Self>, texts: &[impl AsRef<str>], value: &str) -> Editable {
        let view = ComboBox::new();
        view.set_is_editable(true);
        view.set_horizontal_alignment(HorizontalAlignment::Stretch);
        let editable = Editable { view };
        editable.fill(texts);
        let view = &editable.view;
        view.set_text(Some(value.to_owned()));
        let form = Rc::downgrade(self);
        view.property_changed(move |change| {
            if change.property() == ComboBox::text_property().as_property() {
                if let Some(form) = form.upgrade() {
                    form.tell();
                }
            }
        })
        .detach();
        editable
    }

    pub fn line(self: &Rc<Self>, value: Option<&str>) -> Line {
        let view = TextBox::new();
        view.set_text(Some(value.unwrap_or_default()));
        view.set_horizontal_alignment(HorizontalAlignment::Stretch);
        let form = Rc::downgrade(self);
        view.text_changed(move |_, _| {
            if let Some(form) = form.upgrade() {
                form.tell();
            }
        });
        Line {
            view,
            start: value.map(str::to_owned),
        }
    }

    /// A list of names of which one is chosen; a double click is like the first button.
    pub fn list(
        self: &Rc<Self>,
        names: &[String],
        chosen: Option<usize>,
        height: f64,
    ) -> ListField {
        let view = ListBox::new();
        view.set_height(height);
        view.set_horizontal_alignment(HorizontalAlignment::Stretch);
        let list = ListField {
            view,
            is_filling: Rc::default(),
        };
        list.fill(names, chosen);
        let (form, is_filling) = (Rc::downgrade(self), Rc::clone(&list.is_filling));
        list.view.selection_changed(move |_, _| {
            if let (false, Some(form)) = (is_filling.get(), form.upgrade()) {
                form.tell();
            }
        });
        list
    }

    pub fn color(
        self: &Rc<Self>,
        value: Option<Color>,
        automatic: Option<[u8; 3]>,
        none: Option<&str>,
    ) -> Swatch {
        let view = ColorButton::new();
        let palette = view.palette();
        palette.set_scheme(&self.colors.scheme, &self.colors.map);
        palette.set_automatic(
            automatic.map(|[r, g, b]| ferroui_base::media::Color::from_rgb(r, g, b)),
        );
        palette.set_none(none);
        let swatch = Swatch {
            value: Rc::new(Cell::new(value.map(Picked::Color))),
            start: value.map(Picked::Color),
            colors: self.colors.clone(),
            automatic,
            view,
        };
        swatch.show();
        let (form, own, colors) = (
            Rc::downgrade(self),
            Rc::clone(&swatch.value),
            self.colors.clone(),
        );
        let button = swatch.view.downgrade();
        swatch
            .view
            .palette()
            .picked(move |color| {
                let value = match color {
                    PaletteColor::None => Picked::None,
                    color => Picked::Color(colors.to_model(color)),
                };
                own.set(Some(value));
                if let Some(button) = button.upgrade() {
                    show_color(&button, Some(value), automatic, &colors);
                }
                if let Some(form) = form.upgrade() {
                    form.tell();
                }
            })
            .detach();
        swatch
    }

    pub fn font(self: &Rc<Self>, value: Option<&str>) -> Font {
        let view = FontBox::new();
        view.set_horizontal_alignment(HorizontalAlignment::Stretch);
        let fonts = self.colors.theme_fonts();
        view.set_theme_fonts(&[&fonts[0], &fonts[1]]);
        view.set_font(value);
        let known: Rc<RefCell<Option<String>>> = Rc::default();
        let (form, own) = (Rc::downgrade(self), Rc::clone(&known));
        view.picked(move |name| {
            *own.borrow_mut() = Some(name.to_owned());
            if let Some(form) = form.upgrade() {
                form.tell();
            }
        })
        .detach();
        Font { view, known }
    }

    /// The size of a font in half-points.
    pub fn font_size(self: &Rc<Self>, value: Option<i32>) -> FontSize {
        let view = FontSizeBox::new();
        view.set_size(value.map(|size| f64::from(size) / 2.0), false);
        let known: Rc<Cell<Option<i32>>> = Rc::default();
        let (form, own) = (Rc::downgrade(self), Rc::clone(&known));
        view.picked(move |size| {
            own.set(Some((size * 2.0).round() as i32));
            if let Some(form) = form.upgrade() {
                form.tell();
            }
        })
        .detach();
        FontSize { view, known }
    }
}

/// Does something when the dialog has been arranged.
pub(crate) fn later(action: impl FnOnce() + 'static) {
    Dispatcher::ui_thread().post_local(action, DispatcherPriority::BACKGROUND);
}

pub(crate) fn boxed(text: &str) -> BoxedValue {
    Rc::new(text.to_owned())
}

#[derive(Clone)]
pub(crate) struct Check {
    view: Ref<CheckBox>,
    start: Option<bool>,
}

impl Check {
    pub fn view(&self) -> View {
        self.view.clone().upcast()
    }

    pub fn get(&self) -> Option<bool> {
        self.view.is_checked()
    }

    pub fn is_on(&self) -> bool {
        self.get() == Some(true)
    }

    pub fn set(&self, value: bool) {
        self.view.set_is_checked(Some(value));
    }

    /// The value if it is another one than at the start.
    pub fn changed(&self) -> Option<bool> {
        self.get().filter(|_| self.get() != self.start)
    }

    pub fn enable(&self, on: bool) {
        self.view.set_is_enabled(on);
    }
}

#[derive(Clone)]
pub(crate) struct Choice<T> {
    view: Ref<ComboBox>,
    values: Rc<[T]>,
    start: Option<T>,
}

impl<T: Clone + PartialEq> Choice<T> {
    pub fn view(&self) -> View {
        self.view.clone().upcast()
    }

    pub fn get(&self) -> Option<T> {
        usize::try_from(self.view.selected_index())
            .ok()
            .and_then(|index| self.values.get(index).cloned())
    }

    pub fn set(&self, value: Option<&T>) {
        let index = value.and_then(|value| self.values.iter().position(|known| known == value));
        self.view
            .set_selected_index(index.map_or(-1, |index| index as i32));
    }

    pub fn changed(&self) -> Option<T> {
        self.get()
            .filter(|value| Some(value) != self.start.as_ref())
    }

    pub fn enable(&self, on: bool) {
        self.view.set_is_enabled(on);
    }
}

#[derive(Clone)]
pub(crate) struct Radio<T> {
    options: Vec<(T, Ref<RadioButton>)>,
    start: Option<T>,
}

impl<T: Clone + PartialEq> Radio<T> {
    /// The button of one of the options.
    pub fn view(&self, index: usize) -> View {
        self.options[index].1.clone().upcast()
    }

    pub fn views(&self) -> Vec<View> {
        (0..self.options.len())
            .map(|index| self.view(index))
            .collect()
    }

    pub fn get(&self) -> Option<T> {
        self.options
            .iter()
            .find(|(_, button)| button.is_checked() == Some(true))
            .map(|(value, _)| value.clone())
    }

    pub fn is(&self, value: &T) -> bool {
        self.get().as_ref() == Some(value)
    }

    pub fn set(&self, value: &T) {
        for (option, button) in &self.options {
            button.set_is_checked(Some(option == value));
        }
    }

    pub fn changed(&self) -> Option<T> {
        self.get()
            .filter(|value| Some(value) != self.start.as_ref())
    }

    pub fn enable(&self, on: bool) {
        for (_, button) in &self.options {
            button.set_is_enabled(on);
        }
    }
}

#[derive(Clone)]
pub(crate) struct Number {
    view: Ref<ButtonSpinner>,
    text: Ref<TextBox>,
    /// The last number that could be read.
    known: Rc<Cell<Option<f64>>>,
    is_word: Rc<Cell<bool>>,
    start: Option<f64>,
    start_word: bool,
    unit: Unit,
    word: Option<&'static str>,
}

/// The parts of a [`Number`] for its own handlers.
struct WeakNumber {
    text: WeakRef<TextBox>,
    view: WeakRef<ButtonSpinner>,
    known: Rc<Cell<Option<f64>>>,
    is_word: Rc<Cell<bool>>,
    unit: Unit,
    word: Option<&'static str>,
}

impl WeakNumber {
    fn upgrade(&self) -> Option<Number> {
        Some(Number {
            view: self.view.upgrade()?,
            text: self.text.upgrade()?,
            known: self.known.clone(),
            is_word: self.is_word.clone(),
            start: None,
            start_word: false,
            unit: self.unit,
            word: self.word,
        })
    }
}

impl Number {
    fn weak(&self) -> WeakNumber {
        WeakNumber {
            text: self.text.downgrade(),
            view: self.view.downgrade(),
            known: self.known.clone(),
            is_word: self.is_word.clone(),
            unit: self.unit,
            word: self.word,
        }
    }

    pub fn text_box(&self) -> &Ref<TextBox> {
        &self.text
    }

    /// Starts with the word in place of a number.
    pub fn with_word(mut self) -> Self {
        self.is_word.set(true);
        self.start_word = true;
        self.write();
        self
    }

    pub fn view(&self) -> View {
        self.view.clone().upcast()
    }

    /// Takes what is written, and says whether it is another value.
    fn read(&self) -> bool {
        let text = self.text.text().unwrap_or_default();
        let trimmed = text.trim();
        let is_word = self
            .word
            .is_some_and(|word| word.eq_ignore_ascii_case(trimmed));
        if is_word {
            return !self.is_word.replace(true);
        }
        match self.unit.parse(trimmed) {
            Some(value) => {
                let was_word = self.is_word.replace(false);
                // What is only rounded for the text is not another value.
                let is_same = self
                    .known
                    .get()
                    .is_some_and(|known| self.unit.format(known) == self.unit.format(value));
                if !is_same {
                    self.known.set(Some(value));
                }
                was_word || !is_same
            }
            None => false,
        }
    }

    fn write(&self) {
        let text = match (self.is_word.get(), self.word, self.known.get()) {
            (true, Some(word), _) => word.to_owned(),
            (_, _, Some(value)) => self.unit.format(value),
            _ => String::new(),
        };
        if self.text.text().as_deref() != Some(&text) {
            self.text.set_text(Some(&text));
        }
    }

    fn spin(&self, up: bool) {
        let least = self.unit.clamp(0.0);
        self.is_word.set(false);
        let value = self
            .known
            .get()
            .map_or(least, |value| self.unit.next(value, up));
        self.set(Some(value));
    }

    pub fn get(&self) -> Option<f64> {
        self.known.get().filter(|_| !self.is_word.get())
    }

    pub fn is_word(&self) -> bool {
        self.is_word.get()
    }

    pub fn whole(&self) -> Option<i32> {
        self.get().map(|value| value.round() as i32)
    }

    pub fn set(&self, value: Option<f64>) {
        self.is_word.set(false);
        self.known.set(value);
        self.write();
    }

    /// The value if it is another one than at the start.
    pub fn changed(&self) -> Option<i32> {
        let is_same = self.known.get() == self.start && self.is_word.get() == self.start_word;
        self.whole().filter(|_| !is_same)
    }

    pub fn is_changed(&self) -> bool {
        self.known.get() != self.start || self.is_word.get() != self.start_word
    }

    pub fn enable(&self, on: bool) {
        self.view.set_is_enabled(on);
    }
}

#[derive(Clone)]
pub(crate) struct Line {
    view: Ref<TextBox>,
    start: Option<String>,
}

impl Line {
    pub fn view(&self) -> View {
        self.view.clone().upcast()
    }

    pub fn text_box(&self) -> &Ref<TextBox> {
        &self.view
    }

    /// Gives it several lines.
    pub fn tall(self, height: f64) -> Self {
        self.view.set_accepts_return(true);
        self.view.set_text_wrapping(TextWrapping::Wrap);
        self.view.set_height(height);
        self
    }

    pub fn hint(self, text: &str) -> Self {
        self.view.set_placeholder_text(Some(text));
        self
    }

    pub fn secret(self) -> Self {
        self.view.set_password_char('\u{2022}');
        self
    }

    pub fn get(&self) -> String {
        self.view.text().unwrap_or_default()
    }

    pub fn set(&self, text: &str) {
        if self.view.text().as_deref() != Some(text) {
            self.view.set_text(Some(text));
        }
    }

    pub fn changed(&self) -> Option<String> {
        let text = self.get();
        (self.start.as_ref() != Some(&text) && !(self.start.is_none() && text.is_empty()))
            .then_some(text)
    }

    pub fn enable(&self, on: bool) {
        self.view.set_is_enabled(on);
    }
}

#[derive(Clone)]
pub(crate) struct Editable {
    view: Ref<ComboBox>,
}

impl Editable {
    pub fn view(&self) -> View {
        self.view.clone().upcast()
    }

    /// Changes the texts to choose from.
    pub fn fill(&self, texts: &[impl AsRef<str>]) {
        let text = self.view.text();
        self.view.set_items_source(Some(ItemsSource::from_strs(
            texts.iter().map(AsRef::as_ref),
        )));
        self.view.set_text(text);
    }

    pub fn set(&self, text: &str) {
        self.view.set_text(Some(text.to_owned()));
    }

    pub fn get(&self) -> String {
        self.view.text().unwrap_or_default()
    }
}

#[derive(Clone)]
pub(crate) struct ListField {
    view: Ref<ListBox>,
    is_filling: Rc<Cell<bool>>,
}

impl ListField {
    pub fn view(&self) -> View {
        self.view.clone().upcast()
    }

    pub fn fill(&self, names: &[String], chosen: Option<usize>) {
        self.is_filling.set(true);
        self.view.set_items_source(Some(ItemsSource::from_strs(
            names.iter().map(String::as_str),
        )));
        self.choose(chosen);
        self.is_filling.set(false);
    }

    pub fn choose(&self, index: Option<usize>) {
        self.view
            .set_selected_index(index.map_or(-1, |index| index as i32));
        // The list has its size only after the dialog is arranged.
        let view = self.view.clone();
        later(move || {
            let index = view.selected_index();
            if index >= 0 {
                view.scroll_into_view(index);
                // A dialog gives the focus to the first item.
                let chosen = view.container_from_index(index);
                if let Some(chosen) = chosen.filter(|_| view.is_keyboard_focus_within()) {
                    chosen.focus();
                }
            }
        });
    }

    pub fn get(&self) -> Option<usize> {
        usize::try_from(self.view.selected_index()).ok()
    }
}

/// A color that was chosen, or none at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Picked {
    None,
    Color(Color),
}

#[derive(Clone)]
pub(crate) struct Swatch {
    view: Ref<ColorButton>,
    value: Rc<Cell<Option<Picked>>>,
    start: Option<Picked>,
    colors: Rc<Colors>,
    automatic: Option<[u8; 3]>,
}

impl Swatch {
    pub fn view(&self) -> View {
        self.view.clone().upcast()
    }

    pub fn get(&self) -> Option<Picked> {
        self.value.get()
    }

    pub fn color(&self) -> Option<Color> {
        match self.value.get()? {
            Picked::None => None,
            Picked::Color(color) => Some(color),
        }
    }

    pub fn enable(&self, on: bool) {
        self.view.set_is_enabled(on);
    }

    fn show(&self) {
        show_color(&self.view, self.value.get(), self.automatic, &self.colors);
    }

    pub fn changed(&self) -> Option<Picked> {
        self.value.get().filter(|value| Some(*value) != self.start)
    }
}

fn show_color(
    button: &ColorButton,
    value: Option<Picked>,
    automatic: Option<[u8; 3]>,
    colors: &Colors,
) {
    match (value, automatic) {
        (Some(Picked::Color(Color::Auto)), Some(rgb)) => {
            // The button shows the color that the automatic one is now.
            button.set_color(Some(colors.to_palette(&Color::Rgb(rgb))));
            button.palette().set_selected(Some(PaletteColor::Automatic));
        }
        (Some(Picked::None | Picked::Color(Color::Auto)), _) => {
            button.set_color(Some(PaletteColor::None));
        }
        (Some(Picked::Color(color)), _) => button.set_color(Some(colors.to_palette(&color))),
        (None, _) => button.set_color(None),
    }
}

#[derive(Clone)]
pub(crate) struct Font {
    view: Ref<FontBox>,
    known: Rc<RefCell<Option<String>>>,
}

impl Font {
    pub fn view(&self) -> View {
        self.view.clone().upcast()
    }

    /// The font that was chosen in the dialog.
    pub fn changed(&self) -> Option<String> {
        self.known.borrow().clone()
    }
}

#[derive(Clone)]
pub(crate) struct FontSize {
    view: Ref<FontSizeBox>,
    known: Rc<Cell<Option<i32>>>,
}

impl FontSize {
    pub fn view(&self) -> View {
        self.view.clone().upcast()
    }

    /// The size in half-points that was chosen in the dialog.
    pub fn changed(&self) -> Option<i32> {
        self.known.get()
    }
}

// ----- Arrangement -----

pub(crate) fn text(text: &str) -> View {
    let view = TextBlock::new();
    view.set_text(Some(text));
    view.set_text_wrapping(TextWrapping::Wrap);
    view.set_vertical_alignment(VerticalAlignment::Center);
    view.upcast()
}

pub(crate) fn heading(name: &str) -> View {
    let view = TextBlock::new();
    view.set_text(Some(name));
    view.set_font_weight(FontWeight::SemiBold);
    view.set_margin(Thickness::new(0.0, 6.0, 0.0, 0.0));
    view.upcast()
}

pub(crate) fn column(children: impl IntoIterator<Item = View>) -> View {
    let panel = StackPanel::new();
    panel.set_spacing(8.0);
    for child in children {
        panel.children().add(child);
    }
    panel.upcast()
}

pub(crate) fn row(children: impl IntoIterator<Item = View>) -> View {
    let panel = StackPanel::new();
    panel.set_orientation(Orientation::Horizontal);
    panel.set_spacing(8.0);
    for child in children {
        child.set_vertical_alignment(VerticalAlignment::Center);
        panel.children().add(child);
    }
    panel.upcast()
}

/// Cells from left to right in rows of columns, which are written as in markup: `"Auto,*"`.
pub(crate) fn grid(columns: &str, cells: impl IntoIterator<Item = View>) -> View {
    let grid = Grid::new();
    let definitions = ColumnDefinitions::parse(columns).unwrap_or_default();
    let count = columns.split(',').count();
    grid.set_column_definitions(definitions);
    grid.set_column_spacing(12.0);
    grid.set_row_spacing(8.0);
    let mut rows = 0;
    for (index, cell) in cells.into_iter().enumerate() {
        Grid::set_column(&cell, (index % count) as i32);
        Grid::set_row(&cell, (index / count) as i32);
        rows = index / count + 1;
        grid.children().add(cell);
    }
    let definitions = vec!["Auto"; rows].join(",");
    grid.set_row_definitions(RowDefinitions::parse(&definitions).unwrap_or_default());
    grid.upcast()
}

/// Views in one place, of which one is shown.
pub(crate) fn pile(views: impl IntoIterator<Item = View>) -> View {
    let pile = Panel::new();
    for view in views {
        pile.children().add(view);
    }
    pile.upcast()
}

/// A name above something to change.
pub(crate) fn above(name: &str, view: View) -> View {
    AutomationProperties::set_name(&view, Some(name));
    let panel = StackPanel::new();
    panel.set_spacing(4.0);
    panel.children().add(text(name));
    panel.children().add(view);
    panel.upcast()
}

/// A name and something to change for two cells of a [`grid`].
pub(crate) fn named(name: &str, view: View) -> [View; 2] {
    AutomationProperties::set_name(&view, Some(name));
    let name = text(name);
    [name, view]
}

pub(crate) fn nothing() -> View {
    Control::new()
}

pub(crate) fn tabs(pages: Vec<(&str, View)>) -> Ref<TabControl> {
    let tabs = TabControl::new();
    for (name, page) in pages {
        let item = TabItem::new();
        item.set_header(Some(boxed(name)));
        item.set_font_size(15.0);
        item.set_min_height(36.0);
        item.set_padding(Thickness::new(10.0, 0.0, 10.0, 0.0));
        page.set_margin(Thickness::new(0.0, 12.0, 0.0, 0.0));
        page.set_horizontal_alignment(HorizontalAlignment::Stretch);
        item.set_content(Some(Rc::new(page)));
        // The focus goes to the first field of the page that is shown, and not to the tabs.
        item.set_focusable(false);
        tabs.items().add(Some(Control::boxed(&item)));
        later(move || item.set_focusable(true));
    }
    tabs
}

pub(crate) fn scrolled(view: View, height: f64) -> View {
    // The bar is over what scrolls.
    view.set_margin(Thickness::new(0.0, 0.0, 14.0, 0.0));
    let scroll = ScrollViewer::new();
    scroll.set_content(Some(Rc::new(view)));
    scroll.set_max_height(height);
    scroll.upcast()
}

pub(crate) fn wide(view: View, width: f64) -> View {
    // A panel of its own, because some controls hand their alignment on to what they show.
    let panel = Panel::new();
    panel.children().add(view);
    panel.set_width(width);
    panel.set_horizontal_alignment(HorizontalAlignment::Left);
    panel.upcast()
}
