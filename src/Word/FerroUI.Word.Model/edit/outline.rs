//! The outline of a document: its headings, and moving or changing what is under one of them.

use super::refs::heading_level;
use super::update::shown_text;
use super::{Action, Editor, Selection};
use crate::content::*;
use crate::resolve::ListCounters;
use crate::{Path, Position, TextRange};

/// A heading of the body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    /// 1 for the highest one, 9 for the lowest one.
    pub level: u8,
    /// The number that its list gives it.
    pub number: String,
    pub text: String,
    pub range: TextRange,
}

impl Heading {
    /// The index of its paragraph among the blocks of the body.
    pub fn block(&self) -> usize {
        self.range.start.path.block as usize
    }
}

impl Editor {
    /// The headings of the body in the order of the text. Those in tables are not among them, as
    /// nothing is under them.
    pub fn headings(&mut self) -> Vec<Heading> {
        let body = self.document.body().clone();
        let resolver = self.resolver();
        let mut counters = ListCounters::default();
        let mut headings = Vec::new();
        for (path, paragraph) in body.paragraphs(&body.first(), &body.last()) {
            let is_top = path.steps.is_empty();
            let format = match is_top {
                true => resolver.paragraph(&paragraph.props, None),
                false => resolver.paragraph_in(&body, &path),
            };
            let number = format
                .list
                .and_then(|(list, level)| counters.label(resolver, list, level));
            let outline = format.props.outline_level.filter(|level| *level < 9);
            let level = heading_level(resolver, paragraph).or(outline.map(|level| level + 1));
            let Some(level) = level.filter(|_| is_top && !paragraph.is_empty()) else {
                continue;
            };
            let text = shown_text(paragraph).plain_text();
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() {
                continue;
            }
            headings.push(Heading {
                level,
                number: number.unwrap_or_default(),
                text,
                range: TextRange {
                    start: Position::new(StoryId::BODY, path.clone(), 0),
                    end: Position::new(StoryId::BODY, path, paragraph.len()),
                },
            });
        }
        headings
    }

    /// The headings that are under one of a list, which follow it.
    fn below(headings: &[Heading], index: usize) -> usize {
        let level = headings[index].level;
        let under = headings[index + 1..].iter();
        under.take_while(|heading| heading.level > level).count()
    }

    /// The blocks of a heading with everything under it.
    fn section_of(&self, headings: &[Heading], index: usize) -> std::ops::Range<usize> {
        let next = index + 1 + Self::below(headings, index);
        let end = headings
            .get(next)
            .map_or(self.document.body().blocks.len(), Heading::block);
        headings[index].block()..end
    }

    /// Selects a heading with the text under it.
    pub fn select_heading(&mut self, headings: &[Heading], index: usize) -> bool {
        if index >= headings.len() {
            return false;
        }
        let blocks = self.section_of(headings, index);
        let body = self.document.body();
        let end = if blocks.end < body.blocks.len() {
            Position::new(StoryId::BODY, body.nearest(&Path::top(blocks.end)), 0)
        } else {
            self.document.end_of(StoryId::BODY)
        };
        self.select(Selection::new(headings[index].range.start.clone(), end));
        true
    }

    /// Moves a heading with the text under it before another one, or to the end of the document.
    pub fn move_heading(
        &mut self,
        headings: &[Heading],
        index: usize,
        before: Option<usize>,
    ) -> bool {
        if index >= headings.len() {
            return false;
        }
        let blocks = self.section_of(headings, index);
        let to = before
            .and_then(|before| headings.get(before))
            .map_or(self.document.body().blocks.len(), Heading::block);
        self.move_blocks(StoryId::BODY, blocks, to)
    }

    /// Makes a heading one of the next or the previous level, with those under it.
    pub fn change_heading(&mut self, headings: &[Heading], index: usize, deeper: bool) -> bool {
        let Some(heading) = headings.get(index) else {
            return false;
        };
        let count = 1 + Self::below(headings, index);
        let all = &headings[index..index + count];
        let fits = match deeper {
            true => all.iter().all(|heading| heading.level < 9),
            false => heading.level > 1,
        };
        if !fits || !all.iter().all(|heading| self.can_format(&heading.range)) {
            return false;
        }
        let selection = self.selection.clone();
        self.change(Action::Style, |editor| {
            for heading in all {
                let level = match deeper {
                    true => heading.level + 1,
                    false => heading.level - 1,
                };
                editor.selection = Selection::at(heading.range.start.clone());
                editor.set_style_by_name(&format!("heading {level}"));
            }
            editor.selection = selection;
        });
        true
    }

    /// Moves blocks of a story before another one of its blocks.
    pub(super) fn move_blocks(
        &mut self,
        story: StoryId,
        moved: std::ops::Range<usize>,
        to: usize,
    ) -> bool {
        let Some(content) = self.document.story(story) else {
            return false;
        };
        let count = content.blocks.len();
        if moved.is_empty() || moved.end > count || to > count || moved.contains(&to) {
            return false;
        }
        if to == moved.end {
            return false;
        }
        let all = moved.start.min(to)..moved.end.max(to);
        let mut blocks = content.blocks[all.clone()].to_vec();
        let length = moved.len() as i64;
        let (own, others) = if to < moved.start {
            blocks.rotate_right(moved.len());
            (to as i64 - moved.start as i64, length)
        } else {
            blocks.rotate_left(moved.len());
            (to as i64 - moved.end as i64, -length)
        };
        // A story ends with a paragraph.
        let ends = all.end < count
            || matches!(blocks.last().map(|last| &**last), Some(Block::Paragraph(_)));
        let last = Path::top(all.end - 1);
        let whole = TextRange {
            start: Position::new(story, content.nearest(&Path::top(all.start)), 0),
            end: match content.paragraphs(&last, &last).last() {
                Some((path, paragraph)) => Position::new(story, path, paragraph.len()),
                None => Position::new(story, last, 0),
            },
        };
        if !ends || !self.can_edit(&whole) {
            return false;
        }
        self.change(Action::Move, |editor| {
            let shift = |mut position: Position| {
                let block = position.path.block as usize;
                if position.story == story && all.contains(&block) {
                    let by = if moved.contains(&block) { own } else { others };
                    position.path.block = (block as i64 + by) as u32;
                }
                position
            };
            let mut selection = editor.selection.clone();
            selection.anchor = shift(selection.anchor);
            selection.focus = shift(selection.focus);
            editor.replace_blocks(story, &Path::top(all.start), all.len(), blocks);
            editor.selection = selection;
        });
        true
    }
}
