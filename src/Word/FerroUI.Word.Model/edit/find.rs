//! Finding and replacing text and formatting.

use super::{Action, Editor, Fragment, Selection};
use crate::content::*;
use crate::pattern::{self, Match, NewPart, Pattern, PatternError};
use crate::props::*;
use crate::resolve::Resolver;
use crate::{chars, Document, Path, Position, TextRange};
use std::sync::Arc;

/// What to look for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    /// The text, with codes such as `^p` for a paragraph mark. Without any text the formatting
    /// alone is looked for.
    pub text: String,
    pub match_case: bool,
    pub whole_words: bool,
    /// The text is a pattern: `?`, `*`, `[a-z]`, `{2,}`, `(…)`, `<` and `>`.
    pub wildcards: bool,
    /// English words that sound like the text.
    pub sounds_like: bool,
    /// All forms of an English word.
    pub word_forms: bool,
    pub prefix: bool,
    pub suffix: bool,
    pub ignore_punctuation: bool,
    pub ignore_space: bool,
    /// Also text that is hidden, and the codes of fields.
    pub hidden: bool,
    /// Formatting that the text has, from styles or its own.
    pub run: RunProps,
    /// Formatting that its paragraphs have.
    pub paragraph: ParagraphProps,
}

/// What a match is replaced with.
#[derive(Clone, Debug, Default)]
pub struct Replacement {
    /// The text, with codes: `^&` for what was found, `^p` for a paragraph mark, `^c` for the
    /// clipboard, `\1` for a group of a pattern.
    pub text: String,
    /// Formatting for the new text. With no text and some formatting the text stays and gets it.
    pub run: RunProps,
    /// Formatting for the paragraphs the text is in.
    pub paragraph: ParagraphProps,
    /// The content for `^c`.
    pub clipboard: Option<Fragment>,
}

/// A match that [`Editor::find`] went to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub range: TextRange,
    /// The search went over the end of the document and began again.
    pub wrapped: bool,
}

/// The matches in the stories of a document, for one version of it.
#[derive(Debug)]
pub(super) struct Matches {
    version: u64,
    search: Search,
    stories: Vec<(StoryId, Arc<[TextRange]>)>,
}

impl Search {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// Whether there is nothing to look for.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.run.is_empty() && self.paragraph.is_empty()
    }

    fn compiled(&self) -> Result<Option<Pattern>, PatternError> {
        if self.text.is_empty() || self.by_words() {
            return Ok(None);
        }
        Pattern::new(&self.text, self.wildcards, self.folds()).map(Some)
    }

    fn by_words(&self) -> bool {
        !self.wildcards && (self.sounds_like || self.word_forms) && !self.text.is_empty()
    }

    fn folds(&self) -> bool {
        !self.match_case && !self.wildcards
    }
}

/// The text of a story as one piece, with the places its units come from.
struct Flat {
    units: Vec<u16>,
    paths: Vec<Path>,
    /// Where a part without gaps starts, with the index of its way and its offset there.
    parts: Vec<(usize, u32, u32)>,
}

impl Flat {
    fn add(&mut self, offset: usize, units: impl Iterator<Item = u16>) {
        let path = self.paths.len() as u32 - 1;
        let start = self.units.len();
        let fits = self.parts.last().is_some_and(|(flat, own, first)| {
            *own == path && *first as usize + (start - flat) == offset
        });
        if !fits {
            self.parts.push((start, path, offset as u32));
        }
        self.units.extend(units);
    }

    /// Puts a unit between parts that have nothing to do with each other.
    fn divide(&mut self) {
        if !matches!(self.units.last(), None | Some(&pattern::GAP)) {
            self.units.push(pattern::GAP);
            // What follows starts a part of its own.
            self.parts.push((self.units.len() - 1, u32::MAX, 0));
        }
    }

    fn place(&self, story: StoryId, flat: usize) -> Position {
        let index = self.parts.partition_point(|(start, ..)| *start <= flat);
        let (start, path, offset) = self.parts[index.saturating_sub(1)];
        let path = self.paths.get(path as usize).cloned().unwrap_or_default();
        Position::new(story, path, offset as usize + flat - start)
    }
}

