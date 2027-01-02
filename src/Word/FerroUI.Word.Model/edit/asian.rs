//! Asian typography: how words are read over them, characters in a circle, characters that share
//! the place of one, and two lines in one.

use super::{Action, Editor, Selection};
use crate::content::*;
use crate::eq::{self, Figure, FigureAlign};
use crate::exchange::{self, RubyLook};
use crate::props::*;
use crate::{chars, Document, Position, Str, TextRange};
use std::sync::Arc;

type Parts = Vec<(Arc<str>, Arc<RunProps>)>;

/// Where small text over other text stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhoneticAlignment {
    Center,
    /// The letters are spread from edge to edge.
    Letters,
    /// The letters are spread, with half of their distance at the edges.
    #[default]
    Spaces,
    Left,
    Right,
}

impl PhoneticAlignment {
    pub const ALL: [Self; 5] = [
        Self::Center,
        Self::Letters,
        Self::Spaces,
        Self::Left,
        Self::Right,
    ];

    /// The value of `w:rubyAlign`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Center => "center",
            Self::Letters => "distributeLetter",
            Self::Spaces => "distributeSpace",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    fn of(name: &str) -> Self {
        let found = Self::ALL.into_iter().find(|it| it.name() == name);
        found.unwrap_or_default()
    }
}

/// Text with the small text over it, such as how a word is read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhoneticWord {
    pub base: String,
    /// Nothing for text that stays as it is.
    pub guide: String,
}

/// The small text over a part of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneticGuide {
    /// All of the text in its order, also the spaces between words.
    pub words: Vec<PhoneticWord>,
    pub alignment: PhoneticAlignment,
    /// The distance to the text below in points, more or less than the usual one.
    pub offset: i32,
    /// The size of the small text in half-points.
    pub size: i32,
    /// The font of the small text, if it is another one.
    pub font: Option<String>,
}

impl PhoneticGuide {
    fn text(&self) -> String {
        self.words.iter().map(|word| &*word.base).collect()
    }

    /// Puts all of the text under one small text.
    pub fn group(&mut self) {
        let guide = self.words.iter().map(|word| &*word.guide).collect();
        let base = self.text();
        self.words = vec![PhoneticWord { base, guide }];
    }

    /// Gives each character its own small text, as far as there is one for each.
    pub fn split(&mut self) {
        let mut words = Vec::new();
        for word in &self.words {
            let letters: Vec<char> = word.base.chars().collect();
            let guide: Vec<char> = word.guide.chars().collect();
            let share = guide.len().div_ceil(letters.len().max(1));
            let mut parts = guide.chunks(share.max(1));
            for letter in letters {
                let guide = parts.next().unwrap_or_default();
                words.push(PhoneticWord {
                    base: letter.to_string(),
                    guide: guide.iter().collect(),
                });
            }
        }
        self.words = words;
    }
}

/// What is drawn around a character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Enclosure {
    #[default]
    Circle,
    Square,
    Triangle,
    Diamond,
}

impl Enclosure {
    pub const ALL: [Self; 4] = [Self::Circle, Self::Square, Self::Triangle, Self::Diamond];

    /// The character that stands for it in a field.
    pub fn sign(self) -> char {
        match self {
            Self::Circle => '\u{25CB}',
            Self::Square => '\u{25A1}',
            Self::Triangle => '\u{25B3}',
            Self::Diamond => '\u{25C7}',
        }
    }

    pub fn of(sign: char) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.sign() == sign)
    }
}

/// Characters with something around them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnclosedText {
    pub text: String,
    pub enclosure: Enclosure,
    /// The text keeps its size and what is around it is larger.
    pub is_enlarged: bool,
}

/// Up to six characters in two rows that take the place of one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CombinedText {
    pub text: String,
    pub font: Option<String>,
    /// Half-points.
    pub size: i32,
}

impl CombinedText {
    /// How many characters go into the place of one.
    pub const LIMIT: usize = 6;
}

