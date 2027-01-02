//! The pane that goes from one wrong word to the next.

use super::rows::Rows;
use super::{solid, Pane};
use crate::dialogs::form::{above, boxed, later, row, text, Line, View};
use crate::session::{SessionChange, WordSession};
use crate::spelling::{Misspelling, NextMisspelling};
use ferroui_base::media::{Color, FontWeight, TextWrapping};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::documents::Run;
use ferroui_controls::{Button, Dock, StackPanel, TextBlock, ToolTip};
use ferroui_controls_office::language_name;
use ferroui_word_model::edit::Selection;
use ferroui_word_model::Position;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What is done with a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Change,
    ChangeAll,
    Ignore,
    IgnoreAll,
    Add,
}

const ACTS: [(Act, &str, &str); 5] = [
    (Act::Change, "Change", "Put this word here"),
    (
        Act::ChangeAll,
        "Change All",
        "Put this word everywhere in the document",
    ),
    (Act::Ignore, "Ignore Once", "Leave the word as it is here"),
    (
        Act::IgnoreAll,
        "Ignore All",
        "Leave the word as it is everywhere",
    ),
    (Act::Add, "Add to Dictionary", "The word is right"),
];

struct Checker {
    pane: Weak<Pane>,
    note: Ref<TextBlock>,
    sentence: Ref<TextBlock>,
    word: Line,
    rows: Rows,
    /// Everything that is about one word.
    parts: Vec<View>,
    buttons: Vec<(Act, Ref<Button>)>,
    language: Ref<TextBlock>,
    again: Ref<Button>,
    now: RefCell<Option<Misspelling>>,
    suggestions: RefCell<Rc<[String]>>,
    /// The next word is not known yet.
    is_waiting: Cell<bool>,
    /// The pane changes the document or the selection itself.
    is_busy: Cell<bool>,
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let form = &pane.form;
    let note = TextBlock::new();
    note.set_margin(Thickness::new(12.0, 4.0, 10.0, 4.0));
    note.set_font_weight(FontWeight::SemiBold);
    note.set_text_wrapping(TextWrapping::Wrap);
    pane.add(Dock::Top, note.clone().upcast());
    let sentence = TextBlock::new();
    sentence.set_margin(Thickness::new(12.0, 2.0, 10.0, 8.0));
    sentence.set_text_wrapping(TextWrapping::Wrap);
    sentence.set_max_lines(6);
    pane.add(Dock::Top, sentence.clone().upcast());

    let word = form.line(None);
    AutomationProperties::set_name(&word.view(), Some("Change to"));
    let change = above("Change to", word.view());
    change.set_margin(Thickness::new(10.0, 0.0, 10.0, 6.0));
    pane.add(Dock::Top, change.clone());

    let buttons: Vec<(Act, Ref<Button>)> = ACTS
        .iter()
        .map(|(act, name, tip)| {
            let button = Button::new();
            button.set_content(Some(boxed(name)));
            button.set_padding(Thickness::new(10.0, 4.0, 10.0, 4.0));
            ToolTip::set_tip(&button, Some(boxed(tip)));
            (*act, button)
        })
        .collect();
    let under = StackPanel::new();
    under.set_margin(Thickness::new(10.0, 6.0, 10.0, 10.0));
    under.set_spacing(6.0);
    for line in [&buttons[..2], &buttons[2..4], &buttons[4..]] {
        let line = line.iter().map(|(_, button)| button.clone().upcast());
        under.children().add(row(line.collect::<Vec<View>>()));
    }
    let language = TextBlock::new();
    language.set_opacity(0.75);
    under.children().add(language.clone());
    let under: View = under.upcast();
    pane.add(Dock::Bottom, under.clone());
    let again = Button::new();
    again.set_content(Some(boxed("Check Again")));
    again.set_margin(Thickness::new(12.0, 4.0, 10.0, 4.0));
    pane.add(Dock::Top, again.clone().upcast());

