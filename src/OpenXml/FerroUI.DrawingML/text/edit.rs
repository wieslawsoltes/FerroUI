//! Changes of a text: typing, deleting, formatting, and taking parts out and putting them in.

use super::{CharacterProperties, Paragraph, ParagraphProperties, Run, RunContent, TextBody};
use ferroui_rendering_contracts::media::text_formatting::unicode::GraphemeEnumerator;
use std::ops::Range;
use std::sync::Arc;

/// A place between two characters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextPosition {
    pub paragraph: usize,
    /// In UTF-16 units.
    pub offset: usize,
}

impl TextPosition {
    pub fn new(paragraph: usize, offset: usize) -> Self {
        Self { paragraph, offset }
    }
}

/// What is between two places, the first one before the second one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextRange {
    pub start: TextPosition,
    pub end: TextPosition,
}

impl TextRange {
    /// The range between two places in any order.
    pub fn new(a: TextPosition, b: TextPosition) -> Self {
        Self { start: a.min(b), end: a.max(b) }
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }
}

/// The byte offset of a UTF-16 offset in a text. An offset in the middle of a character is the one
/// behind it.
fn byte_offset(text: &str, units: usize) -> usize {
    let mut count = 0;
    for (index, character) in text.char_indices() {
        if count >= units {
            return index;
        }
        count += character.len_utf16();
    }
    text.len()
}

impl Run {
    /// Cuts the run at an offset in it. What is not text has no inside.
    fn split(&self, offset: usize) -> (Run, Run) {
        let (before, after) = self.text.split_at(byte_offset(&self.text, offset));
        let part = |text: &str| Run { text: text.into(), ..self.clone() };
        (part(before), part(after))
    }

    /// The properties of text that is typed beside the run.
    fn properties_beside(&self) -> Arc<CharacterProperties> {
        let mut properties = Arc::clone(&self.properties);
        if matches!(self.content, RunContent::Other(_)) {
            // The font and the style of an equation are only for what is in it.
            let own = Arc::make_mut(&mut properties);
            (own.latin, own.italic) = (None, None);
        }
        properties
    }
}

impl Paragraph {
    /// Cuts the runs at an offset and gives the index of the run behind it. An offset in a field is
    /// moved behind the field.
    fn cut(&mut self, offset: usize) -> usize {
        let mut start = 0;
        for index in 0..self.runs.len() {
            if offset <= start {
                return index;
            }
            let length = self.runs[index].len();
            if offset < start + length {
                if self.runs[index].content != RunContent::Text {
                    return index + 1;
                }
                let (before, after) = self.runs[index].split(offset - start);
                self.runs.splice(index..=index, [before, after]);
                return index + 1;
            }
            start += length;
        }
        self.runs.len()
    }

    /// Joins neighbours with the same properties and lets go of empty ones.
    fn join_runs(&mut self) {
        let mut joined: Vec<Run> = Vec::with_capacity(self.runs.len());
        for run in self.runs.drain(..) {
            if run.content != RunContent::Text {
                joined.push(run);
                continue;
            }
            if run.text.is_empty() {
                continue;
            }
            match joined.last_mut() {
                Some(last) if last.content == RunContent::Text && last.properties == run.properties => {
                    last.text = [&*last.text, &*run.text].concat().into();
                }
                _ => joined.push(run),
            }
        }
        self.runs = joined;
    }

    /// The properties that text typed at an offset takes: those of the character before it, at the
    /// start of the paragraph those of the first one.
    pub fn properties_at(&self, offset: usize) -> Arc<CharacterProperties> {
        let mut start = 0;
        for run in &self.runs {
            start += run.len();
            if offset <= start && !run.is_empty() {
                return run.properties_beside();
            }
        }
        self.runs.last().map(Run::properties_beside).or_else(|| self.end.clone()).unwrap_or_default()
    }

    /// The part between two offsets. The paragraph properties stay with it.
    pub fn slice(&self, range: Range<usize>) -> Paragraph {
        let mut part = self.clone();
        let end = part.cut(range.end);
        part.runs.truncate(end);
        let start = part.cut(range.start);
        part.runs.drain(..start);
        part
    }

