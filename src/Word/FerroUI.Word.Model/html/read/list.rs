//! Lists: those of HTML, and the ones of Word that paragraphs name.

use super::look::{camel, Look, Marker, Own, Styler, WordList};
use super::side::twips;
use super::Reader;
use crate::html::css::value::{unquoted, words};
use crate::html::tree::{Element, NodeId};
use crate::props::*;
use crate::{AbstractList, Document, Level, LevelOverride, LevelSuffix, List, ListKind, Str};
use rustc_hash::FxHashMap;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

const HANGING: i32 = -360;

/// The place of a paragraph in a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Item {
    pub list: i32,
    pub level: u8,
    /// The indents of the level in twips.
    pub indent: i32,
    pub first_line: i32,
    /// What the paragraph says about its indents does not count.
    pub keeps_indent: bool,
}

/// A list element while its items are read.
#[derive(Debug)]
pub(super) struct OpenList {
    parent: Option<Rc<OpenList>>,
    is_ordered: bool,
    start: Option<i32>,
    level: u8,
    /// The list of the items before, and the number of the next one.
    list: Cell<Option<i32>>,
    next: Cell<i32>,
}

impl OpenList {
    pub(super) fn new(parent: Option<Rc<Self>>, is_ordered: bool, start: Option<i32>) -> Self {
        let level = parent
            .as_ref()
            .map_or(0, |parent| (parent.level + 1).min(8));
        Self {
            parent,
            is_ordered,
            start,
            level,
            list: Cell::new(None),
            next: Cell::new(start.unwrap_or(1)),
        }
    }
}

#[derive(Debug)]
struct Definition {
    /// The levels that something says, and those that only have to be there.
    levels: Vec<Level>,
    defined: [bool; 9],
    /// A level was used after the last item of the levels above it.
    used: [bool; 9],
    kind: ListKind,
    number_id: Option<Str>,
    template: Option<Str>,
}

/// All lists of a page.
#[derive(Debug, Default)]
pub(super) struct Lists {
    definitions: Vec<Definition>,
    /// The definition of each list, and the numbers it starts from.
    lists: Vec<(usize, Vec<(u8, i32)>)>,
    /// By the names that Word gives them.
    word_definitions: FxHashMap<Str, usize>,
    word_lists: FxHashMap<(Str, Str), i32>,
}

impl Lists {
    fn add(&mut self, definition: usize, starts: Vec<(u8, i32)>) -> i32 {
        self.lists.push((definition, starts));
        self.lists.len() as i32
    }

    fn definition(&self, list: i32) -> usize {
        self.lists[list as usize - 1].0
    }

