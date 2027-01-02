//! Bullets and numbers.

use super::shape_text::Looks;
use super::{Action, Editor};
use crate::content::*;
use crate::props::*;
use crate::Level;
use crate::{AbstractList, LevelOverride, LevelSuffix, ListKind, Path, Position, Str, TextRange};
use std::sync::Arc;

/// The width of a level of a list in twips.
const STEP: i32 = 720;
const HANGING: i32 = 360;

/// The bullets of the levels: the character, and the font it is taken from.
const BULLETS: [(&str, &str); 3] = [
    ("\u{F0B7}", "Symbol"),
    ("o", "Courier New"),
    ("\u{F0A7}", "Wingdings"),
];

/// Lists with a number for each level that are offered ready-made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outline {
    /// `1)`, `a)`, `i)`
    Parentheses,
    /// `1.`, `1.1.`, `1.1.1.`
    Decimal,
    /// Bullets of different shapes.
    Bullets,
    /// `1`, `1.1`, `1.1.1`, for the headings.
    Headings,
    /// `I.`, `A.`, `1.`, for the headings.
    Roman,
    /// `Chapter 1`, for the headings.
    Chapter,
    /// `Article I.`, `Section 1.01`, for the headings.
    Articles,
}

impl AbstractList {
    fn with_levels(kind: ListKind, levels: Vec<Level>) -> Self {
        Self {
            id: 0,
            kind: Some(kind),
            name: None,
            number_id: None,
            template: None,
            style_link: None,
            number_style_link: None,
            restart_after_break: None,
            levels,
            extra: Vec::new(),
        }
    }

    /// A list of bullets. The first level has the bullet given, the others the usual ones.
    pub fn bullets(text: &str, font: Option<&str>) -> Self {
        let level = |index: u8| {
            let (text, font) = match index {
                0 => (text, font),
                _ => {
                    let (text, font) = BULLETS[usize::from(index) % 3];
                    (text, Some(font))
                }
            };
            let mut level = indented(Level::new(index, NumberFormat::Bullet, text));
            if let Some(font) = font {
                let mut run = RunProps {
                    font_hint: Some(FontHint::Default),
                    ..RunProps::default()
                };
                run.set_font(font);
                run.font_east_asia = None;
                level.run = Arc::new(run);
            }
            level
        };
        Self::with_levels(ListKind::HybridMultiLevel, (0..9).map(level).collect())
    }

    pub fn usual_bullets() -> Self {
        Self::bullets(BULLETS[0].0, Some(BULLETS[0].1))
    }

    /// A list of numbers. `text` is the text of the first level, with `%1` for the number; the
    /// other levels have letters, roman numbers and decimals with the same signs around them.
    pub fn numbers(format: NumberFormat, text: &str) -> Self {
        let level = |index: u8| {
            let format = match index {
                0 => format,
                _ => match index % 3 {
                    0 => NumberFormat::Decimal,
                    1 => NumberFormat::LowerLetter,
                    _ => NumberFormat::LowerRoman,
                },
            };
            let text = text.replace("%1", &format!("%{}", index + 1));
            let mut level = indented(Level::new(index, format, text));
            if format == NumberFormat::LowerRoman {
                // Roman numbers end at the same place, as they differ much in width.
                level.justification = Justification::End;
            }
            level
        };
        Self::with_levels(ListKind::HybridMultiLevel, (0..9).map(level).collect())
    }