    /// Changes the properties of the characters between two offsets.
    fn change_characters(&mut self, range: Range<usize>, change: &mut dyn FnMut(&mut CharacterProperties)) {
        let end = self.cut(range.end);
        let count = self.runs.len();
        let start = self.cut(range.start);
        let end = end + self.runs.len() - count;
        for run in &mut self.runs[start..end.max(start)] {
            run.change(change);
        }
        self.join_runs();
    }

    fn change_end(&mut self, change: &mut dyn FnMut(&mut CharacterProperties)) {
        let end = self.end.get_or_insert_with(|| {
            let mut properties = self.runs.last().map(|run| Arc::clone(&run.properties)).unwrap_or_default();
            if properties.click.is_some() || properties.hover.is_some() {
                let properties = Arc::make_mut(&mut properties);
                (properties.click, properties.hover) = (None, None);
            }
            properties
        });
        change(Arc::make_mut(end));
    }

    /// The offsets of the places for a caret, from the start of the paragraph to its end.
    fn carets(&self) -> Vec<usize> {
        let text: Vec<u16> = self.text().encode_utf16().collect();
        let mut carets = vec![0];
        let mut at = 0;
        let mut graphemes = GraphemeEnumerator::new(&text);
        while let Some(grapheme) = graphemes.move_next() {
            at += grapheme.length();
            carets.push(at);
        }
        carets
    }
}

/// What separates words.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CharacterClass {
    Space,
    Word,
    Punctuation,
    /// Each one is a word, as a rule.
    Ideograph,
}

fn class(character: char) -> CharacterClass {
    match character {
        _ if character.is_whitespace() => CharacterClass::Space,
        '\u{2E80}'..='\u{2FFF}' | '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}' => {
            CharacterClass::Ideograph
        }
        _ if character.is_alphanumeric() || matches!(character, '_' | '\'' | '’') => CharacterClass::Word,
        _ => CharacterClass::Punctuation,
    }
}

impl TextBody {
    pub fn start(&self) -> TextPosition {
        TextPosition::default()
    }

    pub fn end(&self) -> TextPosition {
        let last = self.paragraphs.len() - 1;
        TextPosition::new(last, self.paragraphs[last].len())
    }

    pub fn all(&self) -> TextRange {
        TextRange { start: self.start(), end: self.end() }
    }

    /// The nearest place that exists.
    pub fn clamp(&self, position: TextPosition) -> TextPosition {
        if position.paragraph >= self.paragraphs.len() {
            return self.end();
        }
        TextPosition { offset: position.offset.min(self.paragraphs[position.paragraph].len()), ..position }
    }

    fn clamp_range(&self, range: TextRange) -> TextRange {
        TextRange::new(self.clamp(range.start), self.clamp(range.end))
    }

    /// The paragraphs a range touches. One whose start is the end of the range is not touched.
    pub fn paragraphs_in(&self, range: TextRange) -> Range<usize> {
        let range = self.clamp_range(range);
        let ends_at_start = range.end.offset == 0 && range.end.paragraph > range.start.paragraph;
        range.start.paragraph..range.end.paragraph + usize::from(!ends_at_start)
    }

    /// The place behind the next character, or before the previous one.
    pub fn next_caret(&self, position: TextPosition, forward: bool) -> TextPosition {
        let position = self.clamp(position);
        let carets = self.paragraphs[position.paragraph].carets();
        if forward {
            if let Some(next) = carets.iter().find(|caret| **caret > position.offset) {
                return TextPosition { offset: *next, ..position };
            }
            if position.paragraph + 1 < self.paragraphs.len() {
                return TextPosition::new(position.paragraph + 1, 0);
            }
        } else {
            if let Some(previous) = carets.iter().rev().find(|caret| **caret < position.offset) {
                return TextPosition { offset: *previous, ..position };
            }
            if let Some(previous) = position.paragraph.checked_sub(1) {
                return TextPosition::new(previous, self.paragraphs[previous].len());
            }
        }
        position
    }

