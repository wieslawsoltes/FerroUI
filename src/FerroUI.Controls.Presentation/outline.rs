//! The texts of the slides in one list, each slide with its title and the paragraphs below it.

use crate::panes::form::label;
use crate::session::PresentationSession;
use ferroui_base::input::{InputElement, InputElementImpl, Key, KeyEventArgs};
use ferroui_base::interactivity::{InteractiveImpl, RoutingStrategies};
use ferroui_base::layout::{LayoutableImpl, VerticalAlignment};
use ferroui_base::media::{Color, FontWeight, TextWrapping};
use ferroui_base::reactive::Subscription;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElementImpl, Thickness, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl, Decorator, Dock, DockPanel, ScrollViewer, StackPanel, TextBox};
use ferroui_presentation::edit::OutlineText;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A text of a slide with its box.
struct Entry {
    shape: u32,
    is_title: bool,
    input: Ref<TextBox>,
}

/// A slide of the outline.
struct Row {
    panel: Ref<DockPanel>,
    texts: Ref<StackPanel>,
    entries: Vec<Entry>,
}

/// The outline of a presentation, in which the titles and the texts can be changed. A tab at the
/// start of a line is a level.
#[repr(C)]
pub struct OutlineView {
    base: Decorator,
    viewer: Ref<ScrollViewer>,
    list: Ref<StackPanel>,
    session: RefCell<Option<Rc<PresentationSession>>>,
    changes: RefCell<Option<Subscription>>,
    rows: RefCell<Vec<Row>>,
    is_updating: Cell<bool>,
}

ferro_class!(OutlineView: Decorator);
ferroui_base::ferro_class_info!(OutlineView { new: OutlineView::new });
ferro_impl_classes!(OutlineView: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);
ferro_impl_classes!(OutlineView: InputElementImpl, VisualImpl);

/// The start of the line with a place in a text.
fn line_start(text: &[char], at: usize) -> usize {
    text[..at.min(text.len())].iter().rposition(|letter| *letter == '\n').map_or(0, |index| index + 1)
}

/// Moves the line with the caret a level in or out.
fn indent(input: &TextBox, deeper: bool) {
    let mut text: Vec<char> = input.text().unwrap_or_default().chars().collect();
    let caret = input.caret_index().max(0) as usize;
    let start = line_start(&text, caret);
    let caret = if deeper {
        text.insert(start, '\t');
        caret + 1
    } else if text.get(start) == Some(&'\t') {
        text.remove(start);
        caret.saturating_sub(1).max(start)
    } else {
        return;
    };
    input.set_text(Some(&text.into_iter().collect::<String>()));
    input.set_caret_index(caret as i32);
}

