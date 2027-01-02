//! Fields of forms: putting them into the text, filling them in, and getting from one to the next.

use super::paragraph::units;
use super::{Action, Editor, Field, FieldUpdate, Selection};
use crate::content::{Content, Object, StoryId};
use crate::fields::{number_picture, FieldCode};
use crate::form::{FormCheck, FormData, FormKind, FormList, FormText, FormTextKind};
use crate::{dates::DateTime, formula, Document, Position, ProtectionKind, TextRange};
use std::sync::Arc;

/// What an empty text field shows: five wide spaces.
const EMPTY: &str = "\u{2002}\u{2002}\u{2002}\u{2002}\u{2002}";

/// A field of a form in the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedForm {
    pub field: Field,
    pub data: FormData,
}

fn is_blank(text: &str) -> bool {
    text.chars().all(|char| char == '\u{2002}')
}

impl Document {
    /// What the mark at the start of a field says about a form.
    fn form_of(&self, field: Field) -> Option<PlacedForm> {
        let paragraph = self
            .story(field.begin.story)?
            .paragraph(&field.begin.path)?;
        let data = match &**paragraph.object_at(field.begin.offset as usize)? {
            Object::FieldBegin(mark) => mark.form()?,
            _ => return None,
        };
        Some(PlacedForm { field, data })
    }

    /// The fields of forms in a part of the document, in their order.
    pub fn forms(&self, story: StoryId) -> Vec<PlacedForm> {
        let Some(content) = self.story(story) else {
            return Vec::new();
        };
        let fields = content.fields(story).into_iter();
        fields.filter_map(|field| self.form_of(field)).collect()
    }

    /// The field of a form that is around a place, or starts there.
    pub fn form_at(&self, position: &Position) -> Option<PlacedForm> {
        let story = self.story(position.story)?;
        let around = story.fields_at(position).into_iter();
        let mut around = around.filter_map(|field| self.form_of(field));
        around.next().or_else(|| {
            let starts = story.field_from(position)?;
            self.form_of(starts)
        })
    }
}

impl Editor {
    /// The field of a form with the caret, or the one that is selected.
    pub fn form(&self) -> Option<PlacedForm> {
        let range = self.selection.range();
        let form = self.document.form_at(&range.start)?;
        let whole = form.field.range();
        let is_here = match range.is_empty() {
            true => range.start > whole.start && range.start < whole.end,
            false => range.end <= whole.end,
        };
        is_here.then_some(form)
    }

    /// A name that no bookmark has.
    fn free_form_name(&self, stem: &str) -> String {
        let used = self.document.bookmarks();
        let is_free = |name: &String| {
            let mut used = used.iter();
            !used.any(|bookmark| bookmark.name.eq_ignore_ascii_case(name))
        };
        let mut names = (1..).map(|number: u32| format!("{stem}{number}"));
        names.find(is_free).unwrap_or_default()
    }

    /// Puts a field of a form at the caret, with a bookmark of a new name around it.
    pub fn insert_form(&mut self, kind: FormKind) -> bool {
        if !self.can_edit_selection() || self.protection() == ProtectionKind::Forms {
            return false;
        }
        let mut data = FormData::new(kind);
        data.name = self.free_form_name(data.kind.stem());
        let props = self.typing_props();
        let code = format!(" {} ", data.kind.code());
        let shown = match &data.kind {
            FormKind::Text(text) if text.default.is_empty() => EMPTY,
            FormKind::Text(text) => &text.default,
            _ => "",
        };
        self.change(Action::InsertField, |editor| {
            editor.delete_selected();
            let at = editor.selection.focus.clone();
            let wrap = editor.wrap_at(&at);
            let mut piece = super::fields::field_piece(&code, shown, &props, wrap);
            if let Content::Object(object) = &mut piece.runs[0].content {
                if let Object::FieldBegin(mark) = Arc::make_mut(object) {
                    mark.set_form(&data);
                }
            }
            let end = editor.put_piece(&at, &piece);
            let range = TextRange {
                start: at,
                end: end.clone(),
            };
            editor.mark_bookmark(&range, &data.name);
            editor.selection = Selection::at(end);
        });
        self.typing = None;
        true
    }

