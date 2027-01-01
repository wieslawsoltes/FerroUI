//! The spelling of a document. The [spell checker](ISpellChecker) of the application looks at
//! every paragraph once, while nothing else happens: first at those that are seen. What it found
//! stays known until the paragraph is another one.

use crate::session::{SessionChange, WordSession};
use ferroui_base::platform::{spell_checker, ISpellChecker, SpellingError};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_word_model::edit::{Editor, ProofText, Replacement, Search, Selection};
use ferroui_word_model::{escape_search, Block, Path, Position, RunProps, StoryId, Str, TextRange};
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

/// How long paragraphs are checked at a time while nothing else happens.
const SLICE: Duration = Duration::from_millis(5);
/// How long paragraphs are checked at a time for somebody who waits for the next wrong word.
const PATIENCE: Duration = Duration::from_millis(40);
/// How long after the last edit the rest of the document is looked at again.
const REST: Duration = Duration::from_millis(400);
/// How many paragraphs are looked up at a time.
const BATCH: usize = 64;

/// A word that is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misspelling {
    pub range: TextRange,
    pub word: String,
    /// The language of the word, as files name it.
    pub language: Option<String>,
    /// The word is right, but there are two of them in a row.
    pub is_repeated: bool,
}

/// The place of a wrong word in its paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mistake {
    pub from: usize,
    pub to: usize,
    language: Option<Str>,
    is_repeated: bool,
}

/// What is known of a paragraph.
struct Checked {
    block: Weak<Block>,
    mistakes: Rc<[Mistake]>,
    /// How many of its texts the checker has not answered yet.
    waiting: usize,
}

/// The last paragraph with the caret that was checked. While the one that is typed in is not
/// checked yet, it has the same mistakes outside of what was typed.
struct Recent {
    story: StoryId,
    path: Path,
    block: Weak<Block>,
    text: Vec<u16>,
    mistakes: Rc<[Mistake]>,
}

/// Where the check of the whole document goes on.
struct Walk {
    stories: Vec<StoryId>,
    path: Option<Path>,
}

/// The state of a session.
#[derive(Default)]
pub(crate) struct Spelling {
    known: RefCell<FxHashMap<usize, Checked>>,
    recent: RefCell<Option<Recent>>,
    /// Paragraphs that are seen and not checked.
    wanted: RefCell<Vec<(StoryId, Path)>>,
    walk: RefCell<Option<Walk>>,
    is_posted: Cell<bool>,
    rest: RefCell<Option<Subscription>>,
    /// Answers of the checker are part of what runs now.
    is_checking: Cell<bool>,
    /// The caret is behind something that was typed.
    is_typing: Cell<bool>,
    /// How many wrong words the whole document has, when that is known.
    count: Cell<Option<usize>>,
}

/// What a search for the next wrong word comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NextMisspelling {
    Found(Misspelling),
    /// It is not known yet. The session [tells](SessionChange::spelling) when more is.
    Waiting,
    None,
}

fn key(block: &Arc<Block>) -> usize {
    Arc::as_ptr(block) as usize
}

impl Spelling {
    /// The mistakes of a paragraph that was checked.
    fn known(&self, block: &Arc<Block>) -> Option<Rc<[Mistake]>> {
        let known = self.known.borrow();
        let checked = known.get(&key(block))?;
        (checked.waiting == 0).then(|| Rc::clone(&checked.mistakes))
    }

    fn is_asked(&self, block: &Arc<Block>) -> bool {
        self.known.borrow().contains_key(&key(block))
    }

    /// Forgets the paragraphs that no document has any more.
    fn tidy(&self) {
        self.known
            .borrow_mut()
            .retain(|_, checked| checked.block.strong_count() > 0);
    }

    fn clear(&self) {
        self.known.borrow_mut().clear();
        *self.recent.borrow_mut() = None;
        *self.walk.borrow_mut() = None;
        self.count.set(None);
    }

    /// The mistakes of the paragraph with the caret, also while it is typed in.
    fn known_at(&self, at: &Position, block: &Arc<Block>) -> Option<Rc<[Mistake]>> {
        let paragraph = block.paragraph()?;
        if let Some(mistakes) = self.known(block) {
            let mut recent = self.recent.borrow_mut();
            let is_same = recent.as_ref().is_some_and(|recent| {
                recent.story == at.story
                    && recent.path == at.path
                    && recent.block.as_ptr() == Arc::as_ptr(block)
            });
            if is_same {
                if let Some(recent) = recent.as_mut() {
                    recent.mistakes = Rc::clone(&mistakes);
                }
            } else {
                *recent = Some(Recent {
                    story: at.story,
                    path: at.path.clone(),
                    block: Arc::downgrade(block),
                    text: paragraph.text.clone(),
                    mistakes: Rc::clone(&mistakes),
                });
            }
            return Some(mistakes);
        }
        let recent = self.recent.borrow();
        let recent = recent
            .as_ref()
            .filter(|recent| recent.story == at.story && recent.path == at.path)?;
        Some(moved(&recent.mistakes, &recent.text, &paragraph.text).into())
    }
}

