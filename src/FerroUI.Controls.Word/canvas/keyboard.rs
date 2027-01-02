//! The keys: those that move the caret, type and delete are here, and the others run commands.

use super::{Motion, WordCanvas, WordTool};
use crate::commands::WordCommand;
use crate::typing;
use ferroui_base::input::platform::PlatformHotkeyConfiguration;
use ferroui_base::input::{Key, KeyEventArgs, KeyGesture, KeyModifiers};
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_controls::Application;
use ferroui_word_layout::Caret;
use ferroui_word_model::chars;
use ferroui_word_model::edit::Editor;
use ferroui_word_model::{Drawing, Position, StoryKind};
use std::rc::Rc;

/// The keys of the platform for what every editor has.
pub(crate) fn platform_keys() -> Rc<PlatformHotkeyConfiguration> {
    let Some(registered) = FerroLocator::current().get_service::<PlatformHotkeyConfiguration>()
    else {
        return Rc::default();
    };
    let settings = Application::current().and_then(|application| application.platform_settings());
    settings.map_or(registered, |settings| settings.hotkey_configuration())
}

/// On many keyboards Control and Alt together are the key for a third letter.
fn is_letter(e: &KeyEventArgs) -> bool {
    let both = KeyModifiers::CONTROL | KeyModifiers::ALT;
    e.key_modifiers.contains(both)
        && e.key_text
            .as_deref()
            .is_some_and(|text| text.chars().any(|char| !char.is_control()))
}

impl WordCanvas {
    pub(super) fn key_down(&self, e: &KeyEventArgs) -> bool {
        if self.session.borrow().is_none() || is_letter(e) {
            return false;
        }
        if self.is_composing.get() {
            // The input method has the keys.
            return matches!(
                e.key,
                Key::Tab | Key::Left | Key::Right | Key::Up | Key::Down
            );
        }
        let is_menu =
            e.key == Key::Apps || e.key == Key::F10 && e.key_modifiers == KeyModifiers::SHIFT;
        if is_menu {
            return self.open_menu_at_caret();
        }
        let opens = e.key == Key::Down && e.key_modifiers == KeyModifiers::ALT;
        if opens && self.control_button().is_some() {
            self.open_control();
            return true;
        }
        if self.form_key(e) {
            return true;
        }
        let keys = platform_keys();
        let command = [
            (&keys.copy, WordCommand::Copy),
            (&keys.cut, WordCommand::Cut),
            (&keys.paste, WordCommand::Paste),
            (&keys.undo, WordCommand::Undo),
            (&keys.redo, WordCommand::Redo),
            (&keys.select_all, WordCommand::SelectAll),
        ]
        .into_iter()
        .find(|(gestures, _)| matches(gestures, e));
        if let Some((_, command)) = command {
            let is_done = self.run(command);
            // With nothing to do again, the key does the last thing once more.
            if !is_done && command == WordCommand::Redo {
                return self.repeat();
            }
            return true;
        }
        if self.equation_key(e, keys.whole_word_text_action_modifiers) {
            return true;
        }
        if !self.is_read_only() && self.move_by_key(e, &keys) {
            return true;
        }
        let command = WordCommand::of_key(e.key, e.key_modifiers, keys.command_modifiers);
        if let Some(command) = command {
            // A key for something that cannot be done now does not do anything else.
            return self.run(command) || !self.is_read_only();
        }
        if self.is_read_only() {
            return self.read_by_key(e);
        }
        self.edit_by_key(e, &keys)
    }

