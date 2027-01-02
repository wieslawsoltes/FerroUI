//! What the editor asks before it does something. A question is a card above the editor, so it is
//! the same in a window, on a phone and in a browser.

use super::PresentationEditor;
use crate::film::{FilmExport, FilmFormat};
use crate::flyouts::slide_tile;
use crate::panes::form::{button, label, Number};
use crate::session::PresentationSession;
use ferroui_base::input::{InputElement, Key, KeyEventArgs};
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::{FontWeight, TextTrimming, TextWrapping};
use ferroui_base::utilities::Decimal;
use ferroui_base::{IntoRef, Ref, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    CheckBox, ComboBox, Control, Dock, DockPanel, ListBox, NumericUpDown, ProgressBar, ScrollViewer, SelectionMode,
    StackPanel, TextBox,
};
use ferroui_controls_office::{ColorButton, PaletteColor, TileView};
use ferroui_drawingml::color::DrawingColor;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_presentation::edit::{Album, AlbumFrame, AlbumLayout, Editor, FooterDate, Footers, PaperFooters};
use ferroui_presentation::model::{CustomShow, Presentation, Section, SheetRef, SizeMode, ZoomTarget};
use ferroui_presentation::show::{LinkAction, ShowKind, ShowSettings, ShowSlides};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// The question that is open.
pub(super) struct Dialog {
    accept: Rc<dyn Fn(&PresentationEditor) -> bool>,
    card: Ref<Control>,
    number: u32,
    /// What had the focus before.
    focused: Option<WeakRef<InputElement>>,
}

/// The card of something that takes its time.
pub(super) struct ProgressCard {
    text: Ref<ferroui_controls::TextBlock>,
    bar: Ref<ProgressBar>,
    number: u32,
}

impl ProgressCard {
    /// Says how far it is: the slide that is made, and how many there are.
    pub fn set(&self, (done, count): (usize, usize)) {
        self.text.set_text(Some(&format!("Slide {done} of {count}")));
        self.bar.set_range_value(done.saturating_sub(1) as f64 / count.max(1) as f64);
    }
}

/// The rows of a question.
pub(super) struct Questions(Ref<StackPanel>);

impl Questions {
    pub(super) fn new() -> Self {
        let panel = StackPanel::new();
        panel.set_spacing(8.0);
        Self(panel)
    }

    pub(super) fn add(&self, control: impl IntoRef<Control>) {
        self.0.children().add(control.into_ref());
    }

    fn row(&self, text: &str, control: impl IntoRef<Control>) {
        let row = DockPanel::new();
        let label = label(text);
        label.set_width(130.0);
        DockPanel::set_dock(&label, Dock::Left);
        row.children().add(label);
        row.children().add(control.into_ref());
        self.add(row);
    }

    pub(super) fn text(&self, name: &str, value: &str) -> Ref<TextBox> {
        let input = TextBox::new();
        input.set_text(Some(value));
        self.row(name, input.clone());
        input
    }

    pub(super) fn check(&self, name: &str, value: bool) -> Ref<CheckBox> {
        let check = CheckBox::new();
        check.set_content(Some(Rc::new(name.to_owned())));
        check.set_is_checked(Some(value));
        self.add(check.clone());
        check
    }

    pub(super) fn choice<S: AsRef<str>>(&self, name: &str, names: &[S], value: usize) -> Ref<ComboBox> {
        let choice = ComboBox::new();
        for name in names {
            choice.items().add(Some(Rc::new(name.as_ref().to_owned())));
        }
        choice.set_selected_index(value as i32);
        choice.set_horizontal_alignment(HorizontalAlignment::Stretch);
        self.row(name, choice.clone());
        choice
    }

    /// A text that is there or not. It is there as soon as something is typed.
    fn optional_text(&self, name: &str, value: Option<&str>) -> (Ref<CheckBox>, Ref<TextBox>) {
        let check = self.check(name, value.is_some());
        let input = self.text("Text", value.unwrap_or_default());
        ferroui_controls::automation::AutomationProperties::set_name(&input, Some(name));
        let weak = check.downgrade();
        input.text_changed(move |sender, _| {
            let has_text = sender.downcast_ref::<TextBox>().is_some_and(|input| !text_of(input).is_empty());
            if let Some(check) = weak.upgrade().filter(|_| has_text) {
                check.set_is_checked(Some(true));
            }
        });
        (check, input)
    }

    fn number(&self, name: &str, kind: Number, value: f64) -> Ref<NumericUpDown> {
        let number = NumericUpDown::new();
        number.set_minimum(Decimal::from_f64(kind.minimum));
        number.set_maximum(Decimal::from_f64(kind.maximum));
        number.set_increment(Decimal::from_f64(kind.step));
        number.set_format_string(kind.format);
        number.set_numeric_value(Some(Decimal::from_f64(value)));
        self.row(name, number.clone());
        number
    }
}

/// The date at the bottom of slides or pages.
struct DateQuestion {
    has_date: Ref<CheckBox>,
    kind: Ref<ComboBox>,
    fixed: Ref<TextBox>,
}

impl DateQuestion {
    fn new(questions: &Questions, date: Option<&FooterDate>) -> Self {
        let now = crate::session::now();
        let has_date = questions.check("Date and time", date.is_some());
        let mut dates: Vec<String> = DATES.iter().filter_map(|kind| now.format(kind)).collect();
        dates.push("Fixed".to_owned());
        let (kind, fixed) = match date {
            Some(FooterDate::Today(kind)) => (DATES.iter().position(|known| known == kind).unwrap_or(0), ""),
            Some(FooterDate::Fixed(text)) => (DATES.len(), text.as_str()),
            None => (0, ""),
        };
        let kind = questions.choice("Update automatically", &dates, kind);
        Self { has_date, kind, fixed: questions.text("Fixed date", fixed) }
    }

