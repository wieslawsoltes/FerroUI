//! The pane with the data of the document: its properties and the custom XML parts. Content
//! controls that are made here show a place of it.

use super::rows::Rows;
use super::{flat_button, Pane};
use crate::dialogs::form::{above, boxed, row, View};
use crate::session::{SessionChange, WordSession};
use ferroui_base::media::TextTrimming;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{ComboBox, Dock, DockPanel, ItemsSource, TextBlock, ToolTip};
use ferroui_openxml::{Element, Ns};
use ferroui_word_model::edit::{Editor, PlacedControl};
use ferroui_word_model::{
    ControlCheck, ControlDate, ControlKind, ControlList, DataBinding, DataPart, DocumentProperty,
};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// A place of the data as its row shows it.
#[derive(Clone, PartialEq)]
struct Place {
    depth: usize,
    name: String,
    value: String,
    property: Option<DocumentProperty>,
    binding: DataBinding,
}

struct Mapping {
    pane: Weak<Pane>,
    parts: Ref<ComboBox>,
    rows: Rows,
    /// The roots of the parts that the list has, to see whether others are there.
    known: RefCell<Vec<Arc<Element>>>,
    names: RefCell<Vec<String>>,
    places: RefCell<Rc<[Place]>>,
    chosen: Cell<Option<usize>>,
    is_filling: Cell<bool>,
}