    /// The characters of a paragraph with their offsets.
    fn characters(&self, paragraph: usize) -> Vec<(usize, char)> {
        let mut at = 0;
        let text = self.paragraphs[paragraph].text();
        text.chars()
            .map(|character| {
                let start = at;
                at += character.len_utf16();
                (start, character)
            })
            .collect()
    }

    /// The start of the next word, or the start of this one or of the one before.
    pub fn next_word(&self, position: TextPosition, forward: bool) -> TextPosition {
        let position = self.clamp(position);
        let characters = self.characters(position.paragraph);
        let length = self.paragraphs[position.paragraph].len();
        if forward {
            if position.offset >= length {
                return self.next_caret(position, true);
            }
            let mut rest = characters.iter().skip_while(|(at, _)| *at < position.offset).peekable();
            let first = rest.peek().map_or(CharacterClass::Space, |(_, character)| class(*character));
            if first == CharacterClass::Ideograph {
                rest.next();
            } else {
                while rest.next_if(|(_, character)| class(*character) == first).is_some() {}
            }
            while rest.next_if(|(_, character)| class(*character) == CharacterClass::Space).is_some() {}
            TextPosition { offset: rest.peek().map_or(length, |(at, _)| *at), ..position }
        } else {
            if position.offset == 0 {
                return self.next_caret(position, false);
            }
            let mut rest = characters.iter().rev().skip_while(|(at, _)| *at >= position.offset).peekable();
            let mut start = position.offset;
            while let Some((at, _)) = rest.next_if(|(_, character)| class(*character) == CharacterClass::Space) {
                start = *at;
            }
            if let Some((at, character)) = rest.next() {
                start = *at;
                let first = class(*character);
                let is_same = |character| first != CharacterClass::Ideograph && class(character) == first;
                while let Some((at, _)) = rest.next_if(|(_, character)| is_same(*character)) {
                    start = *at;
                }
            }
            TextPosition { offset: start, ..position }
        }
    }

    /// The word at a place, or the spaces or the punctuation there.
    pub fn word_at(&self, position: TextPosition) -> TextRange {
        let position = self.clamp(position);
        let characters = self.characters(position.paragraph);
        let length = self.paragraphs[position.paragraph].len();
        let index = characters.partition_point(|(at, _)| *at <= position.offset).saturating_sub(1);
        // Behind the last character of a word, the word is meant.
        let index = match characters.get(index) {
            Some((at, character))
                if *at == position.offset && index > 0 && class(*character) != CharacterClass::Word =>
            {
                if class(characters[index - 1].1) == CharacterClass::Word {
                    index - 1
                } else {
                    index
                }
            }
            Some(_) => index,
            None => return TextRange { start: position, end: position },
        };
        let kind = class(characters[index].1);
        let same = |(_, character): &&(usize, char)| class(*character) == kind && kind != CharacterClass::Ideograph;
        let before = characters[..index].iter().rev().take_while(same).count();
        let after = characters[index + 1..].iter().take_while(same).count();
        let at = |index: usize| characters.get(index).map_or(length, |(at, _)| *at);
        TextRange {
            start: TextPosition { offset: at(index - before), ..position },
            end: TextPosition { offset: at(index + 1 + after), ..position },
        }
    }

    /// Deletes a range and gives the place where it was. Paragraphs that are joined take the
    /// properties of the first one.
    pub fn delete(&mut self, range: TextRange) -> TextPosition {
        let TextRange { start, end } = self.clamp_range(range);
        if start == end {
            return start;
        }
        let mut last = Paragraph::clone(&self.paragraphs[end.paragraph]);
        let cut = last.cut(end.offset);
        let rest = last.runs.split_off(cut);
        let first = Arc::make_mut(&mut self.paragraphs[start.paragraph]);
        // A paragraph that loses its text keeps the look of it.
        let removed = first.properties_at(start.offset + 1);
        let cut = first.cut(start.offset);
        first.runs.truncate(cut);
        first.runs.extend(rest);
        if end.paragraph > start.paragraph {
            first.end = last.end;
        }
        first.join_runs();
        if first.runs.is_empty() {
            let mut properties = removed;
            if properties.click.is_some() || properties.hover.is_some() {
                let properties = Arc::make_mut(&mut properties);
                (properties.click, properties.hover) = (None, None);
            }
            first.end = Some(properties);
        }
        self.paragraphs.drain(start.paragraph + 1..=end.paragraph);
        // The start can have moved behind a field that was cut.
        self.clamp(start)
    }

