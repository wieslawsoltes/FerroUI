//! Counting words and lines.

use crate::content::*;
use crate::{Document, TextRange};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// What a text has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    /// Words; a letter of a language without spaces is one.
    pub words: usize,
    /// Characters without spaces.
    pub characters: usize,
    pub characters_with_spaces: usize,
    /// Paragraphs that are not empty.
    pub paragraphs: usize,
}

/// Letters that are words of their own.
fn is_ideograph(unit: u16) -> bool {
    matches!(unit, 0x2E80..=0x2FDF | 0x3005..=0x3007 | 0x3040..=0x30FF | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF66..=0xFF9F | 0xD840..=0xD87F)
}

impl Statistics {
    fn add(&mut self, text: &str) {
        let mut in_word = false;
        let mut any = false;
        for char in text.chars() {
            if char == '\n' || char == '\u{C}' {
                in_word = false;
                continue;
            }
            any = true;
            self.characters_with_spaces += 1;
            if char.is_whitespace() {
                in_word = false;
                continue;
            }
            self.characters += 1;
            let mut units = [0; 2];
            if is_ideograph(char.encode_utf16(&mut units)[0]) {
                self.words += 1;
                in_word = false;
            } else if !in_word {
                in_word = true;
                self.words += 1;
            }
        }
        self.paragraphs += usize::from(any);
    }
}

impl std::ops::AddAssign for Statistics {
    fn add_assign(&mut self, other: Self) {
        self.words += other.words;
        self.characters += other.characters;
        self.characters_with_spaces += other.characters_with_spaces;
        self.paragraphs += other.paragraphs;
    }
}

/// Counts the text of a document again and again, as it is edited. Only the parts that are
/// different from the last time are counted anew.
#[derive(Default)]
pub struct Counter {
    /// Each part by its address, which stays the same while the part is kept here.
    known: FxHashMap<usize, (Arc<Block>, Statistics)>,
}

impl Counter {
    /// The same as [`Document::statistics`].
    pub fn count(&mut self, document: &Document, notes: bool) -> Statistics {
        let mut known = FxHashMap::default();
        let mut count = Statistics::default();
        for story in document.counted_stories(notes) {
            for block in &story.blocks {
                let address = Arc::as_ptr(block) as usize;
                let part = match self.known.remove(&address) {
                    Some((_, part)) => part,
                    None => {
                        let mut part = Statistics::default();
                        visit_paragraphs(std::slice::from_ref(block), &mut |paragraph| {
                            part.add(&paragraph.plain_text());
                        });
                        part
                    }
                };
                count += part;
                known.insert(address, (Arc::clone(block), part));
            }
        }
        self.known = known;
        count
    }
}

impl Document {
    fn counted_stories(&self, notes: bool) -> impl Iterator<Item = &Arc<Story>> + '_ {
        let stories = self.shown_stories().into_iter();
        stories
            .filter_map(|id| self.story(id))
            .filter(move |story| match story.kind {
                StoryKind::Body => true,
                StoryKind::Footnote | StoryKind::Endnote | StoryKind::TextBox => notes,
                _ => false,
            })
    }

    /// Counts the text of the body, and of notes and text boxes when they are meant too.
    pub fn statistics(&self, notes: bool) -> Statistics {
        let mut count = Statistics::default();
        for story in self.counted_stories(notes) {
            story.visit_paragraphs(&mut |paragraph| count.add(&paragraph.plain_text()));
        }
        count
    }

    /// Counts a part of the text.
    pub fn statistics_of(&self, ranges: &[TextRange]) -> Statistics {
        let mut count = Statistics::default();
        for range in ranges {
            for line in self.text_of(range).split('\n') {
                count.add(line);
            }
        }
        count
    }
}