/// The mistakes in a text that are still there in the text after an edit.
fn moved(mistakes: &[Mistake], old: &[u16], new: &[u16]) -> Vec<Mistake> {
    let same = |pair: &(&u16, &u16)| pair.0 == pair.1;
    let before = old.iter().zip(new).take_while(same).count();
    let most = old.len().min(new.len()) - before;
    let ends = old.iter().rev().zip(new.iter().rev());
    let after = ends.take(most).take_while(same).count();
    let (old_end, new_end) = (old.len() - after, new.len() - after);
    let keep = |mistake: &Mistake| {
        if mistake.to < before || (mistake.to == before && before == old.len()) {
            return Some(mistake.clone());
        }
        (mistake.from > old_end).then(|| Mistake {
            from: mistake.from - old_end + new_end,
            to: mistake.to - old_end + new_end,
            ..mistake.clone()
        })
    };
    mistakes.iter().filter_map(keep).collect()
}

impl WordSession {
    /// The checker, when the words of this document are checked.
    fn checker(&self) -> Option<Rc<dyn ISpellChecker>> {
        if !self.view_options().checks_spelling {
            return None;
        }
        let is_hidden = |editor: &Editor| editor.document().settings.flag("hideSpellingErrors");
        if self.read(is_hidden) {
            return None;
        }
        spell_checker()
    }

    /// Whether wrong words are looked for and marked.
    pub fn checks_spelling(&self) -> bool {
        self.checker().is_some()
    }

    /// Follows a change of the session.
    pub(crate) fn spelling_changed(&self, change: SessionChange) {
        let spelling = self.spelling();
        if change.reset {
            spelling.clear();
        }
        if change.document {
            spelling.is_typing.set(!change.reset);
            *spelling.walk.borrow_mut() = None;
            self.check_later(REST);
        } else if change.selection {
            spelling.is_typing.set(false);
        }
        if change.options {
            self.check_later(Duration::ZERO);
        }
    }

    /// Goes on with the whole document after a while.
    fn check_later(&self, after: Duration) {
        let weak = self.downgrade();
        let run = move || {
            if let Some(session) = weak.upgrade() {
                session.begin_walk();
            }
        };
        let timer = DispatcherTimer::run_once(run, after, DispatcherPriority::BACKGROUND);
        *self.spelling().rest.borrow_mut() = Some(timer);
    }

    fn begin_walk(&self) {
        if self.checker().is_none() {
            self.spelling().count.set(None);
            return;
        }
        let mut stories = self.read(|editor| editor.document().shown_stories());
        stories.reverse();
        *self.spelling().walk.borrow_mut() = Some(Walk {
            stories,
            path: None,
        });
        self.post_check();
    }

    fn post_check(&self) {
        if self.spelling().is_posted.replace(true) {
            return;
        }
        let weak = self.downgrade();
        Dispatcher::ui_thread().post_local(
            move || {
                if let Some(session) = weak.upgrade() {
                    session.spelling().is_posted.set(false);
                    session.check_some();
                }
            },
            DispatcherPriority::BACKGROUND,
        );
    }

    fn check_some(&self) {
        let Some(checker) = self.checker() else {
            return;
        };
        let spelling = self.spelling();
        let until = Instant::now() + SLICE;
        let mut is_news = false;
        loop {
            // What is seen comes first.
            let next = spelling.wanted.borrow_mut().pop();
            let Some((story, path)) = next else { break };
            is_news |= self.check(&checker, story, &path);
            if Instant::now() >= until {
                break;
            }
        }
        let is_late = || Instant::now() >= until;
        let is_all = loop {
            if is_late() {
                break false;
            }
            let Some(batch) = self.next_batch() else {
                break true;
            };
            for (story, path) in batch {
                is_news |= self.check(&checker, story, &path);
            }
        };
        if !is_all || !spelling.wanted.borrow().is_empty() {
            self.post_check();
        } else if spelling.walk.borrow_mut().take().is_some() {
            spelling.tidy();
            is_news |= self.count_mistakes();
        }
        if is_news {
            self.raise_spelling();
        }
    }