    fn edit_by_key(&self, e: &KeyEventArgs, keys: &PlatformHotkeyConfiguration) -> bool {
        let command = e.key_modifiers.intersects(keys.command_modifiers);
        let shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        let alt = e.key_modifiers.contains(KeyModifiers::ALT);
        let word = e
            .key_modifiers
            .intersects(keys.whole_word_text_action_modifiers);
        match e.key {
            Key::Escape => self.escape(),
            Key::Back if alt && !command => self.run(WordCommand::Undo),
            Key::Back => self.delete(false, word),
            Key::Delete if shift && !command => self.run(WordCommand::Cut),
            Key::Delete => self.delete(true, word),
            Key::Insert if !command && !shift && !alt => {
                self.edit(|editor| editor.overtype = !editor.overtype);
                true
            }
            Key::Enter if !command && !alt => {
                if self.split_node() {
                    return true;
                }
                let Some(session) = self.session() else {
                    return false;
                };
                let options = session.correct_options();
                session.edit(|editor| match shift {
                    true => editor.insert_break(chars::LINE_BREAK),
                    false => typing::type_paragraph(editor, &options),
                });
                true
            }
            Key::Tab if !alt => self.tab(shift, command),
            Key::F8 => {
                self.extends.set(!shift);
                true
            }
            Key::F5 if !command && !shift && !alt => self.request(WordCommand::GoTo),
            Key::X if alt && !command && !shift => {
                self.edit(|editor| editor.toggle_code()).unwrap_or(false)
            }
            Key::C | Key::R | Key::T | Key::E | Key::OemPeriod | Key::Subtract
                if alt && command =>
            {
                let text = match e.key {
                    Key::C => "©",
                    Key::R => "®",
                    Key::T => "™",
                    Key::E => "€",
                    Key::OemPeriod => "…",
                    _ => "—",
                };
                self.edit(|editor| editor.insert_text(text))
                    .unwrap_or(false)
            }
            _ => false,
        }
    }

    /// The keys that move the caret, with Shift also the end of the selection.
    fn move_by_key(&self, e: &KeyEventArgs, keys: &PlatformHotkeyConfiguration) -> bool {
        let shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        let alt = e.key_modifiers.contains(KeyModifiers::ALT);
        let command = e.key_modifiers.intersects(keys.command_modifiers);
        let word = e
            .key_modifiers
            .intersects(keys.whole_word_text_action_modifiers);
        let edges = [
            (
                &keys.move_cursor_to_the_start_of_document,
                Motion::Story,
                false,
                false,
            ),
            (
                &keys.move_cursor_to_the_end_of_document,
                Motion::Story,
                true,
                false,
            ),
            (
                &keys.move_cursor_to_the_start_of_document_with_selection,
                Motion::Story,
                false,
                true,
            ),
            (
                &keys.move_cursor_to_the_end_of_document_with_selection,
                Motion::Story,
                true,
                true,
            ),
            (
                &keys.move_cursor_to_the_start_of_line,
                Motion::LineEdge,
                false,
                false,
            ),
            (
                &keys.move_cursor_to_the_end_of_line,
                Motion::LineEdge,
                true,
                false,
            ),
            (
                &keys.move_cursor_to_the_start_of_line_with_selection,
                Motion::LineEdge,
                false,
                true,
            ),
            (
                &keys.move_cursor_to_the_end_of_line_with_selection,
                Motion::LineEdge,
                true,
                true,
            ),
        ];
        let edge = edges
            .into_iter()
            .find(|(gestures, ..)| matches(gestures, e));
        let key = self.line_key(e.key);
        let (motion, forward, extends) = match (edge, key) {
            (Some((_, motion, forward, extends)), _) => (motion, forward, extends),
            (None, Key::Home | Key::End) if alt => (Motion::RowEdge, e.key == Key::End, shift),
            (None, Key::PageUp | Key::PageDown) => {
                let motion = match (alt, command) {
                    (true, _) => Motion::ColumnEdge,
                    (_, true) => Motion::Page,
                    _ => Motion::Screen,
                };
                (motion, e.key == Key::PageDown, shift)
            }
            (None, Key::Left | Key::Right) if !alt || word => {
                if !shift && !word && self.nudge(e.key, command) {
                    return true;
                }
                let forward = (key == Key::Right) != self.is_right_to_left();
                (
                    if word {
                        Motion::Word
                    } else {
                        Motion::Character
                    },
                    forward,
                    shift,
                )
            }
            (None, Key::Up | Key::Down) if !alt || word => {
                if !shift && !word && self.nudge(e.key, command) {
                    return true;
                }
                (
                    if word {
                        Motion::Paragraph
                    } else {
                        Motion::Line
                    },
                    key == Key::Down,
                    shift,
                )
            }
            _ => return false,
        };
        self.move_caret(motion, forward, extends);
        true
    }