/// How many characters can get small text at once.
const LIMIT: usize = 400;

/// The text of a code in which the signs of codes stand for themselves.
fn escaped(text: &str) -> String {
    let mut escaped = String::new();
    for char in text.chars() {
        if matches!(char, '\\' | ',' | ';' | '(' | ')') {
            escaped.push('\\');
        }
        escaped.push(char);
    }
    escaped
}

fn scaled(size: i32, by: f64) -> i32 {
    ((f64::from(size) * by).round() as i32).max(2)
}

impl Ruby {
    /// The same text with other properties. The small text keeps its share of the size.
    pub(crate) fn with_format(
        &self,
        document: &Document,
        size_of: &mut dyn FnMut(&Arc<RunProps>) -> i32,
        change: &mut dyn FnMut(&mut RunProps),
    ) -> Ruby {
        let first = |parts: &Parts| parts.first().map(|(_, props)| props.clone());
        let before = first(&self.base).map_or(20, |props| size_of(&props));
        let mut all = |parts: &Parts| -> Parts {
            let change = parts.iter().map(|(text, props)| {
                let mut props = RunProps::clone(props);
                change(&mut props);
                // The mark of the change is on the run.
                props.change = None;
                (text.clone(), Arc::new(props))
            });
            change.collect()
        };
        let (base, mut text) = (all(&self.base), all(&self.text));
        let after = first(&base).map_or(before, |props| size_of(&props));
        let share = f64::from(after) / f64::from(before.max(1));
        let size = scaled(self.size, share);
        for (_, props) in &mut text {
            Arc::make_mut(props).set_size(size);
        }
        let look = RubyLook {
            alignment: &self.alignment,
            size,
            raise: (f64::from(self.raise) * share).round() as i32,
            base_size: after,
        };
        exchange::ruby(document, base, text, &look)
    }
}

impl Editor {
    /// The text that small text can go over: the selected part of a paragraph, or the word at
    /// the caret. Objects that are not letters are no such text.
    fn phonetic_range(&self) -> Option<TextRange> {
        let range = match self.selection.is_caret() {
            true => self.word_at(&self.selection.focus)?,
            false => self.selection.range(),
        };
        if range.start.path != range.end.path || range.is_empty() {
            return None;
        }
        let paragraph = self.paragraph_at(&range.start)?;
        let (from, to) = (range.start.offset as usize, range.end.offset as usize);
        let is_text = |run: &Run| match &run.content {
            Content::Text => true,
            Content::Object(object) => matches!(**object, Object::Ruby(_)),
            Content::Code => false,
        };
        let mut runs = paragraph.spans().filter(|(start, run)| {
            let end = start + run.length as usize;
            *start < to && end > from
        });
        let is_short = to - from <= LIMIT;
        (is_short && runs.all(|(_, run)| is_text(run))).then_some(range)
    }

    /// The letters of a range with their formatting, without what is over them.
    fn phonetic_letters(&self, range: &TextRange) -> Vec<(char, Arc<RunProps>)> {
        let mut letters = Vec::new();
        let Some(paragraph) = self.paragraph_at(&range.start) else {
            return letters;
        };
        let (from, to) = (range.start.offset as usize, range.end.offset as usize);
        for (start, run) in paragraph.spans() {
            let (first, last) = (start.max(from), (start + run.length as usize).min(to));
            if first >= last {
                continue;
            }
            if let Some(Object::Ruby(ruby)) = run.content.object().map(|object| &**object) {
                for (text, props) in &ruby.base {
                    letters.extend(text.chars().map(|char| (char, props.clone())));
                }
                continue;
            }
            let text = String::from_utf16_lossy(&paragraph.text[first..last]);
            let plain = text.chars().filter(|char| !char.is_control());
            letters.extend(plain.map(|char| (char, run.props.clone())));
        }
        letters
    }