    fn answer(&self) -> Option<FooterDate> {
        is_on(&self.has_date).then(|| match DATES.get(index_of(&self.kind)) {
            Some(kind) => FooterDate::Today((*kind).to_owned()),
            None => FooterDate::Fixed(text_of(&self.fixed)),
        })
    }
}

const FILM_TIME: Number = Number { minimum: 0.1, maximum: 600.0, step: 0.5, format: "0.0#" };
const BOOKMARK: Number = Number { minimum: 0.0, maximum: 86_400.0, step: 0.5, format: "0.0##" };
const COUNT: Number = Number { minimum: 1.0, maximum: 9_999.0, step: 1.0, format: "0" };

fn value_of(number: &NumericUpDown, usual: f64) -> f64 {
    number.value().map_or(usual, |value| value.to_f64())
}

fn index_of(choice: &ComboBox) -> usize {
    usize::try_from(choice.selected_index()).unwrap_or(0)
}

fn is_on(check: &CheckBox) -> bool {
    check.is_checked() == Some(true)
}

fn text_of(input: &TextBox) -> String {
    input.text().unwrap_or_default()
}

/// The kinds of dates in the order of the list.
const DATES: [&str; 13] = [
    "datetime1",
    "datetime2",
    "datetime3",
    "datetime4",
    "datetime5",
    "datetime6",
    "datetime7",
    "datetime8",
    "datetime9",
    "datetime10",
    "datetime11",
    "datetime12",
    "datetime13",
];

/// What a link leads to, in the order of the list.
const PLACES: [&str; 10] = [
    "Web page or file",
    "E-mail address",
    "Slide in this presentation",
    "Next slide",
    "Previous slide",
    "First slide",
    "Last slide",
    "End of the show",
    "Custom show",
    "Run a macro",
];
/// The places of them that are not always there.
const SHOW_PLACE: usize = 8;
const MACRO_PLACE: usize = 9;

/// The sizes of slides with their names, in inches.
const SIZES: [(&str, f64, f64); 9] = [
    ("Widescreen (16:9)", 13.333, 7.5),
    ("Standard (4:3)", 10.0, 7.5),
    ("On-screen Show (16:9)", 10.0, 5.625),
    ("On-screen Show (16:10)", 10.0, 6.25),
    ("Letter Paper", 10.0, 7.5),
    ("A3 Paper", 14.0, 10.5),
    ("A4 Paper", 10.833, 7.5),
    ("Banner", 8.0, 1.0),
    ("Custom", 0.0, 0.0),
];

/// What zooms are made for.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum ZoomKind {
    Summary,
    Sections,
    Slides,
}

/// What a list calls a slide.
fn slide_name(document: &Presentation, slide: usize) -> String {
    match document.slide(slide).title().unwrap_or_default().trim() {
        "" => format!("{}. Slide", slide + 1),
        title => format!("{}. {}", slide + 1, title.replace(['\n', '\u{B}'], " ")),
    }
}

/// A list in which any number of slides is chosen by clicks: their numbers, and what they are called.
fn slide_chooser(session: &PresentationSession, slides: impl IntoIterator<Item = (usize, String)>) -> Ref<ListBox> {
    let (renderer, document) = (session.renderer(), session.read(|editor| editor.document().clone()));
    let size = document.slide_size();
    let list = ListBox::new();
    list.set_selection_mode(SelectionMode::MULTIPLE | SelectionMode::TOGGLE);
    list.set_max_height(300.0);
    for (slide, name) in slides {
        let own = document.clone();
        let picture = slide_tile(&renderer, "", move || Some((own.clone(), SheetRef::Slide(slide))));
        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        row.set_spacing(12.0);
        row.children().add(TileView::of(picture.draw, 48.0 * size.0 as f64 / size.1.max(1) as f64, 48.0));
        let text = label(&name);
        text.set_vertical_alignment(VerticalAlignment::Center);
        text.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        text.set_max_width(220.0);
        row.children().add(text);
        AutomationProperties::set_name(&row, Some(&name));
        list.items().add(Some(Rc::new(row.upcast::<Control>())));
    }
    list
}

fn chosen_in(list: &Ref<ListBox>) -> Vec<usize> {
    let chosen = list.selection().selected_indexes();
    let mut chosen: Vec<usize> = chosen.iter().filter_map(|index| usize::try_from(index).ok()).collect();
    chosen.sort_unstable();
    chosen
}