    let rows = Rows::new();
    AutomationProperties::set_name(&rows.view, Some("Suggestions"));
    pane.fill(rows.view.clone().upcast());
    pane.set_focus(rows.view.clone().upcast());

    let this = Rc::new(Checker {
        pane: Rc::downgrade(pane),
        note,
        sentence: sentence.clone(),
        word,
        rows: rows.clone(),
        parts: vec![sentence.upcast(), change, under, rows.view.clone().upcast()],
        buttons,
        language,
        again,
        now: RefCell::default(),
        suggestions: RefCell::new(Rc::new([])),
        is_waiting: Cell::new(false),
        is_busy: Cell::new(false),
    });
    for (act, button) in &this.buttons {
        let (weak, act) = (Rc::downgrade(&this), *act);
        button.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.act(act);
            }
        });
    }
    let weak = Rc::downgrade(&this);
    this.again.click(move |_, _| {
        if let Some(this) = weak.upgrade() {
            this.look_from_caret();
        }
    });
    let weak = Rc::downgrade(&this);
    rows.on_pick(move |index| {
        if let Some(this) = weak.upgrade() {
            let chosen = this.suggestions.borrow().get(index).cloned();
            this.word.set(&chosen.unwrap_or_default());
        }
    });
    let weak = Rc::downgrade(&this);
    rows.on_enter(move |_| {
        if let Some(this) = weak.upgrade() {
            this.act(Act::Change);
        }
    });
    let is_first = Cell::new(true);
    pane.on_update(move |change: SessionChange| {
        if is_first.take() || change.reset {
            this.look_from_caret();
        } else if !this.is_busy.get() {
            this.follow(change);
        }
    });
}

impl Checker {
    fn session(&self) -> Option<Rc<WordSession>> {
        Some(Rc::clone(&self.pane.upgrade()?.form.session))
    }

    fn look_from_caret(self: &Rc<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        let from = session.read(|editor| editor.selection().range().start);
        // A word with the caret in it is the first one.
        let from = session
            .misspelling_at(&from)
            .map_or(from, |found| found.range.start);
        self.look(&from);
    }

    /// Goes to the next wrong word.
    fn look(self: &Rc<Self>, from: &Position) {
        let Some(session) = self.session() else {
            return;
        };
        let next = session.next_misspelling(from);
        self.is_waiting.set(next == NextMisspelling::Waiting);
        let found = match next {
            NextMisspelling::Found(found) => Some(found),
            NextMisspelling::Waiting => {
                self.note.set_text(Some("Checking\u{2026}"));
                None
            }
            NextMisspelling::None => {
                self.note.set_text(Some(match session.checks_spelling() {
                    true => "The spelling check is complete. No wrong words were found.",
                    false => "The spelling is not checked: there is no spell checker, or checking is turned off.",
                }));
                None
            }
        };
        for part in &self.parts {
            part.set_is_visible(found.is_some());
        }
        self.again
            .set_is_visible(found.is_none() && !self.is_waiting.get());
        let Some(found) = found else {
            self.now.borrow_mut().take();
            return;
        };
        self.show(&session, &found);
        let range = found.range.clone();
        *self.now.borrow_mut() = Some(found);
        self.is_busy.set(true);
        let selection = Selection::new(range.start.clone(), range.end.clone());
        session.edit(|editor| editor.select(selection));
        if let Some(editor) = self.pane.upgrade().and_then(|pane| pane.editor()) {
            editor.canvas().show_range(&range);
        }
        self.rest();
    }

    /// The changes that the pane made itself are told a little later.
    fn rest(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        later(move || {
            if let Some(this) = weak.upgrade() {
                this.is_busy.set(false);
            }
        });
    }

