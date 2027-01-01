//! What an input method sees of the text that is edited.
//!
//! Text that is composed is in the document while it is: the slide shows it as it will be. It is a
//! gesture of the editor, so nothing of it is left when the input method gives it up, and all of
//! it is one step when it is finished.

use super::SlideCanvas;
use crate::session::SessionChange;
use ferroui_base::input::text_input::{
    TextInputMethodClient, TextInputMethodClientEvents, TextSelection as InputSelection,
};
use ferroui_base::input::InputElement;
use ferroui_base::{Point, Rect, Ref, Visual, WeakRef};
use ferroui_drawingml::text::{TextPosition, TextRange};
use ferroui_presentation::edit::TextSelection;
use std::cell::Cell;
use std::rc::Rc;

pub(super) struct SlideTextClient {
    canvas: WeakRef<SlideCanvas>,
    events: TextInputMethodClientEvents,
    /// What is composed, to draw a line below it.
    composed: Cell<Option<TextRange>>,
}

impl SlideTextClient {
    pub fn new(canvas: WeakRef<SlideCanvas>) -> Rc<Self> {
        Rc::new(Self { canvas, events: TextInputMethodClientEvents::new(), composed: Cell::new(None) })
    }

    /// The paragraph with the caret, and the selection in it.
    fn surrounding(&self) -> Option<(String, TextSelection)> {
        let canvas = self.canvas.upgrade()?;
        canvas.read(|editor| {
            let (_, text, body) = editor.edited_text()?;
            Some((body.paragraphs.get(text.focus.paragraph)?.text(), text))
        })?
    }
}

impl TextInputMethodClient for SlideTextClient {
    fn events(&self) -> &TextInputMethodClientEvents {
        &self.events
    }

    fn input_method_owner(&self) -> Option<Ref<InputElement>> {
        self.canvas.upgrade().map(Ref::upcast)
    }

    fn text_view_visual(&self) -> Option<Ref<Visual>> {
        self.canvas.upgrade().map(Ref::upcast)
    }

    fn supports_preedit(&self) -> bool {
        true
    }

    fn supports_surrounding_text(&self) -> bool {
        true
    }

    fn surrounding_text(&self) -> String {
        self.surrounding().map(|(text, _)| text).unwrap_or_default()
    }

    fn cursor_rectangle(&self) -> Rect {
        let line = self.canvas.upgrade().and_then(|canvas| canvas.caret_line());
        line.map_or_else(Rect::default, |(from, to)| {
            let corner = Point::new(from.x.min(to.x), from.y.min(to.y));
            Rect::new(corner.x, corner.y, (from.x - to.x).abs().max(1.0), (from.y - to.y).abs().max(1.0))
        })
    }

    fn selection(&self) -> InputSelection {
        let Some((_, text)) = self.surrounding() else { return InputSelection::default() };
        let paragraph = text.focus.paragraph;
        // The part of a longer selection that is in another paragraph is not seen here.
        let anchor = if text.anchor.paragraph == paragraph { text.anchor.offset } else { text.focus.offset };
        InputSelection::new(anchor as i32, text.focus.offset as i32)
    }

    fn set_selection(&self, value: InputSelection) {
        let Some(canvas) = self.canvas.upgrade() else { return };
        let Some((_, text)) = self.surrounding() else { return };
        let place = |offset: i32| TextPosition::new(text.focus.paragraph, offset.max(0) as usize);
        let selection = TextSelection { anchor: place(value.start), focus: place(value.end), ..Default::default() };
        canvas.edit(|editor| editor.set_text_selection(selection));
    }

    fn set_preedit_text(&self, text: Option<&str>) {
        if let Some(canvas) = self.canvas.upgrade() {
            canvas.compose(text.filter(|text| !text.is_empty()));
        }
    }
}

impl SlideCanvas {
    /// What an input method is given, for the tests.
    #[cfg(test)]
    pub(crate) fn text_client(&self) -> Option<Rc<dyn TextInputMethodClient>> {
        self.client.borrow().clone().map(|client| client as Rc<dyn TextInputMethodClient>)
    }

    /// The text that is composed and not finished.
    pub(super) fn composed_range(&self) -> Option<TextRange> {
        self.client.borrow().as_ref()?.composed.get().filter(|_| self.composing.get())
    }

    /// Shows what the input method has until now, in place of what it had before.
    fn compose(&self, text: Option<&str>) {
        if self.is_read_only.get() {
            return;
        }
        let Some(text) = text else {
            self.end_composition();
            return;
        };
        let range = self.edit(|editor| {
            if !self.composing.get() {
                if editor.selection().text.is_none() && !editor.edit_selected(true) {
                    return None;
                }
                editor.begin_gesture();
            }
            self.composing.set(true);
            let mut range = None;
            editor.update_gesture(|editor| {
                let start = editor.selection().text.map(|text| text.to_range().start);
                editor.insert_text(text);
                let end = editor.selection().text.map(|text| text.focus);
                range = start.zip(end).map(|(start, end)| TextRange::new(start, end));
            });
            range
        });
        if let Some(client) = &*self.client.borrow() {
            client.composed.set(range.flatten());
        }
        self.overlay.invalidate_visual();
    }

    /// Takes composed text back. When it is finished, it comes again as typed text.
    pub(super) fn end_composition(&self) {
        if self.composing.replace(false) {
            self.edit(|editor| editor.cancel_gesture());
            if let Some(client) = &*self.client.borrow() {
                client.composed.set(None);
            }
        }
    }

    pub(super) fn notify_text_client(&self, change: SessionChange) {
        let Some(client) = self.client.borrow().clone() else { return };
        if !self.is_focused() {
            return;
        }
        client.raise_cursor_rectangle_changed();
        if change.document {
            client.raise_surrounding_text_changed();
        }
        if change.selection {
            client.raise_selection_changed();
        }
    }
}