impl PresentationEditor {
    /// Opens a question. `accept` does what was asked for and says whether the card goes away.
    pub(super) fn ask(
        &self,
        title: &str,
        questions: &Questions,
        answers: &[(&str, bool)],
        first: Option<Ref<InputElement>>,
        accept: impl Fn(&Self, bool) -> bool + 'static,
    ) -> bool {
        self.close_dialog();
        let number = self.dialogs.get();
        self.dialogs.set(number + 1);
        #[allow(clippy::type_complexity)]
        let accept: Rc<dyn Fn(&Self, bool) -> bool> = Rc::new(accept);
        let panel = StackPanel::new();
        panel.set_spacing(12.0);
        panel.set_min_width(340.0);
        let heading = label(title);
        heading.set_font_size(18.0);
        heading.set_font_weight(FontWeight::SemiBold);
        panel.children().add(heading);
        let viewer = ScrollViewer::new();
        viewer.set_max_height(420.0);
        viewer.set_content(Some(Rc::new(questions.0.clone())));
        panel.children().add(viewer);
        let buttons = StackPanel::new();
        buttons.set_orientation(Orientation::Horizontal);
        buttons.set_horizontal_alignment(HorizontalAlignment::Right);
        buttons.set_spacing(8.0);
        // Without something to write or to choose, the keys go to the usual answer.
        let mut first = first;
        for (name, answer) in answers {
            let (weak, accept, answer) = (self.to_ref().downgrade(), Rc::clone(&accept), *answer);
            let button = button(name, move || {
                if let Some(this) = weak.upgrade().filter(|this| accept(this, answer)) {
                    this.close_dialog_of(number);
                }
            });
            if !answer || answers.len() == 1 {
                button.classes().add("accent");
                first.get_or_insert_with(|| button.clone().upcast());
            }
            buttons.children().add(button);
        }
        let weak = self.to_ref().downgrade();
        buttons.children().add(button("Cancel", move || {
            if let Some(this) = weak.upgrade() {
                this.close_dialog();
            }
        }));
        panel.children().add(buttons);
        let weak = self.to_ref().downgrade();
        panel.add_handler(InputElement::key_down_event(), move |_, e: &KeyEventArgs| {
            let Some(this) = weak.upgrade() else { return };
            match e.key {
                Key::Escape => this.close_dialog(),
                Key::Enter => this.accept_dialog(),
                _ => return,
            }
            e.set_handled(true);
        });

        let top_level = ferroui_controls::TopLevel::get_top_level(Some(self));
        let focused = top_level.and_then(|top_level| top_level.focus_manager().get_focused_element());
        *self.dialog.borrow_mut() = Some(Dialog {
            accept: Rc::new(move |this| accept(this, false)),
            card: panel.upcast(),
            number,
            focused: focused.map(|focused| focused.downgrade()),
        });
        // The questions are in the window only when the place for them is measured.
        if let Some(first) = first {
            let weak = first.downgrade();
            first
                .attached_to_visual_tree(move |_| {
                    let Some(first) = weak.upgrade() else { return };
                    first.focus();
                    if let Some(input) = first.cast::<TextBox>() {
                        input.select_all();
                    }
                })
                .detach();
        }
        self.show_dialog();
        true
    }

    /// Puts the open question in its place. Before the editor is shown there is none.
    pub(super) fn show_dialog(&self) {
        let card = self.dialog.borrow().as_ref().map(|dialog| dialog.card.clone());
        let parts = self.parts.borrow();
        let (Some(card), Some(place)) = (card, &parts.dialog) else { return };
        // What is hidden cannot have the focus.
        if let Some(host) = &parts.dialog_host {
            host.set_is_visible(true);
        }
        place.set_child(Some(card));
    }

    /// Does what the open question asks for, as its button does.
    pub fn accept_dialog(&self) {
        let open = self.dialog.borrow().as_ref().map(|dialog| (Rc::clone(&dialog.accept), dialog.number));
        let Some((accept, number)) = open else { return };
        if accept(self) {
            self.close_dialog_of(number);
        }
    }

    /// Closes a question that was answered, and not another one that the answer led to.
    fn close_dialog_of(&self, number: u32) {
        if self.dialog.borrow().as_ref().is_some_and(|dialog| dialog.number == number) {
            self.close_dialog();
        }
    }

    /// Whether the editor asks something.
    pub fn has_dialog(&self) -> bool {
        self.dialog.borrow().is_some()
    }

    /// Closes the question without doing anything.
    pub fn close_dialog(&self) {
        let Some(dialog) = self.dialog.take() else { return };
        {
            let parts = self.parts.borrow();
            if let Some(place) = &parts.dialog {
                place.set_child(None);
            }
            if let Some(host) = &parts.dialog_host {
                host.set_is_visible(false);
            }
        }
        match dialog.focused.and_then(|focused| focused.upgrade()) {
            Some(focused) => focused.focus(),
            None => self.canvas().focus(),
        };
    }

    /// Does something that closes the presentation or puts another one in its place. When it has
    /// changes, the editor asks first whether they are saved.
    pub fn leave(&self, then: impl FnOnce() + 'static) {
        self.write_object();
        self.ask_macros("PresentationBeforeClose", |this| {
            let weak = this.to_ref().downgrade();
            this.ask_to_leave(move || {
                if let Some(this) = weak.upgrade() {
                    this.tell_macros("PresentationClose");
                    // What is not saved now is not wanted any more.
                    this.follow_recovery(true);
                }
                then();
            });
        });
    }

    fn ask_to_leave(&self, then: impl FnOnce() + 'static) {
        let Some(session) = self.session().filter(|session| session.read(|editor| editor.is_modified())) else {
            return then();
        };
        let path = session.path();
        let name = path.as_ref().and_then(|path| path.file_name()).map(|name| name.to_string_lossy());
        let questions = Questions::new();
        let text = match name {
            Some(name) => format!("Do you want to save the changes to {name}?"),
            None => "Do you want to save this presentation?".to_owned(),
        };
        questions.add(label(&text));
        let then = Cell::new(Some(then));
        self.ask(
            "Save your changes?",
            &questions,
            &[("Save", false), ("Don't Save", true)],
            None,
            move |this, drops| {
                if let Some(then) = then.take() {
                    match drops {
                        true => then(),
                        false => drop(this.save_then(false, then)),
                    }
                }
                true
            },
        );
    }

    /// Says that something did not work.
    pub fn tell(&self, title: &str, text: &str) {
        let questions = Questions::new();
        let text = label(text);
        text.set_max_width(420.0);
        text.set_text_wrapping(TextWrapping::Wrap);
        questions.add(text);
        self.ask(title, &questions, &[("OK", false)], None, |_, _| true);
    }

