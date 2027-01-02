//! Content controls that are bound to data. What is typed into one of them goes into the data, and
//! every other control of the same place shows it.

use super::control::PlacedControl;
use super::{Action, Editor};
use crate::binding::{DataBinding, DocumentProperty};
use crate::content::*;
use crate::{DataPart, DateTime, Document, Path, Position, StoryId, Str};
use ferroui_openxml::flat::to_base64;
use ferroui_openxml::{rel, Element, Ns};
use std::ops::Range;
use std::sync::Arc;

fn is_ticked(value: &str) -> bool {
    matches!(value.trim(), "true" | "1")
}

impl Document {
    /// The text that an empty control shows. The document can have one for every control.
    pub fn placeholder(&self, control: &Control) -> String {
        let own = control.placeholder.as_deref();
        if let Some(text) = own.and_then(|name| self.building_text(name)) {
            return text;
        }
        match control.property() {
            Some(property) => format!("[{}]", property.title()),
            None => control.placeholder_text().to_owned(),
        }
    }

    /// Whether two bindings lead to the same place of the data.
    pub fn is_same_data(&self, one: &DataBinding, other: &DataBinding) -> bool {
        let place = self.data_place(one);
        place.is_some() && place == self.data_place(other)
    }

    /// The text of a building block that is in the document.
    fn building_text(&self, name: &str) -> Option<String> {
        let main = self.package.main_document()?;
        let uri = self.package.related(&main, rel::GLOSSARY_DOCUMENT)?;
        let glossary = self.package.part(&uri)?.element().ok()?;
        let has_name = |part: &&Element| {
            let own = part.path(Ns::W, &["docPartPr", "name"]);
            own.and_then(|own| own.attr("val")) == Some(name)
        };
        let parts = glossary.child(Ns::W, "docParts")?;
        let part = parts.elements().find(has_name)?;
        let mut text = String::new();
        part.child(Ns::W, "docPartBody")?.visit(&mut |element| {
            if element.is(Ns::W, "t") {
                text.push_str(&element.text());
            }
        });
        (!text.is_empty()).then_some(text)
    }

    /// Lets the controls that are bound to data show it. Another program can have changed the data
    /// in the file and not the text.
    pub(crate) fn show_data(&mut self) {
        let mut editor = Editor::new(std::mem::take(self));
        editor.change(Action::Control, Editor::show_data);
        *self = editor.into_document();
    }

    /// The bound controls that are around or in some blocks of a story.
    fn bound_controls(
        &self,
        story: StoryId,
        blocks: Range<usize>,
    ) -> Vec<(PlacedControl, DataBinding)> {
        let count = self.story(story).map_or(0, |story| story.blocks.len());
        let blocks = blocks.start..blocks.end.min(count);
        if blocks.is_empty() {
            return Vec::new();
        }
        let content = self.story(story);
        let Some(last) = content.and_then(|content| content.last_in(&Path::top(blocks.end - 1)))
        else {
            return Vec::new();
        };
        let controls = self.controls_between(story, &Path::top(blocks.start), &last);
        let bound = |placed: PlacedControl| {
            let binding = placed.control.binding()?;
            Some((placed, binding))
        };
        controls.into_iter().filter_map(bound).collect()
    }

    /// What a control shows, without what is deleted but not accepted yet.
    fn text_in(&self, placed: &PlacedControl) -> String {
        let range = &placed.range;
        let Some(story) = self.story(range.start.story) else {
            return String::new();
        };
        let mut text = String::new();
        for (path, paragraph) in story.paragraphs(&range.start.path, &range.end.path) {
            let Some((from, to, mark)) = range.in_paragraph(&path, paragraph.len()) else {
                continue;
            };
            let mut shown = Paragraph::default();
            for (start, run) in paragraph.slice(from..to).spans() {
                let is_gone = Wrap::chain(run.wrap.as_ref()).any(|wrap| {
                    matches!(&wrap.kind, WrapKind::Revision(revision) if revision.kind.removes())
                });
                if !is_gone {
                    let units = &paragraph.text[from + start..from + start + run.length as usize];
                    shown.text.extend_from_slice(units);
                    shown.runs.push(run.clone());
                }
            }
            text.push_str(&shown.plain_text());
            if mark {
                text.push('\n');
            }
        }
        text
    }

