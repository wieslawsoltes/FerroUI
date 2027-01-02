//! What the search looks for: plain text with codes such as `^p`, or a pattern with wildcards.

use crate::chars;

/// The unit that stands for a picture or a shape in text that is searched.
pub(crate) const GRAPHIC: u16 = 0x01;
/// The unit that stands for the end of a cell.
pub(crate) const CELL: u16 = 0x07;
/// The unit that stands for the mark of a paragraph.
pub(crate) const PARAGRAPH: u16 = 0x0D;
/// The unit that stands for the mark of a paragraph that ends a section.
pub(crate) const SECTION: u16 = 0x0F;
/// The unit between parts that no match goes over.
pub(crate) const GAP: u16 = 0;

/// A pattern that cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternError {
    /// A code behind `^` that does not exist.
    Code,
    /// Brackets without their other half, or a count without anything before it.
    Syntax,
    /// A range of characters or a count whose end is before its start.
    Range,
    /// The pattern takes too many repetitions.
    TooLarge,
}

impl std::fmt::Display for PatternError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Code => "a special character of the pattern does not exist",
            Self::Syntax => "the pattern is not valid",
            Self::Range => "the pattern has a range that is not valid",
            Self::TooLarge => "the pattern is too complex",
        })
    }
}

impl std::error::Error for PatternError {}

/// What one unit of the text can be.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Class {
    Any,
    Digit,
    Letter,
    Space,
    Set { ranges: Vec<(u16, u16)>, not: bool },
}

impl Class {
    fn has(&self, unit: u16) -> bool {
        match self {
            Self::Any => true,
            Self::Digit => char::from_u32(u32::from(unit)).is_some_and(|char| char.is_numeric()),
            Self::Letter => char::from_u32(u32::from(unit)).is_some_and(char::is_alphabetic),
            Self::Space => is_space(unit),
            Self::Set { ranges, not } => {
                let has = ranges
                    .iter()
                    .any(|(first, last)| (*first..=*last).contains(&unit));
                has != *not && (!*not || unit != PARAGRAPH)
            }
        }
    }
}

/// A part of a pattern.
#[derive(Clone, Debug)]
enum Item {
    Unit(u16),
    Class(Class),
    /// The start or the end of a word.
    Edge {
        start: bool,
    },
    Group(usize, Vec<Item>),
    /// The text of a group again.
    Again(usize),
    Repeat {
        item: Box<Item>,
        least: u32,
        most: Option<u32>,
        lazy: bool,
    },
}

/// A step of the program a pattern becomes.
#[derive(Clone, Debug)]
enum Step {
    Unit(u16),
    Class(Class),
    Edge {
        start: bool,
    },
    Again(usize),
    /// Goes on at one of two steps; the first is tried first.
    Split(usize, usize),
    Jump(usize),
    Save(usize),
    Found,
}

/// A compiled pattern.
#[derive(Clone, Debug)]
pub(crate) struct Pattern {
    steps: Vec<Step>,
    /// The units, when the pattern has nothing else.
    literal: Option<Vec<u16>>,
    /// No step depends on what a group holds, so what failed once at a place always fails.
    plain: bool,
}

/// A place where a pattern was found, with the places of its groups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Match {
    pub start: usize,
    pub end: usize,
    pub groups: Vec<Option<(usize, usize)>>,
}

/// The most steps a pattern can have.
const LARGEST: usize = 20_000;

pub(crate) fn is_space(unit: u16) -> bool {
    matches!(
        unit,
        0x09 | 0x20 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x202F | 0x205F | 0x3000
    )
}

/// Whether a unit belongs to a word.
pub(crate) fn is_word(unit: u16) -> bool {
    match char::from_u32(u32::from(unit)) {
        Some(char) => char == '_' || char.is_alphanumeric(),
        None => true,
    }
}

