//! Capitals and small letters.

use super::shape_text::Looks;
use super::{Action, Editor};
use crate::content::*;
use crate::TextRange;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Case {
    /// A capital at the start of each sentence.
    Sentence,
    Lower,
    Upper,
    /// A capital at the start of each word.
    Title,
    /// Capitals become small letters and the other way round.
    Toggle,
}

impl Editor {
    /// Changes the capitals of the selected text.
    pub fn change_case(&mut self, case: Case) -> bool {
        let in_shapes = self.in_shapes(Looks::Characters, Action::Format, &mut |editor| {
            editor.change_case(case)
        });
        if let Some(is_done) = in_shapes {
            return is_done;
        }
        let ranges = self.selection.ranges(&self.document);
        if self.selection.is_caret() || !ranges.iter().all(|range| self.can_edit(range)) {
            return false;
        }
        self.change(Action::Format, |editor| {
            for range in &ranges {
                editor.change_case_of(range, case);
            }
        });
        true
    }

    /// The case that follows the one of the selected text: small letters, words with capitals,
    /// capitals.
    pub fn next_case(&self) -> Case {
        let shapes = self.shape_stories(Looks::Characters);
        let text: String = if shapes.is_empty() {
            let ranges = self.selection.ranges(&self.document);
            let texts = ranges.iter().map(|range| self.document.text_of(range));
            texts.collect()
        } else {
            let stories = shapes.iter().filter_map(|id| self.document.story(*id));
            stories.map(|story| story.plain_text()).collect()
        };
        let has = |test: fn(char) -> bool| text.chars().any(test);
        match (has(char::is_uppercase), has(char::is_lowercase)) {
            (false, _) => {
                let sentence = text.contains(['.', '!', '?']);
                if sentence {
                    Case::Sentence
                } else {
                    Case::Title
                }
            }
            (true, true) => Case::Upper,
            (true, false) => Case::Lower,
        }
    }

    fn change_case_of(&mut self, range: &TextRange, case: Case) {
        let story = range.start.story;
        let Some(content) = self.document.story(story).cloned() else {
            return;
        };
        for (path, paragraph) in content.paragraphs(&range.start.path, &range.end.path) {
            let Some((from, to, _)) = range.in_paragraph(&path, paragraph.len()) else {
                continue;
            };
            let mut text = paragraph.text.clone();
            let mut starts = true;
            let mut after_stop = true;
            for (start, run) in paragraph.spans() {
                if !matches!(run.content, Content::Text) {
                    continue;
                }
                let end = start + run.length as usize;
                for (at, unit) in (start..).zip(&mut text[start..end]) {
                    let Some(letter) = char::from_u32(u32::from(*unit)) else {
                        continue;
                    };
                    let is_letter = letter.is_alphanumeric();
                    if (from..to).contains(&at) {
                        let upper = match case {
                            Case::Upper => true,
                            Case::Lower => false,
                            Case::Title => starts,
                            Case::Sentence => after_stop,
                            Case::Toggle => letter.is_lowercase(),
                        };
                        *unit = with_case(letter, upper);
                    }
                    if is_letter {
                        after_stop = false;
                    } else if matches!(letter, '.' | '!' | '?' | '\u{2026}') {
                        after_stop = true;
                    }
                    starts = !is_letter && !matches!(letter, '\'' | '\u{2019}');
                }
            }
            if text != paragraph.text {
                self.update_paragraph(story, &path, |paragraph| paragraph.text = text);
            }
        }
    }
}

/// A letter as a capital or a small one, where that is one letter too.
fn with_case(letter: char, upper: bool) -> u16 {
    let changed = if upper {
        let mut all = letter.to_uppercase();
        (all.len() == 1).then(|| all.next()).flatten()
    } else {
        let mut all = letter.to_lowercase();
        (all.len() == 1).then(|| all.next()).flatten()
    };
    changed
        .and_then(|changed| u16::try_from(changed as u32).ok())
        .unwrap_or(letter as u16)
}