    /// Asks for the name of a new section before the slide, or of one that is there.
    pub(crate) fn ask_for_section(&self, section: Option<usize>) -> bool {
        let Some(session) = self.session() else { return false };
        let name = session.read(|editor| {
            section
                .and_then(|section| editor.document().sections().get(section).map(|section| section.name.to_string()))
        });
        let questions = Questions::new();
        let input = questions.text("Section name", &name.unwrap_or_else(|| "Untitled Section".to_owned()));
        let title = if section.is_some() { "Rename Section" } else { "Add Section" };
        let first = input.clone().upcast::<InputElement>();
        self.ask(title, &questions, &[("OK", false)], Some(first), move |_, _| {
            let name = text_of(&input);
            session.edit(|editor| match section {
                Some(section) => editor.rename_section(section, &name),
                None => editor.slide().is_some_and(|slide| editor.add_section(slide, &name)),
            });
            true
        })
    }

    /// Asks for the text of the selected title of a chart. `false` when none is selected.
    pub(super) fn ask_for_chart_title(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let Some(text) = session.read(|editor| editor.chart_title_text()) else { return false };
        let questions = Questions::new();
        let input = questions.text("Text", &text);
        let first = input.clone().upcast::<InputElement>();
        self.ask("Edit Text", &questions, &[("OK", false)], Some(first), move |_, _| {
            session.edit(|editor| editor.set_chart_title_text(&text_of(&input)));
            true
        });
        true
    }

    pub(super) fn ask_for_layout_name(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let questions = Questions::new();
        let Some(name) = session.read(|editor| editor.layout_name()) else { return false };
        let is_master = matches!(session.read(|editor| editor.view()), SheetRef::Master(_));
        let input = questions.text("Name", &name);
        let first = input.clone().upcast::<InputElement>();
        self.ask(
            if is_master { "Rename Master" } else { "Rename Layout" },
            &questions,
            &[("OK", false)],
            Some(first),
            move |_, _| {
                session.edit(|editor| editor.rename_layout(&text_of(&input)));
                true
            },
        )
    }

    pub(super) fn ask_for_split(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let questions = Questions::new();
        let kind = Number { maximum: 75.0, ..COUNT };
        let columns = questions.number("Number of columns", kind, 2.0);
        let rows = questions.number("Number of rows", kind, 1.0);
        self.ask("Split Cells", &questions, &[("OK", false)], None, move |_, _| {
            let (rows, columns) = (value_of(&rows, 1.0) as usize, value_of(&columns, 1.0) as usize);
            session.edit(|editor| editor.split_cells(rows, columns));
            true
        })
    }

    /// Adds a bookmark to the selected sound or video: where it is while it plays, or at a time that is
    /// asked for.
    pub(super) fn add_bookmark(&self) -> bool {
        let Some(session) = self.session() else { return false };
        if let Some(time) = self.position_of_media() {
            return session.edit(|editor| editor.add_bookmark("", time));
        }
        let last = session.read(Editor::media_bookmarks).last().map_or(0.0, |bookmark| bookmark.time + 1_000.0);
        let questions = Questions::new();
        let time = questions.number("Seconds from the start", BOOKMARK, last / 1_000.0);
        let name = questions.text("Name", "");
        name.set_placeholder_text(Some("Bookmark"));
        let wrong = label("There is a bookmark at this time or with this name already.");
        wrong.set_text_wrapping(TextWrapping::Wrap);
        wrong.set_is_visible(false);
        questions.add(wrong.clone());
        self.ask("Add Bookmark", &questions, &[("OK", false)], None, move |_, _| {
            let time = value_of(&time, 0.0) * 1_000.0;
            let is_added = session.edit(|editor| editor.add_bookmark(&text_of(&name), time));
            wrong.set_is_visible(!is_added);
            is_added
        })
    }