/// The unit for a comparison that does not tell capitals and small letters apart. Curly and
/// straight quotes are the same too.
pub(crate) fn fold(unit: u16) -> u16 {
    match unit {
        0x41..=0x5A => unit + 0x20,
        0x00..=0x7F => unit,
        _ => {
            let Some(char) = char::from_u32(u32::from(quote(unit))) else {
                return unit;
            };
            let mut lower = char.to_lowercase();
            match (lower.next(), lower.next()) {
                (Some(char), None) => u16::try_from(u32::from(char)).unwrap_or(unit),
                _ => unit,
            }
        }
    }
}

/// The straight quote for a curly one.
pub(crate) fn quote(unit: u16) -> u16 {
    match unit {
        0x2018..=0x201B => 0x27,
        0x201C..=0x201F => 0x22,
        unit => unit,
    }
}

/// The unit or the class for the code behind a `^`, and how many characters the code has.
fn code(text: &[char], wildcards: bool) -> Result<(Item, usize), PatternError> {
    let first = *text.first().ok_or(PatternError::Code)?;
    let number = |digits: &[char], radix: usize| -> Option<(u16, usize)> {
        let count = digits
            .iter()
            .take(5)
            .take_while(|char| char.is_ascii_digit())
            .count();
        let text: String = digits[..count].iter().collect();
        Some((text.parse().ok()?, count + radix))
    };
    let item = match first {
        'p' | 'P' => Item::Unit(PARAGRAPH),
        't' | 'T' => Item::Unit(chars::TAB),
        'l' | 'L' => Item::Unit(chars::LINE_BREAK),
        'm' | 'M' if wildcards => Item::Class(Class::Set {
            ranges: vec![(chars::PAGE_BREAK, chars::PAGE_BREAK), (SECTION, SECTION)],
            not: false,
        }),
        'm' | 'M' => Item::Unit(chars::PAGE_BREAK),
        'n' | 'N' => Item::Unit(chars::COLUMN_BREAK),
        'b' | 'B' => Item::Unit(SECTION),
        's' | 'S' => Item::Unit(0xA0),
        'f' | 'F' | 'e' | 'E' => Item::Unit(chars::NOTE),
        'a' | 'A' => Item::Unit(chars::COMMENT),
        'd' | 'D' => Item::Unit(chars::FIELD_BEGIN),
        'g' | 'G' => Item::Unit(GRAPHIC),
        'w' | 'W' => Item::Repeat {
            item: Box::new(Item::Class(Class::Space)),
            least: 1,
            most: None,
            lazy: false,
        },
        'v' | 'V' => Item::Unit(0xB6),
        '%' => Item::Unit(0xA7),
        '~' => Item::Unit(chars::NO_BREAK_HYPHEN),
        '-' => Item::Unit(chars::SOFT_HYPHEN),
        '=' => Item::Unit(0x2013),
        '+' => Item::Unit(0x2014),
        '^' => Item::Unit(0x5E),
        '?' => Item::Class(Class::Any),
        '#' => Item::Class(Class::Digit),
        '$' => Item::Class(Class::Letter),
        'u' | 'U' => {
            let (unit, count) = number(&text[1..], 1).ok_or(PatternError::Code)?;
            return Ok((Item::Unit(unit), count));
        }
        '0'..='9' => {
            let (unit, count) = number(text, 0).ok_or(PatternError::Code)?;
            return Ok((Item::Unit(unit), count));
        }
        _ => return Err(PatternError::Code),
    };
    Ok((item, 1))
}

/// The units of a character.
fn push_char(items: &mut Vec<Item>, char: char) {
    let mut buffer = [0; 2];
    items.extend(
        char.encode_utf16(&mut buffer)
            .iter()
            .copied()
            .map(Item::Unit),
    );
}