    /// What the data should be for what a control shows. Nothing when it says the same already, or
    /// when what is shown cannot be in the data.
    fn data_of(&self, placed: &PlacedControl, binding: &DataBinding, old: &str) -> Option<String> {
        let control = &placed.control;
        let new = match &control.kind {
            ControlKind::CheckBox(check) => {
                if is_ticked(old) == check.checked && !old.is_empty() {
                    return None;
                }
                let (yes, no) = match old.trim() {
                    "0" | "1" => ("1", "0"),
                    _ => ("true", "false"),
                };
                (if check.checked { yes } else { no }).to_owned()
            }
            _ if control.shows_placeholder => String::new(),
            ControlKind::Date(date) if date.store_as.as_deref() != Some("text") => {
                let value = date.value.as_deref().and_then(DateTime::parse);
                let Some(value) = value else {
                    return Some(self.text_in(placed)).filter(|text| text != old);
                };
                if DateTime::parse(old).is_some_and(|old| same_day(&old, &value)) {
                    return None;
                }
                let day = format!("{:04}-{:02}-{:02}", value.year, value.month, value.day);
                match date.store_as.as_deref() {
                    Some("date") => day,
                    _ => format!("{day}T00:00:00"),
                }
            }
            ControlKind::ComboBox(list) | ControlKind::DropDown(list) => {
                let text = self.text_in(placed);
                let item = list.items.iter().find(|(shown, _)| **shown == *text);
                item.map_or(text, |(_, value)| value.to_string())
            }
            ControlKind::Picture => {
                let story = self.story(placed.range.start.story)?;
                let paragraph = story.paragraph(&placed.range.start.path)?;
                let picture = paragraph.runs.iter().find_map(|run| {
                    let object = run.content.object()?;
                    let Object::Drawing(drawing) = &**object else {
                        return None;
                    };
                    drawing.picture_resource()
                })?;
                let target = &self.resources.get(picture)?.target;
                let data = to_base64(&self.package.part(target)?.data().ok()?);
                let signs = |text: &str| -> String { text.split_ascii_whitespace().collect() };
                if signs(&data) == signs(old) {
                    return None;
                }
                data
            }
            ControlKind::Any | ControlKind::RichText if binding.is_rich => {
                return self.flat_text(placed).filter(|new| new != old);
            }
            ControlKind::Any
            | ControlKind::RichText
            | ControlKind::Text { .. }
            | ControlKind::Date(_) => self.text_in(placed),
            ControlKind::Equation
            | ControlKind::Group
            | ControlKind::Citation
            | ControlKind::Bibliography
            | ControlKind::Gallery { .. }
            | ControlKind::RepeatingSection(_)
            | ControlKind::RepeatingItem => return None,
        };
        (new != old).then_some(new)
    }

    /// The content of a control as a document in one text.
    fn flat_text(&self, placed: &PlacedControl) -> Option<String> {
        let fragment = Editor::new(self.clone()).copy_range(&placed.range);
        let document = fragment.to_document();
        let data = crate::files::FileFormat::FlatXml.write(&document).ok()?;
        String::from_utf8(data).ok()
    }
}

fn same_day(one: &DateTime, other: &DateTime) -> bool {
    (one.year, one.month, one.day) == (other.year, other.month, other.day)
}

impl DataPart {
    /// The binding for an element of the part, by the places of the elements on the way to it
    /// among their siblings, or for an attribute of it.
    pub fn binding(&self, way: &[usize], attribute: Option<(Ns, &str)>) -> Option<DataBinding> {
        let mut spaces: Vec<Ns> = Vec::new();
        let mut name_of = |ns: Ns, local: &str| {
            if ns == Ns::NONE {
                return local.to_owned();
            }
            let known = spaces.iter().position(|known| *known == ns);
            let index = known.unwrap_or_else(|| {
                spaces.push(ns);
                spaces.len() - 1
            });
            format!("ns{index}:{local}")
        };
        let mut element = &*self.element;
        let mut path = format!("/{}[1]", name_of(element.ns, &element.local));
        for at in way {
            let next = element.elements().nth(*at)?;
            let is_same = |other: &&Element| other.is(next.ns, &next.local);
            let index = element.elements().take(*at).filter(is_same).count() + 1;
            path.push_str(&format!("/{}[{index}]", name_of(next.ns, &next.local)));
            element = next;
        }
        if let Some((ns, name)) = attribute {
            path.push_str(&format!("/@{}", name_of(ns, name)));
        }
        let spaces = spaces.iter().enumerate();
        let prefixes: String = spaces
            .map(|(index, ns)| format!("xmlns:ns{index}='{}' ", ns.uri()))
            .collect();
        Some(DataBinding {
            store: self.id.clone(),
            path: path.into(),
            prefixes: prefixes.into(),
            is_rich: false,
        })
    }
}