impl Document {
    /// The stories that the document shows, in the order of reading: the text, notes, headers
    /// and footers, comments, each followed by the text boxes in it.
    pub fn shown_stories(&self) -> Vec<StoryId> {
        let mut found = Vec::new();
        self.add_story_with_boxes(StoryId::BODY, &mut found);
        for notes in [&self.footnotes, &self.endnotes] {
            for note in notes.iter().filter(|note| note.separator.is_none()) {
                self.add_story_with_boxes(note.story, &mut found);
            }
        }
        for (_, section) in self.sections() {
            for header in section.headers.iter().flatten() {
                self.add_story_with_boxes(header.story, &mut found);
            }
        }
        for comment in self.comments.iter() {
            self.add_story_with_boxes(comment.story, &mut found);
        }
        found
    }

    /// A story, and the text boxes in it.
    pub fn with_boxes(&self, story: StoryId) -> Vec<StoryId> {
        let mut found = Vec::new();
        self.add_story_with_boxes(story, &mut found);
        found
    }

    fn add_story_with_boxes(&self, id: StoryId, found: &mut Vec<StoryId>) {
        let Some(story) = self.story(id).filter(|_| !found.contains(&id)) else {
            return;
        };
        found.push(id);
        let mut boxes = Vec::new();
        story.visit_paragraphs(&mut |paragraph| {
            for run in &paragraph.runs {
                if let Some(Object::Drawing(drawing)) = run.content.object().map(|object| &**object)
                {
                    boxes.extend_from_slice(&drawing.stories);
                }
            }
        });
        for story in boxes {
            self.add_story_with_boxes(story, found);
        }
    }
}

/// Whether properties are as a search wants them.
fn has_run(wanted: &RunProps, own: &RunProps, resolved: &RunProps, resolver: &Resolver) -> bool {
    let mut looks = RunProps::usual();
    looks.apply(resolved);
    let mut plain = wanted.clone();
    plain.style = None;
    for (wanted, own) in [
        (&mut plain.font_ascii, &mut looks.font_ascii),
        (&mut plain.font_high_ansi, &mut looks.font_high_ansi),
        (&mut plain.font_east_asia, &mut looks.font_east_asia),
        (&mut plain.font_complex, &mut looks.font_complex),
    ] {
        let is_same = match (&*wanted, &*own) {
            (Some(FontRef::Name(_)), Some(font)) => wanted
                .as_ref()
                .is_some_and(|name| *resolver.font(name) == *resolver.font(font)),
            _ => false,
        };
        if is_same {
            own.clone_from(wanted);
        }
    }
    let styled = wanted.style.is_none() || wanted.style == own.style;
    styled && plain.without(&looks).is_empty()
}

fn has_paragraph(
    wanted: &ParagraphProps,
    own: &ParagraphProps,
    resolved: &ParagraphProps,
    resolver: &Resolver,
) -> bool {
    let mut looks = ParagraphProps::usual();
    looks.apply(resolved);
    let mut plain = wanted.clone();
    plain.style = None;
    let styled = wanted
        .style
        .as_ref()
        .is_none_or(|style| style == resolver.paragraph_style(own));
    styled && plain.without(&looks).is_empty()
}