    fn put_form(&mut self, field: &Field, data: &FormData) {
        let (at, offset) = (&field.begin, field.begin.offset as usize);
        self.update_paragraph(at.story, &at.path, |paragraph| {
            let run = paragraph.run_at(offset).map(|(index, _)| index);
            let run = run.and_then(|index| paragraph.runs.get_mut(index));
            if let Some(Content::Object(object)) = run.map(|run| &mut run.content) {
                if let Object::FieldBegin(mark) = Arc::make_mut(object) {
                    mark.set_form(data);
                }
            }
        });
    }

    /// Changes what a field of a form is. The bookmark around it gets its new name, and a text
    /// field shows its new default.
    pub fn set_form(&mut self, placed: &PlacedForm, data: &FormData) -> bool {
        let range = placed.field.range();
        if !self.can_edit(&range) || self.protection() == ProtectionKind::Forms {
            return false;
        }
        let same_code = placed.data.kind.code() == data.kind.code();
        if !same_code || *data == placed.data {
            return false;
        }
        self.change(Action::Form, |editor| {
            editor.put_form(&placed.field, data);
            if data.name != placed.data.name {
                editor.remove_bookmark(&placed.data.name);
                if super::refs::is_bookmark_name(&data.name) {
                    editor.remove_bookmark(&data.name);
                    editor.mark_bookmark(&range, &data.name);
                }
            }
            if let (FormKind::Text(new), FormKind::Text(old)) = (&data.kind, &placed.data.kind) {
                if new.default != old.default && new.kind != FormTextKind::Calculated {
                    editor.show_form_text(&placed.field, &new.default);
                }
            }
        });
        true
    }

    /// Lets a text field show a text, or nothing.
    fn show_form_text(&mut self, field: &Field, text: &str) {
        let text = if text.is_empty() { EMPTY } else { text };
        let value = super::update::Value::Text(text.to_owned());
        self.set_value(field, &FieldCode::parse("FORMTEXT"), value);
    }

    /// Whether a field can be filled in: in a form that is protected, every one that is enabled.
    pub fn can_fill(&self, placed: &PlacedForm) -> bool {
        let is_form = self.protection() == ProtectionKind::Forms;
        !self.read_only
            && placed.data.is_enabled
            && (is_form || self.can_edit(&placed.field.range()))
    }

    /// Ticks a check box of a form, or takes the tick away.
    pub fn toggle_form_check(&mut self, placed: &PlacedForm) -> bool {
        let FormKind::Check(check) = &placed.data.kind else {
            return false;
        };
        let checked = Some(!check.is_checked());
        let kind = FormKind::Check(FormCheck {
            checked,
            ..check.clone()
        });
        self.fill_form(placed, kind)
    }

    /// Chooses an item of a list of a form.
    pub fn choose_form_item(&mut self, placed: &PlacedForm, index: usize) -> bool {
        match &placed.data.kind {
            FormKind::List(list) if index < list.items.len() => {
                let chosen = Some(index);
                let list = FormList {
                    chosen,
                    ..list.clone()
                };
                self.fill_form(placed, FormKind::List(list))
            }
            _ => false,
        }
    }

    fn fill_form(&mut self, placed: &PlacedForm, kind: FormKind) -> bool {
        if !self.can_fill(placed) {
            return false;
        }
        let data = FormData {
            kind,
            ..placed.data.clone()
        };
        self.change(Action::Form, |editor| editor.put_form(&placed.field, &data));
        true
    }

    /// Sets the text of a field of a form.
    pub fn fill_form_text(&mut self, placed: &PlacedForm, text: &str) -> bool {
        let is_text = matches!(placed.data.kind, FormKind::Text(_));
        if !is_text || !self.can_fill(placed) {
            return false;
        }
        self.change(Action::Form, |editor| {
            editor.show_form_text(&placed.field, text)
        });
        true
    }

    /// How many characters can still be typed in place of the selection, where a form says so.
    pub(super) fn form_room(&self) -> Option<usize> {
        if self.protection() != ProtectionKind::Forms {
            return None;
        }
        let placed = self.form()?;
        let FormKind::Text(text) = &placed.data.kind else {
            return None;
        };
        let most = text.length? as usize;
        let known = self.document.text_of(&placed.field.result()?);
        if is_blank(&known) {
            return Some(most);
        }
        let selected = self.document.text_of(&self.selection.range());
        let left = units(&known)
            .count()
            .saturating_sub(units(&selected).count());
        Some(most.saturating_sub(left))
    }

