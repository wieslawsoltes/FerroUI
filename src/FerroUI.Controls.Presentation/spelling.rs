//! The spelling of a presentation. The [spell checker](ISpellChecker) of the application looks at
//! the paragraphs of the sheet that is seen while nothing else happens. What it found stays known
//! for the text wherever it is.

use crate::session::{PresentationSession, SessionChange};
use ferroui_base::platform::{spell_checker, ISpellChecker, SpellingError};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_drawingml::text::TextRange;
use ferroui_openxml::SmallStr;
use ferroui_presentation::edit::{Editor, FindOptions, ProofText, TextPlace};
use ferroui_presentation::model::SheetRef;
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

/// How many paragraphs are checked before something else can happen.
const BATCH: usize = 16;
/// How many texts are remembered before those that are not seen are forgotten.
const KNOWN: usize = 4_000;

/// A word that is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misspelling {
    pub sheet: SheetRef,
    pub place: TextPlace,
    pub range: TextRange,
    pub word: String,
    /// The language of the word, as files name it.
    pub language: Option<String>,
    /// The word is right, but there are two of them in a row.
    pub is_repeated: bool,
    /// The text before the word in its paragraph, as far as it is in the same language.
    pub before: String,
    /// The text behind it.
    pub after: String,
}

/// What a search for the next wrong word comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NextMisspelling {
    Found(Misspelling),
    /// It is not known yet. The session [tells](SessionChange::spelling) when more is.
    Waiting,
    None,
}

/// A text with its language.
type Asked = (Rc<[u16]>, Option<SmallStr>);

/// The place of a wrong word in its text, and whether it is only there twice.
type Mistake = (Range<usize>, bool);

/// The paragraph with the caret as it was when it was checked last. While what is typed is not
/// checked, the mistakes outside of it stay.
struct Recent {
    sheet: SheetRef,
    text: ProofText,
    mistakes: Rc<[Mistake]>,
}

/// The version of the document, the sheet, and its texts.
type SeenTexts = (u64, SheetRef, Rc<[ProofText]>);

/// The state of a session.
#[derive(Default)]
pub(crate) struct Spelling {
    /// What was found in a text. Nothing while the checker has not answered.
    known: RefCell<FxHashMap<Asked, Option<Rc<[Mistake]>>>>,
    /// The texts of the sheet that is seen, for its version.
    seen: RefCell<Option<SeenTexts>>,
    recent: RefCell<Option<Recent>>,
    wanted: RefCell<Vec<ProofText>>,
    is_posted: Cell<bool>,
    /// Answers of the checker are part of what runs now.
    is_checking: Cell<bool>,
    /// The caret is behind something that was typed.
    is_typing: Cell<bool>,
}

fn asked(text: &ProofText) -> Asked {
    (Rc::clone(&text.units), text.language.clone())
}

/// The mistakes in a text that are still there in the text after an edit.
fn moved(mistakes: &[Mistake], old: &[u16], new: &[u16]) -> Vec<Mistake> {
    let before = old.iter().zip(new).take_while(|(old, new)| old == new).count();
    let most = old.len().min(new.len()) - before;
    let after = old.iter().rev().zip(new.iter().rev()).take(most).take_while(|(old, new)| old == new).count();
    let (old_end, new_end) = (old.len() - after, new.len() - after);
    // A word beside the edit is still the same one when it did not grow.
    let is_end = |at: Option<usize>| {
        let letter = at.and_then(|at| char::from_u32((*new.get(at)?).into()));
        letter.is_none_or(|letter| !letter.is_alphanumeric())
    };
    let keep = |(place, is_repeated): &Mistake| {
        if place.end < before || (place.end == before && is_end(Some(before))) {
            return Some((place.clone(), *is_repeated));
        }
        let is_behind = place.start > old_end || (place.start == old_end && is_end(new_end.checked_sub(1)));
        let start = is_behind.then(|| place.start - old_end + new_end)?;
        Some((start..start + place.len(), *is_repeated))
    };
    mistakes.iter().filter_map(keep).collect()
}

impl PresentationSession {
    fn checker(&self) -> Option<Rc<dyn ISpellChecker>> {
        if self.view_options().checks_spelling {
            spell_checker()
        } else {
            None
        }
    }

    /// Whether wrong words are looked for and marked.
    pub fn checks_spelling(&self) -> bool {
        self.checker().is_some()
    }