    /// The place of the end of the selection that moves.
    fn focus_caret(&self) -> Option<Caret> {
        let near = self.focus_page.get();
        self.session()?.locate(|editor, locator| {
            let selection = editor.selection();
            locator.caret(&selection.focus, selection.trailing, near)
        })
    }

    /// The arrow key that does in level text what this one does in the text with the caret.
    fn line_key(&self, key: Key) -> Key {
        if !matches!(key, Key::Left | Key::Right | Key::Up | Key::Down) {
            return key;
        }
        let turns = self.focus_caret().map_or(0, |caret| caret.place.turns());
        match (turns, key) {
            (1, Key::Down) | (3, Key::Up) => Key::Right,
            (1, Key::Up) | (3, Key::Down) => Key::Left,
            (1, Key::Left) | (3, Key::Right) => Key::Down,
            (1, Key::Right) | (3, Key::Left) => Key::Up,
            _ => key,
        }
    }

    fn is_right_to_left(&self) -> bool {
        self.focus_caret().is_some_and(|caret| caret.right_to_left)
    }

    /// Moves a floating object that is selected.
    fn nudge(&self, key: Key, fine: bool) -> bool {
        // Up and down go through the parts of a chart, left and right through the points of a series.
        if let Some(session) = self
            .session()
            .filter(|session| session.chart_part().is_some())
        {
            let is_back = matches!(key, Key::Left | Key::Down);
            return session.step_chart_part(is_back, matches!(key, Key::Left | Key::Right));
        }
        let is_back = matches!(key, Key::Left | Key::Up);
        if self
            .session()
            .is_some_and(|session| session.step_diagram_node(is_back))
        {
            return true;
        }
        let step = if fine { 1.0 } else { 8.0 };
        let (x, y) = match key {
            Key::Left => (-step, 0.0),
            Key::Right => (step, 0.0),
            Key::Up => (0.0, -step),
            _ => (0.0, step),
        };
        self.nudge_object(x, y)
    }

    fn delete(&self, forward: bool, word: bool) -> bool {
        if self.select_equation_beside(forward) {
            return true;
        }
        let Some(session) = self.session() else {
            return false;
        };
        if session.delete_chart_part() || self.delete_in_node(forward) {
            return true;
        }
        let to = session.locate(|editor, locator| {
            let focus = &editor.selection().focus;
            match (forward, word) {
                (_, false) => None,
                (true, true) => locator.next_word(focus),
                (false, true) => locator.previous_word(focus),
            }
        });
        session.edit(|editor| {
            // The key for deleting takes cells away only when nothing else is selected with them.
            if forward {
                editor.delete_forward(to)
            } else {
                editor.delete_backward(to)
            }
        });
        true
    }

    /// The Tab key goes through the cells of a table, changes levels and indents, and else types
    /// a tab.
    fn tab(&self, back: bool, command: bool) -> bool {
        if self
            .session()
            .is_some_and(|session| session.step_diagram_node(back))
        {
            return true;
        }
        self.edit(|editor| {
            let range = editor.selection().range();
            let in_table = range.end.path.table().is_some();
            if in_table && !command {
                return editor.next_cell(!back);
            }
            if command {
                return editor.insert_text("\t");
            }
            let at_start = range.start.offset == 0;
            let many = range.start.path != range.end.path;
            if at_start && editor.in_list() {
                return editor.change_level(!back);
            }
            let is_empty = editor
                .document()
                .paragraph(&range.start)
                .is_none_or(|known| known.is_empty());
            if many || at_start && !is_empty && range.is_empty() {
                return editor.change_indent(!back);
            }
            if back {
                return true;
            }
            editor.insert_text("\t")
        })
        .unwrap_or(false)
    }