/// The text of a story that a search looks at.
fn flat(story: &Story, search: &Search, pattern: Option<&Pattern>, resolver: &Resolver) -> Flat {
    let names = |unit: u16| pattern.is_some_and(|pattern| pattern.names(unit));
    let (fields, soft, comments) = (
        names(chars::FIELD_BEGIN),
        names(chars::SOFT_HYPHEN),
        names(chars::COMMENT),
    );
    let mut text = Flat {
        units: Vec::new(),
        paths: Vec::new(),
        parts: Vec::new(),
    };
    let by_run = !search.run.is_empty();
    let skips = |unit: u16| {
        (unit == chars::SOFT_HYPHEN && !soft)
            || (search.ignore_space && pattern::is_space(unit))
            || (search.ignore_punctuation
                && char::from_u32(u32::from(unit)).is_some_and(is_punctuation))
    };
    let (any_skips, mut next) = (
        !soft || search.ignore_space || search.ignore_punctuation,
        Some(story.first()),
    );
    while let Some(path) = next {
        next = story.next(&path);
        let Some(paragraph) = story.paragraph(&path) else {
            continue;
        };
        let format = (by_run || !search.hidden || !search.paragraph.is_empty())
            .then(|| resolver.paragraph_in(story, &path));
        text.paths.push(path.clone());
        if let Some(format) = &format {
            let wanted = &search.paragraph;
            if !wanted.is_empty()
                && !has_paragraph(wanted, &paragraph.props, &format.props, resolver)
            {
                text.divide();
                continue;
            }
        }
        let shown = |props: &Arc<RunProps>| {
            let Some(format) = &format else { return true };
            if !by_run && props.is_empty() && paragraph.runs.len() == 1 {
                return true;
            }
            let looks = resolver.run(props, format);
            (search.hidden || looks.vanish != Some(true))
                && (!by_run || has_run(&search.run, props, &looks, resolver))
        };
        let mut codes = 0_usize;
        for (start, run) in paragraph.spans() {
            let end = start + run.length as usize;
            let unit = match &run.content {
                Content::Code if !search.hidden => continue,
                Content::Object(object) => match &**object {
                    Object::FieldBegin(_) => {
                        codes += 1;
                        if !fields {
                            continue;
                        }
                        chars::FIELD_BEGIN
                    }
                    Object::FieldSeparator | Object::FieldEnd => {
                        codes = codes.saturating_sub(1);
                        continue;
                    }
                    Object::Comment { .. } if !comments => continue,
                    Object::Drawing(_) => pattern::GRAPHIC,
                    Object::Symbol { unit, .. } => *unit,
                    object => object.unit(),
                },
                _ => 0,
            };
            // Fields in the code of a field have their results there.
            if codes > 1 && !search.hidden {
                continue;
            }
            if !shown(&run.props) {
                if by_run {
                    text.divide();
                }
                continue;
            }
            if run.content.object().is_some() {
                text.add(start, std::iter::once(unit));
                continue;
            }
            let units = &paragraph.text[start..end];
            if !any_skips || !units.iter().any(|unit| skips(*unit)) {
                text.add(start, units.iter().copied());
                continue;
            }
            for (index, unit) in units.iter().enumerate().filter(|(_, unit)| !skips(**unit)) {
                text.add(start + index, std::iter::once(*unit));
            }
        }
        let beside = path.with_index(path.index() + 1);
        let is_last = story
            .blocks_beside(&path)
            .is_some_and(|blocks| blocks.len() == path.index() + 1);
        let mark = match is_last {
            true if path.steps.is_empty() => pattern::PARAGRAPH,
            true => pattern::CELL,
            false if paragraph.section.is_some() => pattern::SECTION,
            false => pattern::PARAGRAPH,
        };
        if by_run && !shown(&paragraph.mark) {
            text.divide();
        } else {
            text.add(paragraph.len(), std::iter::once(mark));
            if story.paragraph(&beside).is_none() {
                // No match goes on behind the end of a cell or before a table.
                text.divide();
            }
        }
    }
    text
}

fn is_punctuation(char: char) -> bool {
    char.is_ascii_punctuation()
        || matches!(char, '\u{2010}'..='\u{2027}' | '\u{3001}'..='\u{3003}' | '\u{3008}'..='\u{3011}' | '\u{00AB}' | '\u{00BB}')
}

/// Calls `visit` with the words of a text: where each starts and ends.
fn words(units: &[u16], visit: &mut dyn FnMut(usize, usize)) {
    let mut start = None;
    for (index, unit) in units.iter().chain([&0]).enumerate() {
        // An apostrophe between letters belongs to the word.
        let inside = pattern::is_word(*unit) && *unit != 0
            || (pattern::quote(*unit) == 0x27
                && start.is_some()
                && units
                    .get(index + 1)
                    .is_some_and(|next| pattern::is_word(*next)));
        match (inside, start) {
            (true, None) => start = Some(index),
            (false, Some(first)) => {
                visit(first, index);
                start = None;
            }
            _ => {}
        }
    }
}

