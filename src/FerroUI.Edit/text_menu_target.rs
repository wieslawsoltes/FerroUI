//! The text menu of the platform for the code editor (docs/porting/native-text-services.md,
//! #1812). Not in the original: there the editor shows only the menus the application gives it.
//!
//! The editor's context requests (the secondary button, the menu key, a long press outside the
//! text) and its touch selection (a double tap, the end of a long-press drag) ask
//! `TextMenu` first; the menu runs the editor's own commands. With
//! `TextMenu.UseSystemMenu="False"`, a `ContextFlyout` set on the editor itself, a platform
//! without a text menu, or one that refuses, the editor's own menu opens as before.

use crate::{EditorCommand, EditorCommandKind, TextArea, TextEditor};
use ferroui_base::input::{ContextRequestedEventArgs, InputElement};
use ferroui_base::platform::{TextMenuCommand, TextMenuCommands, TextMenuKind};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{Rect, Ref};
use ferroui_controls::{ITextMenuTarget, TextMenu};
use std::rc::Rc;

impl ITextMenuTarget for TextEditor {
    fn text_menu_commands(&self) -> TextMenuCommands {
        let can = |kind| EditorCommand::can_execute_on(self, kind);
        let length = self.document().text_length();
        let selection = self.selection();
        let primary = selection.primary();
        let all_selected = selection.segments().len() == 1 && primary.start_offset() == 0 && primary.length() == length;
        TextMenuCommands::NONE
            .with(TextMenuCommands::CUT, can(EditorCommandKind::Cut))
            .with(TextMenuCommands::COPY, can(EditorCommandKind::Copy))
            .with(TextMenuCommands::PASTE, can(EditorCommandKind::Paste))
            .with(TextMenuCommands::SELECT_ALL, length > 0 && !all_selected)
            .with(TextMenuCommands::UNDO, can(EditorCommandKind::Undo))
            .with(TextMenuCommands::REDO, can(EditorCommandKind::Redo))
    }

    fn text_menu_selected_text(&self) -> Option<String> {
        if self.selection().is_empty() {
            return None;
        }
        self.selected_text().ok().filter(|text| !text.is_empty())
    }

    fn text_menu_is_read_only(&self) -> bool {
        self.is_read_only() || self.document().is_read_only()
    }

    fn text_menu_anchor(&self) -> Rect {
        let area = self.text_area();
        let selection = self.selection();
        // The visible part of the primary selection, or the caret.
        let selected = if selection.is_empty() {
            None
        } else {
            let viewport = area.content_viewport();
            area.selection_rectangles(selection.primary(), false).ok().and_then(|rectangles| {
                rectangles
                    .into_iter()
                    .map(|rectangle| rectangle.intersect(viewport))
                    .filter(|rectangle| !rectangle.is_empty())
                    .reduce(|a, b| a.union(b))
            })
        };
        let anchor = selected.unwrap_or_else(|| area.cursor_rectangle());
        area.transform_to_visual(self).map_or(anchor, |transform| anchor.transform_to_aabb(transform))
    }

    fn text_menu_invoker(&self) -> Rc<dyn Fn(TextMenuCommand)> {
        let weak = self.to_ref().downgrade();
        Rc::new(move |command| {
            let Some(editor) = weak.upgrade() else { return };
            let kind = match command {
                TextMenuCommand::Cut => EditorCommandKind::Cut,
                TextMenuCommand::Copy => EditorCommandKind::Copy,
                TextMenuCommand::Paste => EditorCommandKind::Paste,
                TextMenuCommand::SelectAll => EditorCommandKind::SelectAll,
                TextMenuCommand::Undo => EditorCommandKind::Undo,
                TextMenuCommand::Redo => EditorCommandKind::Redo,
                TextMenuCommand::Delete => EditorCommandKind::DeleteSelection,
                TextMenuCommand::Replace(text) => {
                    // The result of an action of the platform on the selection.
                    if !editor.text_menu_is_read_only() {
                        if let Err(error) = editor.replace_selection_with_text(&text) {
                            editor.report_error(error.to_string());
                        }
                    }
                    return;
                }
            };
            EditorCommand::execute_on(&editor, kind);
            // A platform's menu that stays open after Select All (Android's toolbar does) is shown
            // again at the new selection, with its items.
            if kind == EditorCommandKind::SelectAll && TextMenu::is_open_for(&editor) {
                TextMenu::try_show_for_target(&editor, &*editor, TextMenuKind::Touch, None);
            }
        })
    }
}

impl TextEditor {
    /// The class handlers of the text menu of the platform, from the editor's static constructor.
    pub(crate) fn register_text_menu_events() {
        InputElement::context_requested_event()
            .add_class_handler::<TextEditor>(|editor, e| {
                if !e.handled() && editor.try_show_text_menu_for_context_request(e) {
                    e.set_handled(true);
                }
            })
            .detach();
        InputElement::context_canceled_event()
            .add_class_handler::<TextEditor>(|editor, _| TextMenu::hide_for(editor))
            .detach();
    }

    /// A context request on the text of the editor (not on its search panel or a control hosted in
    /// its text) shows the text menu of the platform when there is one.
    fn try_show_text_menu_for_context_request(&self, e: &ContextRequestedEventArgs) -> bool {
        let area = self.text_area();
        if !(e.is_source(&area) || e.is_source(self)) {
            return false;
        }
        TextMenu::try_show_for_target_context_request(self, self, e)
    }
}

impl TextArea {
    /// The touch selection of the editor (a double tap on a word, the end of a long-press drag)
    /// shows the text menu of the platform at the selection.
    pub(crate) fn show_touch_text_menu(&self) {
        if let Some(editor) = self.editor() {
            TextMenu::try_show_for_target(&editor, &*editor, TextMenuKind::Touch, None);
        }
    }

    /// A press, a key or the loss of the focus closes the editor's open text menu of the platform.
    pub(crate) fn hide_text_menu(&self) {
        if let Some(editor) = self.editor() {
            TextMenu::hide_for(&editor);
        }
    }

    /// The text scrolled: the open text menu of the platform follows the selection, after the
    /// layout of the new lines.
    pub(crate) fn scroll_text_menu(&self) {
        let Some(editor) = self.editor() else { return };
        if !TextMenu::is_open_for(&editor) {
            return;
        }
        let weak = editor.downgrade();
        Dispatcher::ui_thread().post_local(
            move || {
                if let Some(editor) = weak.upgrade() {
                    move_text_menu(&editor);
                }
            },
            DispatcherPriority::NORMAL,
        );
    }
}

fn move_text_menu(editor: &Ref<TextEditor>) {
    if TextMenu::is_open_for(editor) {
        TextMenu::update_anchor_for(editor, editor.text_menu_anchor());
    }
}

#[cfg(test)]
#[path = "text_menu_target_tests.rs"]
mod tests;
