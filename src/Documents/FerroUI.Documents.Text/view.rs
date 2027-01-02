use crate::break_line::{stretches, Line};
use crate::fonts::Face;
use crate::shape::{InlineObject, ItemKind, ShapedParagraph};
use crate::style::TextStyle;
use crate::TextContext;
use ferroui_geometry::Point;
use ferroui_rendering_contracts::media::text_formatting::unicode::GraphemeEnumerator;
use ferroui_rendering_contracts::media::text_formatting::GlyphInfo;
use ferroui_rendering_contracts::media::{GlyphInfoList, GlyphRun};
use ferroui_rendering_contracts::utilities::ReadOnlyMemory;
use smallvec::SmallVec;
use std::rc::Rc;

/// The character nearest to a position on a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// The offset in front of which a caret goes.
    pub offset: usize,
    /// The caret belongs to the end of the character before `offset`: at the end of a line that
    /// wraps, and where the direction changes.
    pub trailing: bool,
    /// The position is on the text, not beside it.
    pub inside: bool,
    /// The start of the character at the position, or of the one nearest to it.
    pub character: usize,
}

/// A piece of a line from left to right: one font, one run, one direction.
pub struct VisualRun<'a> {
    pub start: usize,
    pub end: usize,
    /// The index of the run of the source.
    pub run: usize,
    /// The left edge, from the left edge of the room of the line.
    pub x: f64,
    pub width: f64,
    pub kind: &'a ItemKind,
    pub style: &'a Rc<TextStyle>,
    pub face: &'a Rc<Face>,
    pub size: f64,
    pub right_to_left: bool,
    item: usize,
    paragraph: &'a ShapedParagraph,
    line: &'a Line,
}

/// A piece of a line in the order it is seen.
#[derive(Clone, Copy)]
struct Piece {
    item: usize,
    start: usize,
    end: usize,
    level: u8,
    x: f64,
    width: f64,
}

impl ShapedParagraph {
    /// The added room behind the characters in `start..end` of a justified line.
    fn stretched(&self, line: &Line, start: usize, end: usize) -> f64 {
        if line.stretch == 0.0 {
            return 0.0;
        }
        let from = start.max(line.stretch_from as usize);
        let to = end.min(line.content_end as usize);
        let text = self.text.span();
        let count = (from..to.max(from))
            .filter(|&at| stretches(text, at, line.content_end as usize, line.distribute))
            .count();
        count as f64 * line.stretch
    }

    /// The width of `start..end`, which is in one item, on the line.
    fn width_on(&self, line: &Line, start: usize, end: usize) -> f64 {
        if let Some(tab) = line
            .tabs
            .iter()
            .find(|tab| tab.at as usize >= start && (tab.at as usize) < end)
        {
            return tab.width;
        }
        self.x[end] - self.x[start] + self.stretched(line, start, end)
    }

    fn pieces(&self, line: &Line) -> SmallVec<[Piece; 8]> {
        let (start, end) = (line.start as usize, line.end as usize);
        let base = u8::from(self.right_to_left);
        let mut pieces: SmallVec<[Piece; 8]> = SmallVec::new();
        for (index, item) in self.items.iter().enumerate().skip(self.item_at(start)) {
            if item.start as usize >= end {
                break;
            }
            let (from, to) = (
                (item.start as usize).max(start),
                (item.end as usize).min(end),
            );
            // The spaces at the end of a line follow the direction of the paragraph.
            let content = (line.content_end as usize).clamp(from, to);
            let split = if item.level == base { to } else { content };
            if from < split {
                let width = self.width_on(line, from, split);
                pieces.push(Piece {
                    item: index,
                    start: from,
                    end: split,
                    level: item.level,
                    x: 0.0,
                    width,
                });
            }
            if split < to {
                let width = self.width_on(line, split, to);
                pieces.push(Piece {
                    item: index,
                    start: split,
                    end: to,
                    level: base,
                    x: 0.0,
                    width,
                });
            }
        }
        if self.bidi {
            // Rule L2 of the bidirectional algorithm.
            let highest = pieces.iter().map(|piece| piece.level).max().unwrap_or(0);
            for level in (1..=highest).rev() {
                let mut at = 0;
                while at < pieces.len() {
                    let length = pieces[at..]
                        .iter()
                        .take_while(|piece| piece.level >= level)
                        .count();
                    pieces[at..at + length].reverse();
                    at += length.max(1);
                }
            }
        }
        let total: f64 =
            pieces.iter().map(|piece| piece.width).sum::<f64>() + f64::from(line.hyphen);
        let mut x = if self.right_to_left {
            line.available - line.offset - total
        } else {
            line.offset
        };
        if self.right_to_left {
            x += f64::from(line.hyphen);
        }
        for piece in &mut pieces {
            piece.x = x;
            x += piece.width;
        }
        pieces
    }