    /// Follows a change of the session.
    pub(crate) fn spelling_changed(&self, change: SessionChange) {
        let spelling = self.spelling();
        if change.document {
            spelling.is_typing.set(!change.reset);
        } else if change.selection {
            spelling.is_typing.set(false);
        }
    }

    fn known(&self, text: &ProofText) -> Option<Rc<[Mistake]>> {
        self.spelling().known.borrow().get(&asked(text)).cloned().flatten()
    }

    /// Calls `visit` with the wrong words of the sheet that is edited. What is not known yet is
    /// found soon.
    pub(crate) fn visit_mistakes(&self, editor: &Editor, visit: &mut dyn FnMut(TextPlace, TextRange)) {
        if self.checker().is_none() {
            return;
        }
        let spelling = self.spelling();
        let (version, view) = (editor.version(), editor.view());
        let known = spelling.seen.borrow().clone().filter(|seen| (seen.0, seen.1) == (version, view));
        let (.., texts) = known.unwrap_or_else(|| {
            let texts = (version, view, Rc::from(editor.proof_texts(view)));
            spelling.seen.replace(Some(texts.clone()));
            texts
        });
        let caret = editor.edited_text().map(|(place, selection, _)| (place, selection));
        for text in texts.iter() {
            let focus = caret.filter(|(place, _)| *place == text.place).map(|(_, selection)| selection.focus);
            let focus = focus.filter(|focus| {
                let units = text.start..=text.start + text.units.len();
                focus.paragraph == text.paragraph && units.contains(&focus.offset)
            });
            let mut mistakes = self.known(text);
            if mistakes.is_none() && !spelling.known.borrow().contains_key(&asked(text)) {
                spelling.wanted.borrow_mut().push(text.clone());
                self.post_check();
            }
            if focus.is_some() {
                let mut recent = spelling.recent.borrow_mut();
                match (&mistakes, &*recent) {
                    (Some(mistakes), _) => {
                        *recent = Some(Recent { sheet: view, text: text.clone(), mistakes: Rc::clone(mistakes) });
                    }
                    (None, Some(before)) => {
                        let same = (before.sheet, before.text.place, before.text.paragraph, before.text.start)
                            == (view, text.place, text.paragraph, text.start);
                        mistakes = same.then(|| moved(&before.mistakes, &before.text.units, &text.units).into());
                    }
                    _ => {}
                }
            }
            for (place, _) in mistakes.iter().flat_map(|mistakes| mistakes.iter()) {
                let range = text.range(place.clone());
                // A word that is being typed is not wrong yet.
                let is_new = spelling.is_typing.get()
                    && focus == Some(range.end)
                    && caret.is_some_and(|(_, selection)| selection.is_caret());
                if !is_new {
                    visit(text.place, range);
                }
            }
        }
    }

    fn post_check(&self) {
        if self.spelling().is_posted.replace(true) {
            return;
        }
        let weak = self.downgrade();
        let check = move || {
            if let Some(session) = weak.upgrade() {
                session.spelling().is_posted.set(false);
                session.check_some();
            }
        };
        Dispatcher::ui_thread().post_local(check, DispatcherPriority::BACKGROUND);
    }

    fn check_some(&self) {
        let spelling = self.spelling();
        let Some(checker) = self.checker() else {
            spelling.wanted.borrow_mut().clear();
            return;
        };
        let (texts, has_more) = {
            let mut wanted = spelling.wanted.borrow_mut();
            let rest = wanted.len().saturating_sub(BATCH);
            (wanted.split_off(rest), rest > 0)
        };
        let mut is_news = false;
        for text in &texts {
            is_news |= self.check(&checker, text);
        }
        if has_more {
            self.post_check();
        }
        if is_news {
            self.raise_spelling();
        }
    }

    fn raise_spelling(&self) {
        self.raise(SessionChange { spelling: true, ..SessionChange::default() });
    }

