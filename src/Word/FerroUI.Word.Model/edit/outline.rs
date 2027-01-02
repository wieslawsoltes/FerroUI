//! The outline of a document: its headings, and moving or changing what is under one of them.

use super::refs::heading_level;
use super::update::shown_text;
use super::{Action, Editor, Selection};
use crate::content::*;
use crate::resolve::ListCounters;
use crate::{Path, Position, TextRange};
use std::sync::Arc;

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
        self.select_blocks(blocks)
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

    /// The level of a block of the body when it is a heading: 1 for the highest one.
    pub(super) fn level_of(&mut self, block: usize) -> Option<u8> {
        let block = self.document.body().blocks.get(block)?.clone();
        let paragraph = block.paragraph()?;
        let format = self.resolver().paragraph(&paragraph.props, None);
        let level = format.props.outline_level.filter(|level| *level < 9);
        level.map(|level| level + 1)
    }

    /// A heading of the body with everything under it, or another block alone.
    pub fn section_at(&mut self, block: usize) -> std::ops::Range<usize> {
        let count = self.document.body().blocks.len();
        let Some(level) = self.level_of(block) else {
            return block..(block + 1).min(count);
        };
        let next = |next: &usize| self.level_of(*next).is_some_and(|next| next <= level);
        let end = (block + 1..count).find(next).unwrap_or(count);
        block..end
    }

    /// Selects blocks of the body with the marks of their paragraphs.
    pub fn select_blocks(&mut self, blocks: std::ops::Range<usize>) -> bool {
        let body = self.document.body();
        if blocks.is_empty() || blocks.end > body.blocks.len() {
            return false;
        }
        let start_of = |block: usize| {
            let path = body.nearest(&Path::top(block));
            Position::new(StoryId::BODY, path, 0)
        };
        let end = match blocks.end < body.blocks.len() {
            true => start_of(blocks.end),
            false => self.document.end_of(StoryId::BODY),
        };
        let start = start_of(blocks.start);
        self.select(Selection::new(start, end));
        true
    }

    /// Moves a heading of the body with everything under it, or another block alone, before
    /// another block.
    pub fn move_section(&mut self, block: usize, before: usize) -> bool {
        let blocks = self.section_at(block);
        self.move_blocks(StoryId::BODY, blocks, before)
    }

    /// Hides or shows what is under a heading, which is a block of the body. It changes only what
    /// is seen of the document, so it is no step to undo.
    pub fn fold(&mut self, block: usize, is_folded: bool) -> bool {
        if self.level_of(block).is_none() {
            return false;
        }
        let body = Arc::make_mut(&mut self.document.stories[StoryId::BODY.0 as usize]);
        let Block::Paragraph(paragraph) = &*body.blocks[block] else {
            return false;
        };
        if paragraph.folded == Some(is_folded) {
            return false;
        }
        let paragraph = Paragraph {
            folded: Some(is_folded),
            ..paragraph.clone()
        };
        body.blocks[block] = Arc::new(Block::Paragraph(paragraph));
        self.version += 1;
        true
    }

    /// Forgets which headings were folded and unfolded, as if the document was just opened.
    pub fn forget_folds(&mut self) -> bool {
        let is_known = |block: &Arc<Block>| {
            let paragraph = block.paragraph();
            paragraph.is_some_and(|paragraph| paragraph.folded.is_some())
        };
        if !self.document.body().blocks.iter().any(is_known) {
            return false;
        }
        let body = Arc::make_mut(&mut self.document.stories[StoryId::BODY.0 as usize]);
        for block in &mut body.blocks {
            if let Block::Paragraph(paragraph) = &**block {
                if paragraph.folded.is_some() {
                    let paragraph = Paragraph {
                        folded: None,
                        ..paragraph.clone()
                    };
                    *block = Arc::new(Block::Paragraph(paragraph));
                }
            }
        }
        self.version += 1;
        true
    }

    /// Hides or shows what is under every heading.
    pub fn fold_all(&mut self, is_folded: bool) -> bool {
        let mut is_changed = false;
        for block in 0..self.document.body().blocks.len() {
            is_changed |= self.fold(block, is_folded);
        }
        is_changed
    }

    /// The heading that a block of the body is under, or the block itself when it is one.
    pub fn heading_above(&mut self, block: usize) -> Option<usize> {
        (0..=block)
            .rev()
            .find(|block| self.level_of(*block).is_some())
    }

    /// The headings that a block of the body is under, with the nearest one first.
    fn headings_over(&mut self, block: usize) -> Vec<usize> {
        let mut level = self.level_of(block).unwrap_or(10);
        let mut headings = Vec::new();
        for above in (0..block).rev() {
            if level == 1 {
                break;
            }
            if let Some(own) = self.level_of(above).filter(|own| *own < level) {
                level = own;
                headings.push(above);
            }
        }
        headings
    }

    /// Whether a folded heading hides a block of the body.
    pub fn is_folded_away(&mut self, block: usize) -> bool {
        let headings = self.headings_over(block);
        let blocks = &self.document.body().blocks;
        headings.iter().any(|heading| {
            let paragraph = blocks[*heading].paragraph();
            paragraph.is_some_and(Paragraph::is_folded)
        })
    }

    /// Unfolds the headings that a block of the body is under.
    pub fn unfold_around(&mut self, block: usize) -> bool {
        let mut is_changed = false;
        for heading in self.headings_over(block) {
            is_changed |= self.fold(heading, false);
        }
        is_changed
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
