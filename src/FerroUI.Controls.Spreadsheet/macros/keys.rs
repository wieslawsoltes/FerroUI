//! The keys that run macros.

use super::SpreadsheetMacros;
use crate::grid::platform_keys;
use ferroui_base::input::{Key, KeyEventArgs, KeyModifiers};

/// The name that `Application.OnKey` has for a key, with the signs of the keys held with it.
fn name_of(e: &KeyEventArgs) -> Option<String> {
    // The place of a key among those from one to another.
    let place = |first: Key, last: Key| {
        let (key, first, last) = (e.key as i32, first as i32, last as i32);
        u8::try_from(key - first).ok().filter(|_| key <= last)
    };
    let letter = |start: u8, at: u8| char::from(start + at).to_string();
    let key = match e.key {
        _ if place(Key::A, Key::Z).is_some() => letter(b'a', place(Key::A, Key::Z)?),
        _ if place(Key::D0, Key::D9).is_some() => letter(b'0', place(Key::D0, Key::D9)?),
        _ if place(Key::NumPad0, Key::NumPad9).is_some() => letter(b'0', place(Key::NumPad0, Key::NumPad9)?),
        _ if place(Key::F1, Key::F15).is_some() => format!("{{F{}}}", place(Key::F1, Key::F15)? + 1),
        Key::Enter => "{ENTER}".to_owned(),
        Key::Back => "{BACKSPACE}".to_owned(),
        Key::Delete => "{DELETE}".to_owned(),
        Key::Insert => "{INSERT}".to_owned(),
        Key::Escape => "{ESCAPE}".to_owned(),
        Key::Tab => "{TAB}".to_owned(),
        Key::Home => "{HOME}".to_owned(),
        Key::End => "{END}".to_owned(),
        Key::PageUp => "{PGUP}".to_owned(),
        Key::PageDown => "{PGDN}".to_owned(),
        Key::Up => "{UP}".to_owned(),
        Key::Down => "{DOWN}".to_owned(),
        Key::Left => "{LEFT}".to_owned(),
        Key::Right => "{RIGHT}".to_owned(),
        Key::Help => "{HELP}".to_owned(),
        Key::Space => " ".to_owned(),
        _ => return None,
    };
    let mut name = String::new();
    // Ctrl is the key that the platform has for commands.
    let command = platform_keys().command_modifiers | KeyModifiers::CONTROL;
    for (modifier, sign) in [(KeyModifiers::SHIFT, '+'), (command, '^'), (KeyModifiers::ALT, '%')] {
        if e.key_modifiers.intersects(modifier) {
            name.push(sign);
        }
    }
    Some(name + &key)
}

impl SpreadsheetMacros {
    /// Runs the macro of a key. Says whether the key has one, or does nothing because a macro says
    /// so.
    pub(crate) fn take_key(&self, e: &KeyEventArgs) -> bool {
        if self.runner.is_running() {
            return false;
        }
        let Some(name) = name_of(e) else { return false };
        if let Some(key) = self.excel.macro_of_key(&name) {
            if !key.macro_name.is_empty() {
                self.run_from(&key.macro_name, None, key.book);
            }
            return true;
        }
        // Each macro can have a letter with Ctrl; a capital letter is one with Shift.
        let letter = match name.as_bytes() {
            [b'^', letter] => char::from(*letter),
            [b'+', b'^', letter] => char::from(letter.to_ascii_uppercase()),
            _ => return false,
        };
        let active = self.active_book();
        let others = self
            .books
            .borrow()
            .iter()
            .filter(|book| !active.as_ref().is_some_and(|active| std::rc::Rc::ptr_eq(active, book)))
            .cloned()
            .collect::<Vec<_>>();
        for book in active.iter().chain(&others).filter(|book| book.macros.is_enabled() && book.macros.has_code()) {
            let wanted = book.macros.list().into_iter().find(|own| own.key == Some(letter));
            if let Some(wanted) = wanted {
                self.excel.name_step(&wanted.name);
                self.excel.set_caller(None);
                self.record_run(book, &wanted.name);
                self.runner.run(&book.macros, &wanted.full_name(), Vec::new());
                return true;
            }
        }
        false
    }
}
