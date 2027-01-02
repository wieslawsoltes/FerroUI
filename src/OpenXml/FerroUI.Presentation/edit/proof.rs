//! The texts of a presentation as a spell checker wants them.

use super::find::texts;
use super::{Editor, FindOptions, Selection, TextPlace, TextSelection};
use crate::model::SheetRef;
use ferroui_drawingml::text::{Paragraph, RunContent, TextPosition, TextRange};
use ferroui_openxml::SmallStr;
use std::ops::Range;
use std::rc::Rc;

/// A paragraph, or a part of it that is in one language. What is not checked, such as fields and
/// equations, is there as spaces, so that the places are the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProofText {
    pub place: TextPlace,
    pub paragraph: usize,
    /// Where it begins in the paragraph, in UTF-16 units.
    pub start: usize,
    pub units: Rc<[u16]>,
    /// The language as files name it, such as `en-US`.
    pub language: Option<SmallStr>,
}

impl ProofText {
    /// The place of some of its units in the whole text.
    pub fn range(&self, units: Range<usize>) -> TextRange {
        let at = |offset: usize| TextPosition::new(self.paragraph, self.start + offset);
        TextRange::new(at(units.start), at(units.end))
    }

    pub fn text(&self, units: Range<usize>) -> String {
        self.units.get(units).map(String::from_utf16_lossy).unwrap_or_default()
    }

    /// Words that are there twice in a row: the places of the second ones.
    pub fn repeated_words(&self) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        let (mut before, mut word) = (String::new(), String::new());
        let (mut start, mut at) = (0, 0);
        let letters = char::decode_utf16(self.units.iter().copied()).map(|letter| letter.unwrap_or('\u{FFFD}'));
        for letter in letters.chain([' ']) {
            if letter.is_alphanumeric() {
                if word.is_empty() {
                    start = at;
                }
                word.extend(letter.to_lowercase());
            } else {
                if !word.is_empty() {
                    if before == word && word.chars().all(char::is_alphabetic) {
                        found.push(start..at);
                    }
                    before = std::mem::take(&mut word);
                }
                // Anything but a space between two words makes them different.
                if !matches!(letter, ' ' | '\u{A0}') {
                    before.clear();
                }
            }
            at += letter.len_utf16();
        }
        found
    }
}

fn parts(place: TextPlace, number: usize, paragraph: &Paragraph, add: &mut impl FnMut(ProofText)) {
    let mut units: Vec<u16> = Vec::new();
    let (mut start, mut end) = (0, 0);
    let mut language: Option<Option<SmallStr>> = None;
    let mut finish = |start: usize, units: &mut Vec<u16>, language: Option<SmallStr>| {
        let has_word = units.iter().any(|unit| !matches!(unit, 0x20 | 0xA0));
        let units = std::mem::take(units);
        if has_word {
            add(ProofText { place, paragraph: number, start, units: units.into(), language });
        }
    };
    for run in &paragraph.runs {
        let length = run.len();
        if matches!(run.content, RunContent::Text) && run.properties.no_proof != Some(true) {
            let own = &run.properties.language;
            if language.as_ref().is_some_and(|known| known != own) {
                finish(start, &mut units, language.take().flatten());
                start = end;
            }
            language.get_or_insert_with(|| own.clone());
            units.extend(run.text.encode_utf16());
        } else {
            units.extend(std::iter::repeat_n(0x20, length));
        }
        end += length;
    }
    finish(start, &mut units, language.flatten());
}

impl Editor {
    /// The texts of a sheet that are checked, from the back to the front.
    pub fn proof_texts(&self, view: SheetRef) -> Vec<ProofText> {
        let mut found = Vec::new();
        let is_empty_notes = matches!(view, SheetRef::Notes(slide) if self.document().notes_sheet(slide).is_none());
        let Some(sheet) = self.document().sheet(view).filter(|_| !is_empty_notes) else { return found };
        for (place, text) in texts(&sheet) {
            for (number, paragraph) in text.paragraphs.iter().enumerate() {
                parts(place, number, paragraph, &mut |text| found.push(text));
            }
        }
        found
    }