    /// Asks where a click on the selection leads, or what a shape does when the pointer comes over it.
    pub(super) fn ask_for_link(&self, on_hover: bool) -> bool {
        let Some(session) = self.session() else { return false };
        let (known, slides, shows) = session.read(|editor| {
            let document = editor.document();
            let titles = (0..document.slide_count()).map(|slide| {
                let title = document.slide(slide).title().unwrap_or_default();
                format!("{}. {}", slide + 1, title.replace(['\n', '\u{B}'], " "))
            });
            let known = if on_hover { editor.hover_link() } else { editor.link() };
            (known, titles.collect::<Vec<_>>(), document.custom_shows())
        });
        let (action, tooltip) = known.clone().unzip();
        let (mut place, mut address, mut slide, mut show) = (0, String::new(), 0, 0);
        let mut macros = self.macro_names();
        match &action {
            Some(LinkAction::Open(open)) => match open.strip_prefix("mailto:") {
                Some(mail) => (place, address) = (1, mail.to_owned()),
                None => address.clone_from(open),
            },
            Some(LinkAction::Slide(index)) => (place, slide) = (2, *index),
            Some(LinkAction::Next) => place = 3,
            Some(LinkAction::Previous) => place = 4,
            Some(LinkAction::First) => place = 5,
            Some(LinkAction::Last) => place = 6,
            Some(LinkAction::End) => place = 7,
            Some(LinkAction::CustomShow { id, .. }) => {
                place = SHOW_PLACE;
                show = shows.iter().position(|known| known.id == *id).unwrap_or(0);
            }
            Some(LinkAction::Macro(name)) => {
                place = MACRO_PLACE;
                // One that is not there now stays as it is.
                let names = macros.get_or_insert_default();
                names.retain(|known| !known.eq_ignore_ascii_case(name));
                names.insert(0, name.clone());
            }
            _ => {}
        }
        let questions = Questions::new();
        let macros = macros.unwrap_or_default();
        let is_there = |place: usize| match place {
            SHOW_PLACE => !shows.is_empty(),
            MACRO_PLACE => !macros.is_empty(),
            _ => true,
        };
        let places: Rc<[usize]> = (0..PLACES.len()).filter(|place| is_there(*place)).collect();
        let names: Vec<&str> = places.iter().map(|place| PLACES[*place]).collect();
        let at = places.iter().position(|known| *known == place).unwrap_or(0);
        let place = questions.choice("Link to", &names, at);
        let address = questions.text("Address", &address);
        let slide = questions.choice("Slide", &slides, slide);
        let names: Vec<&str> = shows.iter().map(|show| &*show.name).collect();
        let show = questions.choice("Custom show", &names, show);
        let macro_name = questions.choice("Macro", &macros, 0);
        let tooltip = questions.text("ScreenTip", &tooltip.flatten().unwrap_or_default());
        let arrange = {
            let (rows, places) = (questions.0.clone(), places.clone());
            move |at: usize| {
                let place = places.get(at).copied().unwrap_or(0);
                let is_shown = [place < 2, place == 2, place == SHOW_PLACE, place == MACRO_PLACE];
                for (row, is_shown) in (1..).zip(is_shown) {
                    rows.children().get(row).set_is_visible(is_shown);
                }
            }
        };
        arrange(index_of(&place));
        place.selection_changed(move |sender, _| {
            if let Some(place) = sender.downcast_ref::<ComboBox>() {
                arrange(index_of(place));
            }
        });
        let title = match known {
            _ if on_hover => "Action on Mouse Over",
            Some(_) => "Edit Link",
            None => "Insert Link",
        };
        let answers: &[(&str, bool)] =
            if known.is_some() { &[("OK", false), ("Remove", true)] } else { &[("OK", false)] };
        let first = address.clone().upcast::<InputElement>();
        self.ask(title, &questions, answers, Some(first), move |_, removes| {
            if removes {
                session.edit(|editor| editor.set_link(None, None, on_hover));
                return true;
            }
            let text = text_of(&address).trim().to_owned();
            let action = match places.get(index_of(&place)).copied().unwrap_or(0) {
                0 | 1 if text.is_empty() => return false,
                // An address without a scheme is one on the web, unless it looks like a file.
                0 if text.contains(':') || text.contains(['/', '\\']) && !text.starts_with("www.") => {
                    LinkAction::Open(text)
                }
                0 if text.contains('.') => LinkAction::Open(format!("https://{text}")),
                0 => LinkAction::Open(text),
                1 => LinkAction::Open(format!("mailto:{}", text.trim_start_matches("mailto:"))),
                2 => LinkAction::Slide(index_of(&slide)),
                3 => LinkAction::Next,
                4 => LinkAction::Previous,
                5 => LinkAction::First,
                6 => LinkAction::Last,
                7 => LinkAction::End,
                MACRO_PLACE => match macros.get(index_of(&macro_name)) {
                    Some(name) => LinkAction::Macro(name.clone()),
                    None => return false,
                },
                _ => match shows.get(index_of(&show)) {
                    Some(show) => LinkAction::CustomShow { id: show.id, returns: true },
                    None => return false,
                },
            };
            let tooltip = Some(text_of(&tooltip)).filter(|text| !text.trim().is_empty());
            session.edit(|editor| editor.set_link(Some(&action), tooltip.as_deref(), on_hover));
            true
        })
    }

    pub(super) fn ask_for_footers(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let (footers, paper, view) = session.read(|editor| (editor.footers(), editor.paper_footers(), editor.view()));
        let is_paper = matches!(view, SheetRef::Notes(_) | SheetRef::NotesMaster | SheetRef::HandoutMaster);
        let questions = Questions::new();
        let place = questions.choice("For", &["Slides", "Notes and Handouts"], usize::from(is_paper));
        // Both have the same questions with their own answers.
        let (slides, pages) = (Questions::new(), Questions::new());
        let date = DateQuestion::new(&slides, footers.date.as_ref());
        let has_number = slides.check("Slide number", footers.has_number);
        let footer = slides.optional_text("Footer", footers.footer.as_deref());
        let not_on_titles = slides.check("Don't show on title slide", footers.not_on_titles);
        let paper_date = DateQuestion::new(&pages, paper.date.as_ref());
        let header = pages.optional_text("Header", paper.header.as_deref());
        let has_page_number = pages.check("Page number", paper.has_number);
        let paper_footer = pages.optional_text("Footer", paper.footer.as_deref());
        slides.0.set_is_visible(!is_paper);
        pages.0.set_is_visible(is_paper);
        questions.add(slides.0.clone());
        questions.add(pages.0.clone());
        let panels = (slides.0.downgrade(), pages.0.downgrade());
        place.selection_changed(move |sender, _| {
            let is_paper = sender.downcast_ref::<ComboBox>().is_some_and(|place| index_of(place) == 1);
            if let (Some(slides), Some(pages)) = (panels.0.upgrade(), panels.1.upgrade()) {
                slides.set_is_visible(!is_paper);
                pages.set_is_visible(is_paper);
            }
        });
        self.ask(
            "Header and Footer",
            &questions,
            &[("Apply", false), ("Apply to All", true)],
            None,
            move |_, to_all| {
                let given = |(check, text): &(Ref<CheckBox>, Ref<TextBox>)| is_on(check).then(|| text_of(text));
                if index_of(&place) == 1 {
                    // All pages have the same.
                    let footers = PaperFooters {
                        header: given(&header),
                        date: paper_date.answer(),
                        footer: given(&paper_footer),
                        has_number: is_on(&has_page_number),
                    };
                    session.edit(|editor| editor.set_paper_footers(&footers));
                    return true;
                }
                let footers = Footers {
                    date: date.answer(),
                    has_number: is_on(&has_number),
                    footer: given(&footer),
                    not_on_titles: is_on(&not_on_titles),
                };
                session.edit(|editor| editor.set_footers(&footers, to_all));
                true
            },
        )
    }