    /// A list with a number for each level.
    pub fn outline(kind: Outline) -> Self {
        use NumberFormat::{Decimal, LowerLetter, LowerRoman, UpperLetter, UpperRoman};
        let chain = |index: u8| -> String {
            (1..=index + 1)
                .map(|number| format!("%{number}"))
                .collect::<Vec<_>>()
                .join(".")
        };
        let level = |index: u8| {
            let own = format!("%{}", index + 1);
            let (format, text) = match kind {
                Outline::Parentheses => {
                    let format = [Decimal, LowerLetter, LowerRoman][usize::from(index) % 3];
                    let text = match index {
                        0..3 => format!("{own})"),
                        3..6 => format!("({own})"),
                        _ => format!("{own}."),
                    };
                    (format, text)
                }
                Outline::Decimal => (Decimal, chain(index) + "."),
                Outline::Headings => (Decimal, chain(index)),
                Outline::Bullets => {
                    let text = ["\u{2756}", "\u{27A2}", "\u{25AA}", "\u{2022}", "\u{25C6}"]
                        [usize::from(index) % 5];
                    (NumberFormat::Bullet, text.to_owned())
                }
                Outline::Roman => {
                    let format = [UpperRoman, UpperLetter, Decimal, LowerLetter, Decimal]
                        [usize::from(index) % 5];
                    let text = match index {
                        0..3 => format!("{own}."),
                        3 => format!("{own})"),
                        _ => format!("({own})"),
                    };
                    (format, text)
                }
                Outline::Chapter => match index {
                    0 => (Decimal, format!("Chapter {own}")),
                    _ => (NumberFormat::None, String::new()),
                },
                Outline::Articles => match index {
                    0 => (UpperRoman, format!("Article {own}.")),
                    1 => (NumberFormat::DecimalZero, "Section %1.%2".to_owned()),
                    _ => (
                        [LowerLetter, LowerRoman][usize::from(index) % 2],
                        format!("({own})"),
                    ),
                },
            };
            let mut level = Level::new(index, format, text);
            level.legal = kind == Outline::Articles && index == 1;
            let index = i32::from(index);
            let (start, hanging) = match kind {
                Outline::Parentheses | Outline::Bullets => (HANGING * (index + 1), HANGING),
                Outline::Decimal => {
                    let hanging = [360, 432, 504, 648, 792, 936, 1080, 1224, 1440];
                    (HANGING * (index + 1), hanging[index as usize])
                }
                Outline::Headings => (432 + 144 * index, 432 + 144 * index),
                Outline::Roman => (STEP * index, 0),
                Outline::Chapter | Outline::Articles => (0, 0),
            };
            if matches!(kind, Outline::Chapter | Outline::Articles) {
                level.suffix = LevelSuffix::Space;
            }
            level.paragraph = Arc::new(ParagraphProps {
                indent_start: Some(start),
                first_line: Some(-hanging),
                ..ParagraphProps::default()
            });
            level
        };
        Self::with_levels(ListKind::MultiLevel, (0..9).map(level).collect())
    }

    /// Whether the numbers or bullets look the same in both.
    pub fn looks_like(&self, other: &Self) -> bool {
        let font = |level: &Level| level.run.font_ascii.clone();
        let same = |one: &Level, two: &Level| {
            one.format == two.format && one.text == two.text && font(one) == font(two)
        };
        match (self.levels.first(), other.levels.first()) {
            (Some(one), Some(two)) if same(one, two) => {
                // Lists of several levels also have to agree in the others.
                let outline = |list: &Self| list.kind == Some(ListKind::MultiLevel);
                !(outline(self) || outline(other))
                    || self
                        .levels
                        .iter()
                        .zip(&other.levels)
                        .all(|(one, two)| same(one, two))
            }
            _ => false,
        }
    }
}

fn indented(mut level: Level) -> Level {
    level.paragraph = Arc::new(ParagraphProps {
        indent_start: Some(STEP * (i32::from(level.level) + 1)),
        first_line: Some(-HANGING),
        ..ParagraphProps::default()
    });
    level
}

/// The list and the level of a paragraph, each with the style of it.
type Listed = Option<(i32, u8)>;

impl Editor {
    /// The list and the level of a paragraph.
    pub(crate) fn list_of(&mut self, story: StoryId, path: &Path) -> Listed {
        let content = self.document.story(story)?.clone();
        content.paragraph(path)?;
        self.resolver().paragraph_in(&content, path).list
    }

    /// Whether all selected paragraphs are in lists.
    pub fn in_list(&mut self) -> bool {
        let story = self.selection.focus.story;
        let paths = self.selected_paragraphs();
        !paths.is_empty() && paths.iter().all(|path| self.list_of(story, path).is_some())
    }

