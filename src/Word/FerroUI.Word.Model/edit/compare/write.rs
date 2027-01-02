//! Writing a story with what is the same, what is new and what is gone.

use super::pairs::Pairs;
use super::tokens::{is_seen, Side, Token, TokenKind};
use super::{move_name, Comparing};
use crate::chars;
use crate::content::*;
use crate::edit::fragment::mark_revised;
use crate::edit::text::wrap_without;
use rustc_hash::FxHashMap;
use smallvec::{smallvec, SmallVec};
use std::ops::Range;
use std::sync::Arc;

/// Least words of a paragraph that is at another place to call it moved.
const MIN_MOVED_WORDS: usize = 4;

/// Whether a run is the mark of a comment.
pub(super) fn is_comment(run: &Run) -> bool {
    run.content
        .object()
        .is_some_and(|object| matches!(**object, Object::Comment { .. } | Object::CommentNumber))
}

/// What text that is gone is still in: links, but not the content controls of the old document.
/// `combines` leaves its revisions, too.
pub(super) fn only_links(wrap: Option<Arc<Wrap>>, combines: bool) -> Option<Arc<Wrap>> {
    wrap_without(wrap, &|kind| match kind {
        WrapKind::Hyperlink(_) => false,
        WrapKind::Revision(_) => !combines,
        _ => true,
    })
}

fn has_revision(run: &Run) -> bool {
    Wrap::revisions(run.wrap.as_ref()).next().is_some()
}

type Edition<'c> = (&'c [Arc<Block>], &'c Side);

pub(super) struct Writer<'c, 'd> {
    comparison: &'c mut Comparing<'d>,
    old: Edition<'c>,
    new: Edition<'c>,
    pairs: &'c Pairs,
    /// The paragraphs that were moved, with the number of the move.
    moved_from: FxHashMap<u32, u32>,
    moved_to: FxHashMap<u32, u32>,
    blocks: Vec<Arc<Block>>,
    /// The blocks that are only in the old document.
    gone: Vec<usize>,
    /// The paragraph that is written.
    open: Paragraph,
    /// The new paragraph it has text of.
    kept: Option<u32>,
    /// The new paragraph whose points are written, and the next one of them.
    points: (u32, usize),
    /// The same for the old paragraphs, whose comments are kept when documents are combined.
    old_points: (u32, usize),
    /// The number of the move that is open.
    open_move: Option<u32>,
}

impl<'c, 'd> Writer<'c, 'd> {
    pub fn new(
        comparison: &'c mut Comparing<'d>,
        old: Edition<'c>,
        new: Edition<'c>,
        pairs: &'c Pairs,
    ) -> Self {
        let mut writer = Self {
            comparison,
            old,
            new,
            pairs,
            moved_from: FxHashMap::default(),
            moved_to: FxHashMap::default(),
            blocks: Vec::with_capacity(new.0.len()),
            gone: Vec::new(),
            open: Paragraph::default(),
            kept: None,
            points: (0, 0),
            old_points: (0, 0),
            open_move: None,
        };
        if writer.comparison.options.moves {
            writer.find_moves();
        }
        writer
    }

    pub fn write(mut self) -> Vec<Arc<Block>> {
        let (count, new_count) = (self.old.1.tokens.len(), self.new.1.tokens.len());
        let (mut at, mut other) = (0, 0);
        loop {
            let (start, new_start) = (at, other);
            while at < count && self.pairs.old[at].is_none() {
                at += 1;
            }
            while other < new_count && self.pairs.new[other].is_none() {
                other += 1;
            }
            self.changed(start..at, new_start..other);
            if at >= count || other >= new_count {
                break;
            }
            let length = self.same(at, other);
            at += length;
            other += length;
        }
        if !self.open.is_empty() {
            self.close_paragraph();
        }
        self.join_wraps();
        self.blocks
    }