    /// Leaves the innermost of what is going on.
    fn escape(&self) -> bool {
        if self.cancel_drag() {
            return true;
        }
        if self.tool() != WordTool::Select {
            self.set_tool(WordTool::Select);
            return true;
        }
        if self.is_cropping.get() {
            return self.toggle_crop();
        }
        if self.extends.replace(false) {
            return true;
        }
        if let Some(session) = self
            .session()
            .filter(|session| session.chart_part().is_some())
        {
            session.select_chart_part(None);
            return true;
        }
        if let Some(session) = self
            .session()
            .filter(|session| session.diagram_node().is_some())
        {
            session.select_diagram_node(None);
            return true;
        }
        let is_left = self.edit(|editor| {
            let group = editor.selected_members().map(|(at, _)| at);
            if let Some(at) = group {
                // From one in a group to the group.
                editor.select_members(&at, &[]);
                return true;
            }
            if editor.selected_object().is_some() {
                let end = editor.selection().range().end;
                editor.set_caret(end);
                return true;
            }
            let story = editor.selection().focus.story;
            let is_box = editor
                .document()
                .story(story)
                .is_some_and(|story| story.kind == StoryKind::TextBox);
            match editor.document().drawing_of(story).filter(|_| is_box) {
                Some(at) => {
                    let drawing = editor.document().drawing_at(&at);
                    let members = drawing.map(Drawing::members).unwrap_or_default();
                    let member = members.into_iter().find(|it| it.stories.contains(&story));
                    let path: Vec<_> = member.map(|member| member.path).into_iter().collect();
                    editor.select_members(&at, &path);
                    true
                }
                None => false,
            }
        });
        is_left == Some(true) || self.leave_edge()
    }

    /// Types text that is not from an input method any more.
    pub fn type_text(&self, text: &str) -> bool {
        let text: String = text.chars().filter(|char| !char.is_control()).collect();
        if text.is_empty() || self.is_read_only() {
            return false;
        }
        self.end_composition();
        self.extends.set(false);
        if self.type_in_equation(&text) || self.type_in_node(&text) || self.type_in_form(&text) {
            return true;
        }
        let Some(session) = self.session() else {
            return false;
        };
        let options = session.correct_options();
        let before = session.read(|editor| editor.selection().focus.clone());
        let is_typed = session.edit(|editor| typing::type_text(editor, &text, &options));
        let mut repeated = self.repeated.borrow_mut();
        let after = session.read(|editor| editor.selection().focus.clone());
        match &mut *repeated {
            Repeated::Typing { text: known, end } if *end == before => {
                known.push_str(&text);
                *end = after;
            }
            other => *other = Repeated::Typing { text, end: after },
        }
        is_typed
    }

    /// Changes the document in a way that the key for it can repeat for another selection.
    pub fn apply(&self, change: impl Fn(&mut Editor) -> bool + 'static) -> bool {
        if self.is_read_only() {
            return false;
        }
        let is_done = self.on_whole_equation(|| self.edit(&change) == Some(true));
        *self.repeated.borrow_mut() = Repeated::Edit(Rc::new(change));
        is_done
    }

    /// Does the last thing again.
    pub(crate) fn repeat(&self) -> bool {
        let repeated = self.repeated.borrow().clone();
        match repeated {
            Repeated::Nothing => false,
            Repeated::Command(command) => self.run(command),
            Repeated::Edit(change) => self.edit(|editor| change(editor)) == Some(true),
            Repeated::Typing { text, .. } => {
                self.edit(|editor| editor.insert_text(&text)) == Some(true)
            }
        }
    }

    /// Remembers a command that was run.
    pub(crate) fn remember(&self, command: WordCommand) {
        *self.repeated.borrow_mut() = Repeated::Command(command);
    }
}

/// What the key that repeats does.
#[derive(Clone, Default)]
pub(super) enum Repeated {
    #[default]
    Nothing,
    Command(WordCommand),
    Edit(Rc<dyn Fn(&mut Editor) -> bool>),
    /// The text that was typed, and where the caret was behind it.
    Typing {
        text: String,
        end: Position,
    },
}

fn matches(gestures: &[KeyGesture], e: &KeyEventArgs) -> bool {
    gestures.iter().any(|gesture| gesture.matches(Some(e)))
}