struct Parser {
    text: Vec<char>,
    at: usize,
    groups: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.text.get(self.at).copied()
    }

    fn take(&mut self) -> Option<char> {
        let char = self.peek()?;
        self.at += 1;
        Some(char)
    }

    fn plain(&mut self) -> Result<Vec<Item>, PatternError> {
        let mut items = Vec::new();
        while let Some(char) = self.take() {
            if char == '^' {
                let (item, count) = code(&self.text[self.at..], false)?;
                self.at += count;
                items.push(item);
            } else {
                push_char(&mut items, char);
            }
        }
        Ok(items)
    }

    fn wildcards(&mut self, in_group: bool) -> Result<Vec<Item>, PatternError> {
        let mut items: Vec<Item> = Vec::new();
        while let Some(char) = self.take() {
            match char {
                '^' => {
                    let (item, count) = code(&self.text[self.at..], true)?;
                    self.at += count;
                    items.push(item);
                }
                '?' => items.push(Item::Class(Class::Any)),
                '*' => items.push(Item::Repeat {
                    item: Box::new(Item::Class(Class::Any)),
                    least: 0,
                    most: None,
                    lazy: true,
                }),
                '<' => items.push(Item::Edge { start: true }),
                '>' => items.push(Item::Edge { start: false }),
                '[' => items.push(self.set()?),
                '(' => {
                    self.groups += 1;
                    let group = self.groups;
                    let inner = self.wildcards(true)?;
                    items.push(Item::Group(group, inner));
                }
                ')' if in_group => return Ok(items),
                ')' | ']' | '}' => return Err(PatternError::Syntax),
                '{' => {
                    let (least, most) = self.count()?;
                    let item = Box::new(items.pop().ok_or(PatternError::Syntax)?);
                    items.push(Item::Repeat {
                        item,
                        least,
                        most,
                        lazy: false,
                    });
                }
                '@' => {
                    let item = Box::new(items.pop().ok_or(PatternError::Syntax)?);
                    items.push(Item::Repeat {
                        item,
                        least: 1,
                        most: None,
                        lazy: true,
                    });
                }
                '\\' => match self.take().ok_or(PatternError::Syntax)? {
                    digit @ '1'..='9' => {
                        let group = digit as usize - '0' as usize;
                        if group > self.groups {
                            return Err(PatternError::Syntax);
                        }
                        items.push(Item::Again(group));
                    }
                    char => push_char(&mut items, char),
                },
                char => push_char(&mut items, char),
            }
        }
        if in_group {
            return Err(PatternError::Syntax);
        }
        Ok(items)
    }

    /// The characters between brackets.
    fn set(&mut self) -> Result<Item, PatternError> {
        let not = self.peek() == Some('!');
        if not {
            self.at += 1;
        }
        let mut ranges = Vec::new();
        loop {
            let first = match self.take().ok_or(PatternError::Syntax)? {
                ']' if !ranges.is_empty() => break,
                '\\' => self.take().ok_or(PatternError::Syntax)?,
                '^' => {
                    let (item, count) = code(&self.text[self.at..], true)?;
                    self.at += count;
                    match item {
                        Item::Unit(unit) => ranges.push((unit, unit)),
                        Item::Class(Class::Set {
                            ranges: more,
                            not: false,
                        }) => ranges.extend(more),
                        _ => return Err(PatternError::Code),
                    }
                    continue;
                }
                char => char,
            };
            let unit = |char: char| u16::try_from(u32::from(char)).map_err(|_| PatternError::Range);
            let first = unit(first)?;
            let is_range = self.peek() == Some('-')
                && self.text.get(self.at + 1).is_some_and(|next| *next != ']');
            if is_range {
                self.at += 1;
                let last = match self.take() {
                    Some('\\') => self.take(),
                    last => last,
                };
                let last = unit(last.ok_or(PatternError::Syntax)?)?;
                if last < first {
                    return Err(PatternError::Range);
                }
                ranges.push((first, last));
            } else {
                ranges.push((first, first));
            }
        }
        Ok(Item::Class(Class::Set { ranges, not }))
    }

    /// The counts between braces. A semicolon is as good as a comma: where the decimal mark is a
    /// comma the list separator is one.
    fn count(&mut self) -> Result<(u32, Option<u32>), PatternError> {
        let mut text = String::new();
        loop {
            match self.take().ok_or(PatternError::Syntax)? {
                '}' => break,
                char => text.push(char),
            }
        }
        let number = |text: &str| -> Result<u32, PatternError> {
            text.trim().parse().map_err(|_| PatternError::Syntax)
        };
        match text.split_once([',', ';']) {
            None => {
                let count = number(&text)?;
                Ok((count, Some(count)))
            }
            Some((least, most)) => {
                let least = if least.trim().is_empty() {
                    0
                } else {
                    number(least)?
                };
                if most.trim().is_empty() {
                    return Ok((least, None));
                }
                let most = number(most)?;
                if most < least {
                    return Err(PatternError::Range);
                }
                Ok((least, Some(most)))
            }
        }
    }
}