impl OutlineView {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Decorator::construct(),
            viewer: ScrollViewer::new(),
            list: StackPanel::new(),
            session: RefCell::default(),
            changes: RefCell::default(),
            rows: RefCell::default(),
            is_updating: Cell::new(false),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.list.set_spacing(4.0);
        this.list.set_margin(Thickness::uniform(6.0));
        this.viewer.set_content(Some(Rc::new(this.list.clone())));
        this.set_child(Some(this.viewer.clone().upcast::<Control>()));
        // What changed while it was not seen is shown when it is.
        let weak = this.downgrade();
        this.attached_to_visual_tree(move |_| {
            if let Some(this) = weak.upgrade() {
                this.update();
            }
        })
        .detach();
        this
    }

    pub fn session(&self) -> Option<Rc<PresentationSession>> {
        self.session.borrow().clone()
    }

    pub fn set_session(&self, session: Option<&Rc<PresentationSession>>) {
        *self.session.borrow_mut() = session.cloned();
        *self.changes.borrow_mut() = session.map(|session| {
            let weak = self.to_ref().downgrade();
            session.changed(move |change| {
                let Some(this) = weak.upgrade() else { return };
                if change.document || change.slides || change.view {
                    this.update();
                }
                if change.options {
                    this.follow_spelling();
                }
            })
        });
        self.update();
    }

    /// The boxes with the texts of a slide.
    pub fn inputs(&self, slide: usize) -> Vec<Ref<TextBox>> {
        let rows = self.rows.borrow();
        rows.get(slide).map(|row| row.entries.iter().map(|entry| entry.input.clone()).collect()).unwrap_or_default()
    }

    fn update(&self) {
        if self.is_updating.get() || !self.is_attached_to_visual_tree() {
            return;
        }
        let Some(session) = self.session() else {
            self.list.children().clear();
            self.rows.borrow_mut().clear();
            return;
        };
        let (texts, current) = session.read(|editor| {
            let count = editor.document().slide_count();
            ((0..count).map(|slide| editor.outline(slide)).collect::<Vec<_>>(), editor.slide())
        });
        self.is_updating.set(true);
        let mut rows = self.rows.borrow_mut();
        while rows.len() > texts.len() {
            rows.pop();
            self.list.children().remove_at(rows.len());
        }
        while rows.len() < texts.len() {
            let row = self.new_row(rows.len());
            self.list.children().add(row.panel.clone());
            rows.push(row);
        }
        for (slide, (row, texts)) in rows.iter_mut().zip(&texts).enumerate() {
            self.fill(slide, row, texts);
            let color = if current == Some(slide) {
                Color::from_argb(0x30, 0x2B, 0x7C, 0xD3)
            } else {
                Color::from_argb(0, 0, 0, 0)
            };
            row.panel.set_background(Some(crate::util::solid(color)));
        }
        self.is_updating.set(false);
    }

    fn new_row(&self, slide: usize) -> Row {
        let (panel, texts) = (DockPanel::new(), StackPanel::new());
        let number = label(&(slide + 1).to_string());
        number.set_width(28.0);
        number.set_margin(Thickness::new(4.0, 7.0, 0.0, 0.0));
        number.set_vertical_alignment(VerticalAlignment::Top);
        DockPanel::set_dock(&number, Dock::Left);
        panel.children().add(number);
        panel.children().add(texts.clone());
        let weak = self.to_ref().downgrade();
        panel.add_handler_with(
            InputElement::got_focus_event(),
            move |_, _| {
                let Some(session) = weak.upgrade().and_then(|this| this.session()) else { return };
                if session.read(|editor| editor.slide()) != Some(slide) {
                    session.edit(|editor| editor.select_slides(&[slide], slide));
                }
            },
            RoutingStrategies::BUBBLE,
            true,
        );
        Row { panel, texts, entries: Vec::new() }
    }

    fn fill(&self, slide: usize, row: &mut Row, texts: &[OutlineText]) {
        let is_same = row.entries.len() == texts.len()
            && row
                .entries
                .iter()
                .zip(texts)
                .all(|(entry, text)| entry.shape == text.shape && entry.is_title == text.is_title);
        if !is_same {
            row.texts.children().clear();
            row.entries = texts.iter().map(|text| self.new_entry(slide, text)).collect();
            for entry in &row.entries {
                row.texts.children().add(entry.input.clone());
            }
        }
        for (entry, text) in row.entries.iter().zip(texts) {
            let shown = text.text.replace('\u{B}', "\u{2028}");
            if entry.input.text().unwrap_or_default() != shown {
                entry.input.set_text(Some(&shown));
            }
        }
    }

    fn checks_spelling(&self) -> bool {
        self.session().is_some_and(|session| session.view_options().checks_spelling)
    }

    fn follow_spelling(&self) {
        let checks = self.checks_spelling();
        for entry in self.rows.borrow().iter().flat_map(|row| &row.entries) {
            entry.input.set_is_spell_check_enabled(checks);
        }
    }

    fn new_entry(&self, slide: usize, text: &OutlineText) -> Entry {
        let (shape, is_title) = (text.shape, text.is_title);
        let input = TextBox::new();
        input.set_text_wrapping(TextWrapping::Wrap);
        input.set_is_spell_check_enabled(self.checks_spelling());
        input.set_accepts_return(!is_title);
        input.set_border_thickness(Thickness::uniform(0.0));
        input.set_background(Some(crate::util::solid(Color::from_argb(0, 0, 0, 0))));
        input.set_min_height(0.0);
        if is_title {
            input.set_font_weight(FontWeight::SemiBold);
            input.set_placeholder_text(Some("Title"));
        } else {
            input.set_margin(Thickness::new(12.0, 0.0, 0.0, 0.0));
        }
        let weak = self.to_ref().downgrade();
        input.text_changed(move |sender, _| {
            let (Some(this), Some(input)) = (weak.upgrade(), sender.downcast_ref::<TextBox>()) else { return };
            let Some(session) = this.session().filter(|_| !this.is_updating.get()) else { return };
            let text = input.text().unwrap_or_default().replace("\r\n", "\n").replace('\u{2028}', "\u{B}");
            this.is_updating.set(true);
            session.edit(|editor| editor.set_outline_text(slide, shape, &text));
            this.is_updating.set(false);
        });
        let weak = self.to_ref().downgrade();
        input.add_handler_with(
            InputElement::key_down_event(),
            move |sender, e: &KeyEventArgs| {
                let (Some(this), Some(input)) = (weak.upgrade(), sender.downcast_ref::<TextBox>()) else { return };
                let (has_control, has_shift) = (
                    e.key_modifiers.contains(ferroui_base::input::KeyModifiers::CONTROL),
                    e.key_modifiers.contains(ferroui_base::input::KeyModifiers::SHIFT),
                );
                match e.key {
                    Key::Tab if !is_title && !has_control => indent(input, !has_shift),
                    Key::Enter if is_title || has_control => this.go_on(slide, is_title && has_control),
                    _ => return,
                }
                e.set_handled(true);
            },
            RoutingStrategies::TUNNEL,
            false,
        );
        Entry { shape, is_title, input }
    }

    /// Goes to the text below a title, or makes the next slide.
    fn go_on(&self, slide: usize, to_text: bool) {
        let body = self
            .rows
            .borrow()
            .get(slide)
            .and_then(|row| row.entries.iter().find(|entry| !entry.is_title).map(|entry| entry.input.clone()));
        if let Some(body) = body.filter(|_| to_text) {
            body.focus();
            return;
        }
        let Some(session) = self.session() else { return };
        if session.edit(|editor| editor.new_slide(None)) {
            self.update();
            if let Some(title) = self.inputs(slide + 1).first() {
                title.focus();
            }
        }
    }
}