    /// What is done when a field of a form is left: its text is written as the field says, an
    /// empty one gets its wide spaces again, and formulas are computed if it says so.
    pub fn leave_form(&mut self, placed: &PlacedForm) {
        let Some(placed) = self.document.form_at(&placed.field.begin) else {
            return;
        };
        let (FormKind::Text(text), Some(result)) = (&placed.data.kind, placed.field.result())
        else {
            if placed.data.calculates {
                self.compute_forms();
            }
            return;
        };
        let known = self.document.text_of(&result);
        let new = match known.is_empty() || is_blank(&known) {
            true => EMPTY.to_owned(),
            false => text.written(&known, &*self.names),
        };
        let is_changed = new != known && result.start.path == result.end.path;
        if is_changed && self.can_fill(&placed) {
            self.change(Action::Form, |editor| {
                editor.show_form_text(&placed.field, &new)
            });
        }
        if placed.data.calculates {
            self.compute_forms();
        }
    }

    fn compute_forms(&mut self) {
        self.update_fields(None, FieldUpdate::Formulas, &super::update::NoSource);
    }

    /// Selects the next field that can be filled in, or the one before, around the end of the
    /// document if it has to be.
    pub fn go_to_form(&mut self, forward: bool) -> bool {
        let story = self.selection.focus.story;
        if let Some(here) = self.form() {
            self.leave_form(&here);
        }
        let mut forms = self.document.forms(story);
        forms.retain(|placed| {
            let is_typed = match &placed.data.kind {
                FormKind::Text(text) => text.is_typed(),
                _ => true,
            };
            placed.data.is_enabled && is_typed
        });
        let range = self.selection.range();
        let next = match forward {
            true => forms
                .iter()
                .find(|placed| {
                    placed.field.begin > range.start
                        || range.is_empty() && placed.field.begin == range.start
                })
                .or(forms.first()),
            false => forms
                .iter()
                .rfind(|placed| placed.field.end < range.start)
                .or(forms.last()),
        };
        let Some(next) = next else { return false };
        self.select_range(next.place());
        true
    }

    /// Gives all fields of the form what they started with.
    pub fn reset_forms(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let stories = self.document.shown_stories().into_iter();
        let forms: Vec<PlacedForm> = stories
            .flat_map(|story| self.document.forms(story))
            .collect();
        if forms.is_empty() {
            return false;
        }
        self.change(Action::Form, |editor| {
            // From the last on, so that the places of the others stay.
            for placed in forms.iter().rev() {
                let mut data = placed.data.clone();
                match &mut data.kind {
                    FormKind::Text(text) if text.is_typed() => {
                        editor.show_form_text(&placed.field, &text.default);
                    }
                    FormKind::Text(_) => {}
                    FormKind::Check(check) => check.checked = None,
                    FormKind::List(list) => list.chosen = None,
                }
                editor.put_form(&placed.field, &data);
            }
        });
        true
    }
}

impl PlacedForm {
    /// What is selected to fill it in: the text, or the whole field of the others.
    pub fn place(&self) -> TextRange {
        let result = match self.data.kind {
            FormKind::Text(_) => self.field.result(),
            _ => None,
        };
        result.unwrap_or_else(|| self.field.range())
    }
}

impl FormText {
    /// It is typed, and not computed.
    pub fn is_typed(&self) -> bool {
        matches!(
            self.kind,
            FormTextKind::Regular | FormTextKind::Number | FormTextKind::Date
        )
    }

    /// A text as the field writes it.
    fn written(&self, text: &str, names: &dyn crate::dates::DateNames) -> String {
        let cased = |switch: &str| {
            let code = FieldCode::parse(&format!("FORMTEXT \\* {switch}"));
            code.cased(text.to_owned())
        };
        match self.kind {
            FormTextKind::Number if !self.format.is_empty() => match formula::number_in(text) {
                Some(number) => number_picture(number, &self.format),
                None => text.to_owned(),
            },
            FormTextKind::Date if !self.format.is_empty() => match DateTime::parse(text) {
                Some(moment) => moment.format(&self.format, None, names),
                None => text.to_owned(),
            },
            FormTextKind::Regular => match self.format.to_ascii_uppercase().as_str() {
                "UPPERCASE" => cased("Upper"),
                "LOWERCASE" => cased("Lower"),
                "FIRST CAPITAL" => cased("FirstCap"),
                "TITLE CASE" => cased("Caps"),
                _ => text.to_owned(),
            },
            _ => text.to_owned(),
        }
    }
}