    /// Makes the selected paragraphs a list that looks like `list`, or takes them out of it when
    /// all of them are in such a list. Goes on with the list of the paragraph before or behind.
    pub fn toggle_list(&mut self, list: &AbstractList) -> bool {
        let in_shapes = self.in_shapes(Looks::Paragraphs, Action::List, &mut |editor| {
            editor.toggle_list(list)
        });
        if let Some(is_done) = in_shapes {
            return is_done;
        }
        let story = self.selection.focus.story;
        let paths = self.selected_paragraphs();
        let looks = |editor: &mut Self, path: &Path| {
            let (number, level) = editor.list_of(story, path)?;
            let numbering = &editor.document.numbering;
            let known =
                numbering.definition_of(numbering.list(number)?, &editor.document.styles)?;
            // At a deeper level the kind of the list counts, and not its first number.
            let same = known.looks_like(list)
                || level > 0 && {
                    let bullet = |list: &AbstractList, level: u8| {
                        list.levels
                            .get(usize::from(level))
                            .map(|level| level.format == NumberFormat::Bullet)
                    };
                    bullet(known, level) == bullet(list, 0)
                };
            same.then_some(number)
        };
        if !paths.is_empty() && paths.iter().all(|path| looks(self, path).is_some()) {
            return self.remove_list();
        }
        let (Some(first), Some(last)) = (paths.first(), paths.last()) else {
            return false;
        };
        let before = first
            .index()
            .checked_sub(1)
            .map(|index| first.with_index(index));
        let behind = last.with_index(last.index() + 1);
        let neighbour = before
            .and_then(|path| looks(self, &path))
            .or_else(|| looks(self, &behind));
        // Bullets do not count, so one list of them is enough.
        let bullets = list
            .levels
            .first()
            .is_some_and(|level| level.format == NumberFormat::Bullet);
        let known = || {
            let numbering = &self.document.numbering;
            numbering
                .lists()
                .find(|known| {
                    known.overrides.is_empty()
                        && numbering
                            .definition(known.definition)
                            .is_some_and(|definition| definition.looks_like(list))
                })
                .map(|known| known.id)
        };
        let found = neighbour.or_else(|| bullets.then(known).flatten());
        self.change(Action::List, |editor| {
            let number = match found {
                Some(number) => number,
                None => Arc::make_mut(&mut editor.document.numbering).add(list.clone()),
            };
            editor.set_list(number)
        })
    }

    /// Puts the selected paragraphs into a list of the document.
    pub fn set_list(&mut self, list: i32) -> bool {
        let list_style = self
            .document
            .styles
            .by_name("List Paragraph")
            .map(|style| style.id.clone());
        self.change_paragraphs(Action::List, &mut |props, base| {
            let level = props.list.or(base.list).and_then(|list| list.level);
            props.list = Some(ListRef {
                list: Some(list),
                level: Some(level.unwrap_or(0)),
            });
            props.indent_start = None;
            props.indent_start_chars = None;
            props.first_line = None;
            props.first_line_chars = None;
            if props.style.is_none() {
                props.style.clone_from(&list_style);
            }
        })
    }

    /// Takes the selected paragraphs out of their lists.
    pub fn remove_list(&mut self) -> bool {
        let list_style = self
            .document
            .styles
            .by_name("List Paragraph")
            .map(|style| style.id.clone());
        let styles = self.document.styles.clone();
        self.change_paragraphs(Action::List, &mut |props, _| {
            if props.style.is_some() && props.style == list_style {
                props.style = None;
            }
            props.list = styled_list(&styles, props).then_some(ListRef {
                list: Some(0),
                level: None,
            });
            props.indent_start = None;
            props.first_line = None;
        })
    }

    /// Moves the selected paragraphs of lists to the next deeper level or back.
    pub fn change_level(&mut self, deeper: bool) -> bool {
        self.change_paragraphs(Action::List, &mut |props, base| {
            let Some(mut list) = props.list.or(base.list) else {
                return;
            };
            let level = list.level.unwrap_or(0);
            list.level = Some(if deeper {
                (level + 1).min(8)
            } else {
                level.saturating_sub(1)
            });
            props.list = Some(list);
            props.indent_start = None;
            props.first_line = None;
        })
    }