    /// The sheets whose texts are checked one after the other, from the one that is edited on and
    /// around the end to it again: the slides and their notes, or a master by itself.
    pub fn proof_sheets(&self) -> Vec<SheetRef> {
        let mut sheets = self.searched(&FindOptions { in_notes: true, ..FindOptions::default() });
        let here = sheets.iter().position(|sheet| *sheet == self.view());
        sheets.rotate_left(here.unwrap_or(0));
        sheets
    }

    /// Says in which language the selected text is.
    pub fn set_language(&mut self, language: &str) -> bool {
        self.change_characters("Set Language", |own, _| own.language = Some(language.into()))
    }

    /// Leaves the selected text out when the spelling is checked, or takes it in again.
    pub fn toggle_proof(&mut self) -> bool {
        let skips = self.text_format().characters.no_proof != Some(true);
        self.change_characters("Do Not Check Spelling", |own, _| own.no_proof = Some(skips))
    }

    /// The languages of the texts of the slides and of what is selected, in the order of their names.
    pub fn languages(&self) -> Vec<SmallStr> {
        let mut found: Vec<SmallStr> = self.text_format().characters.language.into_iter().collect();
        for sheet in self.searched(&FindOptions::default()) {
            let Some(sheet) = self.document().sheet(sheet) else { continue };
            for (_, text) in texts(&sheet) {
                let runs = text.paragraphs.iter().flat_map(|paragraph| &paragraph.runs);
                for language in runs.filter_map(|run| run.properties.language.as_ref()) {
                    if !found.contains(language) {
                        found.push(language.clone());
                    }
                }
            }
        }
        found.sort();
        found
    }

    /// Selects a text on any sheet.
    pub fn select_text_at(&mut self, view: SheetRef, place: TextPlace, range: TextRange) {
        self.set_view(view);
        self.select(Selection::text(place, TextSelection::range(range)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_drawingml::text::TextBody;

    fn proof(body: &TextBody) -> Vec<ProofText> {
        let mut found = Vec::new();
        let place = TextPlace { shape: 1, cell: None };
        for (number, paragraph) in body.paragraphs.iter().enumerate() {
            parts(place, number, paragraph, &mut |text| found.push(text));
        }
        found
    }

    #[test]
    fn languages_are_apart_and_what_is_not_checked_is_blank() {
        let mut body = TextBody::new("One deux \u{1F600}trois 4\n\nlast");
        let at = |offset| TextPosition::new(0, offset);
        body.change_characters(TextRange::new(at(4), at(16)), |own| own.language = Some("fr-FR".into()));
        body.change_characters(TextRange::new(at(11), at(16)), |own| own.no_proof = Some(true));
        let found: Vec<_> = proof(&body)
            .into_iter()
            .map(|text| (text.paragraph, text.start, text.text(0..text.units.len()), text.language))
            .collect();
        let french = Some("fr-FR".into());
        assert_eq!(found[0], (0, 0, "One ".into(), None));
        assert_eq!(found[1], (0, 4, "deux \u{1F600}     ".into(), french));
        assert_eq!(found[2], (0, 16, " 4".into(), None));
        assert_eq!(found[3], (2, 0, "last".into(), None));
    }

    #[test]
    fn a_word_that_is_there_twice_is_found() {
        let text = &proof(&TextBody::new("The the cat sat on on, on 5 5 \u{1F600} Über über that, that"))[0];
        let words: Vec<String> = text.repeated_words().into_iter().map(|place| text.text(place)).collect();
        assert_eq!(words, ["the", "on", "über"]);
        assert_eq!(text.range(4..7).start, TextPosition::new(0, 4));
    }
}