    /// The size of text at a place in half-points.
    fn size_at(&mut self, at: &Position, props: &Arc<RunProps>) -> i32 {
        let Some(story) = self.document.story(at.story).cloned() else {
            return 20;
        };
        let resolver = self.resolver();
        let format = resolver.paragraph_in(&story, &at.path);
        resolver.run(props, &format).size.unwrap_or(20)
    }

    /// The selected text, or the word at the caret, with what is over it. Each word, and each
    /// character of a script without spaces, is for itself.
    pub fn phonetic_guide(&mut self) -> Option<PhoneticGuide> {
        let range = self.phonetic_range()?;
        let paragraph = self.paragraph_at(&range.start)?.clone();
        let (from, to) = (range.start.offset as usize, range.end.offset as usize);
        let mut words: Vec<PhoneticWord> = Vec::new();
        let mut known: Option<Ruby> = None;
        let mut is_open = false;
        for (start, run) in paragraph.spans() {
            let (first, last) = (start.max(from), (start + run.length as usize).min(to));
            if first >= last {
                continue;
            }
            if let Some(Object::Ruby(ruby)) = run.content.object().map(|object| &**object) {
                let text = |parts: &Parts| parts.iter().map(|(text, _)| &**text).collect();
                words.push(PhoneticWord {
                    base: text(&ruby.base),
                    guide: text(&ruby.text),
                });
                known.get_or_insert_with(|| ruby.clone());
                is_open = false;
                continue;
            }
            for char in String::from_utf16_lossy(&paragraph.text[first..last]).chars() {
                if char.is_control() {
                    continue;
                }
                let is_letter = char.is_alphanumeric();
                let is_alone = chars::is_ideograph(char);
                match words
                    .last_mut()
                    .filter(|_| is_open && is_letter && !is_alone)
                {
                    Some(word) => word.base.push(char),
                    None => words.push(PhoneticWord {
                        base: char.to_string(),
                        guide: String::new(),
                    }),
                }
                is_open = is_letter && !is_alone;
            }
        }
        let props = self.phonetic_letters(&range).first()?.1.clone();
        let size = self.size_at(&range.start, &props);
        Some(match known {
            Some(ruby) => {
                let props = ruby.text.first().map(|(_, props)| props.clone());
                let font = props.and_then(|props| match &props.font_east_asia {
                    Some(FontRef::Name(name)) => Some(name.to_string()),
                    _ => None,
                });
                PhoneticGuide {
                    words,
                    alignment: PhoneticAlignment::of(&ruby.alignment),
                    offset: (ruby.raise - (size - 2)) / 2,
                    size: ruby.size,
                    font,
                }
            }
            None => PhoneticGuide {
                words,
                alignment: PhoneticAlignment::default(),
                offset: 0,
                size: scaled(size, 0.5),
                font: None,
            },
        })
    }