impl Pattern {
    /// Reads what to look for. With `folded` letters are compared as [`fold`] makes them.
    pub fn new(text: &str, wildcards: bool, folded: bool) -> Result<Self, PatternError> {
        let mut parser = Parser {
            text: text.chars().collect(),
            at: 0,
            groups: 0,
        };
        let items = if wildcards {
            parser.wildcards(false)?
        } else {
            parser.plain()?
        };
        let adapt = |unit: u16| match (folded, wildcards) {
            (true, _) => fold(unit),
            (false, false) => quote(unit),
            (false, true) => unit,
        };
        let literal = items
            .iter()
            .map(|item| match item {
                Item::Unit(unit) => Some(adapt(*unit)),
                _ => None,
            })
            .collect();
        let mut pattern = Self {
            steps: Vec::new(),
            literal,
            plain: true,
        };
        pattern.add(&items, &adapt)?;
        pattern.steps.push(Step::Found);
        pattern.plain = !pattern
            .steps
            .iter()
            .any(|step| matches!(step, Step::Again(_)));
        Ok(pattern)
    }

    /// Whether the pattern looks for this unit by itself.
    pub fn names(&self, unit: u16) -> bool {
        self.steps
            .iter()
            .any(|step| matches!(step, Step::Unit(own) if *own == unit))
    }

    fn push(&mut self, step: Step) -> Result<usize, PatternError> {
        if self.steps.len() >= LARGEST {
            return Err(PatternError::TooLarge);
        }
        self.steps.push(step);
        Ok(self.steps.len() - 1)
    }