    /// Finds paragraphs that are gone at one place and new at another one.
    fn find_moves(&mut self) {
        type Places = FxHashMap<Vec<u32>, Vec<u32>>;
        let alone = |side: &Side, pairs: &[Option<u32>]| -> Vec<(Vec<u32>, u32)> {
            let mut found = Vec::new();
            for block in 0..side.starts.len() {
                let range = side.tokens_of(block..block + 1);
                if range.is_empty() || pairs[range.clone()].iter().any(Option::is_some) {
                    continue;
                }
                let tokens = &side.tokens[range];
                let is_paragraph = tokens
                    .iter()
                    .all(|token| token.kind != TokenKind::Block && token.field.is_none());
                let words = tokens.iter().filter(|token| is_seen(token)).count();
                if is_paragraph && words >= MIN_MOVED_WORDS {
                    let keys = tokens.iter().map(|token| token.key).collect();
                    found.push((keys, block as u32));
                }
            }
            found
        };
        let mut places = Places::default();
        for (keys, block) in alone(self.old.1, &self.pairs.old).into_iter().rev() {
            places.entry(keys).or_default().push(block);
        }
        if places.is_empty() {
            return;
        }
        for (keys, block) in alone(self.new.1, &self.pairs.new) {
            if let Some(from) = places.get_mut(&keys).and_then(Vec::pop) {
                self.comparison.moves += 1;
                self.moved_from.insert(from, self.comparison.moves);
                self.moved_to.insert(block, self.comparison.moves);
            }
        }
    }

