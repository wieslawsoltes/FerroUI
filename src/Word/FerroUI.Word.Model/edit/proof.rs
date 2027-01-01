//! The text of a paragraph for a spell checker.

use crate::chars;
use crate::content::*;
use crate::resolve::{ParagraphFormat, Resolver};
use crate::Str;
use smallvec::SmallVec;
use std::ops::Range;
use std::sync::Arc;

/// Text of a paragraph in one language. What is not text for a reader of it is not here: field
/// codes, deleted and hidden text, and text that is marked not to be checked. A space stands for
/// what is between two words and not in the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProofText {
    pub units: Vec<u16>,
    pub language: Option<Str>,
    /// Where parts begin: in the units, and in the paragraph.
    parts: SmallVec<[(usize, usize); 4]>,
}

impl ProofText {
    /// The places in the paragraph of a part of the text.
    pub fn place(&self, range: Range<usize>) -> Range<usize> {
        let place = |at: usize| {
            let index = self.parts.partition_point(|(from, _)| *from <= at);
            let (from, place) = index
                .checked_sub(1)
                .map_or((0, 0), |index| self.parts[index]);
            place + (at - from)
        };
        match range.end.checked_sub(1) {
            Some(last) if range.start <= last => place(range.start)..place(last) + 1,
            _ => place(range.start)..place(range.start),
        }
    }

    fn add(&mut self, unit: u16, place: usize) {
        let at = self.units.len();
        let goes_on = self
            .parts
            .last()
            .is_some_and(|(from, start)| start + (at - from) == place);
        if !goes_on {
            self.parts.push((at, place));
        }
        self.units.push(unit);
    }

    fn divide(&mut self, place: usize) {
        if self.units.last().is_some_and(|unit| *unit != 0x20) {
            self.add(0x20, place);
        }
    }

    /// The words that are there twice in a row: where the second one is.
    pub fn repeated_words(&self) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        let mut last: Option<String> = None;
        let mut at = 0;
        while at < self.units.len() {
            let start = at;
            while self.units.get(at).is_some_and(|unit| is_letter(*unit)) {
                at += 1;
            }
            if at > start {
                let word = String::from_utf16_lossy(&self.units[start..at]).to_lowercase();
                if last.as_ref() == Some(&word) {
                    found.push(start..at);
                }
                last = Some(word);
                continue;
            }
            // Only spaces may be between them.
            if !matches!(self.units[at], 0x20 | 0xA0) {
                last = None;
            }
            at += 1;
        }
        found
    }
}

fn is_letter(unit: u16) -> bool {
    matches!(unit, 0xD800..=0xDFFF | 0x27 | 0x2019)
        || char::from_u32(u32::from(unit)).is_some_and(|char| char.is_alphabetic())
}

/// Letters of languages that are written without spaces, which no list of words helps with.
fn is_ideograph(unit: u16) -> bool {
    matches!(unit, 0x2E80..=0x31FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0xFF66..=0xFF9F
        | 0xD840..=0xD87F)
}

/// Whether letters are of a language that is written from right to left and the like.
fn is_complex(unit: u16) -> bool {
    matches!(unit, 0x0590..=0x08FF | 0x0900..=0x0DFF | 0x0E00..=0x0E7F | 0xFB1D..=0xFDFF
        | 0xFE70..=0xFEFF)
}

impl Paragraph {
    /// What a spell checker looks at, by its languages. `format` is what the paragraph has with
    /// its styles.
    pub fn proof_texts(
        &self,
        format: &Arc<ParagraphFormat>,
        resolver: &Resolver,
    ) -> Vec<ProofText> {
        let mut texts: Vec<ProofText> = Vec::new();
        // The code of a field is between its beginning and the separator.
        let mut codes: SmallVec<[bool; 4]> = SmallVec::new();
        for (start, run) in self.spans() {
            match &run.content {
                Content::Code => continue,
                Content::Object(object) => {
                    match &**object {
                        Object::FieldBegin(_) => codes.push(true),
                        Object::FieldSeparator => {
                            if let Some(code) = codes.last_mut() {
                                *code = false;
                            }
                        }
                        Object::FieldEnd => {
                            codes.pop();
                        }
                        Object::Tab { .. }
                        | Object::Break(_)
                        | Object::Drawing(_)
                        | Object::Equation(_) => {
                            texts.iter_mut().for_each(|text| text.divide(start));
                        }
                        _ => {}
                    }
                    continue;
                }
                Content::Text if codes.contains(&true) => continue,
                Content::Text => {}
            }
            if Wrap::revisions(run.wrap.as_ref()).any(|revision| revision.kind.removes()) {
                continue;
            }
            let looks = resolver.run(&run.props, format);
            if looks.vanish == Some(true) {
                continue;
            }
            if looks.no_proof == Some(true) {
                texts.iter_mut().for_each(|text| text.divide(start));
                continue;
            }
            let is_complex_run = looks.complex == Some(true) || looks.right_to_left == Some(true);
            let units = &self.text[start..start + run.length as usize];
            // The text of each language goes on where it is the last one.
            let mut now = None;
            for (index, &unit) in units.iter().enumerate() {
                let place = start + index;
                let is_neutral = !is_letter(unit);
                let shown = match unit {
                    chars::SOFT_HYPHEN | 0xAD | 0x200B..=0x200F => continue,
                    chars::NO_BREAK_HYPHEN => 0x2D,
                    0..0x20 => 0x20,
                    unit if is_ideograph(unit) => 0x20,
                    unit => unit,
                };
                let at = match now {
                    Some(at) if is_neutral => at,
                    _ => {
                        let language = match is_complex_run || is_complex(unit) {
                            true => &looks.language_complex,
                            false => &looks.language,
                        };
                        text_of(&mut texts, language.as_ref(), place)
                    }
                };
                now = Some(at);
                texts[at].add(shown, place);
            }
        }
        texts.retain(|text| text.units.iter().any(|unit| is_letter(*unit)));
        texts
    }
}