/// The matches in a text, as places in its units.
fn matches_in(units: &[u16], search: &Search, pattern: Option<&Pattern>) -> Vec<Match> {
    let mut found = Vec::new();
    let plain = |start, end| Match {
        start,
        end,
        groups: Vec::new(),
    };
    if search.by_words() {
        let key = |word: &str| {
            if search.sounds_like {
                pattern::sound(word)
            } else {
                pattern::stem(word)
            }
        };
        let wanted = key(search.text.trim());
        if !wanted.is_empty() {
            words(units, &mut |start, end| {
                if key(&String::from_utf16_lossy(&units[start..end])) == wanted {
                    found.push(plain(start, end));
                }
            });
        }
        return found;
    }
    let Some(pattern) = pattern else {
        // Everything that has the formatting, up to the end of each paragraph.
        let mut start = 0;
        for (index, unit) in units.iter().enumerate() {
            let (is_gap, is_mark) = (
                *unit == pattern::GAP,
                matches!(*unit, pattern::PARAGRAPH | pattern::SECTION | pattern::CELL),
            );
            let end = if is_mark { index + 1 } else { index };
            if is_gap || is_mark || index + 1 == units.len() {
                let end = if is_gap || is_mark { end } else { index + 1 };
                if end > start {
                    found.push(plain(start, end));
                }
                start = index + 1;
            }
        }
        return found;
    };
    let word = |at: usize| units.get(at).is_some_and(|unit| pattern::is_word(*unit));
    let fits = |hit: &Match| {
        let starts = hit.start == 0 || !word(hit.start - 1) || !word(hit.start);
        let ends = !word(hit.end) || !word(hit.end - 1);
        (starts || !(search.whole_words || search.prefix))
            && (ends || !(search.whole_words || search.suffix))
    };
    let mut add = |hit: Match| {
        if fits(&hit) {
            found.push(hit);
        }
        true
    };
    if search.folds() {
        let folded: Vec<u16> = units.iter().map(|unit| pattern::fold(*unit)).collect();
        pattern.search(&folded, &mut add);
    } else if search.wildcards {
        pattern.search(units, &mut add);
    } else {
        let quoted: Vec<u16> = units.iter().map(|unit| pattern::quote(*unit)).collect();
        pattern.search(&quoted, &mut add);
    }
    found
}

/// The range of the text a part of the units comes from.
fn range_of(story: &Story, id: StoryId, text: &Flat, start: usize, end: usize) -> TextRange {
    let from = text.place(id, start);
    let last = text.place(id, end.max(start + 1) - 1);
    let length = story.paragraph(&last.path).map_or(0, Paragraph::len);
    let to = if (last.offset as usize) < length {
        last.with_offset(last.offset as usize + 1)
    } else {
        // Behind a mark is the next paragraph, when it is beside this one.
        let next = last.path.with_index(last.path.index() + 1);
        match story.paragraph(&next) {
            Some(_) => Position::new(id, next, 0),
            None => last,
        }
    };
    TextRange {
        start: from,
        end: to,
    }
}

impl Editor {
    /// Everything in a story that is looked for.
    pub fn matches(
        &mut self,
        search: &Search,
        story: StoryId,
    ) -> Result<Arc<[TextRange]>, PatternError> {
        let version = self.version;
        if let Some(known) = &self.matches {
            if known.version == version && known.search == *search {
                if let Some((_, ranges)) = known.stories.iter().find(|(id, _)| *id == story) {
                    return Ok(ranges.clone());
                }
            } else {
                self.matches = None;
            }
        }
        let pattern = search.compiled()?;
        let ranges: Arc<[TextRange]> = match self.document.story(story).cloned() {
            Some(content) if !search.is_empty() => {
                let text = flat(&content, search, pattern.as_ref(), self.resolver());
                matches_in(&text.units, search, pattern.as_ref())
                    .into_iter()
                    .map(|hit| range_of(&content, story, &text, hit.start, hit.end))
                    .collect()
            }
            _ => Arc::new([]),
        };
        self.matches
            .get_or_insert_with(|| Matches {
                version,
                search: search.clone(),
                stories: Vec::new(),
            })
            .stories
            .push((story, ranges.clone()));
        Ok(ranges)
    }