    fn raise_spelling(&self) {
        self.raise(SessionChange {
            spelling: true,
            ..SessionChange::default()
        });
    }

    /// The next paragraphs of the document that were not looked at.
    fn next_batch(&self) -> Option<Vec<(StoryId, Path)>> {
        let mut walk = self.spelling().walk.borrow_mut();
        let walk = walk.as_mut()?;
        self.read(|editor| {
            let document = editor.document();
            let mut batch = Vec::new();
            while let Some(&id) = walk.stories.last() {
                let Some(story) = document.story(id) else {
                    walk.stories.pop();
                    continue;
                };
                let mut path = match walk.path.take() {
                    Some(path) => Some(path),
                    None => Some(story.first()),
                };
                while let Some(at) = path {
                    path = story.next(&at);
                    let block = story.block(&at);
                    if block.is_some_and(|block| {
                        block.paragraph().is_some() && !self.spelling().is_asked(block)
                    }) {
                        batch.push((id, at));
                        if batch.len() >= BATCH {
                            break;
                        }
                    }
                }
                match path {
                    Some(path) => {
                        walk.path = Some(path);
                        return Some(batch);
                    }
                    None => {
                        walk.stories.pop();
                    }
                }
            }
            (!batch.is_empty()).then_some(batch)
        })
    }

    /// Counts the wrong words. Returns whether that is news.
    fn count_mistakes(&self) -> bool {
        let spelling = self.spelling();
        let count = self.read(|editor| {
            let document = editor.document();
            let stories = document.shown_stories();
            let stories = stories.iter().filter_map(|id| document.story(*id));
            let mut count = 0;
            for story in stories {
                let mut next = Some(story.first());
                while let Some(path) = next {
                    next = story.next(&path);
                    let mistakes = story.block(&path).and_then(|block| spelling.known(block));
                    count += mistakes.map_or(0, |mistakes| mistakes.len());
                }
            }
            count
        });
        spelling.count.replace(Some(count)) != Some(count)
    }

    /// Gives a paragraph to the checker, if it did not have it yet. Returns whether wrong words
    /// were found at once.
    fn check(&self, checker: &Rc<dyn ISpellChecker>, story: StoryId, path: &Path) -> bool {
        let spelling = self.spelling();
        let found = self.ask(|editor| {
            let content = Arc::clone(editor.document().story(story)?);
            let block = content.block(path)?;
            if spelling.is_asked(block) {
                return None;
            }
            let paragraph = block.paragraph()?;
            let resolver = editor.resolver();
            let format = resolver.paragraph_in(&content, path);
            let texts = paragraph.proof_texts(&format, resolver);
            Some((key(block), Arc::downgrade(block), texts))
        });
        let Some((key, block, texts)) = found else {
            return false;
        };
        let repeated = texts.iter().flat_map(|text| {
            let words = text.repeated_words().into_iter();
            words.map(|word| {
                let place = text.place(word);
                Mistake {
                    from: place.start,
                    to: place.end,
                    language: text.language.clone(),
                    is_repeated: true,
                }
            })
        });
        let checked = Checked {
            block: block.clone(),
            mistakes: repeated.collect(),
            waiting: texts.len(),
        };
        spelling.known.borrow_mut().insert(key, checked);
        let was_checking = spelling.is_checking.replace(true);
        for text in texts {
            let units: Rc<[u16]> = text.units.as_slice().into();
            let language = text.language.clone();
            let (weak, block) = (self.downgrade(), block.clone());
            let answer = move |errors: Vec<SpellingError>| {
                if let Some(session) = weak.upgrade() {
                    session.answered(key, &block, &text, &errors);
                }
            };
            checker.check_spelling(units, language.as_deref(), Box::new(answer));
        }
        spelling.is_checking.set(was_checking);
        let known = spelling.known.borrow();
        known
            .get(&key)
            .is_some_and(|checked| checked.waiting == 0 && !checked.mistakes.is_empty())
    }