    /// Gives a text to the checker, if it did not have it yet. Returns whether there is an answer
    /// that was not there before.
    fn check(&self, checker: &Rc<dyn ISpellChecker>, text: &ProofText) -> bool {
        let spelling = self.spelling();
        let key = asked(text);
        {
            let mut known = spelling.known.borrow_mut();
            if known.contains_key(&key) {
                return false;
            }
            if known.len() >= KNOWN {
                let seen = spelling.seen.borrow();
                let seen = seen.iter().flat_map(|(.., texts)| texts.iter());
                let seen: Vec<Asked> = seen.map(asked).collect();
                known.retain(|key, _| seen.contains(key));
            }
            known.insert(key.clone(), None);
        }
        let repeated = text.repeated_words();
        let (weak, answered) = (self.downgrade(), key.clone());
        let answer = move |errors: Vec<SpellingError>| {
            let Some(session) = weak.upgrade() else { return };
            let length = answered.0.len();
            let errors = errors.into_iter().filter(|error| error.length > 0 && error.end() <= length);
            let mut mistakes: Vec<Mistake> = errors.map(|error| (error.start..error.end(), false)).collect();
            let others =
                repeated.into_iter().filter(|place| mistakes.iter().all(|(known, _)| known.start != place.start));
            let others: Vec<Mistake> = others.map(|place| (place, true)).collect();
            mistakes.extend(others);
            mistakes.sort_by_key(|(place, _)| place.start);
            let spelling = session.spelling();
            // The word can have been forgotten while the checker was looking.
            if let Some(known) = spelling.known.borrow_mut().get_mut(&answered) {
                *known = Some(mistakes.into());
            }
            if !spelling.is_checking.get() {
                session.raise_spelling();
            }
        };
        let was_checking = spelling.is_checking.replace(true);
        checker.check_spelling(Rc::clone(&key.0), key.1.as_deref(), Box::new(answer));
        spelling.is_checking.set(was_checking);
        let known = spelling.known.borrow();
        known.get(&key).is_some_and(Option::is_some)
    }

    fn misspelling(&self, sheet: SheetRef, text: &ProofText, (place, is_repeated): &Mistake) -> Misspelling {
        Misspelling {
            sheet,
            place: text.place,
            range: text.range(place.clone()),
            word: text.text(place.clone()),
            language: text.language.as_ref().map(ToString::to_string),
            is_repeated: *is_repeated,
            before: text.text(0..place.start),
            after: text.text(place.end..text.units.len()),
        }
    }

    /// The wrong word at the caret, or the one that is selected.
    pub fn misspelling_at_caret(&self) -> Option<Misspelling> {
        self.checker()?;
        let (view, place, range, texts) = self.read(|editor| {
            let (place, selection, _) = editor.edited_text()?;
            Some((editor.view(), place, selection.to_range(), editor.proof_texts(editor.view())))
        })?;
        texts.iter().filter(|text| text.place == place).find_map(|text| {
            let mistakes = self.known(text)?;
            let is_here = |(place, _): &&Mistake| {
                let own = text.range(place.clone());
                own.start <= range.start && range.end <= own.end
            };
            Some(self.misspelling(view, text, mistakes.iter().find(is_here)?))
        })
    }

    /// The first wrong word behind the selection. At the end of the presentation the search goes
    /// on at its beginning.
    pub fn next_misspelling(&self) -> NextMisspelling {
        let Some(checker) = self.checker() else { return NextMisspelling::None };
        let (mut sheets, here) = self.read(|editor| {
            (editor.proof_sheets(), editor.edited_text().map(|(place, selection, _)| (place, selection.to_range())))
        });
        // The first sheet is looked at twice: from the selection on, and up to it.
        sheets.extend(sheets.first().copied());
        let last = sheets.len().saturating_sub(1);
        for (index, sheet) in sheets.into_iter().enumerate() {
            let texts = self.read(|editor| editor.proof_texts(sheet));
            let order = |place: TextPlace| texts.iter().position(|text| text.place == place).unwrap_or(0);
            let from = here.map(|(place, range)| (order(place), range.end)).filter(|_| index == 0);
            for text in &texts {
                self.check(&checker, text);
                let Some(mistakes) = self.known(text) else { return NextMisspelling::Waiting };
                let is_behind = |(place, _): &&Mistake| {
                    from.is_none_or(|from| (order(text.place), text.range(place.clone()).start) >= from)
                };
                if let Some(found) = mistakes.iter().find(is_behind) {
                    return NextMisspelling::Found(self.misspelling(sheet, text, found));
                }
            }
            if index == last {
                break;
            }
        }
        NextMisspelling::None
    }

    /// Words that may have been meant, the best one first.
    pub fn suggestions(&self, misspelling: &Misspelling) -> Vec<String> {
        match self.checker() {
            Some(checker) if !misspelling.is_repeated => {
                checker.suggestions(&misspelling.word, misspelling.language.as_deref())
            }
            _ => Vec::new(),
        }
    }