    /// The place of an item. `indent` is that of its text.
    pub(super) fn item(
        &mut self,
        open: &OpenList,
        marker: Option<&Marker>,
        value: Option<i32>,
        indent: i32,
    ) -> Item {
        let index = usize::from(open.level);
        let usual;
        // The number itself, as style sheets state those of other forms.
        let shown = match marker {
            Some(Marker::Text(text)) if open.is_ordered => {
                let level = guessed_level(open.level, text.trim(), (indent, HANGING));
                (level.format != NumberFormat::Bullet).then_some(level)
            }
            _ => None,
        };
        let marker = match marker {
            Some(marker) => marker,
            None if open.is_ordered => {
                usual = Marker::Number(NumberFormat::Decimal);
                &usual
            }
            None => {
                // Deeper lists of points have other points.
                let (text, font) = [
                    ("\u{F0B7}", "Symbol"),
                    ("o", "Courier New"),
                    ("\u{F0A7}", "Wingdings"),
                ][index.min(2)];
                usual = Marker::Bullet(text, font);
                &usual
            }
        };
        let start = open.start.unwrap_or(1).max(0);
        let is_numbered = matches!(marker, Marker::Number(_)) || shown.is_some();
        let mut wanted = shown.unwrap_or_else(|| level_of(open.level, marker, indent, start));
        wanted.start = start;
        let same = |known: &Level| {
            (known.format, &known.text, &known.paragraph)
                == (wanted.format, &wanted.text, &wanted.paragraph)
        };
        let list = match open.list.get() {
            // The next item of the same list, unless it looks different.
            Some(list) if same(&self.definitions[self.definition(list)].levels[index]) => list,
            last => {
                let around = last.or_else(|| {
                    std::iter::successors(open.parent.as_deref(), |open| open.parent.as_deref())
                        .find_map(|open| open.list.get())
                });
                match around {
                    Some(list) => {
                        let definition = self.definition(list);
                        let known = &mut self.definitions[definition];
                        if !known.defined[index] {
                            known.levels[index] = wanted;
                            known.defined[index] = true;
                            list
                        } else if same(&known.levels[index]) && known.levels[index].start == start {
                            if known.used[index] {
                                self.add(definition, vec![(open.level, start)])
                            } else {
                                list
                            }
                        } else {
                            let mut definition = self.new_definition(open.is_ordered);
                            let known = &self.definitions[self.definition(list)];
                            for level in 0..index {
                                definition.levels[level] = known.levels[level].clone();
                                definition.defined[level] = known.defined[level];
                            }
                            definition.levels[index] = wanted;
                            definition.defined[index] = true;
                            self.definitions.push(definition);
                            self.add(self.definitions.len() - 1, Vec::new())
                        }
                    }
                    None => {
                        let mut definition = self.new_definition(open.is_ordered);
                        definition.levels[index] = wanted;
                        definition.defined[index] = true;
                        self.definitions.push(definition);
                        self.add(self.definitions.len() - 1, Vec::new())
                    }
                }
            }
        };
        let list = match value {
            Some(value) if is_numbered && value != open.next.get() && value >= 0 => {
                open.next.set(value);
                let definition = self.definition(list);
                self.add(definition, vec![(open.level, value)])
            }
            _ => list,
        };
        open.next.set(open.next.get().saturating_add(1));
        open.list.set(Some(list));
        let definition = self.definition(list);
        let used = &mut self.definitions[definition].used;
        used[index] = true;
        used[index + 1..].fill(false);
        Item {
            list,
            level: open.level,
            indent,
            first_line: HANGING,
            keeps_indent: false,
        }
    }

    fn new_definition(&self, is_ordered: bool) -> Definition {
        let usual = if is_ordered {
            AbstractList::numbers(NumberFormat::Decimal, "%1.")
        } else {
            AbstractList::usual_bullets()
        };
        Definition {
            levels: usual.levels,
            defined: [false; 9],
            used: [false; 9],
            kind: ListKind::HybridMultiLevel,
            number_id: None,
            template: None,
        }
    }

    /// Puts the lists into the document. Lists that look the same share their definition.
    pub(super) fn finish(&mut self, document: &mut Document) {
        if self.lists.is_empty() {
            return;
        }
        let numbering = Arc::make_mut(&mut document.numbering);
        let mut places: Vec<i32> = Vec::with_capacity(self.definitions.len());
        let mut known: Vec<(usize, i32)> = Vec::new();
        for (index, definition) in self.definitions.iter().enumerate() {
            let same = known.iter().rev().take(64).find(|(other, _)| {
                let other = &self.definitions[*other];
                other.levels == definition.levels && other.number_id == definition.number_id
            });
            if let Some((_, id)) = same {
                places.push(*id);
                continue;
            }
            let id = known.len() as i32;
            known.push((index, id));
            places.push(id);
            let mut list = AbstractList::usual_bullets();
            list.id = id;
            list.kind = Some(definition.kind);
            list.number_id = definition.number_id.clone();
            list.template = definition.template.clone();
            list.levels = definition.levels.clone();
            numbering.set_definition(list);
        }
        let mut seen: Vec<bool> = vec![false; known.len()];
        for (index, (definition, starts)) in self.lists.iter().enumerate() {
            let id = places[*definition];
            let mut overrides: Vec<LevelOverride> = starts
                .iter()
                .map(|(level, start)| LevelOverride {
                    level: *level,
                    start: Some(*start),
                    definition: None,
                })
                .collect();
            // A list goes on counting where another one of its definition ended.
            let is_known = std::mem::replace(&mut seen[id as usize], true);
            let is_word = self.definitions[*definition].number_id.is_some();
            if is_known && overrides.is_empty() && !is_word {
                overrides = self.definitions[*definition]
                    .levels
                    .iter()
                    .filter(|level| level.format != NumberFormat::Bullet)
                    .map(|level| LevelOverride {
                        level: level.level,
                        start: Some(level.start),
                        definition: None,
                    })
                    .collect();
            }
            numbering.set_list(List {
                id: index as i32 + 1,
                definition: id,
                overrides,
            });
        }
    }
}