    /// Puts small text over the selected text, or over the word at the caret, and takes away what
    /// was there.
    pub fn set_phonetic_guide(&mut self, guide: &PhoneticGuide) -> bool {
        let Some(range) = self.phonetic_range() else {
            return false;
        };
        if !self.can_edit(&range) {
            return false;
        }
        let letters = self.phonetic_letters(&range);
        let Some(first) = letters.first().map(|(_, props)| props.clone()) else {
            return false;
        };
        let base_size = self.size_at(&range.start, &first);
        // Text that is the same keeps the formatting of each letter.
        let is_same = guide
            .text()
            .chars()
            .eq(letters.iter().map(|(char, _)| *char));
        let mut known = letters.into_iter();
        let wrap = self.wrap_at(&range.start);
        let look = RubyLook {
            alignment: guide.alignment.name(),
            size: guide.size.clamp(2, 400),
            raise: (base_size - 2 + guide.offset * 2).max(0),
            base_size,
        };
        let mut piece = Paragraph::default();
        for word in &guide.words {
            let mut parts: Parts = Vec::new();
            for char in word.base.chars() {
                let props = match is_same {
                    true => known
                        .next()
                        .map_or_else(|| first.clone(), |(_, props)| props),
                    false => first.clone(),
                };
                match parts.last_mut().filter(|(_, last)| *last == props) {
                    Some((text, _)) => *text = format!("{text}{char}").into(),
                    None => parts.push((char.to_string().into(), props)),
                }
            }
            let text = word.guide.trim();
            if text.is_empty() {
                for (text, props) in parts {
                    piece.push_units(&text, &props, Content::Text, wrap.clone());
                }
                continue;
            }
            let Some(own) = parts.first().map(|(_, props)| props.clone()) else {
                continue;
            };
            let mut small = RunProps::clone(&own);
            small.set_size(look.size);
            if let Some(font) = &guide.font {
                let font = FontRef::Name(font.as_str().into());
                small.font_ascii = Some(font.clone());
                small.font_high_ansi = Some(font.clone());
                small.font_east_asia = Some(font);
            }
            let small = vec![(text.into(), Arc::new(small))];
            let ruby = exchange::ruby(&self.document, parts, small, &look);
            piece.push_object(Object::Ruby(ruby), &own, wrap.clone());
        }
        self.replace_piece(&range, &piece)
    }

    /// Puts a piece in the place of a part of a paragraph, and selects it.
    fn replace_piece(&mut self, range: &TextRange, piece: &Paragraph) -> bool {
        self.change(Action::Format, |editor| {
            editor.selection = Selection::new(range.start.clone(), range.end.clone());
            editor.delete_selected();
            let at = editor.selection.focus.clone();
            let end = editor.put_piece(&at, piece);
            editor.selection = Selection::new(at, end);
        });
        self.typing = None;
        true
    }

    /// The `EQ` field that the selection or the caret is at, with the parts that it draws.
    fn selected_figure(&self) -> Option<(TextRange, Vec<Figure>)> {
        let range = self.selection.range();
        let story = self.document.story(range.start.story)?;
        // A selected field begins at the selection, and the caret can be behind one.
        let inside = range.start.with_offset(range.start.offset as usize + 1);
        let fields = story.fields_at(&inside);
        let field = fields.into_iter().next().or_else(|| {
            let before = range
                .start
                .offset
                .checked_sub(1)
                .filter(|_| range.is_empty())?;
            let fields = story.fields_at(&range.start.with_offset(before as usize));
            fields.into_iter().next()
        })?;
        let end = field.end.with_offset(field.end.offset as usize + 1);
        let whole = TextRange {
            start: field.begin.clone(),
            end,
        };
        let is_all = range.is_empty() || range.start >= whole.start && range.end <= whole.end;
        let paragraph = story.paragraph(&field.end.path)?;
        let (index, _) = paragraph.run_at(field.end.offset as usize)?;
        let figure = paragraph.figure_of(index).filter(|_| is_all)?;
        Some((whole, figure))
    }

    /// The characters with something around them that are selected.
    pub fn enclosed_text(&self) -> Option<EnclosedText> {
        let (_, parts) = self.selected_figure()?;
        let [Figure::Over(_, parts)] = &*parts else {
            return None;
        };
        let [around, text] = &**parts else {
            return None;
        };
        let size = |parts: &[Figure]| match parts {
            [Figure::Text(text)] => text.first().and_then(|(_, props)| props.size),
            _ => None,
        };
        Some(EnclosedText {
            enclosure: Enclosure::of(eq::linear(around).chars().next()?)?,
            text: eq::linear(text),
            is_enlarged: size(text).is_none() && size(around).is_some(),
        })
    }