    /// Puts text at a place and gives the place behind it. A line feed begins a paragraph and a
    /// vertical tab a line. The text takes `properties`, or those of the text around it.
    pub fn insert(
        &mut self,
        position: TextPosition,
        text: &str,
        properties: Option<Arc<CharacterProperties>>,
    ) -> TextPosition {
        let mut position = self.clamp(position);
        let properties = properties.unwrap_or_else(|| {
            let paragraph = &self.paragraphs[position.paragraph];
            let mut properties = paragraph.properties_at(position.offset);
            // Text typed at the end of a link does not belong to it.
            let goes_on = position.offset < paragraph.len()
                && paragraph.properties_at(position.offset + 1).click == properties.click
                && position.offset > 0;
            if properties.click.is_some() && !goes_on {
                Arc::make_mut(&mut properties).click = None;
            }
            properties
        });
        for (index, line) in text.replace("\r\n", "\n").split(['\n', '\r', '\u{2029}']).enumerate() {
            if index > 0 {
                position = self.split(position);
            }
            if line.is_empty() {
                continue;
            }
            let paragraph = Arc::make_mut(&mut self.paragraphs[position.paragraph]);
            let at = paragraph.cut(position.offset);
            let before: usize = paragraph.runs[..at].iter().map(Run::len).sum();
            let mut runs = Vec::new();
            for (index, piece) in line.split(['\u{B}', '\u{2028}']).enumerate() {
                if index > 0 {
                    runs.push(Run::line_break(Arc::clone(&properties)));
                }
                // Other control characters are not allowed in the markup.
                let piece: String =
                    piece.chars().filter(|character| *character == '\t' || !character.is_control()).collect();
                if !piece.is_empty() {
                    runs.push(Run::text(&piece, Arc::clone(&properties)));
                }
            }
            position.offset = before + runs.iter().map(Run::len).sum::<usize>();
            paragraph.runs.splice(at..at, runs);
            paragraph.join_runs();
        }
        position
    }

    /// Cuts the paragraph at a place in two and gives the start of the second one.
    pub fn split(&mut self, position: TextPosition) -> TextPosition {
        let position = self.clamp(position);
        let first = Arc::make_mut(&mut self.paragraphs[position.paragraph]);
        let typed = first.properties_at(position.offset);
        let cut = first.cut(position.offset);
        let mut second = Paragraph {
            properties: Arc::clone(&first.properties),
            runs: first.runs.split_off(cut),
            end: first.end.clone(),
        };
        let without_link = |mut properties: Arc<CharacterProperties>| {
            if properties.click.is_some() || properties.hover.is_some() {
                let properties = Arc::make_mut(&mut properties);
                (properties.click, properties.hover) = (None, None);
            }
            properties
        };
        if second.runs.is_empty() {
            second.end = Some(without_link(Arc::clone(&typed)));
        }
        if first.runs.is_empty() {
            first.end = Some(without_link(typed));
        }
        self.paragraphs.insert(position.paragraph + 1, Arc::new(second));
        TextPosition::new(position.paragraph + 1, 0)
    }

    /// The paragraphs of a range, the first and the last one cut.
    pub fn slice(&self, range: TextRange) -> Vec<Arc<Paragraph>> {
        let TextRange { start, end } = self.clamp_range(range);
        (start.paragraph..=end.paragraph)
            .map(|index| {
                let paragraph = &self.paragraphs[index];
                let from = if index == start.paragraph { start.offset } else { 0 };
                let to = if index == end.paragraph { end.offset } else { paragraph.len() };
                if from == 0 && to == paragraph.len() {
                    Arc::clone(paragraph)
                } else {
                    Arc::new(paragraph.slice(from..to))
                }
            })
            .collect()
    }