    /// Takes what the checker found in a text of a paragraph.
    fn answered(
        &self,
        key: usize,
        block: &Weak<Block>,
        text: &ProofText,
        errors: &[SpellingError],
    ) {
        let spelling = self.spelling();
        {
            let mut known = spelling.known.borrow_mut();
            let Some(checked) = known.get_mut(&key) else {
                return;
            };
            if !Weak::ptr_eq(&checked.block, block) || checked.waiting == 0 {
                return;
            }
            checked.waiting -= 1;
            let errors = errors
                .iter()
                .filter(|error| error.length > 0 && error.end() <= text.units.len());
            let found = errors.map(|error| {
                let place = text.place(error.start..error.end());
                Mistake {
                    from: place.start,
                    to: place.end,
                    language: text.language.clone(),
                    is_repeated: false,
                }
            });
            let mut mistakes: Vec<Mistake> = found.collect();
            if !mistakes.is_empty() {
                let of_others = checked
                    .mistakes
                    .iter()
                    .filter(|other| !mistakes.iter().any(|mistake| mistake.from == other.from));
                let of_others: Vec<Mistake> = of_others.cloned().collect();
                mistakes.extend(of_others);
                mistakes.sort_by_key(|mistake| mistake.from);
                checked.mistakes = mistakes.into();
            }
        }
        if !spelling.is_checking.get() {
            // The checker took its time.
            self.count_mistakes();
            self.raise_spelling();
        }
    }

    /// Calls `visit` with the wrong words of paragraphs that are seen: those of some blocks of
    /// the body, or all of another story. What is not known yet is found soon.
    pub(crate) fn visit_mistakes(
        &self,
        editor: &Editor,
        id: StoryId,
        blocks: Option<(usize, usize)>,
        visit: &mut dyn FnMut(TextRange),
    ) {
        let spelling = self.spelling();
        let Some(story) = editor.document().story(id) else {
            return;
        };
        let focus = &editor.selection().focus;
        let is_typing = spelling.is_typing.get() && editor.selection().is_caret();
        let (mut next, end) = match blocks {
            Some((first, last)) => (story.first_in(&Path::top(first)), last),
            None => (Some(story.first()), usize::MAX),
        };
        while let Some(path) = next {
            if path.block as usize >= end {
                break;
            }
            next = story.next(&path);
            let Some(block) = story.block(&path) else {
                continue;
            };
            let has_caret = focus.story == id && focus.path == path;
            let mistakes = match has_caret {
                true => spelling.known_at(focus, block),
                false => spelling.known(block),
            };
            if !spelling.is_asked(block) && block.paragraph().is_some() {
                spelling.wanted.borrow_mut().push((id, path.clone()));
                self.post_check();
            }
            for mistake in mistakes.iter().flat_map(|mistakes| mistakes.iter()) {
                // A word that is being typed is not wrong yet.
                let is_new = has_caret && is_typing && mistake.to == focus.offset as usize;
                if !is_new {
                    let at = |offset| Position::new(id, path.clone(), offset);
                    visit(TextRange::new(at(mistake.from), at(mistake.to)));
                }
            }
        }
    }

    /// How many wrong words the document has. Nothing while that is not known, or when its
    /// spelling is not checked.
    pub fn misspellings(&self) -> Option<usize> {
        self.spelling()
            .count
            .get()
            .filter(|_| self.checks_spelling())
    }

    fn misspelling(&self, story: StoryId, path: &Path, mistake: &Mistake) -> Option<Misspelling> {
        let at = |offset| Position::new(story, path.clone(), offset);
        let range = TextRange::new(at(mistake.from), at(mistake.to));
        let word = self.read(|editor| editor.document().text_of(&range));
        (!word.is_empty()).then(|| Misspelling {
            range,
            word,
            language: mistake
                .language
                .as_ref()
                .map(|language| language.to_string()),
            is_repeated: mistake.is_repeated,
        })
    }

    /// The wrong word at a position.
    pub fn misspelling_at(&self, position: &Position) -> Option<Misspelling> {
        self.checker()?;
        let mistakes = self.read(|editor| {
            let story = editor.document().story(position.story)?;
            self.spelling().known(story.block(&position.path)?)
        })?;
        let offset = position.offset as usize;
        let mistake = mistakes
            .iter()
            .find(|mistake| mistake.from <= offset && offset <= mistake.to)?;
        self.misspelling(position.story, &position.path, mistake)
    }