    /// The pieces of the line from left to right, with their positions. Hidden text is left out.
    pub fn visual_runs<'a>(&'a self, line: &'a Line) -> impl Iterator<Item = VisualRun<'a>> + 'a {
        self.pieces(line).into_iter().filter_map(move |piece| {
            let item = &self.items[piece.item];
            (item.kind != ItemKind::Hidden).then(|| VisualRun {
                start: piece.start,
                end: piece.end,
                run: item.run as usize,
                x: piece.x,
                width: piece.width,
                kind: &item.kind,
                style: &item.style,
                face: &item.face,
                size: f64::from(item.size),
                right_to_left: piece.level & 1 == 1,
                item: piece.item,
                paragraph: self,
                line,
            })
        })
    }

    /// The hyphen at the end of a divided word, with its left edge.
    pub fn hyphen_run(
        &self,
        context: &TextContext,
        line: &Line,
        baseline: f64,
    ) -> Option<(Rc<GlyphRun>, usize)> {
        let (item, mut glyph) = self.line_hyphen(context, line)?;
        glyph.glyph_cluster = 0;
        let pieces = self.pieces(line);
        let x = if self.right_to_left {
            pieces.first().map_or(0.0, |piece| piece.x) - f64::from(line.hyphen)
        } else {
            pieces
                .iter()
                .map(|piece| piece.x + piece.width)
                .fold(line.offset, f64::max)
        };
        let item = &self.items[item];
        let run = GlyphRun::new(
            item.face.typeface.clone(),
            f64::from(item.size),
            ReadOnlyMemory::from_slice(&[0x2D]),
            GlyphInfoList::from(vec![glyph]),
            Some(Point::new(x, baseline - f64::from(item.style.style().rise))),
            0,
        );
        Some((run, item.run as usize))
    }

    /// The position of the front edge of the character at `offset`, or with `trailing` of the end
    /// of the one before it.
    pub fn position(&self, line: &Line, offset: usize, trailing: bool) -> f64 {
        let pieces = self.pieces(line);
        let offset = offset.clamp(line.start as usize, line.end as usize);
        let within = |piece: &&Piece| {
            if trailing && offset > line.start as usize {
                piece.start < offset && offset <= piece.end
            } else {
                piece.start <= offset && offset < piece.end
            }
        };
        let piece = pieces.iter().find(within).or_else(|| {
            pieces
                .iter()
                .find(|piece| piece.start <= offset && offset <= piece.end)
        });
        let Some(piece) = piece else {
            return if self.right_to_left {
                line.available - line.offset
            } else {
                line.offset
            };
        };
        let before = if offset == piece.start {
            0.0
        } else if offset == piece.end {
            piece.width
        } else {
            self.width_on(line, piece.start, offset)
        };
        if piece.level & 1 == 1 {
            piece.x + piece.width - before
        } else {
            piece.x + before
        }
    }

    /// The character at a position from the left edge of the room of the line.
    pub fn hit(&self, line: &Line, x: f64) -> Hit {
        let pieces = self.pieces(line);
        // A break at the end of the line is not a place for a caret behind it.
        let last = self.last_caret(line);
        let Some(first) = pieces.first() else {
            return Hit {
                offset: line.start as usize,
                trailing: false,
                inside: false,
                character: line.start as usize,
            };
        };
        let mut piece = first;
        let mut inside = x >= first.x;
        for candidate in &pieces {
            if candidate.width > 0.0 && x >= candidate.x {
                piece = candidate;
            }
        }
        inside &= x <= piece.x + piece.width;
        let right_to_left = piece.level & 1 == 1;
        let distance = if right_to_left {
            piece.x + piece.width - x
        } else {
            x - piece.x
        };
        if matches!(
            self.items[piece.item].kind,
            ItemKind::Tab | ItemKind::TabTo(_) | ItemKind::Object(_)
        ) {
            let behind = distance > piece.width / 2.0;
            let offset = if behind { piece.end } else { piece.start };
            return Hit {
                offset: offset.min(last),
                trailing: behind,
                inside,
                character: piece.start,
            };
        }
        // The first place for a caret behind the position.
        let mut width = 0.0;
        let mut at = piece.start;
        let mut character = at;
        let text = self.text.span();
        while at < piece.end {
            // The characters of a letter go together: all behind the first one have no width.
            let mut next = at + 1;
            while next < piece.end
                && self.x[next + 1] == self.x[next]
                && !is_caret_place(text, next)
            {
                next += 1;
            }
            let advance = self.x[next] - self.x[at] + self.stretched(line, at, next);
            if distance >= width {
                character = at;
            }
            if distance < width + advance / 2.0 {
                break;
            }
            width += advance;
            at = next;
        }
        let at = at.min(last);
        Hit {
            offset: at,
            trailing: at == piece.end && at > piece.start,
            inside,
            character,
        }
    }

    /// The last offset on the line where a caret can be.
    fn last_caret(&self, line: &Line) -> usize {
        match line.ends {
            crate::LineEnd::Break(_) => line.end as usize - 1,
            _ => line.end as usize,
        }
    }

    /// The parts of the line between two offsets, as left edge and width, from left to right.
    pub fn selection(&self, line: &Line, start: usize, end: usize) -> SmallVec<[(f64, f64); 2]> {
        let mut spans: SmallVec<[(f64, f64); 2]> = SmallVec::new();
        for piece in self.pieces(line) {
            let (from, to) = (piece.start.max(start), piece.end.min(end));
            if from >= to {
                continue;
            }
            let before = if from == piece.start {
                0.0
            } else {
                self.width_on(line, piece.start, from)
            };
            let width = if (from, to) == (piece.start, piece.end) {
                piece.width
            } else {
                self.width_on(line, from, to)
            };
            let x = if piece.level & 1 == 1 {
                piece.x + piece.width - before - width
            } else {
                piece.x + before
            };
            match spans.last_mut() {
                Some(last) if (last.0 + last.1 - x).abs() < 0.01 => last.1 += width,
                _ => spans.push((x, width)),
            }
        }
        spans
    }

    /// The end of the letter behind `offset`, past text that is hidden.
    pub fn next_caret(&self, offset: usize) -> Option<usize> {
        let text = self.text.span();
        let mut at = offset;
        while at < text.len() {
            let item = &self.items[self.item_at(at)];
            if item.kind != ItemKind::Hidden {
                let letter = GraphemeEnumerator::new(&text[at..item.end as usize]).next()?;
                return Some(at + letter.length());
            }
            at = item.end as usize;
        }
        None
    }

    /// The start of the letter in front of `offset`, past text that is hidden.
    pub fn previous_caret(&self, offset: usize) -> Option<usize> {
        let text = self.text.span();
        let mut at = offset.min(text.len());
        while at > 0 {
            let item = &self.items[self.item_at(at - 1)];
            let start = item.start as usize;
            if item.kind == ItemKind::Hidden {
                at = start;
                continue;
            }
            // Letters are counted from a place where one begins for sure.
            let is_plain = |unit: &u16| (0x20..0x7F).contains(unit);
            let from = text[start..at - 1]
                .iter()
                .rposition(is_plain)
                .map_or(start, |plain| start + plain);
            let mut last = from;
            for letter in GraphemeEnumerator::new(&text[from..at]) {
                if from + letter.offset() + letter.length() < at {
                    last = from + letter.offset() + letter.length();
                }
            }
            return Some(last);
        }
        None
    }
}