    pub(super) fn ask_for_slide_size(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let ((width, height), first_number) =
            session.read(|editor| (editor.document().slide_size(), editor.document().first_number()));
        let inches = |emu: i64| emu as f64 / EMU_PER_INCH as f64;
        let (width, height) = (inches(width), inches(height));
        let is_same = |(_, wide, high): &(&str, f64, f64)| (wide - width).abs() < 0.01 && (high - height).abs() < 0.01;
        let questions = Questions::new();
        let names = SIZES.map(|(name, ..)| name);
        let size =
            questions.choice("Slides sized for", &names, SIZES.iter().position(is_same).unwrap_or(SIZES.len() - 1));
        let kind = Number::INCHES.from(1.0, 56.0);
        let wide = questions.number("Width", kind, width);
        let high = questions.number("Height", kind, height);
        let number = questions.number("Number slides from", Number { minimum: 0.0, ..COUNT }, first_number.into());
        let mode = questions.choice("Content", &["Ensure Fit", "Maximize", "Keep as is"], 0);
        let (own_wide, own_high) = (wide.clone(), high.clone());
        size.selection_changed(move |sender, _| {
            let Some(size) = sender.downcast_ref::<ComboBox>() else { return };
            if let Some((_, width, height)) = SIZES.get(index_of(size)).filter(|(_, width, _)| *width > 0.0) {
                own_wide.set_numeric_value(Some(Decimal::from_f64(*width)));
                own_high.set_numeric_value(Some(Decimal::from_f64(*height)));
            }
        });
        self.ask("Slide Size", &questions, &[("OK", false)], None, move |_, _| {
            let emu = |number: &NumericUpDown, usual: f64| {
                // Sizes of the list are whole pixels: 13.333 inches are 1280 of them.
                let pixels = value_of(number, usual) * 96.0;
                let pixels = if (pixels - pixels.round()).abs() < 0.05 { pixels.round() } else { pixels };
                (pixels * 9_525.0).round() as i64
            };
            let mode = [SizeMode::Fit, SizeMode::Fill, SizeMode::Keep][index_of(&mode).min(2)];
            session.edit(|editor| {
                editor.set_slide_size(emu(&wide, width), emu(&high, height), mode);
                editor.set_first_number(value_of(&number, 1.0) as i32);
            });
            true
        })
    }

    pub(super) fn ask_for_show_settings(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let (settings, shows, count) = session.read(|editor| {
            let document = editor.document();
            let known = document.show_properties();
            let settings = known.as_ref().map(ShowSettings::read).unwrap_or_default();
            (settings, document.custom_shows(), document.slide_count())
        });
        let questions = Questions::new();
        let kinds = ["Presented by a speaker (full screen)", "Browsed by an individual (window)", "Browsed at a kiosk"];
        let kinds_of = [ShowKind::Presented, ShowKind::Browsed, ShowKind::Kiosk];
        let kind = kinds_of.iter().position(|kind| *kind == settings.kind).unwrap_or(0);
        let kind = questions.choice("Show type", &kinds, kind);
        let is_looped = questions.check("Loop continuously until Esc", settings.is_looped);
        let no_narration = questions.check("Show without narration", !settings.has_narration);
        let no_animation = questions.check("Show without animation", !settings.has_animation);
        let uses_timings = questions.check("Use slide timings, if present", settings.uses_timings);
        let names: Vec<&str> = ["All", "From … to …"].into_iter().chain(shows.iter().map(|show| &*show.name)).collect();
        let (chosen, from, to) = match settings.slides {
            ShowSlides::All => (0, 1, count as u32),
            ShowSlides::Range(from, to) => (1, from, to),
            ShowSlides::Custom(id) => {
                (shows.iter().position(|show| show.id == id).map_or(0, |index| index + 2), 1, count as u32)
            }
        };
        let slides = questions.choice("Show slides", &names, chosen);
        let from = questions.number("From", COUNT, from.into());
        let to = questions.number("To", COUNT, to.into());
        let pen = ColorButton::new();
        session.read(|editor| {
            let context = editor.laid().context.clone();
            pen.palette().set_scheme(&context.theme.colors, &context.colors);
            let color = settings.pen.clone().unwrap_or_else(|| DrawingColor::rgb(0xFF_0000));
            pen.set_color(PaletteColor::from_drawing(&color));
        });
        let own = pen.clone();
        pen.palette().picked(move |color| own.set_color(Some(color))).detach();
        pen.set_horizontal_alignment(HorizontalAlignment::Left);
        questions.row("Pen color", pen.clone());
        self.ask("Set Up Show", &questions, &[("OK", false)], None, move |_, _| {
            let mut settings = settings.clone();
            settings.kind = kinds_of[index_of(&kind).min(2)];
            settings.is_looped = is_on(&is_looped);
            settings.has_narration = !is_on(&no_narration);
            settings.has_animation = !is_on(&no_animation);
            settings.uses_timings = is_on(&uses_timings);
            settings.slides = match index_of(&slides) {
                0 => ShowSlides::All,
                1 => {
                    let (from, to) = (value_of(&from, 1.0) as u32, value_of(&to, 1.0) as u32);
                    ShowSlides::Range(from.min(to), from.max(to))
                }
                index => shows.get(index - 2).map_or(ShowSlides::All, |show| ShowSlides::Custom(show.id)),
            };
            settings.pen = pen.palette().selected().and_then(PaletteColor::to_drawing).or(settings.pen);
            session.edit(|editor| {
                editor.change_document("Set Up Show", |document| {
                    document.set_show_properties(Some(settings.write()));
                    true
                })
            });
            true
        })
    }