    /// Selects the next or the previous match: first in the story of the caret, then in the
    /// others.
    pub fn find(&mut self, search: &Search, forward: bool) -> Result<Option<Found>, PatternError> {
        let selected = self.selection.range();
        let current = selected.start.story;
        let mut stories = self.document.shown_stories();
        let at = stories.iter().position(|story| *story == current);
        stories.rotate_left(at.unwrap_or(0));
        let first_story = stories.iter().position(|story| *story == StoryId::BODY);
        if !forward {
            stories[1..].reverse();
        }
        let ranges = self.matches(search, current)?;
        let next = if forward {
            let index = ranges.partition_point(|range| {
                range.start < selected.end
                    || (range.start == selected.end && range.is_empty())
                    || *range == selected
            });
            ranges.get(index).cloned()
        } else {
            let index = ranges.partition_point(|range| range.end <= selected.start);
            index.checked_sub(1).map(|index| ranges[index].clone())
        };
        if let Some(range) = next {
            self.select(Selection::new(range.start.clone(), range.end.clone()));
            return Ok(Some(Found {
                range,
                wrapped: false,
            }));
        }
        let first_story = first_story.unwrap_or(0);
        for index in 1..=stories.len() {
            let story = stories[index % stories.len()];
            let ranges = self.matches(search, story)?;
            let range = if forward {
                ranges.first()
            } else {
                ranges.last()
            };
            if let Some(range) = range.cloned() {
                let wrapped = index == stories.len()
                    || (forward && first_story > 0 && index >= first_story)
                    || (!forward && index > 0 && first_story == 0);
                self.select(Selection::new(range.start.clone(), range.end.clone()));
                return Ok(Some(Found { range, wrapped }));
            }
        }
        Ok(None)
    }

    /// Replaces the selected text when it is a match, and goes to the next one.
    pub fn replace(
        &mut self,
        search: &Search,
        with: &Replacement,
        forward: bool,
    ) -> Result<Option<Found>, PatternError> {
        let selected = self.selection.range();
        let parts = pattern::new_parts(&with.text, search.wildcards)?;
        let ranges = self.matches(search, selected.start.story)?;
        if !selected.is_empty()
            && ranges
                .binary_search_by(|range| range.start.cmp(&selected.start))
                .is_ok_and(|index| ranges[index] == selected)
            && self.can_edit(&selected)
        {
            let pattern = search.compiled()?;
            let groups = self.groups_of(search, pattern.as_ref(), &selected);
            self.change(Action::Replace, |editor| {
                let new = editor.replace_one(&selected, &groups, &parts, search, with);
                editor.selection = Selection::at(if forward { new.end } else { new.start });
            });
        }
        self.find(search, forward)
    }

    /// Replaces all matches in the document, or in a range, and returns how many there were.
    pub fn replace_all(
        &mut self,
        search: &Search,
        with: &Replacement,
        within: Option<&TextRange>,
    ) -> Result<usize, PatternError> {
        let parts = pattern::new_parts(&with.text, search.wildcards)?;
        let pattern = search.compiled()?;
        let needs_groups = parts.iter().any(|part| matches!(part, NewPart::Group(_)));
        let stories = match within {
            Some(range) => vec![range.start.story],
            None => self.document.shown_stories(),
        };
        let mut all = Vec::new();
        for story in stories {
            let ranges = self.matches(search, story)?;
            let inside = |range: &&TextRange| {
                within.is_none_or(|within| range.start >= within.start && range.end <= within.end)
            };
            all.extend(
                ranges
                    .iter()
                    .filter(inside)
                    .filter(|range| self.can_edit(range))
                    .cloned(),
            );
        }
        // The list keeps the document from being changed in its place.
        self.matches = None;
        if all.is_empty() {
            return Ok(0);
        }
        let groups: Vec<Vec<Option<TextRange>>> = all
            .iter()
            .map(|range| {
                if needs_groups {
                    self.groups_of(search, pattern.as_ref(), range)
                } else {
                    Vec::new()
                }
            })
            .collect();
        let count = all.len();
        self.change(Action::Replace, |editor| {
            for (range, groups) in all.iter().zip(&groups).rev() {
                let at_selection = editor.selection.range() == *range;
                let new = editor.replace_one(range, groups, &parts, search, with);
                if at_selection {
                    editor.selection = Selection::new(new.start, new.end);
                }
            }
        });
        Ok(count)
    }