    /// The first wrong word behind a position. At the end of the document the search goes on at
    /// its beginning.
    pub fn next_misspelling(&self, from: &Position) -> NextMisspelling {
        let Some(checker) = self.checker() else {
            return NextMisspelling::None;
        };
        let until = Instant::now() + PATIENCE;
        let document = self.document();
        let mut stories = document.shown_stories();
        let here = stories.iter().position(|story| *story == from.story);
        stories.rotate_left(here.unwrap_or(0));
        stories.push(from.story);
        let count = stories.len();
        for (index, id) in stories.into_iter().enumerate() {
            let Some(story) = document.story(id) else {
                continue;
            };
            // The first story is there twice: from the position, and up to it.
            let (is_first, is_last) = (index == 0, index + 1 == count);
            let mut next = Some(match is_first {
                true => from.path.clone(),
                false => story.first(),
            });
            while let Some(path) = next {
                if is_last && path > from.path {
                    break;
                }
                next = story.next(&path);
                let Some(block) = story.block(&path) else {
                    continue;
                };
                self.check(&checker, id, &path);
                let Some(mistakes) = self.spelling().known(block) else {
                    if block.paragraph().is_some() {
                        return NextMisspelling::Waiting;
                    }
                    continue;
                };
                let is_here = path == from.path;
                let wanted = mistakes.iter().find(|mistake| {
                    let is_behind = mistake.from >= from.offset as usize;
                    !is_here || (is_first && is_behind) || (is_last && !is_behind)
                });
                if let Some(found) = wanted.and_then(|found| self.misspelling(id, &path, found)) {
                    return NextMisspelling::Found(found);
                }
                if Instant::now() >= until {
                    // The rest is looked at while nothing else happens.
                    self.begin_walk();
                    return NextMisspelling::Waiting;
                }
            }
        }
        NextMisspelling::None
    }

    /// Words that may have been meant, the best one first.
    pub fn suggestions(&self, misspelling: &Misspelling) -> Vec<String> {
        if misspelling.is_repeated {
            return Vec::new();
        }
        let language = misspelling.language.as_deref();
        spell_checker().map_or_else(Vec::new, |checker| {
            checker.suggestions(&misspelling.word, language)
        })
    }

    /// Puts another word in place of a wrong one, or takes away the second of two words.
    pub fn correct(&self, misspelling: &Misspelling, word: Option<&str>) -> bool {
        let mut range = misspelling.range.clone();
        self.edit(|editor| {
            if word.is_none() {
                // The space before it goes too.
                let text = editor
                    .document()
                    .paragraph(&range.start)
                    .map(|paragraph| paragraph.text.clone())
                    .unwrap_or_default();
                let mut from = range.start.offset as usize;
                while from > 0 && matches!(text.get(from - 1), Some(0x20 | 0xA0)) {
                    from -= 1;
                }
                range.start = range.start.with_offset(from);
            }
            editor.select(Selection::new(range.start.clone(), range.end.clone()));
            match word {
                Some(word) => editor.insert_text(word),
                None => editor.delete_forward(None),
            }
        })
    }

    /// Puts another word in place of a wrong one wherever it is in the document.
    pub fn correct_all(&self, misspelling: &Misspelling, word: &str) -> usize {
        let search = Search {
            text: escape_search(&misspelling.word, false),
            match_case: true,
            whole_words: true,
            ..Search::default()
        };
        let with = Replacement {
            text: word.replace('^', "^^"),
            ..Replacement::default()
        };
        let count = self.edit(|editor| editor.replace_all(&search, &with, None));
        count.unwrap_or(0)
    }

    /// Takes a word as it is at this place.
    pub fn ignore_once(&self, misspelling: &Misspelling) -> bool {
        let range = &misspelling.range;
        self.edit(|editor| {
            editor.select(Selection::new(range.start.clone(), range.end.clone()));
            let changed = editor.format_text(&RunProps {
                no_proof: Some(true),
                ..RunProps::default()
            });
            editor.select(Selection::at(range.end.clone()));
            changed
        })
    }

    /// Takes a word as it is until the application ends.
    pub fn ignore_word(&self, word: &str) {
        if let Some(checker) = spell_checker() {
            checker.ignore_word(word);
            self.forget_word(word);
        }
    }

    /// Adds a word to the dictionary of the user.
    pub fn add_word(&self, word: &str) {
        if let Some(checker) = spell_checker() {
            checker.add_to_dictionary(word);
            self.forget_word(word);
        }
    }

    /// The paragraphs where a word is wrong are checked again.
    fn forget_word(&self, word: &str) {
        let word = word.to_lowercase();
        let has_word = |checked: &Checked| {
            let block = checked.block.upgrade();
            let Some(paragraph) = block.as_ref().and_then(|block| block.paragraph()) else {
                return false;
            };
            checked.mistakes.iter().any(|mistake| {
                let text = paragraph.text.get(mistake.from..mistake.to);
                text.is_some_and(|text| String::from_utf16_lossy(text).to_lowercase() == word)
            })
        };
        let spelling = self.spelling();
        spelling
            .known
            .borrow_mut()
            .retain(|_, checked| !has_word(checked));
        *spelling.recent.borrow_mut() = None;
        self.begin_walk();
        self.raise_spelling();
    }
}