fn is_caret_place(text: &[u16], at: usize) -> bool {
    use ferroui_rendering_contracts::media::text_formatting::unicode::{Codepoint, Script};
    if (0xDC00..0xE000).contains(&text[at]) {
        return false;
    }
    let (codepoint, _) = Codepoint::read_at(text, at);
    codepoint.script() != Script::Inherited && codepoint.value() != 0x200D
}

impl VisualRun<'_> {
    pub fn object(&self) -> Option<InlineObject> {
        match self.kind {
            ItemKind::Object(object) => Some(*object),
            _ => None,
        }
    }

    /// The character at an offset of the text.
    pub fn unit(&self, at: usize) -> u16 {
        self.paragraph.text.span()[at]
    }

    /// The left edge and the width of the character at an offset, which is in this piece. In a
    /// ligature all characters after the first one have no width.
    pub fn place_of(&self, at: usize) -> (f64, f64) {
        let before = if at > self.start {
            self.paragraph.width_on(self.line, self.start, at)
        } else {
            0.0
        };
        let width = self.paragraph.width_on(self.line, at, at + 1);
        let left = if self.right_to_left {
            self.x + self.width - before - width
        } else {
            self.x + before
        };
        (left, width)
    }

    /// The leader of a tab.
    pub fn leader(&self) -> u8 {
        self.line
            .tabs
            .iter()
            .find(|tab| tab.at as usize == self.start)
            .map_or(0, |tab| tab.leader)
    }

    /// The horizontal scale the glyph run has to be drawn with, around its own origin.
    pub fn scale(&self) -> f64 {
        f64::from(self.style.style().scale)
    }

    /// The glyphs of a text piece with their origin at the left edge and the baseline. `None` for
    /// everything that is not text.
    pub fn glyph_run(&self, baseline: f64) -> Option<Rc<GlyphRun>> {
        let ItemKind::Text {
            glyphs: (first, last),
        } = *self.kind
        else {
            return None;
        };
        let item = &self.paragraph.items[self.item];
        let base = item.start as usize;
        let glyphs = &self.paragraph.glyphs[first as usize..last as usize];
        let (start, end) = ((self.start - base) as i32, (self.end - base) as i32);
        let backward = item.level & 1 == 1;
        // The clusters ascend, or descend in text from right to left.
        let (from, to) = if backward {
            (
                glyphs.partition_point(|glyph| glyph.glyph_cluster >= end),
                glyphs.partition_point(|glyph| glyph.glyph_cluster >= start),
            )
        } else {
            (
                glyphs.partition_point(|glyph| glyph.glyph_cluster < start),
                glyphs.partition_point(|glyph| glyph.glyph_cluster < end),
            )
        };
        let mut glyphs: Vec<GlyphInfo> = glyphs[from..to].to_vec();
        if glyphs.is_empty() {
            return None;
        }
        let scale = self.scale();
        self.add_gaps(&mut glyphs, base, backward, scale);
        for glyph in &mut glyphs {
            glyph.glyph_cluster -= start;
        }
        let rise = f64::from(item.style.style().rise);
        Some(GlyphRun::new(
            item.face.typeface.clone(),
            f64::from(item.size),
            self.paragraph.text.slice(self.start, self.end - self.start),
            GlyphInfoList::from(glyphs),
            Some(Point::new(self.x / scale, baseline - rise)),
            i32::from(item.level),
        ))
    }

    /// Adds the room behind characters (of a justified line, between scripts) to their glyphs.
    fn add_gaps(&self, glyphs: &mut [GlyphInfo], base: usize, backward: bool, scale: f64) {
        let (paragraph, line) = (self.paragraph, self.line);
        let first_gap = paragraph
            .gaps
            .partition_point(|(at, _)| (*at as usize) < self.start);
        let gaps = &paragraph.gaps[first_gap..];
        let has_gaps = gaps
            .first()
            .is_some_and(|(at, _)| (*at as usize) < self.end);
        if line.stretch == 0.0 && !has_gaps {
            return;
        }
        let count = glyphs.len();
        for index in 0..count {
            let cluster = glyphs[index].glyph_cluster;
            // The last glyph of a cluster carries its room; in text from right to left the first
            // one does, moved by it.
            let (edge, next) = if backward {
                (
                    index == 0 || glyphs[index - 1].glyph_cluster != cluster,
                    index.checked_sub(1),
                )
            } else {
                (
                    index + 1 == count || glyphs[index + 1].glyph_cluster != cluster,
                    Some(index + 1),
                )
            };
            if !edge {
                continue;
            }
            let start = base + cluster as usize;
            let end = next
                .and_then(|next| glyphs.get(next))
                .map_or(self.end, |next| base + next.glyph_cluster as usize);
            let between: f32 = gaps
                .iter()
                .take_while(|(at, _)| (*at as usize) < end)
                .filter(|(at, _)| *at as usize >= start)
                .map(|(_, gap)| gap)
                .sum();
            let room = (f64::from(between) + paragraph.stretched(line, start, end)) / scale;
            if room != 0.0 {
                if backward {
                    // The room is on the left, behind the character in reading order.
                    let same = glyphs[index..]
                        .iter()
                        .take_while(|glyph| glyph.glyph_cluster == cluster)
                        .count();
                    for glyph in &mut glyphs[index..index + same] {
                        glyph.glyph_offset.x += room;
                    }
                }
                glyphs[index].glyph_advance += room;
            }
        }
    }
}
