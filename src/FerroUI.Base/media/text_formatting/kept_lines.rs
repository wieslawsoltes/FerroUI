//! The lines a paragraph had in the layout before, for the layout that is being made
//! (docs/porting/desktop-performance.md, section 9.150).
//!
//! A line follows from the runs of its paragraph from its start on, as far as it reaches, and from
//! the width and the properties of the paragraph. After an edit of the paragraph the lines before
//! the change are therefore its lines again, but for the last two: the line the change is in, and
//! the one before it, which a shorter word can move up to. The lines after the change are its lines
//! again from the first one on that starts at a character an old line started at. They are made
//! again over the runs of the new text, at the place they have there: nothing of them is measured
//! again, and nothing holds the glyphs of the text before.

use std::rc::Rc;

use crate::media::text_formatting::formatting_object_pool::FormattingObjectPool;
use crate::media::text_formatting::indexed_text_run::IndexedTextRun;
use crate::media::text_formatting::shaped_buffer::BreakTable;
use crate::media::text_formatting::text_formatter_impl::TextFormatterImpl;
use crate::media::text_formatting::text_line_impl::TextLineImpl;
use crate::media::text_formatting::text_run_cache::{same_style, CachedShapingResult};
use crate::media::text_formatting::wrapping_text_line_break::WrappingTextLineBreak;
use crate::media::text_formatting::{
    ShapedTextRun, TextEndOfParagraph, TextLine, TextLineBreak, TextParagraphProperties, TextRun,
};
use crate::media::TextWrapping;

/// The lines of a paragraph in a layout, all of them or, when the layout stopped before its end,
/// those it made.
pub(crate) type ParagraphLines = Rc<[Rc<dyn TextLine>]>;

/// A paragraph with its lines: where it started in its text, its runs, and its lines.
pub(crate) struct LaidOutParagraph<'a> {
    pub start: i32,
    pub result: &'a CachedShapingResult,
    pub lines: Option<&'a ParagraphLines>,
}

impl LaidOutParagraph<'_> {
    pub(crate) fn end(&self) -> i32 {
        self.start + self.result.text_source_length
    }
}

/// The lines of the layout before for a paragraph of this one, asked for in the order of the text.
pub(crate) struct KeptLines {
    /// Where the paragraph starts in the text.
    start: i32,
    /// Its runs.
    result: CachedShapingResult,
    /// Whether an edit gave the paragraph other runs than the ones the lines are made of.
    edited: bool,
    /// The lines before the change and those after it; all of them in the first for a paragraph
    /// that is as it was.
    parts: [Option<Part>; 2],
    /// The run of the paragraph the last line ended in, and where that run starts in it.
    run: (usize, i32),
    /// Whether the line before was a kept one: what follows it is not in its line break.
    after_kept: bool,
}

/// Some lines of the layout before.
struct Part {
    lines: ParagraphLines,
    /// The lines from `next` on and before `end` are not passed yet.
    next: usize,
    end: usize,
    /// How far they moved in the text.
    offset: i32,
    /// A line that starts before this place of the text is not one of them.
    from: i32,
}

impl Part {
    /// The line that starts at `start` of the text, `indent` from the edge of its paragraph.
    fn line_at(&mut self, start: i32, indent: f64) -> Option<&Rc<dyn TextLine>> {
        if start < self.from {
            return None;
        }
        let first = |line: &Rc<dyn TextLine>| line.first_text_source_index() + self.offset;
        while self.next < self.end && first(&self.lines[self.next]) < start {
            self.next += 1;
        }
        let line = self.lines[..self.end].get(self.next)?;
        (first(line) == start && indent_of(line) == Some(indent)).then_some(line)
    }
}

/// How far from the edge of its paragraph a line of the default formatter starts.
fn indent_of(line: &Rc<dyn TextLine>) -> Option<f64> {
    line.as_any().downcast_ref::<TextLineImpl>().map(TextLineImpl::line_indent)
}

impl KeptLines {
    /// The lines of a paragraph that has the runs they are made of.
    pub(crate) fn of(paragraph: &LaidOutParagraph) -> Option<Self> {
        let lines = paragraph.lines?.clone();
        let part = Part { end: lines.len(), lines, next: 0, offset: 0, from: paragraph.start };
        Some(Self::new(paragraph, false, [Some(part), None]))
    }