impl Editor {
    /// Keeps what bound controls show and their data the same. Runs at the end of every change, as
    /// a part of it.
    pub(super) fn keep_data(&mut self) {
        let Some(record) = &self.open else { return };
        if !record.head.has_data_of(&self.document) {
            self.show_data();
            return;
        }
        let changed = record.changed_blocks(&self.document);
        let mut is_new = false;
        // The items first, because the others are counted by them.
        for (story, blocks) in &changed {
            for (placed, _) in self.document.bound_controls(*story, blocks.clone()) {
                is_new |= self.store_items(&placed);
            }
        }
        for (story, blocks) in changed {
            for (placed, binding) in self.document.bound_controls(story, blocks) {
                let mut place = self.document.data_place(&binding);
                if let (None, Some(property)) = (&place, placed.control.property()) {
                    if !placed.control.shows_placeholder {
                        self.document.need_cover(property);
                        place = self.document.data_place(&binding);
                    }
                }
                let Some(place) = place else { continue };
                let old = self.document.data_at(&place).unwrap_or_default();
                if let Some(new) = self.document.data_of(&placed, &binding, &old) {
                    self.document.set_data_at(&place, &new);
                    is_new = true;
                }
            }
        }
        if is_new {
            self.show_data();
        }
    }

    /// Lets every bound control show what is in its data.
    fn show_data(&mut self) {
        let stories: Vec<StoryId> = self.document.stories().map(|(id, _)| id).collect();
        for story in stories {
            let all = self.document.bound_controls(story, 0..usize::MAX);
            let mut is_arranged = false;
            for (placed, _) in all.iter().rev() {
                if let Some(placed) = self.placed_again(placed) {
                    is_arranged |= self.show_items(&placed);
                }
            }
            let all = match is_arranged {
                true => self.document.bound_controls(story, 0..usize::MAX),
                false => all,
            };
            // From the end, so that the places of the others stay.
            for (placed, binding) in all.into_iter().rev() {
                let place = self.document.data_place(&binding);
                let Some(value) = place.and_then(|place| self.document.data_at(&place)) else {
                    continue;
                };
                // What is in it can have changed.
                let Some(placed) = self.placed_again(&placed) else {
                    continue;
                };
                self.show_value(&placed, &binding, &value);
            }
        }
    }

    fn placed_again(&self, placed: &PlacedControl) -> Option<PlacedControl> {
        let start = &placed.range.start;
        let inside = match placed.is_block {
            true => start.clone(),
            false => start.with_offset(start.offset as usize + 1),
        };
        let around = self.document.controls_at(&inside);
        around.into_iter().find(|other| other.is_same(placed))
    }

    /// Lets a control show a value of the data.
    fn show_value(&mut self, placed: &PlacedControl, binding: &DataBinding, value: &str) -> bool {
        let control = &placed.control;
        let value = value.replace("\r\n", "\n");
        let is_empty = value.trim().is_empty();
        if is_empty && control.shows_placeholder || binding.is_rich {
            return false;
        }
        let text = self.document.text_in(placed);
        let mut change: Box<dyn FnOnce(&mut Control)> = Box::new(|_| {});
        let shown = match &control.kind {
            ControlKind::CheckBox(check) => {
                if is_ticked(&value) == check.checked {
                    return false;
                }
                let mut check = check.clone();
                check.checked = !check.checked;
                self.in_place(placed, |editor| editor.put_check(placed, check));
                return true;
            }
            ControlKind::Date(date) if date.store_as.as_deref() != Some("text") => {
                match DateTime::parse(&value) {
                    Some(new) => {
                        let old = date.value.as_deref().and_then(DateTime::parse);
                        let is_same = old.is_some_and(|old| same_day(&old, &new));
                        if is_same && !control.shows_placeholder {
                            return false;
                        }
                        let format = date.format.as_deref().unwrap_or("M/d/yyyy");
                        let day = format!("{:04}-{:02}-{:02}", new.year, new.month, new.day);
                        change = Box::new(move |control| {
                            if let ControlKind::Date(date) = &mut control.kind {
                                date.value = Some(format!("{day}T00:00:00Z").into());
                            }
                        });
                        new.format(format, date.language.as_deref(), &*self.names)
                    }
                    None => value,
                }
            }
            ControlKind::ComboBox(list) | ControlKind::DropDown(list) => {
                let item = list.items.iter().find(|(_, own)| **own == *value);
                let shown = item.map_or_else(|| value.clone(), |(shown, _)| shown.to_string());
                change = Box::new(move |control| {
                    if let ControlKind::ComboBox(list) | ControlKind::DropDown(list) =
                        &mut control.kind
                    {
                        list.last_value = Some(value.into());
                    }
                });
                shown
            }
            ControlKind::Any
            | ControlKind::RichText
            | ControlKind::Text { .. }
            | ControlKind::Date(_) => value,
            _ => return false,
        };
        let shown = if is_empty { String::new() } else { shown };
        if text == shown && !control.shows_placeholder {
            return false;
        }
        // Lines stay in the paragraph.
        let shown = shown.replace('\n', "\u{B}");
        self.in_place(placed, |editor| editor.fill_control(placed, &shown, change));
        true
    }