/// A level of a list with a marker.
fn level_of(index: u8, marker: &Marker, indent: i32, start: i32) -> Level {
    let number = format!("%{}.", index + 1);
    let (format, text) = match marker {
        Marker::Bullet(text, _) => (NumberFormat::Bullet, *text),
        Marker::Number(format) => (*format, number.as_str()),
        Marker::Text(text) => (NumberFormat::Bullet, text.trim_end()),
        Marker::None => (NumberFormat::None, ""),
    };
    let mut level = Level::new(index, format, text);
    level.start = start;
    if let Marker::Bullet(_, font) = marker {
        let mut run = RunProps {
            font_hint: Some(FontHint::Default),
            ..RunProps::default()
        };
        run.set_font(*font);
        run.font_east_asia = None;
        level.run = Arc::new(run);
    }
    level.paragraph = Arc::new(ParagraphProps {
        indent_start: Some(indent),
        first_line: Some(HANGING),
        ..ParagraphProps::default()
    });
    level
}

impl Reader<'_> {
    /// The place of a paragraph in a list of Word.
    pub(super) fn word_list(
        &mut self,
        word: &WordList,
        node: NodeId,
        look: &Look,
        states_indent: bool,
    ) -> Item {
        let definition = match self.lists.word_definitions.get(&word.list) {
            Some(definition) => *definition,
            None => {
                let definition = self.word_definition(&word.list);
                self.lists.definitions.push(definition);
                let index = self.lists.definitions.len() - 1;
                self.lists.word_definitions.insert(word.list.clone(), index);
                index
            }
        };
        let index = usize::from(word.level);
        if !self.lists.definitions[definition].defined[index] {
            // Without its definition the number itself says how it is made.
            let shown = self.shown_number(node);
            let indent = (twips(look.left), look.first_line.unwrap_or(HANGING));
            let level = guessed_level(word.level, &shown, indent);
            let known = &mut self.lists.definitions[definition];
            known.levels[index] = level;
            known.defined[index] = true;
        }
        // Word leaves out the indent that the style of the paragraphs has.
        let known = &mut self.lists.definitions[definition].levels[index];
        if known.paragraph.indent_start.is_none() {
            Arc::make_mut(&mut known.paragraph).indent_start = Some(twips(look.left));
        }
        let key = (word.list.clone(), word.over.clone());
        let list = match self.lists.word_lists.get(&key) {
            Some(list) => *list,
            None => {
                let starts = self
                    .sheet
                    .list(&word.list)
                    .iter()
                    .filter(|rule| rule.over == Some(&*word.over))
                    .filter_map(|rule| {
                        let level = rule.level.filter(|level| (1..=9).contains(level))?;
                        let start = rule
                            .block
                            .iter()
                            .find(|one| one.name == "mso-level-start-at")?;
                        Some((level - 1, start.value.parse().ok()?))
                    })
                    .collect();
                let list = self.lists.add(definition, starts);
                self.lists.word_lists.insert(key, list);
                list
            }
        };
        let level = &self.lists.definitions[definition].levels[index];
        Item {
            list,
            level: word.level,
            indent: level.paragraph.indent_start.unwrap_or(0),
            first_line: level.paragraph.first_line.unwrap_or(0),
            keeps_indent: !states_indent,
        }
    }

    /// What the rules of `@list` say.
    fn word_definition(&self, name: &str) -> Definition {
        let mut definition = self.lists.new_definition(true);
        definition.kind = ListKind::MultiLevel;
        for level in &mut definition.levels {
            level.justification = Justification::Start;
        }
        for rule in self
            .sheet
            .list(name)
            .iter()
            .filter(|rule| rule.over.is_none())
        {
            let get = |name: &str| {
                rule.block
                    .iter()
                    .rev()
                    .find(|one| one.name == name)
                    .map(|one| &*one.value)
            };
            let Some(level) = rule.level else {
                if get("mso-list-type") == Some("hybrid") {
                    definition.kind = ListKind::HybridMultiLevel;
                }
                definition.number_id = get("mso-list-id").map(|id| {
                    id.parse::<u32>()
                        .map_or_else(|_| id.into(), |id| format!("{id:08X}").as_str().into())
                });
                let template = get("mso-list-template-ids").and_then(|ids| words(ids).next());
                definition.template = template
                    .and_then(|id| id.parse::<i64>().ok())
                    .map(|id| format!("{:08X}", id as u32).as_str().into());
                continue;
            };
            let Some(index) = (level as usize).checked_sub(1).filter(|index| *index < 9) else {
                continue;
            };
            let base = Look::default();
            let mut styler = Styler::new(&base, self.kind);
            styler.declarations(rule.block.iter().map(|one| (&*one.name, &*one.value)));
            let (look, own) = styler.finish("p");
            definition.levels[index] = word_level(index as u8, &get, &look, &own);
            definition.defined[index] = true;
        }
        definition
    }

    /// The number in front of a paragraph of Word for programs that do not know lists.
    fn shown_number(&self, node: NodeId) -> String {
        let tree = self.tree;
        let is_number = |element: &Element<'_>| {
            element.attr("style").is_some_and(|style| {
                let style = style.to_ascii_lowercase();
                style.contains("mso-list:ignore") || style.contains("mso-list: ignore")
            })
        };
        tree.all_in(node)
            .take(50)
            .find(|node| tree.element(*node).is_some_and(is_number))
            .map_or(String::new(), |node| tree.text_of(node))
            .trim_matches(|char: char| char.is_whitespace())
            .to_owned()
    }
}

