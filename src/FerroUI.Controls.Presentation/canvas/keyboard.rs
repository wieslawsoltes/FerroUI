//! The keys of the canvas: moving the caret and the shapes, typing and deleting. Commands such as
//! bold belong to the command layer, so a menu and a key do the same.

use super::pointer::NUDGE;
use super::{EditorTool, SlideCanvas};
use ferroui_base::input::platform::PlatformHotkeyConfiguration;
use ferroui_base::input::{Key, KeyEventArgs, KeyModifiers};
use ferroui_base::{FerroLocator, LocatorExtensions, Rect};
use ferroui_controls::Application;
use ferroui_openxml::units::pixels_to_emu;
use ferroui_presentation::edit::{Motion, Selection};
use std::rc::Rc;

/// The keys of the platform for what every editor has.
pub(crate) fn platform_keys() -> Rc<PlatformHotkeyConfiguration> {
    let Some(registered) = FerroLocator::current().get_service::<PlatformHotkeyConfiguration>() else {
        return Rc::default();
    };
    let settings = Application::current().and_then(|application| application.platform_settings());
    settings.map_or(registered, |settings| settings.hotkey_configuration())
}

impl SlideCanvas {
    pub(super) fn key_down(&self, e: &KeyEventArgs) -> bool {
        if self.session().is_none() {
            return false;
        }
        if self.composing.get() {
            // The input method has the keys.
            return matches!(e.key, Key::Tab | Key::Left | Key::Right | Key::Up | Key::Down);
        }
        let keys = platform_keys();
        let matches = |gestures: &[ferroui_base::input::KeyGesture]| gestures.iter().any(|g| g.matches(Some(e)));
        if matches(&keys.copy) {
            return self.copy();
        }
        if self.is_read_only.get() {
            return false;
        }
        if matches(&keys.cut) {
            return self.cut();
        }
        if matches(&keys.paste) {
            self.paste(Default::default());
            return true;
        }
        if matches(&keys.undo) {
            return self.edit(|editor| editor.undo()).unwrap_or(false);
        }
        if matches(&keys.redo) {
            return self.edit(|editor| editor.redo()).unwrap_or(false);
        }
        if matches(&keys.select_all) {
            self.edit(|editor| editor.select_all());
            return true;
        }
        let in_text = self.text_place().is_some();
        if in_text && self.move_caret(e, &keys) {
            return true;
        }
        let command = e.key_modifiers.intersects(keys.command_modifiers);
        let shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        let word = e.key_modifiers.intersects(keys.whole_word_text_action_modifiers);
        match e.key {
            Key::Escape => self.escape(),
            Key::Back | Key::Delete if self.delete_node() => true,
            Key::Back => self.edit(|editor| delete(editor, false, word)).unwrap_or(false),
            Key::Delete => self.edit(|editor| delete(editor, true, word)).unwrap_or(false),
            Key::Enter if !self.points.borrow().is_empty() => self.finish_path(false),
            Key::Enter if command && in_text => self.next_placeholder(),
            Key::Enter if in_text => {
                let options = self.session().map(|session| session.correct_options()).unwrap_or_default();
                self.edit(|editor| match shift {
                    true => editor.insert_break(true),
                    false => editor.type_paragraph(&options),
                })
                .unwrap_or(false)
            }
            Key::Enter | Key::F2 => self.edit(|editor| editor.edit_selected(true)).unwrap_or(false),
            Key::Tab if in_text && !command => self.edit(|editor| editor.tab(shift)).unwrap_or(false),
            Key::Tab if !command => self.select_next(shift),
            Key::Left | Key::Right | Key::Up | Key::Down if !in_text => self.nudge(e.key, command, shift),
            _ => false,
        }
    }

    /// The keys that move the caret, with Shift also the end of the selection.
    fn move_caret(&self, e: &KeyEventArgs, keys: &PlatformHotkeyConfiguration) -> bool {
        let shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        let word = e.key_modifiers.intersects(keys.whole_word_text_action_modifiers);
        let matches = |gestures: &[ferroui_base::input::KeyGesture]| gestures.iter().any(|g| g.matches(Some(e)));
        let edges = [
            (&keys.move_cursor_to_the_start_of_document, Motion::Text, false, false),
            (&keys.move_cursor_to_the_end_of_document, Motion::Text, true, false),
            (&keys.move_cursor_to_the_start_of_document_with_selection, Motion::Text, false, true),
            (&keys.move_cursor_to_the_end_of_document_with_selection, Motion::Text, true, true),
            (&keys.move_cursor_to_the_start_of_line, Motion::LineEdge, false, false),
            (&keys.move_cursor_to_the_end_of_line, Motion::LineEdge, true, false),
            (&keys.move_cursor_to_the_start_of_line_with_selection, Motion::LineEdge, false, true),
            (&keys.move_cursor_to_the_end_of_line_with_selection, Motion::LineEdge, true, true),
        ];
        let edge = edges.into_iter().find(|(gestures, ..)| matches(gestures));
        let (motion, forward, extends) = match (edge, e.key) {
            (Some((_, motion, forward, extends)), _) => (motion, forward, extends),
            (None, Key::Left | Key::Right) => {
                let is_right = e.key == Key::Right;
                let forward = is_right != self.read(|editor| editor.is_right_to_left()).unwrap_or(false);
                (if word { Motion::Word } else { Motion::Character }, forward, shift)
            }
            (None, Key::Up | Key::Down) => {
                (if word { Motion::Paragraph } else { Motion::Line }, e.key == Key::Down, shift)
            }
            _ => return false,
        };
        self.edit(|editor| editor.move_caret(motion, forward, extends));
        true
    }

