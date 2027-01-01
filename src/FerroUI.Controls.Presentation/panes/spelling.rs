//! The pane that goes from one wrong word to the next.

use super::form::{button, label};
use super::rows::Rows;
use super::{frame, Pane};
use crate::editor::PresentationEditor;
use crate::session::{PresentationSession, SessionChange};
use crate::spelling::{Misspelling, NextMisspelling};
use crate::util::solid;
use ferroui_base::layout::Orientation;
use ferroui_base::media::{Color, FontWeight, TextWrapping};
use ferroui_base::reactive::Subscription;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::documents::Run;
use ferroui_controls::{Button, Control, StackPanel, TextBlock, TextBox, ToolTip};
use ferroui_controls_office::language_name;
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
    (Act::ChangeAll, "Change All", "Put this word everywhere in the presentation"),
    (Act::Ignore, "Ignore Once", "Leave the word as it is here"),
    (Act::IgnoreAll, "Ignore All", "Leave the word as it is everywhere"),
    (Act::Add, "Add to Dictionary", "The word is right"),
];

/// How many words are shown before and after the wrong one.
const AROUND: usize = 12;

pub(super) struct SpellingPane {
    control: Ref<Control>,
    editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>>,
    session: RefCell<Option<Rc<PresentationSession>>>,
    changes: RefCell<Option<Subscription>>,
    weak: Weak<Self>,
    note: Ref<TextBlock>,
    sentence: Ref<TextBlock>,
    word: Ref<TextBox>,
    suggestions: Rc<Rows<String>>,
    /// What is there for a word that is not known, but not for one that is there twice.
    change: Ref<StackPanel>,
    acts: Ref<StackPanel>,
    buttons: Vec<(Act, Ref<Button>)>,
    language: Ref<TextBlock>,
    again: Ref<Button>,
    now: RefCell<Option<Misspelling>>,
    /// The next word is not known yet.
    is_waiting: Cell<bool>,
    /// The pane changes the document or the selection itself.
    is_busy: Cell<bool>,
}

fn stack(orientation: Orientation, parts: impl IntoIterator<Item = Ref<Control>>) -> Ref<StackPanel> {
    let stack = StackPanel::new();
    stack.set_orientation(orientation);
    stack.set_spacing(6.0);
    for part in parts {
        stack.children().add(part);
    }
    stack
}