    /// The lines an edit left to `paragraph`, which has its new runs: lines of `first`, the
    /// paragraph that started there before, from its start on, and of `last`, the one that ended
    /// there, up to its end. The two are the same one unless the edit joined or cut paragraphs.
    /// `None` when there is no such line.
    pub(crate) fn of_edit(
        paragraph: &LaidOutParagraph,
        first: Option<&LaidOutParagraph>,
        last: Option<&LaidOutParagraph>,
        wrapping: TextWrapping,
    ) -> Option<Self> {
        // Text that gets narrower with a character can fit as a whole where a part of it does not,
        // so a line of it can follow from all the text after it.
        let gets_narrower = |result: &CachedShapingResult| {
            let mut shaped = result.shaped_runs.iter().filter_map(|run| run.downcast_ref::<ShapedTextRun>());
            shaped.any(|run| run.shaped_buffer().has_negative_advance())
        };
        if gets_narrower(paragraph.result) {
            return None;
        }
        let direction = paragraph.result.resolved_flow_direction;
        let is_alike = |old: &&LaidOutParagraph| {
            old.result.resolved_flow_direction == direction && !gets_narrower(old.result)
        };

        // `WrapWithOverflow` looks for the end of a word that is wider than the line however far
        // that is, also in the text after the line.
        let before = first.filter(|_| wrapping == TextWrapping::Wrap).filter(is_alike).and_then(|old| {
            let lines = old.lines?.clone();
            let end = lines_before(&lines, old.start + same_start(old.result, paragraph.result));
            (end > 0).then_some(Part { lines, next: 0, end, offset: 0, from: paragraph.start })
        });
        let after = last.filter(is_alike).and_then(|old| {
            let lines = old.lines?.clone();
            let same = same_end(old.result, paragraph.result);
            (same > 0).then(|| Part {
                end: lines.len(),
                lines,
                next: 0,
                offset: paragraph.end() - old.end(),
                from: paragraph.end() - same,
            })
        });
        let has_lines = before.is_some() || after.is_some();
        has_lines.then(|| Self::new(paragraph, true, [before, after]))
    }

    fn new(paragraph: &LaidOutParagraph, edited: bool, parts: [Option<Part>; 2]) -> Self {
        let (start, result) = (paragraph.start, paragraph.result.clone());
        Self { start, result, edited, parts, run: (0, 0), after_kept: false }
    }

    /// Whether the lines are those of the layout before themselves.
    pub(crate) fn are_unchanged(&self) -> bool {
        !self.edited
    }

    /// The line that starts at `start` of the text, `indent` from the edge of the paragraph, which
    /// has the properties `properties`. `None` when it has to be formatted.
    pub(crate) fn line_at(
        &mut self,
        start: i32,
        indent: f64,
        properties: &Rc<dyn TextParagraphProperties>,
    ) -> Option<Rc<dyn TextLine>> {
        let kept = self.parts.iter_mut().flatten().find_map(|part| {
            let offset = part.offset;
            part.line_at(start, indent).map(|line| (line.clone(), offset))
        });
        let line = kept.and_then(|(line, offset)| {
            if self.edited {
                self.over_the_new_runs(&line, offset, properties)
            } else {
                Some(line)
            }
        });
        self.after_kept |= line.is_some();
        line
    }

    /// For a line that has to be formatted at `start`, the line break before it, which gives it the
    /// runs that are left of the paragraph. `None` when the line before was formatted too: its own
    /// line break has them.
    pub(crate) fn line_break_at(&mut self, start: i32) -> Option<TextLineBreak> {
        if !std::mem::take(&mut self.after_kept) {
            return None;
        }
        let object_pool = FormattingObjectPool::instance();
        let split = TextFormatterImpl::split_text_runs(&self.result.shaped_runs, start - self.start, object_pool);
        let (before, after) = split.deconstruct();
        object_pool.text_run_lists.return_optional(before);
        let mut after = after?;
        let remaining: Vec<Rc<dyn TextRun>> = after.drain(..).collect();
        object_pool.text_run_lists.return_list(after);
        let line_break = WrappingTextLineBreak::new(None, self.result.resolved_flow_direction, remaining);
        Some(line_break.with_line_metrics_mode(self.result.line_metrics_mode))
    }

    /// `line`, which is `offset` characters further on now, over the runs the paragraph has now.
    fn over_the_new_runs(
        &mut self,
        line: &Rc<dyn TextLine>,
        offset: i32,
        properties: &Rc<dyn TextParagraphProperties>,
    ) -> Option<Rc<dyn TextLine>> {
        let line = line.as_any().downcast_ref::<TextLineImpl>()?;
        let old_runs = line.indexed_text_runs()?;
        let mut runs: Vec<Option<Rc<dyn TextRun>>> = vec![None; old_runs.len()];
        let mut indexed_runs = Vec::with_capacity(old_runs.len());
        // In the order of the text, as the runs of the paragraph are.
        for indexed_run in old_runs.iter() {
            let index = indexed_run.text_source_character_index + offset;
            let run = self.run_at(index - self.start, indexed_run.text_run.borrow().as_ref()?)?;
            *runs.get_mut(usize::try_from(indexed_run.run_index.get()).ok()?)? = Some(run.clone());
            indexed_runs.push(IndexedTextRun {
                text_source_character_index: index,
                run_index: indexed_run.run_index.clone(),
                next_run_index: indexed_run.next_run_index.clone(),
                text_run: Some(run).into(),
                bidi_level: indexed_run.bidi_level,
            });
        }
        let runs = runs.into_iter().collect::<Option<Vec<_>>>()?;
        Some(line.over_runs(runs, indexed_runs.into(), offset, properties.clone()))
    }