    fn old_paragraph(&self, token: &Token) -> Option<&'c Paragraph> {
        match &*self.old.0[token.block as usize] {
            Block::Paragraph(paragraph) => Some(paragraph),
            _ => None,
        }
    }

    fn new_paragraph(&self, block: u32) -> Option<&'c Paragraph> {
        match &*self.new.0[block as usize] {
            Block::Paragraph(paragraph) => Some(paragraph),
            _ => None,
        }
    }

    // ----- What is not the same -----

    fn changed(&mut self, old: Range<usize>, new: Range<usize>) {
        // What is gone comes first, but it does not divide a paragraph with a table.
        let tokens = &self.old.1.tokens[old.clone()];
        let is_open = tokens
            .last()
            .is_some_and(|last| !matches!(last.kind, TokenKind::Mark | TokenKind::Block));
        let blocks = &self.new.1.tokens[new.clone()];
        let last = blocks
            .iter()
            .rposition(|token| token.kind == TokenKind::Block);
        let behind = match last {
            Some(last) if is_open => new.start + last + 1,
            _ => new.start,
        };
        self.added(new.start..behind);
        self.removed(old, behind);
        self.added(behind..new.end);
    }

    /// The parts of tokens: text in one paragraph, its end, or a block.
    fn parts(tokens: &[Token]) -> Vec<Token> {
        let mut parts: Vec<Token> = Vec::new();
        for token in tokens {
            let is_text = |token: &Token| !matches!(token.kind, TokenKind::Mark | TokenKind::Block);
            match parts.last_mut() {
                Some(last) if is_text(last) && is_text(token) && last.block == token.block => {
                    last.span.end = token.span.end;
                }
                _ => parts.push(token.clone()),
            }
        }
        parts
    }

    fn added(&mut self, range: Range<usize>) {
        for part in Self::parts(&self.new.1.tokens[range]) {
            let moved = self.moved_to.get(&part.block).copied();
            let kind = match moved {
                Some(_) => RevisionKind::MovedTo,
                None => RevisionKind::Inserted,
            };
            self.open_move(moved, false);
            let Some(paragraph) = self.new_paragraph(part.block) else {
                let mut block = [self.new.0[part.block as usize].clone()];
                let combines = self.comparison.combines;
                mark_revised(&mut block, &self.comparison.revision(kind), combines);
                self.blocks.extend(block);
                continue;
            };
            if part.kind == TokenKind::Mark {
                self.finish_points(part.block, paragraph.len() + 1);
                self.close_move(false);
                self.open.props = paragraph.props.clone();
                self.open.mark = paragraph.mark.clone();
                self.open.section = paragraph.section.clone();
                self.open.wrap = paragraph.wrap.clone();
                self.open.id = paragraph.id;
                self.open.mark_revisions = self.mark_revisions(paragraph, kind);
                self.close_paragraph();
                continue;
            }
            let (start, end) = (part.span.start as usize, part.span.end as usize);
            self.finish_points(part.block, start);
            let base = self.open.len();
            for (at, run) in paragraph.spans() {
                let (from, to) = (at.max(start), (at + run.length as usize).min(end));
                if from < to {
                    let wrap = if self.comparison.combines && has_revision(run) {
                        run.wrap.clone()
                    } else {
                        Some(self.revised(run.wrap.as_ref(), kind))
                    };
                    self.open.text.extend(&paragraph.text[from..to]);
                    self.open
                        .push_run(to - from, &run.props, run.content.clone(), wrap);
                }
            }
            self.points_in(part.block, start..end, base);
        }
    }

    /// Writes what is gone. `place` is the token of the new story behind it.
    fn removed(&mut self, range: Range<usize>, place: usize) {
        let around = self.around(place);
        for part in Self::parts(&self.old.1.tokens[range]) {
            let moved = self.moved_from.get(&part.block).copied();
            let kind = match moved {
                Some(_) => RevisionKind::MovedFrom,
                None => RevisionKind::Deleted,
            };
            self.open_move(moved, true);
            let Some(paragraph) = self.old_paragraph(&part) else {
                let block = &self.old.0[part.block as usize];
                if matches!(**block, Block::Table(_)) {
                    let mut block = [self.comparison.imported(block)];
                    let combines = self.comparison.combines;
                    mark_revised(&mut block, &self.comparison.revision(kind), combines);
                    self.gone.push(self.blocks.len());
                    self.blocks.extend(block);
                }
                continue;
            };
            if part.kind == TokenKind::Mark {
                self.finish_old_points(part.block, paragraph.len() + 1);
                self.close_move(true);
                // The new text in it has the looks of the new paragraph.
                let new = self.kept.and_then(|block| self.new_paragraph(block));
                match new {
                    Some(new) => {
                        self.open.props = self
                            .comparison
                            .paragraph_props(&paragraph.props, &new.props);
                    }
                    None => {
                        self.open.props =
                            self.comparison.importer.paragraph_props(&paragraph.props);
                        self.gone.push(self.blocks.len());
                    }
                }
                self.open.mark = self.comparison.importer.run_props(&paragraph.mark);
                self.open.mark_revisions = self.mark_revisions(paragraph, kind);
                self.close_paragraph();
                continue;
            }
            let (start, end) = (part.span.start as usize, part.span.end as usize);
            for (at, run) in paragraph.spans() {
                let (from, to) = (at.max(start), (at + run.length as usize).min(end));
                if from >= to {
                    continue;
                }
                self.finish_old_points(part.block, from);
                if is_comment(run) {
                    self.old_comment(run);
                    continue;
                }
                let importer = &mut self.comparison.importer;
                let props = importer.run_props(&run.props);
                let content = match &run.content {
                    Content::Object(object) => Content::Object(importer.object(object)),
                    other => other.clone(),
                };
                let is_known = self.comparison.combines && has_revision(run);
                let wrap = match &around {
                    Some(around) if !is_known => Some(around.clone()),
                    _ => importer.wrap(only_links(run.wrap.clone(), is_known).as_ref()),
                };
                let wrap = if is_known {
                    wrap
                } else {
                    Some(self.revised(wrap.as_ref(), kind))
                };
                self.open.text.extend(&paragraph.text[from..to]);
                self.open.push_run(to - from, &props, content, wrap);
            }
        }
    }

    /// The link or the content control that the new text has before and behind a place.
    fn around(&self, place: usize) -> Option<Arc<Wrap>> {
        let tokens = &self.new.1.tokens;
        let (before, behind) = (tokens.get(place.checked_sub(1)?)?, tokens.get(place)?);
        let is_text = |token: &Token| !matches!(token.kind, TokenKind::Mark | TokenKind::Block);
        if before.block != behind.block || !is_text(before) || !is_text(behind) {
            return None;
        }
        let paragraph = self.new_paragraph(before.block)?;
        let wrap_at = |offset: u32| {
            let (index, _) = paragraph.run_at(offset as usize)?;
            paragraph.runs[index].wrap.clone()
        };
        let (one, other) = (wrap_at(before.span.end - 1), wrap_at(behind.span.start));
        one.filter(|one| same_wrap(&Some(one.clone()), &other))
    }

    /// The elements with the one of a revision in them.
    fn revised(&mut self, wrap: Option<&Arc<Wrap>>, kind: RevisionKind) -> Arc<Wrap> {
        self.within(wrap, self.comparison.revision(kind))
    }

    fn within(&mut self, wrap: Option<&Arc<Wrap>>, revision: Revision) -> Arc<Wrap> {
        let key = (wrap.map_or(0, |wrap| Arc::as_ptr(wrap) as usize), revision);
        if let Some((_, known)) = self.comparison.wraps.get(&key) {
            return known.clone();
        }
        let new = Wrap::new(wrap.cloned(), WrapKind::Revision(key.1.clone()));
        let known = (wrap.cloned(), new.clone());
        self.comparison.wraps.insert(key, known);
        new
    }

    fn open_move(&mut self, moved: Option<u32>, from: bool) {
        let Some(number) = moved.filter(|_| self.open_move.is_none()) else {
            return;
        };
        let id = self.comparison.importer.new_point();
        self.open.points.push(Point {
            offset: self.open.len() as u32,
            kind: PointKind::MoveStart {
                from,
                id,
                name: move_name(number),
                author: self.comparison.options.author.clone(),
            },
        });
        self.open_move = Some(id);
    }

    fn close_move(&mut self, from: bool) {
        if let Some(id) = self.open_move.take() {
            self.open.points.push(Point {
                offset: self.open.len() as u32,
                kind: PointKind::MoveEnd { from, id },
            });
        }
    }

    // ----- What is the same -----

    /// Writes what is the same from a place on, and returns how many tokens that are.
    fn same(&mut self, at: usize, other: usize) -> usize {
        let (tokens, new_tokens) = (&self.old.1.tokens, &self.new.1.tokens);
        let (token, new) = (&tokens[at], &new_tokens[other]);
        match token.kind {
            TokenKind::Block => {
                let block = &self.new.0[new.block as usize];
                let block = match &*self.old.0[token.block as usize] {
                    Block::Table(table) => self.comparison.table(table, block),
                    _ => block.clone(),
                };
                self.blocks.push(block);
                return 1;
            }
            TokenKind::Mark => {
                self.same_mark(token, new);
                return 1;
            }
            _ => {}
        }
        let is_next = |count: usize| {
            self.pairs.old.get(at + count) == Some(&Some((other + count) as u32))
                && tokens[at + count].block == token.block
                && new_tokens[other + count].block == new.block
                && tokens[at + count].kind != TokenKind::Mark
        };
        let count = (1..).find(|count| !is_next(*count)).unwrap_or(1);
        let (Some(paragraph), Some(new_paragraph)) =
            (self.old_paragraph(token), self.new_paragraph(new.block))
        else {
            return count;
        };
        self.kept = Some(new.block);
        // Text that is of the same length can differ in its looks at any letter.
        let mut index = 0;
        while index < count {
            let first = index;
            let is_like = |index: usize| {
                let (span, new_span) = (&tokens[at + index].span, &new_tokens[other + index].span);
                let text = &paragraph.text[span.start as usize..span.end as usize];
                span.len() == new_span.len()
                    && !(self.comparison.combines && text.contains(&chars::COMMENT))
            };
            index += 1;
            let like = is_like(first);
            if like {
                while index < count && is_like(index) {
                    index += 1;
                }
            }
            let span = tokens[at + first].span.start..tokens[at + index - 1].span.end;
            let new_span =
                new_tokens[other + first].span.start..new_tokens[other + index - 1].span.end;
            self.same_text(
                (paragraph, token.block),
                span,
                (new_paragraph, new.block),
                new_span,
                like,
            );
        }
        count
    }

    fn same_text(
        &mut self,
        (old, old_block): (&Paragraph, u32),
        span: Range<u32>,
        (new, block): (&Paragraph, u32),
        new_span: Range<u32>,
        is_like: bool,
    ) {
        let (start, end) = (new_span.start as usize, new_span.end as usize);
        self.finish_points(block, start);
        let base = self.open.len();
        for (at, run) in new.spans() {
            let (mut from, to) = (at.max(start), (at + run.length as usize).min(end));
            while from < to {
                let place = span.start as usize + if is_like { from - start } else { 0 };
                let Some((index, run_start)) = old.run_at(place) else {
                    break;
                };
                let old_run = &old.runs[index];
                self.finish_old_points(old_block, place);
                let length = if is_like {
                    (run_start + old_run.length as usize - place).min(to - from)
                } else {
                    to - from
                };
                let props = if is_comment(run) {
                    // What the old version has comments on ends before the marks, too.
                    let text = &old.text[span.start as usize..span.end as usize];
                    let marks = text.iter().position(|unit| *unit == chars::COMMENT);
                    if let Some(marks) = marks {
                        self.finish_old_points(old_block, span.start as usize + marks);
                    }
                    run.props.clone()
                } else {
                    self.comparison.run_props(&old_run.props, &run.props)
                };
                if let (Some(old), Some(new)) = (old_run.content.object(), run.content.object()) {
                    self.comparison.pair_stories(old, new);
                }
                let wrap = self.both_wraps(old_run, run);
                self.open.text.extend(&new.text[from..from + length]);
                self.open
                    .push_run(length, &props, run.content.clone(), wrap);
                from += length;
            }
        }
        self.points_in(block, start..end, base);
        if !is_like && self.comparison.combines {
            // The marks of comments are behind the text that they are for.
            for (at, run) in old.spans() {
                if (span.start as usize..span.end as usize).contains(&at) && is_comment(run) {
                    self.finish_old_points(old_block, at);
                    self.old_comment(run);
                }
            }
        }
    }

    /// The elements of text that is in both versions. When they are combined, a revision of the
    /// old one is in them, too.
    fn both_wraps(&mut self, old: &Run, new: &Run) -> Option<Arc<Wrap>> {
        if !self.comparison.combines || has_revision(new) {
            return new.wrap.clone();
        }
        let mut wrap = new.wrap.clone();
        let revisions: Vec<Revision> = Wrap::revisions(old.wrap.as_ref()).cloned().collect();
        for revision in revisions.into_iter().rev() {
            wrap = Some(self.within(wrap.as_ref(), revision));
        }
        wrap
    }

    fn mark_revisions(
        &self,
        paragraph: &Paragraph,
        kind: RevisionKind,
    ) -> SmallVec<[Arc<Revision>; 1]> {
        if self.comparison.combines && !paragraph.mark_revisions.is_empty() {
            return paragraph.mark_revisions.clone();
        }
        smallvec![Arc::new(self.comparison.revision(kind))]
    }

    fn same_mark(&mut self, token: &Token, new_token: &Token) {
        let (Some(old), Some(new)) = (
            self.old_paragraph(token),
            self.new_paragraph(new_token.block),
        ) else {
            return;
        };
        self.finish_old_points(token.block, old.len() + 1);
        self.finish_points(new_token.block, new.len() + 1);
        self.open.props = self.comparison.paragraph_props(&old.props, &new.props);
        self.open.mark = self.comparison.run_props(&old.mark, &new.mark);
        self.open.section = match (&old.section, &new.section) {
            (Some(old), Some(new)) => Some(self.comparison.section(old, new)),
            (_, new) => new.clone(),
        };
        self.open.wrap = new.wrap.clone();
        self.open.id = new.id;
        self.open.mark_revisions = if new.mark_revisions.is_empty() {
            old.mark_revisions.clone()
        } else {
            new.mark_revisions.clone()
        };
        if is_as_before(&self.open, new) {
            // Nothing in it has changed.
            self.open = Paragraph::default();
            self.kept = None;
            self.blocks
                .push(self.new.0[new_token.block as usize].clone());
        } else {
            self.close_paragraph();
        }
    }

    // ----- Paragraphs and their points -----

    fn close_paragraph(&mut self) {
        let mut paragraph = std::mem::take(&mut self.open);
        paragraph.normalize();
        self.kept = None;
        self.blocks.push(Arc::new(Block::Paragraph(paragraph)));
    }

    /// Writes the points of a new paragraph up to an offset at the end of what is written.
    fn finish_points(&mut self, block: u32, offset: usize) {
        if self.points.0 != block {
            self.points = (block, 0);
        }
        let Some(paragraph) = self.new_paragraph(block) else {
            return;
        };
        self.kept = Some(block);
        while let Some(point) = paragraph.points.get(self.points.1) {
            if point.offset as usize > offset {
                break;
            }
            self.open.points.push(Point {
                offset: self.open.len() as u32,
                kind: point.kind.clone(),
            });
            self.points.1 += 1;
        }
    }

    /// Writes where comments of an old paragraph start and end, up to an offset.
    fn finish_old_points(&mut self, block: u32, offset: usize) {
        if !self.comparison.combines {
            return;
        }
        if self.old_points.0 != block {
            self.old_points = (block, 0);
        }
        let Block::Paragraph(paragraph) = &*self.old.0[block as usize] else {
            return;
        };
        while let Some(point) = paragraph.points.get(self.old_points.1) {
            if point.offset as usize > offset {
                break;
            }
            self.old_points.1 += 1;
            let (PointKind::CommentStart { id } | PointKind::CommentEnd { id }) = &point.kind
            else {
                continue;
            };
            if self.comparison.common.contains(id) {
                continue;
            }
            if let Some(kind) = self.comparison.importer.point(&point.kind) {
                self.open.points.push(Point {
                    offset: self.open.len() as u32,
                    kind,
                });
            }
        }
    }

    /// Writes the mark of a comment of the old document, when documents are combined.
    fn old_comment(&mut self, run: &Run) {
        let Some(Object::Comment { id }) = run.content.object().map(|object| &**object) else {
            return;
        };
        if !self.comparison.combines || self.comparison.common.contains(id) {
            return;
        }
        if let Some(id) = self.comparison.importer.comment(*id) {
            let props = self.comparison.importer.run_props(&run.props);
            self.open.push_object(Object::Comment { id }, &props, None);
        }
    }

    /// Writes the points in text that was just written, which starts at `base`.
    fn points_in(&mut self, block: u32, span: Range<usize>, base: usize) {
        let Some(paragraph) = self.new_paragraph(block) else {
            return;
        };
        while let Some(point) = paragraph.points.get(self.points.1) {
            let offset = point.offset as usize;
            if offset > span.end || (offset == span.end && point.kind.is_start()) {
                break;
            }
            self.open.points.push(Point {
                offset: (base + offset - span.start) as u32,
                kind: point.kind.clone(),
            });
            self.points.1 += 1;
        }
    }

    /// Blocks that are gone between two that are in the same content control are in it, too.
    fn join_wraps(&mut self) {
        let wrap_of = |block: &Arc<Block>| match &**block {
            Block::Paragraph(paragraph) => paragraph.wrap.clone(),
            Block::Table(table) => table.wrap.clone(),
            Block::Other(other) => other.wrap.clone(),
        };
        let mut index = 0;
        while index < self.gone.len() {
            let first = self.gone[index];
            let mut end = first + 1;
            index += 1;
            while self.gone.get(index) == Some(&end) {
                end += 1;
                index += 1;
            }
            let before = first
                .checked_sub(1)
                .and_then(|before| wrap_of(&self.blocks[before]));
            let behind = self.blocks.get(end).and_then(wrap_of);
            if before.is_none() || !same_wrap(&before, &behind) {
                continue;
            }
            for block in &mut self.blocks[first..end] {
                match Arc::make_mut(block) {
                    Block::Paragraph(paragraph) => paragraph.wrap.clone_from(&before),
                    Block::Table(table) => table.wrap.clone_from(&before),
                    Block::Other(_) => {}
                }
            }
        }
    }
}