    /// The text of a range, a line for each paragraph.
    pub fn text_in(&self, range: TextRange) -> String {
        self.slice(range).iter().map(|paragraph| paragraph.text()).collect::<Vec<_>>().join("\n")
    }

    /// Replaces the text by another one, as an edit in a plain text box: what both have in common
    /// stays as it is, with its look. Says whether anything is different.
    pub fn set_text(&mut self, text: &str) -> bool {
        let old = self.text_in(self.all());
        if old == text {
            return false;
        }
        let common = |one: &mut dyn Iterator<Item = (char, char)>| -> usize {
            one.take_while(|(old, new)| old == new).map(|(old, _)| old.len_utf8()).sum()
        };
        let start = common(&mut old.chars().zip(text.chars()));
        let end = common(&mut old[start..].chars().rev().zip(text[start..].chars().rev()));
        let place = |bytes: usize| {
            let before = &old[..bytes];
            let line = before.rfind('\n').map_or(0, |at| at + 1);
            TextPosition::new(before.matches('\n').count(), before[line..].encode_utf16().count())
        };
        let (from, to) = (place(start), place(old.len() - end));
        let at = self.delete(TextRange::new(from, to));
        self.insert(at, &text[start..text.len() - end], None);
        true
    }

    /// Puts paragraphs at a place and gives the place behind them. The first one joins the text
    /// before it and the last one the text behind it.
    pub fn insert_paragraphs(&mut self, position: TextPosition, paragraphs: &[Arc<Paragraph>]) -> TextPosition {
        let position = self.clamp(position);
        let Some((first, others)) = paragraphs.split_first() else { return position };
        let insert = |target: &mut Arc<Paragraph>, offset: usize, runs: &[Run]| {
            let target = Arc::make_mut(target);
            let at = target.cut(offset);
            let before: usize = target.runs[..at].iter().map(Run::len).sum();
            target.runs.splice(at..at, runs.iter().cloned());
            target.join_runs();
            before + runs.iter().map(Run::len).sum::<usize>()
        };
        let Some((last, middle)) = others.split_last() else {
            let offset = insert(&mut self.paragraphs[position.paragraph], position.offset, &first.runs);
            return TextPosition { offset, ..position };
        };
        let is_empty = self.paragraphs[position.paragraph].is_empty();
        let next = self.split(position);
        insert(&mut self.paragraphs[position.paragraph], position.offset, &first.runs);
        if is_empty {
            Arc::make_mut(&mut self.paragraphs[position.paragraph]).properties = Arc::clone(&first.properties);
        }
        let offset = insert(&mut self.paragraphs[next.paragraph], 0, &last.runs);
        if self.paragraphs[next.paragraph].len() == offset {
            Arc::make_mut(&mut self.paragraphs[next.paragraph]).properties = Arc::clone(&last.properties);
        }
        self.paragraphs.splice(next.paragraph..next.paragraph, middle.iter().cloned());
        TextPosition::new(next.paragraph + middle.len(), offset)
    }

    /// Changes the properties of the characters of a range. The end of a paragraph belongs to the
    /// range when the range goes on behind it or holds the whole paragraph.
    pub fn change_characters(&mut self, range: TextRange, mut change: impl FnMut(&mut CharacterProperties)) {
        let TextRange { start, end } = self.clamp_range(range);
        let paragraphs = self.paragraphs.iter_mut().enumerate().take(end.paragraph + 1).skip(start.paragraph);
        for (index, paragraph) in paragraphs {
            let paragraph = Arc::make_mut(paragraph);
            let length = paragraph.len();
            let from = if index == start.paragraph { start.offset } else { 0 };
            let to = if index == end.paragraph { end.offset } else { length };
            if index < end.paragraph || (from == 0 && to == length) {
                paragraph.change_end(&mut change);
            }
            if from < to {
                paragraph.change_characters(from..to, &mut change);
            }
        }
    }

    /// Gives the characters of a range what `properties` says.
    pub fn format_characters(&mut self, range: TextRange, properties: &CharacterProperties) {
        self.change_characters(range, |own| own.apply(properties));
    }