    fn escape(&self) -> bool {
        if self.cancel_drag() {
            return true;
        }
        if self.is_picking_color() {
            self.stop_picking_color();
            return true;
        }
        if !self.points.borrow().is_empty() {
            self.points.borrow_mut().clear();
            self.overlay.invalidate_visual();
            return true;
        }
        if self.tool() != EditorTool::Select {
            self.set_tool(EditorTool::Select);
            return true;
        }
        if self.cropped.take().is_some() {
            self.notify_mode();
            return true;
        }
        if self.leave_points() {
            return true;
        }
        self.edit(|editor| {
            if editor.selection().text.is_some() {
                editor.leave_text();
                return true;
            }
            if editor.chart_part().is_some() {
                editor.select_chart_part(None);
                return true;
            }
            // A shape in a group gives the selection back to the group.
            let around = editor.selection().single().and_then(|id| {
                let sheet = editor.sheet();
                let path = sheet.path(id);
                path.len().checked_sub(2).map(|index| path[index].id)
            });
            match around {
                Some(group) => editor.select(Selection::shape(group)),
                None if editor.selection().is_empty() => return false,
                None => editor.select(Selection::default()),
            }
            true
        })
        .unwrap_or(false)
    }

    /// Moves the selected shapes with the arrow keys: a step, or one pixel with Control. Without a
    /// selection the keys are for the list of slides or for scrolling.
    fn nudge(&self, key: Key, command: bool, shift: bool) -> bool {
        if self.read(|editor| editor.chart_part().is_some()).unwrap_or(false) {
            // Up and down go through the parts of a chart, left and right through the points of a series.
            let (is_back, in_series) = (matches!(key, Key::Left | Key::Down), matches!(key, Key::Left | Key::Right));
            return self.edit(|editor| editor.step_chart_part(is_back, in_series)).unwrap_or(false);
        }
        if self.read(|editor| editor.selection().is_empty()).unwrap_or(true) {
            return false;
        }
        let (x, y) = match key {
            Key::Left => (-1.0, 0.0),
            Key::Right => (1.0, 0.0),
            Key::Up => (0.0, -1.0),
            _ => (0.0, 1.0),
        };
        if shift {
            // Shift changes the size, as in PowerPoint.
            return self
                .edit(|editor| {
                    let laid = editor.laid();
                    let Some(shape) = editor.selection().shapes.first().and_then(|id| laid.shape(*id)) else {
                        return false;
                    };
                    let step = if command { 1.01 } else { 1.1 };
                    let size = shape.size();
                    let grow = |length: f64, by: f64| {
                        (by != 0.0).then(|| pixels_to_emu(length * if by > 0.0 { step } else { 1.0 / step }))
                    };
                    editor.set_size(grow(size.width, x), grow(size.height, -y), false)
                })
                .unwrap_or(false);
        }
        let grid = self.session().and_then(|session| session.snap_options().grid);
        let step = if command { self.on_sheet(1.0) } else { grid.unwrap_or(NUDGE * 4.0) };
        self.edit(|editor| editor.nudge_shapes(pixels_to_emu(x * step), pixels_to_emu(y * step))).unwrap_or(false)
    }

    /// Selects the shape in front of the selected one, or the one behind it.
    fn select_next(&self, backward: bool) -> bool {
        self.edit(|editor| {
            let sheet = editor.sheet();
            let shapes: Vec<u32> = sheet.shapes.iter().filter(|shape| !shape.is_hidden).map(|shape| shape.id).collect();
            if shapes.is_empty() {
                return false;
            }
            let selected = editor.selection().shapes.last();
            let place = selected.and_then(|id| shapes.iter().position(|shape| shape == id));
            let next = match (place, backward) {
                (Some(place), false) => (place + 1) % shapes.len(),
                (Some(place), true) => (place + shapes.len() - 1) % shapes.len(),
                (None, false) => 0,
                (None, true) => shapes.len() - 1,
            };
            editor.select(Selection::shape(shapes[next]));
            true
        })
        .unwrap_or(false)
    }

    /// Goes from one placeholder to the next one, and from the last one to a new slide.
    fn next_placeholder(&self) -> bool {
        self.edit(|editor| {
            let sheet = editor.sheet();
            let places: Vec<u32> = sheet
                .shapes
                .iter()
                .filter(|shape| shape.placeholder.is_some() && shape.can_have_text())
                .map(|shape| shape.id)
                .collect();
            let current = editor.selection().single();
            let next = places.iter().position(|id| Some(*id) == current).map_or(0, |place| place + 1);
            match places.get(next) {
                Some(shape) => {
                    let place = ferroui_presentation::edit::TextPlace { shape: *shape, cell: None };
                    editor.edit_shape(place, true)
                }
                None => editor.new_slide(None),
            }
        })
        .unwrap_or(false)
    }

    /// Types text that is not from an input method any more.
    pub(super) fn type_text(&self, text: &str) -> bool {
        let text: String = text.chars().filter(|character| !character.is_control()).collect();
        if text.is_empty() || self.is_read_only.get() {
            return false;
        }
        self.end_composition();
        let Some(session) = self.session() else { return false };
        let options = session.correct_options();
        let is_typed = session.edit(|editor| {
            if editor.selection().text.is_none() && !editor.edit_selected(true) {
                return false;
            }
            editor.type_text(&text, &options)
        });
        if is_typed {
            self.show_caret();
        }
        is_typed
    }

    fn show_caret(&self) {
        if let Some((from, to)) = self.caret_line() {
            self.bring_into_view_rect(Rect::from_points(from, to).inflate(8.0));
        }
    }
}

fn delete(editor: &mut ferroui_presentation::edit::Editor, forward: bool, word: bool) -> bool {
    if editor.selection().text.is_some() {
        editor.delete_text(forward, word)
    } else {
        editor.delete()
    }
}