/// Whether a paragraph was written as it is in the new document.
fn is_as_before(written: &Paragraph, new: &Paragraph) -> bool {
    let same_section = match (&written.section, &new.section) {
        (Some(one), Some(other)) => Arc::ptr_eq(one, other),
        (one, other) => one.is_none() && other.is_none(),
    };
    same_section
        && Arc::ptr_eq(&written.props, &new.props)
        && Arc::ptr_eq(&written.mark, &new.mark)
        && written.mark_revisions == new.mark_revisions
        && written.text == new.text
        && written.points.len() == new.points.len()
        && runs_are_same(&written.runs, &new.runs)
}

/// Whether runs have the same looks and are in the same elements, whatever their ends are.
fn runs_are_same(one: &[Run], other: &[Run]) -> bool {
    let (mut one, mut other) = (one.iter(), other.iter());
    let (mut left, mut right) = (one.next(), other.next());
    let (mut left_rest, mut right_rest) = (
        left.map_or(0, |run| run.length),
        right.map_or(0, |run| run.length),
    );
    while let (Some(run), Some(new)) = (left, right) {
        let same = (Arc::ptr_eq(&run.props, &new.props) || run.props == new.props)
            && same_wrap(&run.wrap, &new.wrap);
        if !same {
            return false;
        }
        let length = left_rest.min(right_rest);
        left_rest -= length;
        right_rest -= length;
        if left_rest == 0 {
            left = one.next();
            left_rest = left.map_or(0, |run| run.length);
        }
        if right_rest == 0 {
            right = other.next();
            right_rest = right.map_or(0, |run| run.length);
        }
    }
    left.is_none() && right.is_none()
}