    fn add(&mut self, items: &[Item], adapt: &dyn Fn(u16) -> u16) -> Result<(), PatternError> {
        for item in items {
            match item {
                Item::Unit(unit) => {
                    self.push(Step::Unit(adapt(*unit)))?;
                }
                Item::Class(class) => {
                    self.push(Step::Class(class.clone()))?;
                }
                Item::Edge { start } => {
                    self.push(Step::Edge { start: *start })?;
                }
                Item::Again(group) => {
                    self.push(Step::Again(*group))?;
                }
                Item::Group(group, inner) => {
                    self.push(Step::Save(group * 2))?;
                    self.add(inner, adapt)?;
                    self.push(Step::Save(group * 2 + 1))?;
                }
                Item::Repeat {
                    item,
                    least,
                    most,
                    lazy,
                } => {
                    let item = std::slice::from_ref(&**item);
                    for _ in 0..*least {
                        self.add(item, adapt)?;
                    }
                    let split = |body: usize, behind: usize| {
                        if *lazy {
                            Step::Split(behind, body)
                        } else {
                            Step::Split(body, behind)
                        }
                    };
                    match most {
                        None => {
                            let at = self.push(Step::Found)?;
                            self.add(item, adapt)?;
                            let behind = self.push(Step::Jump(at))? + 1;
                            self.steps[at] = split(at + 1, behind);
                        }
                        Some(most) => {
                            let mut splits = Vec::new();
                            for _ in *least..*most {
                                splits.push(self.push(Step::Found)?);
                                self.add(item, adapt)?;
                            }
                            let behind = self.steps.len();
                            for at in splits {
                                self.steps[at] = split(at + 1, behind);
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Calls `found` with every match in the text, until it says to stop.
    pub fn search(&self, text: &[u16], found: &mut dyn FnMut(Match) -> bool) {
        if let Some(literal) = &self.literal {
            let Some((first, rest)) = literal.split_first() else {
                return;
            };
            let mut at = 0;
            while let Some(next) = text[at..].iter().position(|unit| unit == first) {
                let start = at + next;
                let end = start + literal.len();
                if text.get(start + 1..end) == Some(rest) {
                    let goes_on = found(Match {
                        start,
                        end,
                        groups: Vec::new(),
                    });
                    if !goes_on {
                        return;
                    }
                    at = end;
                } else {
                    at = start + 1;
                }
            }
            return;
        }
        let mut run = Run {
            pattern: self,
            text,
            failed: vec![
                0;
                if self.plain {
                    (self.steps.len() * (text.len() + 1)).div_ceil(64)
                } else {
                    0
                }
            ],
        };
        let mut start = 0;
        while start <= text.len() {
            match run.at(start) {
                Some(hit) if hit.end > start => {
                    start = hit.end;
                    if !found(hit) {
                        return;
                    }
                }
                _ => start += 1,
            }
        }
    }
}

/// How far a repetition goes in a pattern that names a group again.
const FARTHEST: usize = 4096;

struct Run<'p> {
    pattern: &'p Pattern,
    text: &'p [u16],
    /// For each place and step whether going on there failed.
    failed: Vec<u64>,
}

impl Run<'_> {
    fn bit(&self, step: usize, at: usize) -> (usize, u64) {
        let index = at * self.pattern.steps.len() + step;
        (index / 64, 1 << (index % 64))
    }

    /// The match that starts at a place.
    fn at(&mut self, start: usize) -> Option<Match> {
        type Saved = smallvec::SmallVec<[Option<usize>; 8]>;
        let mut waiting: Vec<(usize, usize, Saved)> = vec![(0, start, Saved::new())];
        let text = self.text;
        let word = |at: usize| text.get(at).is_some_and(|unit| is_word(*unit));
        while let Some((mut step, mut at, mut saved)) = waiting.pop() {
            loop {
                if self.pattern.plain {
                    let (index, bit) = self.bit(step, at);
                    if self.failed[index] & bit != 0 {
                        break;
                    }
                    self.failed[index] |= bit;
                } else if at - start > FARTHEST {
                    break;
                }
                let goes_on = match &self.pattern.steps[step] {
                    Step::Unit(unit) => text.get(at) == Some(unit),
                    Step::Class(class) => text
                        .get(at)
                        .is_some_and(|unit| *unit != GAP && class.has(*unit)),
                    Step::Edge { start } => {
                        let before = at > 0 && word(at - 1);
                        if (before, word(at)) != (!*start, *start) {
                            break;
                        }
                        step += 1;
                        continue;
                    }
                    Step::Again(group) => {
                        let part = |index: usize| saved.get(index).copied().flatten();
                        let (Some(from), Some(to)) = (part(group * 2), part(group * 2 + 1)) else {
                            break;
                        };
                        let length = to - from;
                        if text.get(at..at + length) != Some(&text[from..to]) {
                            break;
                        }
                        at += length;
                        step += 1;
                        continue;
                    }
                    Step::Split(first, second) => {
                        waiting.push((*second, at, saved.clone()));
                        step = *first;
                        continue;
                    }
                    Step::Jump(to) => {
                        step = *to;
                        continue;
                    }
                    Step::Save(index) => {
                        if saved.len() <= *index {
                            saved.resize(*index + 1, None);
                        }
                        saved[*index] = Some(at);
                        step += 1;
                        continue;
                    }
                    Step::Found => {
                        // The next match can start here.
                        for step in 0..self.pattern.steps.len() {
                            if self.pattern.plain {
                                let (index, bit) = self.bit(step, at);
                                self.failed[index] &= !bit;
                            }
                        }
                        let groups = saved
                            .chunks(2)
                            .skip(1)
                            .map(|part| Some((part[0]?, *part.get(1)?.as_ref()?)))
                            .collect();
                        return Some(Match {
                            start,
                            end: at,
                            groups,
                        });
                    }
                };
                if !goes_on {
                    break;
                }
                at += 1;
                step += 1;
            }
        }
        None
    }
}

/// A part of the text a match is replaced with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NewPart {
    Text(String),
    /// The mark of a paragraph.
    Paragraph,
    /// A break, as a character of the text.
    Break(u16),
    /// What was found.
    Found,
    /// What a group of the pattern holds.
    Group(usize),
    Clipboard,
}

/// Reads the text that replaces a match.
pub(crate) fn new_parts(text: &str, wildcards: bool) -> Result<Vec<NewPart>, PatternError> {
    let chars: Vec<char> = text.chars().collect();
    let mut parts = Vec::new();
    let mut plain = String::new();
    let mut at = 0;
    while let Some(&char) = chars.get(at) {
        at += 1;
        let part = match char {
            '\n' => NewPart::Paragraph,
            '\r' => continue,
            '\\' if wildcards => match chars.get(at) {
                Some(digit @ '0'..='9') => {
                    at += 1;
                    match *digit as usize - '0' as usize {
                        0 => NewPart::Found,
                        group => NewPart::Group(group),
                    }
                }
                Some(next) => {
                    plain.push(*next);
                    at += 1;
                    continue;
                }
                None => return Err(PatternError::Syntax),
            },
            '^' => match chars.get(at) {
                Some('&') => {
                    at += 1;
                    NewPart::Found
                }
                Some('c' | 'C') => {
                    at += 1;
                    NewPart::Clipboard
                }
                _ => {
                    let (item, count) = code(&chars[at..], false)?;
                    at += count;
                    match item {
                        Item::Unit(PARAGRAPH) => NewPart::Paragraph,
                        Item::Unit(
                            unit @ (chars::LINE_BREAK | chars::PAGE_BREAK | chars::COLUMN_BREAK),
                        ) => NewPart::Break(unit),
                        Item::Unit(
                            unit @ (chars::TAB
                            | chars::NO_BREAK_HYPHEN
                            | chars::SOFT_HYPHEN
                            | 0x20..),
                        ) => {
                            plain.extend(char::from_u32(u32::from(unit)));
                            continue;
                        }
                        _ => return Err(PatternError::Code),
                    }
                }
            },
            char => {
                plain.push(char);
                continue;
            }
        };
        if !plain.is_empty() {
            parts.push(NewPart::Text(std::mem::take(&mut plain)));
        }
        parts.push(part);
    }
    if !plain.is_empty() {
        parts.push(NewPart::Text(plain));
    }
    Ok(parts)
}

/// The text with the characters that have a meaning in a search taken by themselves.
pub fn escape_search(text: &str, wildcards: bool) -> String {
    let mut escaped = String::with_capacity(text.len());
    for char in text.chars() {
        match char {
            '^' => escaped.push_str("^^"),
            '\n' => escaped.push_str("^p"),
            '\t' => escaped.push_str("^t"),
            '?' | '*' | '<' | '>' | '[' | ']' | '(' | ')' | '{' | '}' | '@' | '\\' | '!'
                if wildcards =>
            {
                escaped.push('\\');
                escaped.push(char);
            }
            char => escaped.push(char),
        }
    }
    escaped
}

// ----- English words -----

/// A key that is the same for words that sound alike.
pub(crate) fn sound(word: &str) -> String {
    let lower: Vec<char> = word
        .to_lowercase()
        .chars()
        .filter(|char| char.is_alphabetic())
        .collect();
    let mut key = String::new();
    let mut last = ' ';
    let mut at = 0;
    while at < lower.len() {
        let next = |by: usize| lower.get(at + by).copied().unwrap_or(' ');
        let (sound, taken) = match (lower[at], next(1)) {
            ('p', 'h') => ('f', 2),
            ('k' | 'g' | 'p', 'n') if at == 0 => ('n', 2),
            ('w', 'r') if at == 0 => ('r', 2),
            ('g', 'h') if at > 0 => (' ', 2),
            ('c', 'h') => ('x', 2),
            ('s', 'h') => ('x', 2),
            ('t', 'i') if matches!(next(2), 'o' | 'a') => ('x', 2),
            ('t', 'h') => ('0', 2),
            ('c', 'k') => ('k', 2),
            ('c', 'e' | 'i' | 'y') => ('s', 1),
            ('c' | 'q', _) => ('k', 1),
            ('d', 'g') => ('j', 2),
            ('g', 'e' | 'i' | 'y') => ('j', 1),
            ('b', _) if at > 0 && lower[at - 1] == 'm' && at + 1 == lower.len() => (' ', 1),
            ('z', _) => ('s', 1),
            ('v', _) => ('f', 1),
            ('x', _) => ('k', 1),
            ('h' | 'w' | 'y', _) if at > 0 => (' ', 1),
            ('a' | 'e' | 'i' | 'o' | 'u' | 'y', _) if at == 0 => ('a', 1),
            ('a' | 'e' | 'i' | 'o' | 'u', _) => (' ', 1),
            (char, _) => (char, 1),
        };
        if sound != ' ' && sound != last {
            key.push(sound);
        }
        last = if matches!(lower[at], 'h' | 'w') {
            last
        } else {
            sound
        };
        at += taken;
    }
    key
}

/// The irregular forms of words, each line with the form they go back to first.
const IRREGULAR: &str = "be am is are was were been being|have has had|do does did done|go goes went gone|\
say said|make made|take took taken|come came|see saw seen|know knew known|get got gotten|give gave given|\
find found|think thought|tell told|become became|show showed shown|leave left|feel felt|put|bring brought|\
begin began begun|keep kept|hold held|write wrote written|stand stood|hear heard|let|mean meant|set|meet met|\
run ran|pay paid|sit sat|speak spoke spoken|lie lay lain|lead led|read|grow grew grown|lose lost|fall fell fallen|\
send sent|build built|understand understood|draw drew drawn|break broke broken|spend spent|cut|rise rose risen|\
drive drove driven|buy bought|wear wore worn|choose chose chosen|seek sought|throw threw thrown|catch caught|\
deal dealt|win won|forget forgot forgotten|lay laid|sell sold|fight fought|bear bore borne|teach taught|\
eat ate eaten|sing sang sung|strike struck|hang hung|shake shook shaken|ride rode ridden|feed fed|shoot shot|\
drink drank drunk|hit|arise arose arisen|fly flew flown|spread|sleep slept|cost|beat beaten|light lit|\
bind bound|cast|hide hid hidden|swing swung|hurt|swim swam swum|steal stole stolen|tear tore torn|bend bent|\
child children|man men|woman women|foot feet|tooth teeth|mouse mice|person people|goose geese|\
good better best|bad worse worst|far further furthest farther farthest";

/// What the forms of an English word have in common: `making`, `makes` and `made` give the same.
pub(crate) fn stem(word: &str) -> String {
    let word = word.to_lowercase();
    for line in IRREGULAR.split('|') {
        if line.split_whitespace().any(|form| form == word) {
            let first = line.split_whitespace().next().unwrap_or_default();
            return cut_ending(first);
        }
    }
    cut_ending(&word)
}

fn cut_ending(word: &str) -> String {
    let has_vowel = |text: &str| text.contains(['a', 'e', 'i', 'o', 'u', 'y']);
    let mut stem = word.strip_suffix("'s").unwrap_or(word).to_owned();
    if let Some(short) = stem.strip_suffix("ies").filter(|short| short.len() > 1) {
        return format!("{short}y");
    }
    for ending in ["ingly", "edly", "ing", "ed", "est", "er", "es", "s"] {
        let Some(short) = stem.strip_suffix(ending) else {
            continue;
        };
        if short.chars().count() < 3 && !(ending == "ing" || ending == "s" || ending == "es")
            || !has_vowel(short)
            || (ending == "s" && short.ends_with(['s', 'u', 'i']))
        {
            continue;
        }
        stem = short.to_owned();
        break;
    }
    // A doubled letter before the ending, a silent letter at the end.
    let mut chars: Vec<char> = stem.chars().collect();
    if let [.., one, two] = chars.as_slice() {
        if one == two && !matches!(two, 'a' | 'e' | 'i' | 'o' | 'u' | 'l' | 's' | 'z') {
            chars.pop();
        }
    }
    if chars.len() > 2 && chars.last() == Some(&'e') {
        chars.pop();
    }
    if chars.len() > 2 && chars.last() == Some(&'i') {
        chars.pop();
        chars.push('y');
    }
    chars.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(pattern: &str, wildcards: bool, text: &str) -> Vec<String> {
        let pattern = Pattern::new(pattern, wildcards, !wildcards).unwrap();
        let units: Vec<u16> = text.encode_utf16().collect();
        let folded: Vec<u16> = units.iter().map(|unit| fold(*unit)).collect();
        let mut found = Vec::new();
        pattern.search(if wildcards { &units } else { &folded }, &mut |hit| {
            found.push(String::from_utf16_lossy(&units[hit.start..hit.end]));
            true
        });
        found
    }

    #[test]
    fn plain_text_with_codes() {
        assert_eq!(all("the", false, "The other THE"), ["The", "the", "THE"]);
        assert_eq!(all("a^#^#", false, "a1 a12 a123"), ["a12", "a12"]);
        assert_eq!(all("^$^?c", false, "abc 1bc"), ["abc"]);
        assert_eq!(all("a^wb", false, "a \t b ab"), ["a \t b"]);
        assert_eq!(all("^p", false, "a\rb\r"), ["\r", "\r"]);
        assert_eq!(all("^65^u8364^^", false, "A\u{20AC}^"), ["A\u{20AC}^"]);
        assert_eq!(
            all("\"q\"", false, "\u{201C}Q\u{201D}"),
            ["\u{201C}Q\u{201D}"]
        );
        assert_eq!(
            Pattern::new("^k", false, true).unwrap_err(),
            PatternError::Code
        );
    }

    #[test]
    fn wildcards() {
        assert_eq!(all("s?t", true, "sat set sit St"), ["sat", "set", "sit"]);
        assert_eq!(all("s*d", true, "sad started"), ["sad", "started"]);
        assert_eq!(all("<(inter)", true, "interesting splinter"), ["inter"]);
        assert_eq!(all("(in)>", true, "in within interesting"), ["in", "in"]);
        assert_eq!(
            all("[r-t]ight", true, "right sight light"),
            ["right", "sight"]
        );
        assert_eq!(
            all("t[!a-m]ck", true, "tock tuck tack tick"),
            ["tock", "tuck"]
        );
        assert_eq!(all("fe{2}d", true, "fed feed"), ["feed"]);
        assert_eq!(all("fe{1,}d", true, "fed feed"), ["fed", "feed"]);
        assert_eq!(
            all("10{1,3}", true, "10 100 1000 10000"),
            ["10", "100", "1000", "1000"]
        );
        assert_eq!(all("lo@t", true, "lot loot"), ["lot", "loot"]);
        assert_eq!(all("<*>", true, "one two"), ["one", "two"]);
        assert_eq!(
            all("(<*>) \\1", true, "the the cat cat"),
            ["the the", "cat cat"]
        );
        assert_eq!(all("\\?\\*", true, "a?*"), ["?*"]);
        for (pattern, error) in [
            ("(a", PatternError::Syntax),
            ("a)", PatternError::Syntax),
            ("{2}", PatternError::Syntax),
            ("[z-a]", PatternError::Range),
            ("a{3,2}", PatternError::Range),
            ("(a{255}){255}", PatternError::TooLarge),
        ] {
            assert_eq!(Pattern::new(pattern, true, false).unwrap_err(), error);
        }
    }

    #[test]
    fn a_pattern_that_finds_nothing_ends_soon() {
        let text = "a".repeat(20_000);
        assert!(all("a*a*a*b", true, &text).is_empty());
        assert!(all("(a@)@b", true, &text).is_empty());
    }

    #[test]
    fn english_words() {
        for (one, other) in [
            ("their", "there"),
            ("night", "nite"),
            ("phish", "fish"),
            ("write", "right"),
        ] {
            assert_eq!(sound(one), sound(other), "{one} {other}");
        }
        assert_ne!(sound("cat"), sound("dog"));
        for (one, other) in [
            ("making", "made"),
            ("runs", "running"),
            ("stories", "story"),
            ("tried", "trying"),
            ("boxes", "box"),
            ("larger", "largest"),
            ("were", "is"),
        ] {
            assert_eq!(stem(one), stem(other), "{one} {other}");
        }
        assert_ne!(stem("bring"), stem("bed"));
    }
}