    /// The part of the runs of the paragraph that `old_run`, a run of an old line, is now; it starts
    /// `at` characters after the start of the paragraph.
    fn run_at(&mut self, at: i32, old_run: &Rc<dyn TextRun>) -> Option<Rc<dyn TextRun>> {
        let (mut index, mut start) = self.run;
        if at < start {
            (index, start) = (0, 0);
        }
        let run = loop {
            let run = self.result.shaped_runs.get(index)?;
            if at < start + run.length() {
                break run;
            }
            (index, start) = (index + 1, start + run.length());
        };
        self.run = (index, start);

        match (run.downcast_ref::<ShapedTextRun>(), old_run.downcast_ref::<ShapedTextRun>()) {
            (Some(run), Some(old_run)) => run.part_as(at - start, old_run).map(|run| Rc::new(run) as Rc<dyn TextRun>),
            (None, None) => (at == start && run.length() == old_run.length()).then(|| run.clone()),
            _ => None,
        }
    }
}

/// How many of `lines`, the lines a paragraph had, are its lines again when nothing changed before
/// `change` in the text.
///
/// The text a line follows from ends in the line after it: it ends with the first word that does not
/// fit, or the first part of that word, and the line after it starts with that word and is as wide.
/// The rules of line breaks look a few characters further. (The first line of a paragraph can be
/// wider than the second. It is formatted in any case: that shapes the paragraph.)
fn lines_before(lines: &ParagraphLines, change: i32) -> usize {
    let is_before = |line: &Rc<dyn TextLine>| {
        line.first_text_source_index() + line.length() + BreakTable::LOOK as i32 <= change
    };
    lines.partition_point(is_before).saturating_sub(1)
}

/// Whether two shaped runs differ in their text and glyphs only.
fn same_look(old: &ShapedTextRun, new: &ShapedTextRun) -> bool {
    let (a, b) = (old.shaped_buffer(), new.shaped_buffer());
    a.bidi_level() == b.bidi_level()
        && Rc::ptr_eq(a.glyph_typeface(), b.glyph_typeface())
        && a.font_rendering_em_size() == b.font_rendering_em_size()
        && same_style(old.run_properties(), new.run_properties())
}

/// How many characters the runs of two paragraphs have in common from their starts: runs that end
/// at the same characters, look the same and have the same glyphs for them.
fn same_start(old: &CachedShapingResult, new: &CachedShapingResult) -> i32 {
    let mut same = 0;
    for (old, new) in old.shaped_runs.iter().zip(new.shaped_runs.iter()) {
        let (Some(old), Some(new)) = (old.downcast_ref::<ShapedTextRun>(), new.downcast_ref::<ShapedTextRun>()) else {
            break;
        };
        if !same_look(old, new) {
            break;
        }
        let length = new.shaped_buffer().same_start(old.shaped_buffer()) as i32;
        same += length;
        if length < old.length().max(new.length()) {
            break;
        }
    }
    same
}

/// How many characters the runs of two paragraphs have in common up to their ends, where the text can
/// be broken at the same places too (`ShapedBuffer::same_end`).
fn same_end(old: &CachedShapingResult, new: &CachedShapingResult) -> i32 {
    let mut same = 0;
    for (old, new) in old.shaped_runs.iter().rev().zip(new.shaped_runs.iter().rev()) {
        match (old.downcast_ref::<ShapedTextRun>(), new.downcast_ref::<ShapedTextRun>()) {
            (Some(old), Some(new)) if same_look(old, new) => {
                let length = new.shaped_buffer().same_end(old.shaped_buffer()) as i32;
                same += length;
                if length < old.length().max(new.length()) {
                    break;
                }
            }
            // The end of the text or of a line, which nothing is drawn for.
            (None, None)
                if old.as_text_end_of_line().is_some()
                    && new.as_text_end_of_line().is_some()
                    && old.is::<TextEndOfParagraph>() == new.is::<TextEndOfParagraph>()
                    && old.length() == new.length() =>
            {
                same += new.length();
            }
            _ => break,
        }
    }
    same
}
