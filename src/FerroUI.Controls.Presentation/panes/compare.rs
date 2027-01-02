//! The pane with what another version of the presentation has changed.

use super::form::{button, label};
use super::quiet::WhenQuiet;
use super::rows::Rows;
use super::{frame, Pane};
use crate::editor::{PresentationEditor, SlideSource};
use crate::flyouts::slide_tile;
use crate::session::PresentationSession;
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_base::reactive::Subscription;
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Button, Control, StackPanel, TextBlock, WrapPanel};
use ferroui_controls_office::TileView;
use ferroui_presentation::model::{Difference, SheetRef};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The largest size of the picture of a slide of the other version.
const SLIDE: (f64, f64) = (240.0, 200.0);

/// A difference, with the heading of its slide when it is the first one there.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    heading: Option<String>,
    difference: Difference,
}

pub(super) struct ComparePane {
    control: Ref<Control>,
    editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>>,
    session: RefCell<Option<Rc<PresentationSession>>>,
    changes: RefCell<Vec<Subscription>>,
    weak: Weak<Self>,
    note: Ref<TextBlock>,
    rows: Rc<Rows<Row>>,
    details: Ref<StackPanel>,
    about: Ref<TextBlock>,
    picture: Ref<TileView>,
    buttons: [Ref<Button>; 3],
    chosen: RefCell<Option<Difference>>,
    /// What is to stay as it is here.
    ignored: RefCell<Vec<Difference>>,
    compared: RefCell<Option<Rc<SlideSource>>>,
    quiet: Rc<WhenQuiet>,
}

fn show_row(row: &Row) -> Ref<Control> {
    let lines = StackPanel::new();
    if let Some(heading) = &row.heading {
        let heading = label(heading);
        heading.set_font_weight(FontWeight::SemiBold);
        heading.set_margin(Thickness::new(0.0, 0.0, 0.0, 6.0));
        heading.set_text_wrapping(TextWrapping::Wrap);
        lines.children().add(heading);
    }
    let difference = &row.difference;
    let text = match difference.shape {
        Some(_) => format!("{}: {}", difference.name, difference.label()),
        None => difference.label(),
    };
    let line = label(&text);
    line.set_text_wrapping(TextWrapping::Wrap);
    lines.children().add(line);
    let name = row.heading.as_ref().map_or(text.clone(), |heading| format!("{heading}, {text}"));
    AutomationProperties::set_name(&lines, Some(&name));
    lines.upcast()
}