    /// The places of the groups of a pattern in a match.
    fn groups_of(
        &mut self,
        search: &Search,
        pattern: Option<&Pattern>,
        range: &TextRange,
    ) -> Vec<Option<TextRange>> {
        let Some(pattern) = pattern.filter(|_| search.wildcards) else {
            return Vec::new();
        };
        let id = range.start.story;
        let Some(story) = self.document.story(id).cloned() else {
            return Vec::new();
        };
        // The paragraphs of the match are enough.
        let (first, last) = (range.start.path.index(), range.end.path.index());
        let Some(blocks) = story.blocks_beside(&range.start.path) else {
            return Vec::new();
        };
        let part = Story {
            kind: story.kind,
            blocks: blocks[first..=last.min(blocks.len() - 1)].to_vec(),
        };
        let mut any_format = search.clone();
        any_format.run = RunProps::default();
        any_format.paragraph = ParagraphProps::default();
        let text = flat(&part, &any_format, Some(pattern), self.resolver());
        let start = Position::new(id, Path::top(0), range.start.offset as usize);
        let mut groups = Vec::new();
        let full = |position: Position| {
            let index = first + position.path.index();
            Position {
                path: range.start.path.with_index(index),
                ..position
            }
        };
        for hit in matches_in(&text.units, &any_format, Some(pattern)) {
            if text.place(id, hit.start) < start {
                continue;
            }
            groups = hit
                .groups
                .iter()
                .map(|group| {
                    let (from, to) = (*group)?;
                    let found = range_of(&part, id, &text, from, to);
                    Some(TextRange {
                        start: full(found.start.clone()),
                        end: if from == to {
                            full(found.start)
                        } else {
                            full(found.end)
                        },
                    })
                })
                .collect();
            break;
        }
        groups
    }

    /// Replaces a match and returns where the new text is.
    fn replace_one(
        &mut self,
        range: &TextRange,
        groups: &[Option<TextRange>],
        parts: &[NewPart],
        search: &Search,
        with: &Replacement,
    ) -> TextRange {
        let formats = !with.run.is_empty() || !with.paragraph.is_empty();
        let mut new = range.clone();
        if !(parts.is_empty() && formats) {
            let found = |editor: &Self, range: &TextRange| editor.copy_range(range);
            let pieces: Vec<Option<Fragment>> = parts
                .iter()
                .map(|part| match part {
                    NewPart::Found => Some(found(self, range)),
                    NewPart::Group(group) => {
                        let range = groups.get(group - 1)?.as_ref()?;
                        (!range.is_empty()).then(|| found(self, range))
                    }
                    NewPart::Clipboard => with.clipboard.clone(),
                    _ => None,
                })
                .collect();
            let text = if search.match_case || search.wildcards {
                String::new()
            } else {
                self.document.text_of(range)
            };
            let props = self.props_at(&range.start.with_offset(range.start.offset as usize + 1));
            let gap = self.erase(range);
            let start = gap.end;
            let mut at = start.clone();
            for (part, piece) in parts.iter().zip(pieces) {
                at = match part {
                    NewPart::Text(new) => {
                        let new = like(new, &text);
                        self.put_text(&at, &new, &props)
                    }
                    NewPart::Break(unit) => {
                        let wrap = self.wrap_at(&at);
                        let mut piece = Paragraph {
                            text: vec![*unit],
                            ..Paragraph::default()
                        };
                        piece.push_run(1, &props, Content::Text, wrap);
                        self.put_piece(&at, &piece)
                    }
                    NewPart::Paragraph => self.split_paragraph(&at, &props),
                    _ => match piece {
                        Some(piece) => self.put_fragment(&piece, &at),
                        None => at,
                    },
                };
            }
            new = TextRange { start, end: at };
        }
        if !with.run.is_empty() {
            self.change_text(
                &new,
                &mut |props, base| {
                    if let Some(style) = &with.run.style {
                        *props = RunProps {
                            style: Some(style.clone()),
                            ..RunProps::default()
                        };
                    }
                    props.change_over(&with.run, base);
                },
                false,
            );
        }
        if !with.paragraph.is_empty() {
            let paths: Vec<Path> = self
                .document
                .story(new.start.story)
                .map(|story| {
                    story
                        .paragraphs(&new.start.path, &new.end.path)
                        .map(|(path, _)| path)
                        .filter(|path| {
                            *path == new.start.path || *path != new.end.path || new.end.offset > 0
                        })
                        .collect()
                })
                .unwrap_or_default();
            self.change_paragraphs_at(new.start.story, &paths, &mut |props, base| {
                props.change_over(&with.paragraph, base);
            });
        }
        new
    }
}

/// New text in the capitals of the text it replaces: all of them, or the first one.
fn like(new: &str, old: &str) -> String {
    let letters = || old.chars().filter(|char| char.is_alphabetic());
    let is_lower = !new.chars().any(char::is_uppercase);
    if !is_lower || !old.starts_with(char::is_uppercase) {
        return new.to_owned();
    }
    if letters().count() > 1 && letters().all(char::is_uppercase) {
        return new.to_uppercase();
    }
    let mut chars = new.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