    /// Changes the content of a control without a revision, and leaves what is selected.
    pub(super) fn in_place(&mut self, placed: &PlacedControl, change: impl FnOnce(&mut Self)) {
        let before = self.selection.clone();
        self.untracked += 1;
        change(self);
        self.untracked -= 1;
        let end = self.selection.focus.clone();
        self.selection = before.carried(&placed.range.start, &placed.range.end, &end);
    }

    /// Puts a control with a property of the document in the place of the selection.
    pub fn insert_property(&mut self, property: DocumentProperty) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        self.change(Action::Control, |editor| {
            editor.document.need_cover(property);
            editor.delete_selected();
            editor.insert_bound(property.kind(), property.title(), &property.binding())
        })
    }

    /// Puts a control that shows some data of the document at the caret, or around what is
    /// selected.
    pub fn insert_bound(&mut self, kind: ControlKind, title: &str, binding: &DataBinding) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        self.change(Action::Control, |editor| {
            let known = editor.document.controls(editor.selection.focus.story);
            if !editor.insert_control_with(kind, Some(title.into()), Some(binding)) {
                return false;
            }
            let all = editor.document.controls(editor.selection.focus.story);
            let is_new = |placed: &&PlacedControl| {
                !known.iter().any(|old| old.control.id == placed.control.id)
            };
            let Some(placed) = all.iter().find(is_new) else {
                return false;
            };
            editor.show_bound(&placed.range.start, binding);
            true
        })
    }

    /// Shows the data in a control that is new or has got a binding, and puts the caret behind
    /// what it shows.
    fn show_bound(&mut self, at: &Position, binding: &DataBinding) {
        let Some(value) = self.document.bound_value(binding) else {
            return;
        };
        let inside = at.with_offset(at.offset as usize + 1);
        let around = self.document.controls_at(&inside);
        let is_own = |placed: &PlacedControl| placed.control.binding().as_ref() == Some(binding);
        let Some(placed) = around.into_iter().find(is_own) else {
            return;
        };
        if matches!(placed.control.kind, ControlKind::RepeatingSection(_)) {
            if self.show_items(&placed) {
                self.show_data();
            }
            return;
        }
        if self.show_value(&placed, binding, &value) {
            if let Some(placed) = self.document.controls_at(&inside).into_iter().find(is_own) {
                self.selection = super::Selection::at(placed.range.end);
            }
        }
    }

    /// Binds a control to data, which it shows then, or takes the binding away.
    pub fn bind_control(&mut self, placed: &PlacedControl, binding: Option<&DataBinding>) -> bool {
        if self.read_only {
            return false;
        }
        let mut control = placed.control.clone();
        control.set_binding(binding);
        self.change(Action::Control, |editor| {
            editor.rewrap(placed, Some(control));
            if let Some(binding) = binding {
                editor.show_bound(&placed.range.start, binding);
            }
        });
        true
    }

    /// Adds data to the document, for controls that are bound to it. Returns its identifier.
    pub fn add_data(&mut self, element: Element) -> Option<Str> {
        if self.read_only {
            return None;
        }
        let count = self.document.data.len();
        let id = crate::data_parts::id_of(&format!("{}{count}", element.to_xml()));
        let part = DataPart {
            uri: Str::default(),
            id: Some(id.clone()),
            element: Arc::new(element),
        };
        self.change(Action::Control, |editor| {
            Arc::make_mut(&mut editor.document.data).push(part);
        });
        Some(id)
    }
}