    pub fn set_level(&mut self, level: u8) -> bool {
        self.change_paragraphs(Action::List, &mut |props, base| {
            if let Some(mut list) = props.list.or(base.list) {
                list.level = Some(level.min(8));
                props.list = Some(list);
                props.indent_start = None;
                props.first_line = None;
            }
        })
    }

    /// Lets the numbers of the list start anew at the first selected paragraph.
    pub fn restart_list(&mut self, start: i32) -> bool {
        let story = self.selection.focus.story;
        let Some(path) = self.selected_paragraphs().into_iter().next() else {
            return false;
        };
        let Some((number, level)) = self.list_of(story, &path) else {
            return false;
        };
        let Some(mut list) = self
            .document
            .numbering
            .list(number)
            .map(|list| (**list).clone())
        else {
            return false;
        };
        self.change(Action::List, |editor| {
            list.overrides.retain(|change| change.level != level);
            list.overrides.push(LevelOverride {
                level,
                start: Some(start),
                definition: None,
            });
            list.overrides.sort_by_key(|change| change.level);
            let numbering = Arc::make_mut(&mut editor.document.numbering);
            list.id = numbering.add_list(list.definition);
            let new = list.id;
            numbering.set_list(list);
            editor.replace_list(story, &path, number, new);
        });
        true
    }

    /// Lets the numbers go on from the list before that looks the same.
    pub fn continue_list(&mut self) -> bool {
        let story = self.selection.focus.story;
        let Some(path) = self.selected_paragraphs().into_iter().next() else {
            return false;
        };
        let Some((number, _)) = self.list_of(story, &path) else {
            return false;
        };
        let Some(content) = self.document.story(story).cloned() else {
            return false;
        };
        let definition = |editor: &Self, number: i32| {
            let list = editor.document.numbering.list(number)?;
            editor
                .document
                .numbering
                .definition_of(list, &editor.document.styles)
                .cloned()
        };
        let Some(own) = definition(self, number) else {
            return false;
        };
        let mut before = content.previous(&path);
        while let Some(at) = before {
            if let Some((other, _)) = self.list_of(story, &at) {
                let same = definition(self, other)
                    .is_some_and(|other| other.id == own.id || other.looks_like(&own));
                if other != number && same {
                    self.change(Action::List, |editor| {
                        editor.replace_list(story, &path, number, other);
                    });
                    return true;
                }
            }
            before = content.previous(&at);
        }
        false
    }

    /// Puts the paragraphs of a list from one on into another list.
    fn replace_list(&mut self, story: StoryId, from: &Path, old: i32, new: i32) {
        let Some(content) = self.document.story(story).cloned() else {
            return;
        };
        let mut paths = Vec::new();
        for (path, _) in content.paragraphs(from, &content.last()) {
            if self
                .list_of(story, &path)
                .is_some_and(|(list, _)| list == old)
            {
                paths.push(path);
            }
        }
        self.change_paragraphs_at(story, &paths, &mut |props, base| {
            let level = props.list.or(base.list).and_then(|list| list.level);
            props.list = Some(ListRef {
                list: Some(new),
                level,
            });
        });
    }

    /// Changes the definition of the list at the caret, for all of its paragraphs.
    pub fn change_list(&mut self, change: impl FnOnce(&mut AbstractList, u8)) -> bool {
        let position = self.selection.focus.clone();
        let Some((number, level)) = self.list_of(position.story, &position.path) else {
            return false;
        };
        let numbering = &self.document.numbering;
        let Some(definition) = numbering
            .list(number)
            .and_then(|list| numbering.definition_of(list, &self.document.styles))
            .map(|definition| (**definition).clone())
        else {
            return false;
        };
        self.change(Action::List, |editor| {
            let mut definition = definition;
            change(&mut definition, level);
            Arc::make_mut(&mut editor.document.numbering).set_definition(definition);
        });
        true
    }