impl ComparePane {
    pub fn create() -> Rc<dyn Pane> {
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>> = Rc::default();
            let browse = {
                let editor = Rc::clone(&editor);
                button("Compare With…", move || {
                    if let Some(editor) = editor.borrow().as_ref().and_then(WeakRef::upgrade) {
                        editor.browse_for_version();
                    }
                })
            };
            browse.set_horizontal_alignment(HorizontalAlignment::Left);
            let wrapped = || {
                let text = label("");
                text.set_text_wrapping(TextWrapping::Wrap);
                text
            };
            let (note, about) = (wrapped(), wrapped());
            let pane = weak.clone();
            let rows = Rows::new(show_row, move |chosen: &[usize]| {
                let Some(pane) = pane.upgrade() else { return };
                if let Some(row) = chosen.first().and_then(|index| pane.rows.item(*index)) {
                    pane.choose(row.difference);
                }
            });
            rows.list.set_max_height(320.0);
            AutomationProperties::set_name(&rows.list, Some("Changes"));
            let run = |does: fn(&Self)| {
                let pane = weak.clone();
                move || {
                    if let Some(pane) = pane.upgrade() {
                        does(&pane);
                    }
                }
            };
            let buttons = [
                button("Accept", run(|pane| pane.accept())),
                button("Ignore", run(|pane| pane.ignore())),
                button("Accept All", run(|pane| pane.accept_all())),
            ];
            let actions = WrapPanel::new();
            actions.set_item_spacing(6.0);
            actions.set_line_spacing(6.0);
            buttons.iter().for_each(|button| actions.children().add(button.clone()));
            let picture = TileView::of(Rc::new(|_, _| {}), SLIDE.0, SLIDE.1);
            picture.set_horizontal_alignment(HorizontalAlignment::Left);
            let stack = |parts: Vec<Ref<Control>>| {
                let stack = StackPanel::new();
                stack.set_orientation(Orientation::Vertical);
                stack.set_spacing(8.0);
                parts.into_iter().for_each(|part| stack.children().add(part));
                stack
            };
            let details = stack(vec![about.clone().upcast(), picture.clone().upcast()]);
            let parts =
                vec![note.clone().upcast(), actions.upcast(), rows.list.clone().upcast(), details.clone().upcast()];
            let content = stack(parts);
            Self {
                control: frame("Compare", &editor, Some(browse.upcast()), content.upcast()).upcast(),
                editor,
                session: RefCell::default(),
                changes: RefCell::default(),
                weak: weak.clone(),
                note,
                rows,
                details,
                about,
                picture,
                buttons,
                chosen: RefCell::default(),
                ignored: RefCell::default(),
                compared: RefCell::default(),
                quiet: WhenQuiet::new(run(|pane| pane.look())),
            }
        })
    }

    fn editor(&self) -> Option<Ref<PresentationEditor>> {
        self.editor.borrow().as_ref().and_then(WeakRef::upgrade)
    }

    /// The session and the other version.
    fn both(&self) -> Option<(Rc<PresentationSession>, Rc<SlideSource>)> {
        Some((self.session.borrow().clone()?, self.compared.borrow().clone()?))
    }

    /// Compares the two again. What was chosen stays so while it is there.
    fn look(&self) {
        let other = self.editor().and_then(|editor| editor.compared_version());
        let is_same = match (&*self.compared.borrow(), &other) {
            (Some(one), Some(two)) => Rc::ptr_eq(one, two),
            (None, None) => true,
            _ => false,
        };
        if !is_same {
            self.ignored.borrow_mut().clear();
            self.compared.replace(other);
        }
        let Some((session, other)) = self.both() else {
            self.note.set_text(Some("Choose another version of this presentation to see what is different there."));
            self.rows.set(Vec::new(), &[]);
            self.rows.list.set_is_visible(false);
            self.show(None);
            return;
        };
        let mut differences = session.read(|editor| editor.differences(&other.document));
        let ignored = self.ignored.borrow();
        differences.retain(|difference| !ignored.contains(difference));
        drop(ignored);
        self.note.set_text(Some(&match differences.len() {
            0 => format!("{} has nothing else that is different.", other.name),
            1 => format!("There is one change in {}.", other.name),
            count => format!("There are {count} changes in {}.", other.name),
        }));
        let chosen = self.chosen.borrow().clone();
        let index = chosen.and_then(|chosen| differences.iter().position(|difference| *difference == chosen));
        let mut slide = None;
        let heading = |difference: &Difference| {
            let Some(id) = difference.slide else { return "Presentation".to_owned() };
            let (number, document) = session.read(|editor| match editor.document().index_of(id) {
                Some(index) => (index, editor.document().clone()),
                None => (other.document.index_of(id).unwrap_or(0), other.document.clone()),
            });
            match document.slide(number).title().unwrap_or_default().replace(['\n', '\u{B}'], " ").trim() {
                "" => format!("Slide {}", number + 1),
                title => format!("Slide {}: {title}", number + 1),
            }
        };
        let rows = differences.into_iter().map(|difference| {
            let is_first = slide.replace(difference.slide) != Some(difference.slide);
            Row { heading: is_first.then(|| heading(&difference)), difference }
        });
        let rows: Vec<Row> = rows.collect();
        self.rows.list.set_is_visible(!rows.is_empty());
        self.show(index.map(|index| rows[index].difference.clone()));
        self.buttons[2].set_is_enabled(!rows.is_empty() && self.can_change());
        self.rows.set(rows, index.as_slice());
    }

    fn can_change(&self) -> bool {
        self.editor().is_some_and(|editor| !editor.is_locked())
    }

    /// Shows the slide of a difference as it is in the other version.
    fn show(&self, difference: Option<Difference>) {
        let is_open = self.can_change();
        self.buttons[0].set_is_enabled(difference.is_some() && is_open);
        self.buttons[1].set_is_enabled(difference.is_some());
        if difference.is_none() {
            self.buttons[2].set_is_enabled(false);
        }
        let other = self.both().and_then(|(session, other)| {
            let slide = other.document.index_of(difference.as_ref()?.slide?)?;
            Some((session.renderer(), other, slide))
        });
        self.details.set_is_visible(other.is_some());
        if *self.chosen.borrow() == difference {
            return;
        }
        if let Some((renderer, other, slide)) = other {
            self.about.set_text(Some(&format!("Slide {} in {}", slide + 1, other.name)));
            let size = other.document.slide_size();
            let (width, height) = (size.0.max(1) as f64, size.1.max(1) as f64);
            let scale = (SLIDE.0 / width).min(SLIDE.1 / height);
            self.picture.set_width(width * scale);
            self.picture.set_height(height * scale);
            let make = move || Some((other.document.clone(), SheetRef::Slide(slide)));
            self.picture.set_draw(Some(slide_tile(&renderer, "", make).draw));
        }
        *self.chosen.borrow_mut() = difference;
    }

    /// Goes to a difference that the user chose.
    fn choose(&self, difference: Difference) {
        if let Some((session, _)) = self.both() {
            session.edit(|editor| editor.show_difference(&difference));
        }
        self.show(Some(difference));
    }

    /// Takes the chosen change over, and goes to the next one.
    fn accept(&self) {
        let Some(((session, other), chosen)) = self.both().zip(self.chosen.borrow().clone()) else { return };
        if session.edit(|editor| editor.take_differences(&other.document, &[chosen])) {
            self.go_on();
        }
    }

    fn ignore(&self) {
        let Some(chosen) = self.chosen.borrow().clone() else { return };
        self.ignored.borrow_mut().push(chosen);
        self.go_on();
    }

    fn accept_all(&self) {
        let Some((session, other)) = self.both() else { return };
        let all: Vec<Difference> = (0..).map_while(|index| self.rows.item(index)).map(|row| row.difference).collect();
        session.edit(|editor| editor.take_differences(&other.document, &all));
        self.look();
    }

    fn go_on(&self) {
        let index = usize::try_from(self.rows.list.selected_index()).unwrap_or(0);
        self.look();
        let next = self.rows.item(index).or_else(|| self.rows.item(index.checked_sub(1)?));
        if let Some(row) = next {
            self.choose(row.difference);
            self.look();
        }
    }
}

impl Pane for ComparePane {
    fn control(&self) -> Ref<Control> {
        self.control.clone()
    }

    fn set_editor(&self, editor: Option<&PresentationEditor>) {
        *self.editor.borrow_mut() = editor.map(|editor| editor.to_ref().downgrade());
        let session = editor.and_then(|editor| editor.session());
        let mut changes = Vec::new();
        if let (Some(editor), Some(session)) = (editor, &session) {
            let weak = self.weak.clone();
            changes.push(session.changed(move |change| {
                let Some(pane) = weak.upgrade() else { return };
                if change.reset {
                    pane.look();
                } else if change.document {
                    pane.quiet.changed();
                }
            }));
            let weak = self.weak.clone();
            changes.push(editor.source_changed(move || {
                if let Some(pane) = weak.upgrade() {
                    pane.look();
                }
            }));
        }
        *self.changes.borrow_mut() = changes;
        *self.session.borrow_mut() = session;
        self.quiet.stop();
        self.look();
    }
}