/// A level as `@list l0:level1` states it.
fn word_level<'v>(
    index: u8,
    get: &dyn Fn(&str) -> Option<&'v str>,
    look: &Look,
    own: &Own,
) -> Level {
    let format = match get("mso-level-number-format") {
        None => NumberFormat::Decimal,
        Some("image-bullet") => NumberFormat::Bullet,
        Some("roman-lower") => NumberFormat::LowerRoman,
        Some("roman-upper") => NumberFormat::UpperRoman,
        Some("alpha-lower") => NumberFormat::LowerLetter,
        Some("alpha-upper") => NumberFormat::UpperLetter,
        Some("arabic-leading-zero") => NumberFormat::DecimalZero,
        Some(name) => NumberFormat::parse(&camel(name)).unwrap_or(NumberFormat::Decimal),
    };
    let usual = format!("%{}.", index + 1);
    let text = match get("mso-level-text") {
        Some("none") => String::new(),
        Some(text) => unquoted(text).into_owned(),
        None if format == NumberFormat::None => String::new(),
        None => usual,
    };
    // Symbols are written as the letters at their places.
    let font = match &look.run.font_ascii {
        Some(FontRef::Name(name)) => name.as_str(),
        _ => "",
    };
    let is_symbols = matches!(
        font,
        "Symbol" | "Wingdings" | "Wingdings 2" | "Wingdings 3" | "Webdings"
    );
    let text = if format == NumberFormat::Bullet && is_symbols {
        text.encode_utf16()
            .filter_map(|unit| {
                let byte = crate::rtf::western_byte(unit);
                char::from_u32(byte.map_or(u32::from(unit), |byte| 0xF000 + u32::from(byte)))
            })
            .collect()
    } else {
        text
    };
    let mut level = Level::new(index, format, &*text);
    let start = get("mso-level-start-at").and_then(|start| start.parse().ok());
    level.start = start.unwrap_or(1);
    level.suffix = match get("mso-level-suffix") {
        Some("space") => LevelSuffix::Space,
        Some("none") => LevelSuffix::Nothing,
        _ => LevelSuffix::Tab,
    };
    level.justification = match get("mso-level-number-position") {
        Some("right") => Justification::End,
        Some("center") => Justification::Center,
        _ => Justification::Start,
    };
    level.legal = get("mso-level-legal-format") == Some("yes");
    if let Some(after) = get("mso-level-reset-level") {
        level.restart = after
            .strip_prefix("level")
            .unwrap_or(after)
            .parse()
            .ok()
            .or((after == "never").then_some(0));
    }
    let mut run = look.run.clone();
    if run.size.is_none() {
        Arc::make_mut(&mut run).size_complex = None;
    }
    level.run = run;
    let mut paragraph = ParagraphProps {
        indent_start: own.margin[3].map(twips),
        first_line: look.first_line,
        ..ParagraphProps::default()
    };
    let stop = get("mso-level-tab-stop").filter(|stop| *stop != "none");
    let units = crate::html::css::value::Units {
        em: super::look::USUAL_SIZE,
        root: super::look::USUAL_SIZE,
        whole: 0.0,
    };
    if let Some(stop) = stop.and_then(|stop| crate::html::css::value::length(stop, units)) {
        paragraph.tabs = Some(vec![Tab {
            position: twips(stop),
            kind: TabKind::Number,
            leader: TabLeader::None,
        }]);
    }
    level.paragraph = Arc::new(paragraph);
    level
}

