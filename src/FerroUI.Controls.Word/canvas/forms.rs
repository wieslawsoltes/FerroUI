//! Fields of forms: filling them in while the document is protected for that, and opening what
//! they are otherwise.

use super::pointer::{Drag, Grain};
use super::WordCanvas;
use crate::commands::WordCommand;
use ferroui_base::input::{Key, KeyEventArgs, KeyModifiers};
use ferroui_base::{Point, Rect};
use ferroui_word_model::edit::{Editor, PlacedForm};
use ferroui_word_model::{FormKind, Position, ProtectionKind};

impl WordCanvas {
    /// Only the form in the document can be filled in.
    pub(super) fn is_form(&self) -> bool {
        !self.is_read_only() && self.read(Editor::protection) == Some(ProtectionKind::Forms)
    }

    /// The field with the caret, where it can be filled in now.
    fn filled_form(&self) -> Option<PlacedForm> {
        self.read(|editor| editor.form().filter(|placed| editor.can_fill(placed)))
            .flatten()
            .filter(|_| self.is_form())
    }

    /// The list with the caret, which has a button that opens it.
    pub(super) fn filled_list(&self) -> Option<PlacedForm> {
        self.filled_form()
            .filter(|placed| matches!(placed.data.kind, FormKind::List(_)))
    }

    fn form_at(&self, character: &Position) -> Option<PlacedForm> {
        self.read(|editor| editor.document().form_at(character))?
    }

    /// Ends what was typed in a field before the pointer goes elsewhere.
    pub(super) fn leave_form_for(&self, at: Point) {
        let Some(here) = self.filled_form() else {
            return;
        };
        let next = self
            .text_at(at)
            .and_then(|(_, hit)| self.form_at(hit.character.as_ref().unwrap_or(&hit.position)));
        if next.is_none_or(|next| next.field != here.field) {
            self.edit(|editor| editor.leave_form(&here));
        }
    }

    /// What a click on a field does. In a form that is filled in it ticks a box, opens a list or
    /// selects an empty text; elsewhere two clicks open what the field is.
    pub(super) fn press_form(&self, character: &Position, clicks: i32) -> bool {
        let Some(placed) = self.form_at(character) else {
            return false;
        };
        let select = || self.edit(|editor| editor.select_range(placed.place()));
        if !self.is_form() {
            if self.is_read_only() {
                return false;
            }
            if clicks == 2 {
                select();
                return self.request(WordCommand::FormFieldDialog);
            }
            // A box and a list are selected as a whole.
            let is_whole = clicks == 1 && !matches!(placed.data.kind, FormKind::Text(_));
            if is_whole {
                select();
                let (anchor, grain) = (placed.place(), Grain::Character);
                self.start_drag(Drag::Text { anchor, grain });
            }
            return is_whole;
        }
        if self.read(|editor| editor.can_fill(&placed)) != Some(true) {
            return false;
        }
        match &placed.data.kind {
            FormKind::Text(text) => {
                let shown = self.read(|editor| editor.document().text_of(&placed.place()));
                let is_empty = shown.is_some_and(|text| text.trim().is_empty());
                if !text.is_typed() || !is_empty {
                    return false;
                }
                select();
            }
            FormKind::Check(_) => {
                select();
                self.edit(|editor| editor.toggle_form_check(&placed));
            }
            FormKind::List(_) => {
                select();
                self.open_control();
            }
        }
        true
    }

    /// The keys that lead through a form.
    pub(super) fn form_key(&self, e: &KeyEventArgs) -> bool {
        if !self.is_form() {
            return false;
        }
        let shift = e.key_modifiers == KeyModifiers::SHIFT;
        let plain = e.key_modifiers == KeyModifiers::NONE;
        let is_text = || {
            let form = self.filled_form();
            form.is_none_or(|placed| matches!(placed.data.kind, FormKind::Text(_)))
        };
        let forward = match e.key {
            Key::Tab if plain || shift => !shift,
            Key::Down | Key::Right if plain && !is_text() => true,
            Key::Up | Key::Left if plain && !is_text() => false,
            Key::F4 if plain && self.filled_list().is_some() => {
                self.open_control();
                return true;
            }
            _ => return false,
        };
        self.edit(|editor| editor.go_to_form(forward)) == Some(true)
    }

    /// What a typed character does with a box or a list: a space ticks it or opens it.
    pub(super) fn type_in_form(&self, text: &str) -> bool {
        let Some(placed) = self.filled_form() else {
            return false;
        };
        match &placed.data.kind {
            FormKind::Text(_) => false,
            FormKind::Check(_) => {
                if matches!(text, " " | "x" | "X") {
                    self.edit(|editor| editor.toggle_form_check(&placed));
                }
                true
            }
            FormKind::List(_) => {
                if text == " " {
                    self.open_control();
                }
                true
            }
        }
    }

    /// The parts of a list on the pages.
    pub(super) fn form_areas(&self, placed: &PlacedForm) -> Vec<Rect> {
        self.areas_of(&placed.field.range())
    }
}