    /// Asks which slides or sections zooms are made for.
    pub(super) fn ask_for_zooms(&self, kind: ZoomKind) -> bool {
        let Some(session) = self.session() else { return false };
        let (slides, begins) = session.read(|editor| {
            let document = editor.document();
            let sections = document.sections();
            let begins = |slide: usize| {
                let id = document.slide_id(slide);
                id.is_some() && sections.iter().any(|section| section.slides.first().copied() == id)
            };
            match kind {
                ZoomKind::Sections => {
                    let count = |count: usize| if count == 1 { "1 slide".into() } else { format!("{count} slides") };
                    let row = |section: &Section| {
                        let first = document.index_of(*section.slides.first()?)?;
                        Some((first, format!("{} ({})", section.name, count(section.slides.len()))))
                    };
                    (sections.iter().filter_map(row).collect::<Vec<_>>(), Vec::new())
                }
                _ => {
                    let all = 0..document.slide_count();
                    let rows = all.clone().map(|slide| (slide, slide_name(document, slide)));
                    (rows.collect(), all.map(begins).collect())
                }
            }
        });
        let questions = Questions::new();
        let (title, text) = match kind {
            ZoomKind::Summary => ("Insert Summary Zoom", "The first slides of the sections to show"),
            ZoomKind::Sections => ("Insert Section Zoom", "The sections to zoom to"),
            ZoomKind::Slides => ("Insert Slide Zoom", "The slides to zoom to"),
        };
        let list = slide_chooser(&session, slides);
        if kind == ZoomKind::Summary {
            // A presentation that has sections already is likely to be summed up by them.
            for (slide, _) in begins.iter().enumerate().filter(|(_, begins)| **begins) {
                list.selection().select(slide as i32);
            }
        }
        questions.add(label(text));
        questions.add(list.clone());
        self.ask(title, &questions, &[("Insert", false)], None, move |_, _| {
            let chosen = chosen_in(&list);
            session.edit(|editor| {
                let document = editor.document();
                let targets: Vec<ZoomTarget> = match kind {
                    ZoomKind::Summary => return editor.insert_summary(&chosen),
                    ZoomKind::Sections => {
                        let mut sections = document.sections();
                        sections.retain(|section| !section.slides.is_empty());
                        chosen
                            .iter()
                            .filter_map(|index| Some(ZoomTarget::Section(sections.get(*index)?.id.clone())))
                            .collect()
                    }
                    ZoomKind::Slides => {
                        chosen.iter().filter_map(|slide| Some(ZoomTarget::Slide(document.slide_id(*slide)?))).collect()
                    }
                };
                editor.insert_zooms(&targets)
            })
        })
    }

    /// Asks for the order of the pictures of an album, each a file with its name, and how its slides
    /// look.
    pub fn ask_for_album(&self, pictures: Vec<(Arc<[u8]>, String)>) -> bool {
        let Some(session) = self.session() else { return false };
        let questions = Questions::new();
        let list = ListBox::new();
        list.set_max_height(220.0);
        list.set_min_width(300.0);
        AutomationProperties::set_name(&list, Some("Pictures in the album"));
        let pictures = Rc::new(RefCell::new(pictures));
        for (_, name) in pictures.borrow().iter() {
            list.items().add(Some(Rc::new(name.clone())));
        }
        list.set_selected_index(0);
        let order = StackPanel::new();
        order.set_orientation(Orientation::Horizontal);
        order.set_spacing(6.0);
        for (name, step) in [("Move Up", -1), ("Move Down", 1), ("Remove", 0)] {
            let (list, pictures) = (list.downgrade(), Rc::clone(&pictures));
            order.children().add(button(name, move || {
                let Some(list) = list.upgrade() else { return };
                let mut pictures = pictures.borrow_mut();
                let count = pictures.len();
                let Some(from) = usize::try_from(list.selected_index()).ok().filter(|from| *from < count) else {
                    return;
                };
                let Some(to) = from.checked_add_signed(step).filter(|to| *to < count) else { return };
                let picture = pictures.remove(from);
                list.items().remove_at(from);
                if step != 0 {
                    list.items().insert(to, Some(Rc::new(picture.1.clone())));
                    pictures.insert(to, picture);
                }
                list.set_selected_index(to.min(pictures.len().saturating_sub(1)) as i32);
            }));
        }
        questions.add(label("Pictures in the album"));
        questions.add(list);
        questions.add(order);
        let layout = questions.choice("Picture layout", &AlbumLayout::ALL.map(AlbumLayout::name), 1);
        let frame = questions.choice("Frame shape", &AlbumFrame::ALL.map(AlbumFrame::name), 0);
        let title = questions.text("Title", "Photo Album");
        let captions = questions.check("Captions below all pictures", false);
        self.ask("Photo Album", &questions, &[("Create", false)], None, move |_, _| {
            let album = Album {
                pictures: pictures.borrow().clone(),
                title: text_of(&title),
                layout: AlbumLayout::ALL[index_of(&layout).min(3)],
                frame: AlbumFrame::ALL[index_of(&frame).min(3)],
                has_captions: is_on(&captions),
            };
            album.pictures.is_empty() || session.edit(|editor| editor.insert_album(&album))
        })
    }

