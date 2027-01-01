//! What an input method sees of the text that is edited.
//!
//! Text that is composed is in the document while it is: the page shows it as it will be. It is a
//! gesture of the editor, so nothing of it is left when the input method gives it up, and all of
//! it is one step when it is finished.

use super::WordCanvas;
use crate::session::SessionChange;
use ferroui_base::input::text_input::{
    TextInputMethodClient, TextInputMethodClientEvents, TextSelection as InputSelection,
};
use ferroui_base::input::InputElement;
use ferroui_base::{Point, Rect, Ref, Visual, WeakRef};
use ferroui_word_model::edit::{Action, Selection};
use ferroui_word_model::{Position, TextRange};
use std::cell::RefCell;
use std::rc::Rc;

pub(super) struct WordTextClient {
    canvas: WeakRef<WordCanvas>,
    events: TextInputMethodClientEvents,
    /// What is composed, to draw a line below it.
    composed: RefCell<Option<TextRange>>,
}

impl WordTextClient {
    pub fn new(canvas: WeakRef<WordCanvas>) -> Rc<Self> {
        Rc::new(Self {
            canvas,
            events: TextInputMethodClientEvents::new(),
            composed: RefCell::default(),
        })
    }

    /// The paragraph with the caret, and the selection in it.
    fn surrounding(&self) -> Option<(String, Selection)> {
        self.canvas.upgrade()?.read(|editor| {
            let selection = editor.selection().clone();
            let paragraph = editor.document().paragraph(&selection.focus)?;
            Some((String::from_utf16_lossy(&paragraph.text), selection))
        })?
    }
}

impl TextInputMethodClient for WordTextClient {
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
            let (width, height) = (
                (from.x - to.x).abs().max(1.0),
                (from.y - to.y).abs().max(1.0),
            );
            Rect::new(corner.x, corner.y, width, height)
        })
    }

    fn selection(&self) -> InputSelection {
        let Some((_, selection)) = self.surrounding() else {
            return InputSelection::default();
        };
        let (anchor, focus) = (&selection.anchor, &selection.focus);
        // The part of a longer selection that is in another paragraph is not seen here.
        let from = if anchor.path == focus.path {
            anchor.offset
        } else {
            focus.offset
        };
        InputSelection::new(from as i32, focus.offset as i32)
    }

    fn set_selection(&self, value: InputSelection) {
        let Some(canvas) = self.canvas.upgrade() else {
            return;
        };
        let Some((_, selection)) = self.surrounding() else {
            return;
        };
        let place = |offset: i32| selection.focus.with_offset(offset.max(0) as usize);
        canvas.edit(|editor| editor.select(Selection::new(place(value.start), place(value.end))));
    }

    fn set_preedit_text(&self, text: Option<&str>) {
        if let Some(canvas) = self.canvas.upgrade() {
            canvas.compose(text.filter(|text| !text.is_empty()));
        }
    }
}

impl WordCanvas {
    /// The text that is composed and not finished.
    pub(super) fn composed_range(&self) -> Option<TextRange> {
        let client = self.client.borrow();
        let range = client.as_ref()?.composed.borrow().clone();
        range.filter(|_| self.is_composing.get())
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
        let begins = !self.is_composing.replace(true);
        if begins {
            self.composed.replace(self.equation.borrow().clone());
        }
        let base = self.composed.borrow().clone();
        if let Some(base) = base {
            if begins {
                self.edit(|editor| editor.begin_gesture());
            }
            self.compose_in_equation(&base, text);
            return;
        }
        let range = self.edit(|editor| {
            if begins {
                editor.begin_gesture();
            }
            editor.update_gesture(Action::Typing, |editor| {
                let start: Position = editor.selection().range().start;
                editor.insert_text(text);
                TextRange::new(start, editor.selection().focus.clone())
            })
        });
        if let Some(client) = &*self.client.borrow() {
            *client.composed.borrow_mut() = range.flatten();
        }
        self.overlay.invalidate_visual();
    }

    /// Takes composed text back. When it is finished, it comes again as typed text.
    pub(super) fn end_composition(&self) {
        if self.is_composing.replace(false) {
            self.edit(|editor| editor.cancel_gesture());
            if let Some(base) = self.composed.take() {
                *self.equation.borrow_mut() = Some(base);
            }
            if let Some(client) = &*self.client.borrow() {
                *client.composed.borrow_mut() = None;
            }
        }
    }

    pub(super) fn notify_text_client(&self, change: SessionChange) {
        let Some(client) = self.client.borrow().clone() else {
            return;
        };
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