    /// The range that a command for a few characters replaces, and their text.
    fn few_characters(&self) -> Option<(TextRange, String)> {
        if let Some((range, parts)) = self.selected_figure() {
            return Some((range, eq::linear(&parts)));
        }
        let range = self.selection.range();
        if range.is_empty() {
            return Some((range, String::new()));
        }
        let mut range = self.phonetic_range()?;
        // Spaces at the ends of the selected text stay as they are.
        let paragraph = self.paragraph_at(&range.start)?;
        let (from, to) = (range.start.offset as usize, range.end.offset as usize);
        let selected = paragraph.text.get(from..to)?;
        let is_letter = |unit: &u16| *unit != u16::from(b' ');
        if let Some(first) = selected.iter().position(is_letter) {
            let last = selected.iter().rposition(is_letter).unwrap_or(first);
            range.end = range.start.with_offset(from + last + 1);
            range.start = range.start.with_offset(from + first);
        }
        let letters = self.phonetic_letters(&range);
        Some((range, letters.into_iter().map(|(char, _)| char).collect()))
    }

    /// The selected text in one paragraph, for a command that changes a few characters.
    pub fn selected_characters(&self) -> Option<String> {
        self.few_characters().map(|(_, text)| text)
    }

    /// The formatting of the text in a range, without that of a field in it.
    fn props_of_few(&self, range: &TextRange) -> Arc<RunProps> {
        match range.is_empty() {
            true => self.typing_props(),
            false => self
                .paragraph_at(&range.start)
                .and_then(|paragraph| paragraph.run_of(range.start.offset as usize))
                .map(|run| run.props.clone())
                .unwrap_or_default(),
        }
    }

    fn put_figure(&mut self, range: &TextRange, code: Parts, props: &Arc<RunProps>) -> bool {
        let wrap = self.wrap_at(&range.start);
        let mut piece = Paragraph::default();
        let begin = Object::FieldBegin(FieldMark::default());
        piece.push_object(begin, props, wrap.clone());
        for (text, props) in code {
            piece.push_units(&text, &props, Content::Code, wrap.clone());
        }
        piece.push_object(Object::FieldEnd, props, wrap);
        self.replace_piece(range, &piece)
    }

    /// Puts something around the selected character, or puts such a character at the caret.
    /// With `None` what is around it goes.
    pub fn enclose(&mut self, enclosed: Option<&EnclosedText>) -> bool {
        let Some((range, _)) = self.few_characters() else {
            return false;
        };
        if !self.can_edit(&range) {
            return false;
        }
        let props = self.props_of_few(&range);
        let Some(enclosed) = enclosed else {
            let Some(text) = self.enclosed_text().map(|enclosed| enclosed.text) else {
                return false;
            };
            let mut piece = Paragraph::default();
            piece.push_units(&text, &props, Content::Text, self.wrap_at(&range.start));
            return self.replace_piece(&range, &piece);
        };
        let size = self.size_at(&range.start, &props);
        let sized = |by: f64, position: i32| {
            let mut props = RunProps::clone(&props);
            props.set_size(scaled(size, by));
            props.position = Some(position);
            Arc::new(props)
        };
        let is_long = enclosed.text.chars().count() > 1;
        let (around, text) = match enclosed.is_enlarged {
            true => {
                let by = if is_long { 1.9 } else { 1.5 };
                // The middle of both is at the same height.
                let lower = f64::from(size) * (by - 1.0) * MIDDLE;
                (sized(by, -lower.round() as i32), props.clone())
            }
            false => {
                let by = if is_long { 0.5 } else { 0.66 };
                let higher = f64::from(size) * (1.0 - by) * MIDDLE;
                (props.clone(), sized(by, higher.round() as i32))
            }
        };
        let code = vec![
            (" eq \\o\\ac(".into(), props.clone()),
            (enclosed.enclosure.sign().to_string().into(), around),
            (",".into(), props.clone()),
            (escaped(&enclosed.text).into(), text),
            (") ".into(), props.clone()),
        ];
        self.put_figure(&range, code, &props)
    }