/// The text in a language. Where another one was before, the words there are not its own.
fn text_of(texts: &mut Vec<ProofText>, language: Option<&Str>, place: usize) -> usize {
    let known = texts
        .iter()
        .position(|text| text.language.as_ref() == language);
    let at = known.unwrap_or_else(|| {
        texts.push(ProofText {
            language: language.cloned(),
            ..ProofText::default()
        });
        texts.len() - 1
    });
    for (index, text) in texts.iter_mut().enumerate() {
        if index != at {
            text.divide(place);
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use crate::edit::{Editor, Selection};
    use crate::{Document, RunProps, StoryId};

    fn texts(editor: &mut Editor) -> Vec<(String, Option<String>)> {
        let document = editor.document().clone();
        let story = document.story(StoryId::BODY).unwrap();
        let path = story.first();
        let resolver = editor.resolver();
        let format = resolver.paragraph_in(story, &path);
        let texts = story
            .paragraph(&path)
            .unwrap()
            .proof_texts(&format, resolver);
        texts
            .into_iter()
            .map(|text| {
                let language = text.language.map(|language| language.to_string());
                (String::from_utf16_lossy(&text.units), language)
            })
            .collect()
    }

    fn select(editor: &mut Editor, from: usize, to: usize) {
        let start = editor.document().start_of(StoryId::BODY);
        editor.select(Selection::new(
            start.with_offset(from),
            start.with_offset(to),
        ));
    }

    #[test]
    fn each_language_is_checked_alone() {
        let mut editor = Editor::new(Document::blank());
        editor.insert_text("A word, ein Wort, a code");
        select(&mut editor, 8, 16);
        editor.format_text(&RunProps {
            language: Some("de-DE".into()),
            ..RunProps::default()
        });
        select(&mut editor, 20, 24);
        editor.format_text(&RunProps {
            no_proof: Some(true),
            ..RunProps::default()
        });
        let found = texts(&mut editor);
        assert_eq!(found[0], ("A word, , a ".into(), Some("en-US".into())));
        assert_eq!(found[1], ("ein Wort ".into(), Some("de-DE".into())));
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn places_go_over_what_is_not_checked() {
        let mut editor = Editor::new(Document::blank());
        editor.insert_text("The the cat \u{2013} cat and And");
        let document = editor.document().clone();
        let story = document.story(StoryId::BODY).unwrap();
        let path = story.first();
        let resolver = editor.resolver();
        let format = resolver.paragraph_in(story, &path);
        let text = &story
            .paragraph(&path)
            .unwrap()
            .proof_texts(&format, resolver)[0];
        assert_eq!(text.repeated_words(), [4..7, 22..25]);
        assert_eq!(text.place(4..7), 4..7);
    }

    #[test]
    fn a_word_with_a_soft_hyphen_is_one_word() {
        let mut editor = Editor::new(Document::blank());
        editor.insert_text("one exam");
        editor.insert_text("\u{AD}");
        editor.insert_text("ple here");
        let document = editor.document().clone();
        let story = document.story(StoryId::BODY).unwrap();
        let path = story.first();
        let resolver = editor.resolver();
        let format = resolver.paragraph_in(story, &path);
        let paragraph = story.paragraph(&path).unwrap();
        let text = &paragraph.proof_texts(&format, resolver)[0];
        assert_eq!(String::from_utf16_lossy(&text.units), "one example here");
        assert_eq!(text.place(4..11), 4..12);
        assert_eq!(text.place(12..16), 13..17);
    }
}