/// The level whose number looks like `shown`.
fn guessed_level(index: u8, shown: &str, (indent, first_line): (i32, i32)) -> Level {
    let inner = shown.trim_matches(|char: char| !char.is_alphanumeric());
    let is_number = !inner.is_empty() && inner.bytes().all(|byte| byte.is_ascii_digit());
    let is_roman =
        |signs: &str| !inner.is_empty() && inner.chars().all(|char| signs.contains(char));
    let is_letter = |range: std::ops::RangeInclusive<u8>| {
        inner.len() == 1 && inner.bytes().all(|byte| range.contains(&byte))
    };
    let has_signs = shown.len() > inner.len();
    let format = if is_number {
        NumberFormat::Decimal
    } else if !has_signs {
        NumberFormat::Bullet
    } else if is_roman("ivx") {
        NumberFormat::LowerRoman
    } else if is_roman("IVX") {
        NumberFormat::UpperRoman
    } else if is_letter(b'a'..=b'z') {
        NumberFormat::LowerLetter
    } else if is_letter(b'A'..=b'Z') {
        NumberFormat::UpperLetter
    } else {
        NumberFormat::Bullet
    };
    let marker = match format {
        NumberFormat::Bullet => match shown {
            "" | "·" | "•" | "\u{F0B7}" => Marker::Bullet("\u{F0B7}", "Symbol"),
            "o" => Marker::Bullet("o", "Courier New"),
            "§" | "\u{F0A7}" => Marker::Bullet("\u{F0A7}", "Wingdings"),
            "ü" => Marker::Bullet("\u{F0FC}", "Wingdings"),
            "Ø" => Marker::Bullet("\u{F0D8}", "Wingdings"),
            "v" => Marker::Bullet("\u{F076}", "Wingdings"),
            shown => Marker::Text(shown.chars().take(20).collect::<String>().as_str().into()),
        },
        format => Marker::Number(format),
    };
    let mut level = level_of(index, &marker, indent, 1);
    if format != NumberFormat::Bullet {
        level.text = shown
            .replacen(inner, &format!("%{}", index + 1), 1)
            .as_str()
            .into();
    }
    Arc::make_mut(&mut level.paragraph).first_line = Some(first_line);
    level
}