    /// The characters that share the place of one, when they are selected.
    pub fn combined_text(&mut self) -> Option<CombinedText> {
        let (_, parts) = self.selected_figure()?;
        let [Figure::Over(FigureAlign::Spread, rows)] = &*parts else {
            return None;
        };
        let mut all = CombinedText::default();
        for row in rows {
            let [Figure::Shifted(parts)] = &**row else {
                return None;
            };
            for (_, part) in parts {
                let [Figure::Text(text)] = &**part else {
                    return None;
                };
                let props = &text.first()?.1;
                all.size = props.size.unwrap_or(all.size);
                all.font = match &props.font_east_asia {
                    Some(FontRef::Name(name)) => Some(name.to_string()),
                    _ => None,
                };
                all.text.push_str(&eq::linear(part));
            }
        }
        Some(all)
    }

    /// The size that characters get which share the place of one, in half-points.
    pub fn combined_size(&mut self) -> i32 {
        let Some((range, _)) = self.few_characters() else {
            return 10;
        };
        let props = self.props_of_few(&range);
        scaled(self.size_at(&range.start, &props), 0.5)
    }

    /// Puts up to six characters in the place of one: the selected ones, or others at the
    /// caret. With `None` they stand beside each other again.
    pub fn combine(&mut self, combined: Option<&CombinedText>) -> bool {
        let Some((range, _)) = self.few_characters() else {
            return false;
        };
        if !self.can_edit(&range) {
            return false;
        }
        let props = self.props_of_few(&range);
        let Some(combined) = combined else {
            let Some(text) = self.combined_text().map(|combined| combined.text) else {
                return false;
            };
            let mut piece = Paragraph::default();
            piece.push_units(&text, &props, Content::Text, self.wrap_at(&range.start));
            return self.replace_piece(&range, &piece);
        };
        let letters: Vec<char> = combined.text.chars().take(CombinedText::LIMIT).collect();
        if letters.is_empty() {
            return false;
        }
        let size = f64::from(self.size_at(&range.start, &props)) / 2.0;
        let mut small = RunProps::clone(&props);
        small.set_size(combined.size.clamp(2, 400));
        if let Some(font) = &combined.font {
            let font = FontRef::Name(font.as_str().into());
            small.font_ascii = Some(font.clone());
            small.font_high_ansi = Some(font.clone());
            small.font_east_asia = Some(font);
        }
        let small = Arc::new(small);
        let (upper, lower) = letters.split_at(letters.len().div_ceil(2));
        let text = |part: &[char]| escaped(&part.iter().collect::<String>());
        let (up, down) = ((size * 0.48).round() as i32, (size * 0.12).round() as i32);
        let code = vec![
            (format!(" eq \\o\\ad(\\s\\up {up}(").into(), props.clone()),
            (text(upper).into(), small.clone()),
            (format!("),\\s\\do {down}(").into(), props.clone()),
            (text(lower).into(), small),
            (")) ".into(), props.clone()),
        ];
        self.put_figure(&range, code, &props)
    }

    /// Puts the selected text in two lines of half the size, in brackets if wanted: `round`,
    /// `square`, `angle` or `curly`.
    pub fn set_two_lines(&mut self, brackets: Option<&str>) -> bool {
        let layout = EastAsianLayout {
            id: Some(self.next_layout()),
            combine: true,
            combine_brackets: brackets.map(Str::from),
            ..EastAsianLayout::default()
        };
        !self.selection.is_caret() && self.set_east_asian_layout(Some(layout))
    }

    /// Puts the selected text level into a line that goes from top to bottom. `fits` makes it as
    /// wide as the line.
    pub fn set_level_text(&mut self, fits: bool) -> bool {
        let layout = EastAsianLayout {
            id: Some(self.next_layout()),
            vertical: true,
            vertical_compress: fits,
            ..EastAsianLayout::default()
        };
        !self.selection.is_caret() && self.set_east_asian_layout(Some(layout))
    }