    /// Replaces the characters of a range one by one. `map` gets each one and the one before it in its
    /// paragraph. Fields keep their text.
    pub fn map_characters(&mut self, range: TextRange, mut map: impl FnMut(Option<char>, char) -> char) {
        let TextRange { start, end } = self.clamp_range(range);
        let paragraphs = self.paragraphs.iter_mut().enumerate().take(end.paragraph + 1).skip(start.paragraph);
        for (index, paragraph) in paragraphs {
            let paragraph = Arc::make_mut(paragraph);
            let length = paragraph.len();
            let from = if index == start.paragraph { start.offset } else { 0 };
            let to = if index == end.paragraph { end.offset } else { length };
            let (mut at, mut before) = (0, None);
            for run in &mut paragraph.runs {
                if run.content != RunContent::Text {
                    at += run.len();
                    before = None;
                    continue;
                }
                let mapped: String = run
                    .text
                    .chars()
                    .map(|character| {
                        let place = at;
                        at += character.len_utf16();
                        let result = match (from..to).contains(&place) {
                            true => map(before, character),
                            false => character,
                        };
                        before = Some(result);
                        // Offsets stay what they are.
                        if result.len_utf16() == character.len_utf16() {
                            result
                        } else {
                            character
                        }
                    })
                    .collect();
                if *mapped != *run.text {
                    run.text = mapped.into();
                }
            }
        }
    }

    /// Changes the properties of the paragraphs a range touches.
    pub fn change_paragraphs(&mut self, range: TextRange, mut change: impl FnMut(&mut ParagraphProperties)) {
        for index in self.paragraphs_in(range) {
            change(Arc::make_mut(&mut Arc::make_mut(&mut self.paragraphs[index]).properties));
        }
    }

    /// The properties of the runs a range touches, with the lengths they have in it. An empty range
    /// gives those that typed text takes.
    pub fn characters_in(&self, range: TextRange) -> Vec<(usize, usize, Arc<CharacterProperties>)> {
        let range = self.clamp_range(range);
        if range.is_empty() {
            let paragraph = range.start.paragraph;
            return vec![(paragraph, 0, self.paragraphs[paragraph].properties_at(range.start.offset))];
        }
        let mut result = Vec::new();
        for (index, paragraph) in self.slice(range).iter().enumerate() {
            let number = range.start.paragraph + index;
            if paragraph.is_empty() {
                result.push((number, 0, self.paragraphs[number].end.clone().unwrap_or_default()));
            }
            result.extend(paragraph.runs.iter().map(|run| (number, run.len(), Arc::clone(&run.properties))));
        }
        result
    }

    /// The places of a text, from the start. Without `match_case` the case of letters that have one
    /// does not matter.
    pub fn find(&self, needle: &str, match_case: bool, whole_words: bool) -> Vec<TextRange> {
        let fold = |character: char| {
            let mut lower = character.to_lowercase();
            match (match_case, lower.next(), lower.next()) {
                (false, Some(lower), None) => lower,
                _ => character,
            }
        };
        let needle: Vec<char> = needle.chars().map(fold).collect();
        let mut found = Vec::new();
        if needle.is_empty() {
            return found;
        }
        for index in 0..self.paragraphs.len() {
            let characters = self.characters(index);
            let length = self.paragraphs[index].len();
            let is_word = |at: Option<usize>| {
                at.and_then(|at| characters.get(at)).is_some_and(|c| class(c.1) == CharacterClass::Word)
            };
            let mut at = 0;
            while at + needle.len() <= characters.len() {
                let end = at + needle.len();
                let matches = characters[at..end].iter().zip(&needle).all(|((_, a), b)| fold(*a) == *b)
                    && !(whole_words && (is_word(at.checked_sub(1)) || is_word(Some(end))));
                if matches {
                    let offset = |index: usize| characters.get(index).map_or(length, |(at, _)| *at);
                    found.push(TextRange {
                        start: TextPosition::new(index, offset(at)),
                        end: TextPosition::new(index, offset(end)),
                    });
                    at = end;
                } else {
                    at += 1;
                }
            }
        }
        found
    }
}