impl SpellingPane {
    pub fn create() -> Rc<dyn Pane> {
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>> = Rc::default();
            let note = label("");
            note.set_font_weight(FontWeight::SemiBold);
            let sentence = label("");
            sentence.set_text_wrapping(TextWrapping::Wrap);
            sentence.set_max_lines(6);
            let word = TextBox::new();
            AutomationProperties::set_name(&word, Some("Change to"));
            let pane = weak.clone();
            let suggestions = Rows::new(
                |text: &String| label(text).upcast(),
                move |chosen| {
                    let Some(pane) = pane.upgrade() else { return };
                    let chosen = chosen.first().and_then(|index| pane.suggestions.item(*index));
                    pane.word.set_text(chosen.as_deref());
                },
            );
            suggestions.list.set_max_height(190.0);
            AutomationProperties::set_name(&suggestions.list, Some("Suggestions"));
            let change = stack(
                Orientation::Vertical,
                [label("Change to").upcast(), word.clone().upcast(), suggestions.list.clone().upcast()],
            );
            let buttons: Vec<(Act, Ref<Button>)> = ACTS
                .iter()
                .map(|(act, name, tip)| {
                    let (pane, act) = (weak.clone(), *act);
                    let run = move || {
                        if let Some(pane) = pane.upgrade() {
                            pane.act(act);
                        }
                    };
                    let button = button(name, run);
                    ToolTip::set_tip(&button, Some(Rc::new((*tip).to_owned())));
                    (act, button)
                })
                .collect();
            let lines = [&buttons[..2], &buttons[2..4], &buttons[4..]].map(|line| {
                let buttons = line.iter().map(|(_, button)| button.clone().upcast());
                stack(Orientation::Horizontal, buttons).upcast()
            });
            let acts = stack(Orientation::Vertical, lines);
            let language = label("");
            language.set_opacity(0.75);
            acts.children().add(language.clone());
            let pane = weak.clone();
            let again = button("Check Again", move || {
                if let Some(pane) = pane.upgrade() {
                    pane.look(true);
                }
            });
            let content = stack(
                Orientation::Vertical,
                [
                    note.clone().upcast(),
                    sentence.clone().upcast(),
                    change.clone().upcast(),
                    acts.clone().upcast(),
                    again.clone().upcast(),
                ],
            );
            content.set_spacing(10.0);
            Self {
                control: frame("Spelling", &editor, None, content.upcast()).upcast(),
                editor,
                session: RefCell::default(),
                changes: RefCell::default(),
                weak: weak.clone(),
                note,
                sentence,
                word,
                suggestions,
                change,
                acts,
                buttons,
                language,
                again,
                now: RefCell::default(),
                is_waiting: Cell::new(false),
                is_busy: Cell::new(false),
            }
        })
    }

    fn session(&self) -> Option<Rc<PresentationSession>> {
        self.session.borrow().clone()
    }

    /// Goes to the next wrong word, which can be the one with the caret.
    fn look(&self, from_caret: bool) {
        let Some(session) = self.session() else { return };
        let here = if from_caret { session.misspelling_at_caret() } else { None };
        let next = here.map_or_else(|| session.next_misspelling(), NextMisspelling::Found);
        self.is_waiting.set(next == NextMisspelling::Waiting);
        let found = match next {
            NextMisspelling::Found(found) => Some(found),
            NextMisspelling::Waiting => {
                self.note.set_text(Some("Checking…"));
                None
            }
            NextMisspelling::None => {
                self.note.set_text(Some(if session.checks_spelling() {
                    "The spelling check is complete. No wrong words were found."
                } else {
                    "The spelling is not checked: there is no spell checker, or checking is turned off."
                }));
                None
            }
        };
        self.sentence.set_is_visible(found.is_some());
        self.acts.set_is_visible(found.is_some());
        self.change.set_is_visible(found.as_ref().is_some_and(|found| !found.is_repeated));
        self.again.set_is_visible(found.is_none() && !self.is_waiting.get());
        if let Some(found) = &found {
            self.show(&session, found);
            self.changing(|| session.select_misspelling(found));
        }
        *self.now.borrow_mut() = found;
    }

    /// Runs something that changes the session, whose changes the pane knows then.
    fn changing<T>(&self, change: impl FnOnce() -> T) -> T {
        let was_busy = self.is_busy.replace(true);
        let result = change();
        self.is_busy.set(was_busy);
        result
    }

    fn show(&self, session: &PresentationSession, found: &Misspelling) {
        self.note.set_text(Some(if found.is_repeated { "Repeated word" } else { "Not in the dictionary" }));
        let before: Vec<&str> = found.before.split_inclusive(char::is_whitespace).collect();
        let after: Vec<&str> = found.after.split_inclusive(char::is_whitespace).collect();
        let start = before.len().saturating_sub(AROUND);
        let more = if start > 0 { "… " } else { "" };
        let before = format!("{more}{}", before[start..].concat());
        let more = if after.len() > AROUND { "…" } else { "" };
        let after = format!("{}{more}", after[..after.len().min(AROUND)].concat());
        if let Some(inlines) = self.sentence.inlines() {
            inlines.clear();
            inlines.add(Run::with_text(Some(&before)));
            let word = Run::with_text(Some(&found.word));
            word.set_font_weight(FontWeight::Bold);
            word.set_foreground(Some(solid(Color::from_rgb(0xD1, 0x34, 0x38))));
            inlines.add(word);
            inlines.add(Run::with_text(Some(&after)));
        }
        let suggestions = session.suggestions(found);
        self.word.set_text(Some(suggestions.first().map_or("", String::as_str)));
        let first: &[usize] = if suggestions.is_empty() { &[] } else { &[0] };
        self.suggestions.set(suggestions, first);
        let language = found.language.as_deref().map(language_name);
        self.language.set_text(Some(language.unwrap_or("Unknown language")));
        for (act, button) in &self.buttons {
            match act {
                Act::Change => {
                    let name = if found.is_repeated { "Delete" } else { "Change" };
                    button.set_content(Some(Rc::new(name.to_owned())));
                }
                Act::Ignore => {}
                _ => button.set_is_visible(!found.is_repeated),
            }
        }
    }

    fn act(&self, act: Act) {
        let Some((session, now)) = self.session().zip(self.now.borrow().clone()) else { return };
        let word = self.word.text().unwrap_or_default();
        let word = word.trim();
        self.changing(|| match act {
            Act::Change if now.is_repeated => {
                session.correct(&now, None);
            }
            Act::Change if !word.is_empty() => {
                session.correct(&now, Some(word));
            }
            Act::ChangeAll if !word.is_empty() => {
                session.correct_all(&now, word);
            }
            Act::Change | Act::ChangeAll => {}
            Act::Ignore => {
                session.ignore_once(&now);
            }
            Act::IgnoreAll => {
                session.ignore_word(&now.word);
            }
            Act::Add => {
                session.add_word(&now.word);
            }
        });
        self.look(false);
    }

    /// After a change that was made elsewhere.
    fn follow(&self, change: SessionChange) {
        let Some(session) = self.session() else { return };
        if self.is_waiting.get() {
            if change.spelling || change.document {
                self.look(true);
            }
            return;
        }
        let now = self.now.borrow().clone();
        let is_gone = now.is_some_and(|now| !session.is_still_there(&now));
        if change.reset || change.options || (change.document && is_gone) {
            self.look(true);
        }
    }
}

impl Pane for SpellingPane {
    fn control(&self) -> Ref<Control> {
        self.control.clone()
    }

    fn set_editor(&self, editor: Option<&PresentationEditor>) {
        *self.editor.borrow_mut() = editor.map(|editor| editor.to_ref().downgrade());
        let session = editor.and_then(|editor| editor.session());
        let weak = self.weak.clone();
        *self.changes.borrow_mut() = session.as_ref().map(|session| {
            session.changed(move |change| {
                if let Some(pane) = weak.upgrade().filter(|pane| !pane.is_busy.get()) {
                    pane.follow(change);
                }
            })
        });
        self.control.set_is_enabled(editor.is_some_and(|editor| !editor.is_read_only()));
        *self.session.borrow_mut() = session;
        self.look(true);
    }
}