    /// Whether a wrong word is still where it was found.
    pub fn is_still_there(&self, misspelling: &Misspelling) -> bool {
        self.read(|editor| is_there(editor, misspelling))
    }

    /// Selects a wrong word. Returns whether it is still there.
    pub fn select_misspelling(&self, misspelling: &Misspelling) -> bool {
        self.edit(|editor| select(editor, misspelling))
    }

    /// Puts another word in place of a wrong one, or takes away the second of two words.
    pub fn correct(&self, misspelling: &Misspelling, word: Option<&str>) -> bool {
        self.edit(|editor| {
            let mut wrong = misspelling.clone();
            if !select(editor, &wrong) {
                return false;
            }
            match word.filter(|word| !word.is_empty()) {
                Some(word) => editor.insert_text(word),
                None => {
                    // The space before it goes too.
                    let body = editor.text_body(wrong.place);
                    let text = body.map(|body| body.paragraphs[wrong.range.start.paragraph].text()).unwrap_or_default();
                    let before: Vec<u16> = text.encode_utf16().take(wrong.range.start.offset).collect();
                    wrong.range.start.offset -=
                        before.iter().rev().take_while(|unit| matches!(unit, 0x20 | 0xA0)).count();
                    editor.select_text_at(wrong.sheet, wrong.place, wrong.range);
                    editor.delete_text(true, false)
                }
            }
        })
    }

    /// Puts another word in place of a wrong one wherever it is in the presentation. Returns how
    /// many there were.
    pub fn correct_all(&self, misspelling: &Misspelling, word: &str) -> usize {
        let options =
            FindOptions { text: misspelling.word.clone(), matches_case: true, whole_words: true, in_notes: true };
        self.edit(|editor| editor.replace_all(&options, word))
    }

    /// Takes a word as it is at this place.
    pub fn ignore_once(&self, misspelling: &Misspelling) -> bool {
        self.edit(|editor| {
            select(editor, misspelling) && editor.change_characters("Ignore Once", |own, _| own.no_proof = Some(true))
        })
    }

    /// Takes a word as it is until the application ends.
    /// Returns whether there is a spell checker that was told.
    pub fn ignore_word(&self, word: &str) -> bool {
        self.teach(|checker| checker.ignore_word(word))
    }

    /// Adds a word to the dictionary of the user.
    pub fn add_word(&self, word: &str) -> bool {
        self.teach(|checker| checker.add_to_dictionary(word))
    }

    /// Tells the checker of a word, and forgets what it found before it knew it.
    fn teach(&self, teach: impl FnOnce(&Rc<dyn ISpellChecker>)) -> bool {
        let Some(checker) = spell_checker() else { return false };
        teach(&checker);
        let spelling = self.spelling();
        spelling.known.borrow_mut().retain(|_, mistakes| mistakes.as_ref().is_some_and(|mistakes| mistakes.is_empty()));
        *spelling.recent.borrow_mut() = None;
        self.raise_spelling();
        true
    }
}

fn is_there(editor: &Editor, misspelling: &Misspelling) -> bool {
    let (range, mut texts) = (misspelling.range, editor.proof_texts(misspelling.sheet).into_iter());
    texts.any(|text| {
        let is_here = text.place == misspelling.place && text.paragraph == range.start.paragraph;
        is_here
            && range.start.offset.checked_sub(text.start).is_some_and(|start| {
                text.text(start..start + range.end.offset - range.start.offset) == misspelling.word
            })
    })
}

fn select(editor: &mut Editor, misspelling: &Misspelling) -> bool {
    let is_there = is_there(editor, misspelling);
    if is_there {
        editor.select_text_at(misspelling.sheet, misspelling.place, misspelling.range);
    }
    is_there
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistakes_outside_of_an_edit_stay() {
        let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
        let known = [(0..3, false), (8..11, true)];
        let starts = |old: &str, new: &str| {
            moved(&known, &units(old), &units(new)).into_iter().map(|(place, _)| place.start).collect::<Vec<_>>()
        };
        assert_eq!(starts("teh one cta", "teh ones cta"), [0, 9]);
        assert_eq!(starts("teh one cta", "teh one cta "), [0, 8]);
        assert_eq!(starts("teh one cta", "tehh one cta"), [9]);
        assert_eq!(starts("teh one cta", "teh one ctaa"), [0]);
        assert_eq!(starts("teh one cta", "teh one a cta"), [0, 10]);
        assert_eq!(starts("teh one cta", "teh one acta"), [0]);
    }
}