    fn show(self: &Rc<Self>, session: &Rc<WordSession>, found: &Misspelling) {
        self.note.set_text(Some(match found.is_repeated {
            true => "Repeated word",
            false => "Not in the dictionary",
        }));
        // Some of the text around the word.
        let (before, after) = session.read(|editor| {
            let document = editor.document();
            let paragraph = document.paragraph(&found.range.start);
            let length = paragraph.map_or(0, |paragraph| paragraph.len());
            let (from, to) = (&found.range.start, &found.range.end);
            let part = |from: usize, to: usize| {
                let at = |offset| found.range.start.with_offset(offset);
                document.text_of(&ferroui_word_model::TextRange::new(at(from), at(to)))
            };
            (
                part(0, from.offset as usize),
                part(to.offset as usize, length),
            )
        });
        let before: Vec<&str> = before.split_inclusive(char::is_whitespace).collect();
        let after: Vec<&str> = after.split_inclusive(char::is_whitespace).collect();
        let start = before.len().saturating_sub(12);
        let mut first = before[start..].concat();
        if start > 0 {
            first.insert_str(0, "\u{2026} ");
        }
        let mut last = after[..after.len().min(12)].concat();
        if after.len() > 12 {
            last.push('\u{2026}');
        }
        if let Some(inlines) = self.sentence.inlines() {
            inlines.clear();
            inlines.add(Run::with_text(Some(&first)));
            let word = Run::with_text(Some(&found.word));
            word.set_font_weight(FontWeight::Bold);
            word.set_foreground(Some(solid(Color::from_rgb(0xD1, 0x34, 0x38))));
            inlines.add(word);
            inlines.add(Run::with_text(Some(&last)));
        }
        let suggestions: Rc<[String]> = session.suggestions(found).into();
        *self.suggestions.borrow_mut() = Rc::clone(&suggestions);
        let first = suggestions.first().cloned().unwrap_or_default();
        self.word.set(&first);
        let chosen = (!suggestions.is_empty()).then_some(0);
        self.rows.fill(suggestions.len(), chosen, move |index| {
            Some(text(suggestions.get(index)?))
        });
        let language = found.language.as_deref().map(language_name);
        self.language
            .set_text(Some(language.unwrap_or("Unknown language")));
        for (act, button) in &self.buttons {
            match act {
                Act::Change => {
                    let name = if found.is_repeated {
                        "Delete"
                    } else {
                        "Change"
                    };
                    button.set_content(Some(boxed(name)));
                }
                Act::Ignore => {}
                _ => button.set_is_visible(!found.is_repeated),
            }
        }
        // There is nothing to choose from for a word that is there twice.
        self.parts[1].set_is_visible(!found.is_repeated);
        self.parts[3].set_is_visible(!found.is_repeated);
    }

    fn act(self: &Rc<Self>, act: Act) {
        let Some((session, now)) = self.session().zip(self.now.borrow().clone()) else {
            return;
        };
        let word = self.word.get();
        let has_word = !word.trim().is_empty();
        let mut from = now.range.end.clone();
        self.is_busy.set(true);
        match act {
            Act::Change if now.is_repeated => {
                session.correct(&now, None);
                from = session.read(|editor| editor.selection().range().end);
            }
            Act::Change if has_word => {
                session.correct(&now, Some(&word));
                from = session.read(|editor| editor.selection().range().end);
            }
            Act::ChangeAll if has_word => {
                session.correct_all(&now, &word);
                from = now.range.start.clone();
            }
            Act::Change | Act::ChangeAll => {}
            Act::Ignore => {
                session.ignore_once(&now);
            }
            Act::IgnoreAll => session.ignore_word(&now.word),
            Act::Add => session.add_word(&now.word),
        }
        self.look(&from);
        self.rest();
    }

    /// After a change that was made elsewhere.
    fn follow(self: &Rc<Self>, change: SessionChange) {
        let Some(session) = self.session() else {
            return;
        };
        if self.is_waiting.get() {
            if change.spelling || change.document {
                self.look_from_caret();
            }
            return;
        }
        let now = self.now.borrow().clone();
        let is_there = now.as_ref().is_some_and(|now| {
            session.read(|editor| editor.document().text_of(&now.range)) == now.word
        });
        if change.options || (now.is_some() && change.document && !is_there) {
            self.look_from_caret();
        }
    }
}