    /// What [`Self::set_two_lines`] or [`Self::set_level_text`] gave the selected text.
    pub fn east_asian_layout(&mut self) -> Option<EastAsianLayout> {
        let range = self.selection.range();
        let paragraph = self.paragraph_at(&range.start)?;
        let run = paragraph.run_of(range.start.offset as usize)?;
        run.props.east_asian_layout.clone()
    }

    pub fn set_east_asian_layout(&mut self, layout: Option<EastAsianLayout>) -> bool {
        let range = self.with_same_layout();
        let ranges = self.selection.ranges(&self.document);
        let ranges = match range {
            Some(range) => vec![range],
            None => ranges,
        };
        if ranges.iter().any(|range| !self.can_format(range)) {
            return false;
        }
        self.change(Action::Format, |editor| {
            for range in &ranges {
                let mut change = |props: &mut RunProps, _: &RunProps| {
                    props.east_asian_layout.clone_from(&layout);
                };
                editor.change_text(range, &mut change, false);
            }
        });
        true
    }

    /// The text in one paragraph that has the same layout as the selected one.
    fn with_same_layout(&mut self) -> Option<TextRange> {
        let id = self.east_asian_layout()?.id;
        let range = self.selection.range();
        let paragraph = self.paragraph_at(&range.start)?;
        let is_same = |run: &Run| {
            let layout = run.props.east_asian_layout.as_ref();
            layout.is_some_and(|layout| layout.id == id)
        };
        let (from, to) = (range.start.offset as usize, range.end.offset as usize);
        let (mut first, mut last) = (None, 0);
        for (start, run) in paragraph.spans() {
            let end = start + run.length as usize;
            if !is_same(run) {
                if start >= from {
                    break;
                }
                first = None;
                continue;
            }
            first.get_or_insert(start);
            last = end;
        }
        let first = first.filter(|first| *first <= from && last >= to)?;
        Some(TextRange {
            start: range.start.with_offset(first),
            end: range.start.with_offset(last),
        })
    }

    /// A number that no other text in two lines has.
    fn next_layout(&self) -> i64 {
        let mut last = 0;
        for story in &self.document.stories {
            for (_, paragraph) in story.paragraphs(&story.first(), &story.last()) {
                for run in &paragraph.runs {
                    let layout = run.props.east_asian_layout.as_ref();
                    last = last.max(layout.and_then(|layout| layout.id).unwrap_or(0));
                }
            }
        }
        last.saturating_add(1)
    }

    /// Gives the selected text a width in twips, which the room between its characters makes.
    /// With `None` it has its own again.
    pub fn set_fit_width(&mut self, width: Option<i32>) -> bool {
        if self.selection.is_caret() {
            return false;
        }
        let id = self.next_fit();
        let ranges = self.selection.ranges(&self.document);
        if ranges.iter().any(|range| !self.can_format(range)) {
            return false;
        }
        self.change(Action::Format, |editor| {
            for range in &ranges {
                let mut change = |props: &mut RunProps, _: &RunProps| {
                    let fit = width.map(|width| width.clamp(20, 31_680));
                    props.fit_text = fit.map(|width| FitText { width, id });
                };
                editor.change_text(range, &mut change, false);
            }
        });
        true
    }

    /// The width that the text at the start of the selection was given, in twips.
    pub fn fit_width(&self) -> Option<i32> {
        let range = self.selection.range();
        let paragraph = self.paragraph_at(&range.start)?;
        let run = paragraph.run_of(range.start.offset as usize)?;
        Some(run.props.fit_text?.width)
    }

    fn next_fit(&self) -> i64 {
        let mut last = 0;
        for story in &self.document.stories {
            for (_, paragraph) in story.paragraphs(&story.first(), &story.last()) {
                let fits = paragraph.runs.iter().filter_map(|run| run.props.fit_text);
                last = fits.fold(last, |last, fit| last.max(fit.id));
            }
        }
        last.saturating_add(1)
    }
}

/// How far the middle of a letter is above the baseline, for a font size of 1.
const MIDDLE: f64 = 0.38;