    /// Lets styles number their paragraphs with levels of the list at the caret.
    pub fn link_list_styles(&mut self, linked: &[(Str, u8)]) -> bool {
        let position = self.selection.focus.clone();
        let Some((number, _)) = self.list_of(position.story, &position.path) else {
            return false;
        };
        self.change(Action::List, |editor| {
            let styles = Arc::make_mut(&mut editor.document.styles);
            let all: Vec<Arc<crate::Style>> = styles.iter().cloned().collect();
            for style in all {
                let level = linked.iter().find(|(id, _)| *id == style.id);
                let old = style.props.paragraph.list;
                let list = match level {
                    Some((_, level)) => Some(ListRef {
                        list: Some(number),
                        level: Some(*level),
                    }),
                    None if old.is_some_and(|old| old.list == Some(number)) => None,
                    None => continue,
                };
                if list != old {
                    let mut style = (*style).clone();
                    Arc::make_mut(&mut style.props.paragraph).list = list;
                    styles.set(style);
                }
            }
        });
        true
    }

    /// Numbers the headings of the document with a list, each style with its level.
    pub fn number_headings(&mut self, mut list: AbstractList) -> bool {
        self.change(Action::List, |editor| {
            let mut ids: Vec<(u8, Str)> = Vec::new();
            for level in 1..=9_u8 {
                let name = format!("heading {level}");
                if let Some(id) = editor.need_style(&name) {
                    ids.push((level - 1, id));
                }
            }
            for (level, id) in &ids {
                if let Some(level) = list.levels.get_mut(usize::from(*level)) {
                    level.style = Some(id.clone());
                }
            }
            let number = Arc::make_mut(&mut editor.document.numbering).add(list);
            let styles = Arc::make_mut(&mut editor.document.styles);
            for (level, id) in ids {
                if let Some(style) = styles.get(&id) {
                    let mut style = (**style).clone();
                    let props = Arc::make_mut(&mut style.props.paragraph);
                    props.list = Some(ListRef {
                        list: Some(number),
                        level: Some(level),
                    });
                    styles.set(style);
                }
            }
        });
        true
    }

    /// Ends the list at an empty paragraph, or goes back one level.
    pub(crate) fn leave_list(&mut self, position: &Position) -> bool {
        let Some((_, level)) = self.list_of(position.story, &position.path) else {
            return false;
        };
        self.selection = super::Selection::at(position.clone());
        if level > 0 {
            self.change_level(false)
        } else {
            self.remove_list()
        }
    }

    /// Takes the number and then the indent off the paragraph that starts at the caret. Nothing
    /// happens to one without them.
    pub(crate) fn loosen(&mut self, position: &Position) -> bool {
        let Some(content) = self.document.story(position.story).cloned() else {
            return false;
        };
        if content.paragraph(&position.path).is_none() {
            return false;
        }
        let format = self.resolver().paragraph_in(&content, &position.path);
        let indent = format.props.indent_start.unwrap_or(0);
        let first = format.props.first_line.unwrap_or(0);
        if format.list.is_some() {
            let styles = self.document.styles.clone();
            // The text stays where it is.
            return self.change_paragraphs(Action::List, &mut |props, _| {
                props.list = styled_list(&styles, props).then_some(ListRef {
                    list: Some(0),
                    level: None,
                });
                props.indent_start = (indent != 0).then_some(indent);
                props.first_line = None;
            });
        }
        let paragraph = content.paragraph(&position.path);
        let own = paragraph.is_some_and(|paragraph| {
            paragraph
                .props
                .indent_start
                .is_some_and(|indent| indent > 0)
                || paragraph.props.first_line.is_some_and(|first| first > 0)
        });
        if !own || !self.can_format(&TextRange::at(position.clone())) {
            return false;
        }
        let over = if first > 0 {
            ParagraphProps {
                first_line: Some(0),
                ..ParagraphProps::default()
            }
        } else {
            let step = self.document.settings.default_tab().max(1);
            ParagraphProps {
                indent_start: Some(((indent - 1).div_euclid(step) * step).max(0)),
                first_line: Some(0),
                ..ParagraphProps::default()
            }
        };
        self.format_paragraphs(&over)
    }
}

/// Whether the style of a paragraph puts it into a list.
fn styled_list(styles: &crate::Styles, props: &ParagraphProps) -> bool {
    props.style.as_deref().is_some_and(|id| {
        styles
            .chain(id)
            .iter()
            .any(|style| style.props.paragraph.list.is_some())
    })
}