    /// Asks how a show becomes an animated picture or a video, and makes it.
    pub(super) fn ask_for_film(&self, format: FilmFormat) -> bool {
        let Some(session) = self.session() else { return false };
        let count = session.read(|editor| editor.document().slide_count());
        let usual = FilmExport::new(format);
        let questions = Questions::new();
        const HEIGHTS: [u32; 5] = [240, 360, 480, 720, 1_080];
        let sizes = HEIGHTS.map(|height| format!("{height} pixels high"));
        let size = questions.choice("Size", &sizes, HEIGHTS.iter().position(|it| *it == usual.height).unwrap_or(2));
        let first = questions.number("From slide", COUNT, 1.0);
        let last = questions.number("To slide", COUNT, count as f64);
        let time = questions.number("Seconds for a slide", FILM_TIME, usual.film.slide_time / 1_000.0);
        let timings = questions.check("Use the times that are saved in the slides", usual.film.uses_timings);
        let title = match format {
            FilmFormat::Gif => "Create an Animated GIF",
            FilmFormat::Avi => "Create a Video",
        };
        if format == FilmFormat::Avi {
            let note = label(if cfg!(feature = "mp3") {
                "Sounds in WAV and MP3 files are heard in it. Videos are seen as pictures."
            } else {
                "Sounds in WAV files are heard in it. Videos are seen as pictures."
            });
            note.set_text_wrapping(TextWrapping::Wrap);
            note.set_opacity(0.75);
            questions.add(note);
        }
        self.ask(title, &questions, &[("Create", false)], None, move |this, _| {
            let mut options = usual;
            options.height = HEIGHTS[index_of(&size).min(HEIGHTS.len() - 1)];
            let slide = |number: &NumericUpDown, usual: usize| value_of(number, usual as f64) as u32;
            options.film.slides = match (slide(&first, 1), slide(&last, count)) {
                (first, last) if first <= 1 && last as usize >= count => ShowSlides::All,
                (first, last) => ShowSlides::Range(first.min(last), last.max(first)),
            };
            options.film.slide_time = value_of(&time, 1.0) * 1_000.0;
            options.film.uses_timings = is_on(&timings);
            this.close_dialog();
            this.export_film(title, options);
            true
        })
    }

    /// Shows how far something is that takes its time. Returns the text and the bar of it, and whether
    /// it is still wanted.
    pub(super) fn show_progress(&self, title: &str) -> ProgressCard {
        let questions = Questions::new();
        let text = label("");
        let bar = ProgressBar::new();
        bar.set_min_width(300.0);
        bar.set_maximum(1.0);
        AutomationProperties::set_name(&bar, Some(title));
        questions.add(text.clone());
        questions.add(bar.clone());
        self.ask(title, &questions, &[], None, |_, _| false);
        ProgressCard { text, bar, number: self.dialogs.get() - 1 }
    }

    pub(super) fn is_wanted(&self, progress: &ProgressCard) -> bool {
        self.dialog.borrow().as_ref().is_some_and(|dialog| dialog.number == progress.number)
    }

    pub(super) fn end_progress(&self, progress: &ProgressCard) {
        self.close_dialog_of(progress.number);
    }

    /// Asks for a custom show: a new one, or the changes of one that is there.
    pub(super) fn ask_for_custom_shows(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let (shows, slides) = session.read(|editor| {
            let document = editor.document();
            let slides = 0..document.slide_count();
            let slides = slides.map(|slide| (document.slide(slide).uri.clone(), slide_name(document, slide)));
            (document.custom_shows(), slides.collect::<Vec<_>>())
        });
        let questions = Questions::new();
        let names: Vec<&str> = shows.iter().map(|show| &*show.name).chain(["New…"]).collect();
        let which = questions.choice("Show", &names, 0);
        let name = questions.text("Slide show name", shows.first().map_or("Custom Show 1", |show| &*show.name));
        let names = slides.iter().enumerate();
        let list = slide_chooser(&session, names.map(|(slide, (_, title))| (slide, title.clone())));
        let choose = {
            let (list, name, shows, slides) = (list.clone(), name.clone(), shows.clone(), slides.clone());
            move |show: usize| {
                let show = shows.get(show);
                let count = shows.len() + 1;
                name.set_text(Some(&show.map_or_else(|| format!("Custom Show {count}"), |show| show.name.clone())));
                list.selection().clear();
                for (index, (uri, _)) in slides.iter().enumerate() {
                    if show.is_some_and(|show| show.slides.contains(uri)) {
                        list.selection().select(index as i32);
                    }
                }
            }
        };
        choose(0);
        which.selection_changed(move |sender, _| {
            if let Some(which) = sender.downcast_ref::<ComboBox>() {
                choose(index_of(which));
            }
        });
        questions.add(label("Slides in the show"));
        questions.add(list.clone());
        let removes = questions.check("Remove this show", false);
        self.ask("Custom Shows", &questions, &[("OK", false)], None, move |_, _| {
            let mut all = shows.clone();
            let index = index_of(&which);
            if is_on(&removes) {
                if index < all.len() {
                    all.remove(index);
                }
            } else {
                let chosen = chosen_in(&list);
                let chosen = chosen.iter().filter_map(|index| slides.get(*index));
                let show = CustomShow {
                    name: text_of(&name),
                    id: all
                        .get(index)
                        .map_or_else(|| all.iter().map(|show| show.id + 1).max().unwrap_or(0), |show| show.id),
                    slides: chosen.map(|(uri, _)| uri.clone()).collect(),
                };
                if show.slides.is_empty() || show.name.trim().is_empty() {
                    return false;
                }
                match all.get_mut(index) {
                    // The order of the slides stays when they are the same ones.
                    Some(known)
                        if known.slides.len() == show.slides.len()
                            && show.slides.iter().all(|slide| known.slides.contains(slide)) =>
                    {
                        known.name = show.name;
                    }
                    Some(known) => *known = show,
                    None => all.push(show),
                }
            }
            session.edit(|editor| editor.set_custom_shows(&all));
            true
        })
    }

    pub(super) fn ask_for_fonts(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let used = session.read(|editor| editor.used_fonts());
        if used.is_empty() {
            return false;
        }
        let questions = Questions::new();
        let old = questions.choice("Replace", &used, 0);
        let new = questions.text("With", "");
        let first = new.clone().upcast::<InputElement>();
        self.ask("Replace Font", &questions, &[("Replace", false)], Some(first), move |_, _| {
            let (new, old) = (text_of(&new), used.get(index_of(&old)));
            let Some(old) = old.filter(|_| !new.trim().is_empty()) else { return false };
            session.edit(|editor| editor.replace_font(old, new.trim()));
            true
        })
    }
}