/// What a control shows in place of a whole property or element, in the order of the list.
fn kinds() -> [(ControlKind, &'static str); 8] {
    [
        (ControlKind::Text { multi_line: false }, "Plain text"),
        (ControlKind::Text { multi_line: true }, "Text with lines"),
        (ControlKind::CheckBox(ControlCheck::default()), "Check box"),
        (ControlKind::ComboBox(ControlList::default()), "Combo box"),
        (
            ControlKind::DropDown(ControlList::default()),
            "Drop-down list",
        ),
        (ControlKind::Date(ControlDate::default()), "Date picker"),
        (ControlKind::Picture, "Picture"),
        (ControlKind::RepeatingSection(None), "Repeating section"),
    ]
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let form = &pane.form;
    let session = form.session.clone();
    let parts = ComboBox::new();
    parts.set_horizontal_alignment(ferroui_base::layout::HorizontalAlignment::Stretch);
    AutomationProperties::set_name(&parts, Some("Data of the document"));
    let top = above("Data of the document", parts.clone().upcast());
    top.set_margin(Thickness::new(10.0, 2.0, 10.0, 6.0));
    pane.add(Dock::Top, top);

    let rows = Rows::new();
    AutomationProperties::set_name(&rows.view, Some("Elements"));
    let this = Rc::new(Mapping {
        pane: Rc::downgrade(pane),
        parts: parts.clone(),
        rows: rows.clone(),
        known: RefCell::default(),
        names: RefCell::default(),
        places: RefCell::new(Rc::new([])),
        chosen: Cell::default(),
        is_filling: Cell::default(),
    });

    let all = kinds();
    let kind = form.choice(
        &all.each_ref().map(|(kind, name)| (kind.clone(), *name)),
        Some(&all[0].0),
    );
    AutomationProperties::set_name(&kind.view(), Some("Kind of content control"));
    let insert: Rc<dyn Fn()> = {
        let (weak, kind) = (Rc::downgrade(&this), kind.clone());
        Rc::new(move || {
            if let (Some(this), Some(kind)) = (weak.upgrade(), kind.get()) {
                this.insert(kind);
            }
        })
    };
    let button = |name: &str, tip: &str, run: Rc<dyn Fn()>| {
        let button = flat_button(name, tip);
        button.click(move |_, _| run());
        button.upcast()
    };
    let weak = Rc::downgrade(&this);
    let bind = Rc::new(move || {
        if let Some(this) = weak.upgrade() {
            this.bind();
        }
    });
    let weak = Rc::downgrade(pane);
    let add = Rc::new(move || {
        if let Some(editor) = weak.upgrade().and_then(|pane| pane.editor()) {
            editor.add_data_from_file();
        }
    });
    let under = ferroui_controls::StackPanel::new();
    under.set_margin(Thickness::new(10.0, 6.0, 10.0, 8.0));
    under.set_spacing(4.0);
    under
        .children()
        .add(above("Kind of content control", kind.view()));
    under.children().add(row([
        button(
            "Insert",
            "Insert a Content Control for the Element",
            insert.clone(),
        ),
        button(
            "Map Selected",
            "Let the Selected Content Control Show the Element",
            bind,
        ),
        button(
            "Add Part\u{2026}",
            "Add the Data of an XML File to the Document",
            add,
        ),
    ]));
    pane.add(Dock::Bottom, under.upcast());
    pane.set_focus(rows.view.clone().upcast());
    pane.fill(rows.view.clone().upcast());

    let weak = Rc::downgrade(&this);
    parts.selection_changed(move |_, _| {
        if let Some(this) = weak.upgrade() {
            if !this.is_filling.get() {
                this.fill_rows();
            }
        }
    });
    let weak = Rc::downgrade(&this);
    rows.on_pick(move |index| {
        if let Some(this) = weak.upgrade() {
            this.chosen.set(Some(index));
        }
    });
    rows.on_enter(move |_| insert());
    pane.on_update(move |change: SessionChange| {
        if change.document {
            this.fill_parts(&session);
        }
        this.mark_here(&session);
    });
}

/// How the list names a part: by its root, and its namespace when there is one.
fn name_of(element: &Element) -> String {
    let space = element.ns.uri();
    match space.is_empty() {
        true => element.local.to_string(),
        false => format!("{} ({space})", element.local),
    }
}

/// The places of a part, each with those in it.
fn places_of(part: &DataPart) -> Vec<Place> {
    let mut places = Vec::new();
    add_places(part, &part.element, &mut Vec::new(), &mut places);
    places
}

fn add_places(part: &DataPart, element: &Element, way: &mut Vec<usize>, places: &mut Vec<Place>) {
    let has_others = element.elements().next().is_some();
    let depth = way.len();
    let mut add = |depth: usize, name: String, value: String, attribute: Option<(Ns, &str)>| {
        if let Some(binding) = part.binding(way, attribute) {
            places.push(Place {
                depth,
                name,
                value,
                property: None,
                binding,
            });
        }
    };
    let value = match has_others {
        true => String::new(),
        false => element.text(),
    };
    add(depth, element.local.to_string(), value, None);
    for attribute in &element.attributes {
        add(
            depth + 1,
            format!("@{}", attribute.local),
            attribute.value.to_string(),
            Some((attribute.ns, &attribute.local)),
        );
    }
    for (index, child) in element.elements().enumerate() {
        way.push(index);
        add_places(part, child, way, places);
        way.pop();
    }
}

/// The parts that the pane shows: the one for cover pages is among the properties.
fn shown_parts(editor: &Editor) -> Vec<DataPart> {
    let parts = editor.document().data_parts().iter();
    let others = parts.filter(|part| !part.element.is(Ns::CPPR, "CoverPageProperties"));
    others.cloned().collect()
}

impl Mapping {
    fn session(&self) -> Option<Rc<WordSession>> {
        Some(self.pane.upgrade()?.form.session.clone())
    }

    fn fill_parts(self: &Rc<Self>, session: &Rc<WordSession>) {
        let parts = session.read(shown_parts);
        let roots: Vec<Arc<Element>> = parts.iter().map(|part| part.element.clone()).collect();
        let mut names = vec!["Document properties".to_owned()];
        names.extend(roots.iter().map(|root| name_of(root)));
        if *self.names.borrow() != names {
            let is_new = names.len() > self.names.borrow().len() && !self.names.borrow().is_empty();
            let old = self.parts.selected_index().max(0);
            let now = match is_new {
                // The one that was added.
                true => names.len() as i32 - 1,
                false => old.min(names.len() as i32 - 1),
            };
            self.is_filling.set(true);
            let texts: Vec<&str> = names.iter().map(String::as_str).collect();
            self.parts
                .set_items_source(Some(ItemsSource::from_strs(texts)));
            self.parts.set_selected_index(now);
            self.is_filling.set(false);
            *self.names.borrow_mut() = names;
        }
        *self.known.borrow_mut() = roots;
        self.fill_rows();
    }

    fn fill_rows(self: &Rc<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        let at = self.parts.selected_index().max(0) as usize;
        let places: Rc<[Place]> = session
            .read(|editor| match at.checked_sub(1) {
                None => {
                    let document = editor.document();
                    let place = |property: DocumentProperty| {
                        let binding = property.binding();
                        Place {
                            depth: 0,
                            name: property.title().to_owned(),
                            value: document.bound_value(&binding).unwrap_or_default(),
                            property: Some(property),
                            binding,
                        }
                    };
                    DocumentProperty::ALL.into_iter().map(place).collect()
                }
                Some(at) => shown_parts(editor)
                    .get(at)
                    .map(places_of)
                    .unwrap_or_default(),
            })
            .into();
        if *self.places.borrow() == places {
            return;
        }
        let is_like = {
            let old = self.places.borrow();
            old.len() == places.len() && old.iter().zip(&*places).all(|(a, b)| a.name == b.name)
        };
        let chosen = self.chosen.get().filter(|_| is_like);
        self.chosen.set(chosen);
        *self.places.borrow_mut() = Rc::clone(&places);
        self.rows.fill(places.len(), chosen, move |index| {
            Some(line(places.get(index)?))
        });
    }

    /// Chooses the row of what the control at the caret shows.
    fn mark_here(&self, session: &Rc<WordSession>) {
        let binding = session.read(|editor| editor.control()?.control.binding());
        let Some(binding) = binding else { return };
        let here = session.read(|editor| {
            let document = editor.document();
            let places = self.places.borrow();
            places
                .iter()
                .position(|place| document.is_same_data(&place.binding, &binding))
        });
        if here.is_some() {
            self.chosen.set(here);
            self.rows.choose(here, true);
        }
    }

    fn place(&self) -> Option<Place> {
        self.places.borrow().get(self.chosen.get()?).cloned()
    }

    fn insert(&self, kind: ControlKind) {
        let (Some(session), Some(place)) = (self.session(), self.place()) else {
            return;
        };
        session.edit(|editor| match (&kind, place.property) {
            (ControlKind::Text { .. }, Some(property)) => editor.insert_property(property),
            (ControlKind::RepeatingSection(_), None) => {
                let mut binding = place.binding.clone();
                // All elements of the name, and not only this one.
                if let Some((path, _)) = place.binding.path.rsplit_once('[') {
                    binding.path = path.into();
                }
                editor.insert_bound(kind.clone(), &place.name, &binding)
            }
            _ => editor.insert_bound(kind.clone(), &place.name, &place.binding),
        });
        self.leave();
    }

    fn bind(&self) {
        let (Some(session), Some(place)) = (self.session(), self.place()) else {
            return;
        };
        let placed: Option<PlacedControl> = session.read(Editor::control);
        if let Some(placed) = placed {
            session.edit(|editor| editor.bind_control(&placed, Some(&place.binding)));
            self.leave();
        } else if let Some(editor) = self.pane.upgrade().and_then(|pane| pane.editor()) {
            editor.tell(
                "XML Mapping",
                "Select a content control first. It shows the element then.",
            );
        }
    }

    fn leave(&self) {
        if let Some(editor) = self.pane.upgrade().and_then(|pane| pane.editor()) {
            editor.canvas().focus();
        }
    }
}

fn line(place: &Place) -> View {
    let line = DockPanel::new();
    line.set_margin(Thickness::new(place.depth as f64 * 14.0, 0.0, 0.0, 0.0));
    let name = TextBlock::new();
    name.set_text(Some(&place.name));
    line.children().add(name);
    if !place.value.is_empty() {
        let value = TextBlock::new();
        let text = place.value.split_whitespace().collect::<Vec<_>>().join(" ");
        value.set_text(Some(&text));
        value.set_opacity(0.65);
        value.set_margin(Thickness::new(10.0, 0.0, 0.0, 0.0));
        value.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        line.children().add(value);
        ToolTip::set_tip(&line, Some(boxed(&text)));
    }
    line.upcast()
}
