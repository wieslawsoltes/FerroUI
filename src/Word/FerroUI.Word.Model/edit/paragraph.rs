//! Cutting, joining and changing the text of one paragraph.

use crate::chars;
use crate::content::*;
use std::ops::Range;

impl Paragraph {
    /// Whether what is under the paragraph is hidden while it is a heading.
    pub fn is_folded(&self) -> bool {
        self.folded.or(self.props.collapsed) == Some(true)
    }

    /// Lets a run start at an offset and returns its index.
    pub fn divide_run(&mut self, offset: usize) -> usize {
        let Some((index, start)) = self.run_at(offset) else {
            return self.runs.len();
        };
        if start == offset {
            return index;
        }
        let mut rest = self.runs[index].clone();
        let length = (offset - start) as u32;
        rest.length -= length;
        self.runs[index].length = length;
        self.runs.insert(index + 1, rest);
        index + 1
    }

    /// The runs of a part of the text, which begin and end with it.
    fn divide(&mut self, range: &Range<usize>) -> Range<usize> {
        let start = self.divide_run(range.start);
        let end = self.divide_run(range.end);
        start..end.max(start)
    }

    /// Takes the text from an offset on, with its runs and points. The properties of both parts
    /// are the same, and the section stays with the second.
    pub fn split_off(&mut self, offset: usize) -> Self {
        let offset = offset.min(self.len());
        let first = self.divide_run(offset);
        let mut rest = Self {
            props: self.props.clone(),
            mark: self.mark.clone(),
            mark_revisions: std::mem::take(&mut self.mark_revisions),
            section: self.section.take(),
            text: self.text.split_off(offset),
            runs: self.runs.split_off(first),
            points: Vec::new(),
            wrap: self.wrap.clone(),
            id: self.id.take(),
            folded: None,
        };
        let points = std::mem::take(&mut self.points);
        for (index, point) in points.iter().enumerate() {
            let at = point.offset as usize;
            // An end stays with the text before it, when that is where its start is.
            let stays = at < offset
                || (at == offset
                    && !point.kind.is_start()
                    && !points[..index].iter().any(|other| {
                        other.offset as usize == offset && is_pair(&other.kind, &point.kind)
                    }));
            if stays {
                self.points.push(point.clone());
            } else {
                rest.points.push(Point {
                    offset: (at - offset) as u32,
                    kind: point.kind.clone(),
                });
            }
        }
        rest
    }

    /// Adds the text of another paragraph at the end.
    pub fn append(&mut self, other: Self) {
        let length = self.text.len() as u32;
        self.text.extend(other.text);
        for run in other.runs {
            self.push_run(run.length as usize, &run.props, run.content, run.wrap);
        }
        self.points
            .extend(other.points.into_iter().map(|point| Point {
                offset: point.offset + length,
                kind: point.kind,
            }));
    }

    /// A part of the text in a paragraph with the same properties. Points at the edges are left
    /// out.
    pub fn slice(&self, range: Range<usize>) -> Self {
        let mut part = Self {
            props: self.props.clone(),
            mark: self.mark.clone(),
            wrap: self.wrap.clone(),
            text: self.text[range.clone()].to_vec(),
            ..Self::default()
        };
        for (start, run) in self.spans() {
            let from = start.max(range.start);
            let to = (start + run.length as usize).min(range.end);
            if from < to {
                part.push_run(to - from, &run.props, run.content.clone(), run.wrap.clone());
            }
        }
        part.points = self
            .points
            .iter()
            .filter(|point| {
                let at = point.offset as usize;
                (at > range.start || (at == range.start && point.kind.is_start()))
                    && (at < range.end || (at == range.end && !point.kind.is_start()))
            })
            .map(|point| Point {
                offset: point.offset - range.start as u32,
                kind: point.kind.clone(),
            })
            .collect();
        part
    }

    /// Takes the points of a part of the text. Those at its edges are taken where their range is
    /// in the part.
    pub(crate) fn take_points(&mut self, range: &Range<usize>, taken: &mut Vec<PointKind>) {
        self.points.retain(|point| {
            let at = point.offset as usize;
            let inside = (at > range.start || (at == range.start && point.kind.is_start()))
                && (at < range.end || (at == range.end && !point.kind.is_start()));
            if inside {
                taken.push(point.kind.clone());
            }
            !inside
        });
    }

    /// Takes text away. The points in it come to its place.
    pub fn remove(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        let runs = self.divide(&range);
        self.runs.drain(runs);
        self.text.drain(range.clone());
        let length = range.len() as u32;
        for point in &mut self.points {
            let at = point.offset as usize;
            if at >= range.end {
                point.offset -= length;
            } else if at > range.start {
                point.offset = range.start as u32;
            }
        }
        self.normalize();
    }

    /// Puts the text of another paragraph at an offset. Points at the offset stay before it.
    pub fn insert(&mut self, offset: usize, piece: &Self) {
        if piece.is_empty() && piece.points.is_empty() {
            return;
        }
        let at = self.divide_run(offset);
        self.text.splice(offset..offset, piece.text.iter().copied());
        self.runs.splice(at..at, piece.runs.iter().cloned());
        let length = piece.len() as u32;
        let behind = self
            .points
            .iter()
            .position(|point| point.offset as usize > offset)
            .unwrap_or(self.points.len());
        for point in &mut self.points[behind..] {
            point.offset += length;
        }
        self.points.splice(
            behind..behind,
            piece.points.iter().map(|point| Point {
                offset: point.offset + offset as u32,
                kind: point.kind.clone(),
            }),
        );
        self.normalize();
    }

    pub fn add_point(&mut self, offset: usize, kind: PointKind) {
        let at = self
            .points
            .iter()
            .position(|point| point.offset as usize > offset)
            .unwrap_or(self.points.len());
        self.points.insert(
            at,
            Point {
                offset: offset as u32,
                kind,
            },
        );
    }

    /// Changes the runs of a part of the text.
    pub fn change_runs(&mut self, range: Range<usize>, change: &mut dyn FnMut(&mut Run)) {
        if range.is_empty() {
            return;
        }
        for index in self.divide(&range) {
            change(&mut self.runs[index]);
        }
        self.normalize();
    }

    /// The run of a character.
    pub fn run_of(&self, offset: usize) -> Option<&Run> {
        self.run_at(offset).map(|(index, _)| &self.runs[index])
    }

    /// The offset behind the character or the letters joined to one at an offset.
    pub fn after(&self, offset: usize) -> usize {
        let text = &self.text;
        let mut at = offset + unit_length(text, offset);
        while at < text.len() {
            let point = code_point(text, at);
            let before = text[at - 1];
            if joins(point) || before == ZERO_WIDTH_JOINER || is_flag_pair(text, offset, at) {
                at += unit_length(text, at);
            } else {
                break;
            }
        }
        at.min(text.len())
    }

    /// The offset before the character that ends at an offset. Marks over letters are characters
    /// of their own here, as the key for deleting takes them one by one.
    pub fn before(&self, offset: usize) -> usize {
        let text = &self.text;
        let Some(mut at) = offset.checked_sub(1) else {
            return 0;
        };
        let low = |at: usize| (0xDC00..0xE000).contains(&text[at]);
        if at > 0 && low(at) {
            at -= 1;
        }
        // Pictures made of several go as one.
        loop {
            let point = code_point(text, at);
            let joined = at > 0
                && (text[at - 1] == ZERO_WIDTH_JOINER
                    || matches!(point, 0xFE0F | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F));
            if !joined {
                break;
            }
            at -= 1;
            if at > 0 && low(at) {
                at -= 1;
            }
            if text[at] == ZERO_WIDTH_JOINER && at > 0 {
                at -= 1;
                if at > 0 && low(at) {
                    at -= 1;
                }
            }
        }
        at
    }
}

const ZERO_WIDTH_JOINER: u16 = 0x200D;

fn unit_length(text: &[u16], at: usize) -> usize {
    let pair = text
        .get(at)
        .is_some_and(|unit| (0xD800..0xDC00).contains(unit))
        && text
            .get(at + 1)
            .is_some_and(|unit| (0xDC00..0xE000).contains(unit));
    1 + usize::from(pair)
}

fn code_point(text: &[u16], at: usize) -> u32 {
    let high = u32::from(text[at]);
    if unit_length(text, at) == 2 {
        0x10000 + ((high - 0xD800) << 10) + (u32::from(text[at + 1]) - 0xDC00)
    } else {
        high
    }
}

/// Characters that are drawn with the one before.
fn joins(point: u32) -> bool {
    matches!(point,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x05BF | 0x05C1..=0x05C2
        | 0x05C4..=0x05C5 | 0x05C7 | 0x0610..=0x061A | 0x064B..=0x065F | 0x0670
        | 0x06D6..=0x06DC | 0x06DF..=0x06E4 | 0x06E7..=0x06E8 | 0x06EA..=0x06ED
        | 0x0900..=0x0903 | 0x093A..=0x093C | 0x093E..=0x094F | 0x0951..=0x0957
        | 0x0962..=0x0963 | 0x0981..=0x0983 | 0x09BC | 0x09BE..=0x09CD | 0x0A01..=0x0A03
        | 0x0A3C..=0x0A51 | 0x0A81..=0x0A83 | 0x0ABC | 0x0ABE..=0x0ACD | 0x0B01..=0x0B03
        | 0x0B3C | 0x0B3E..=0x0B57 | 0x0BBE..=0x0BCD | 0x0C00..=0x0C04 | 0x0C3E..=0x0C56
        | 0x0CBC | 0x0CBE..=0x0CD6 | 0x0D00..=0x0D03 | 0x0D3E..=0x0D4D | 0x0DCA..=0x0DDF
        | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E | 0x0EB1 | 0x0EB4..=0x0EBC
        | 0x0EC8..=0x0ECD | 0x0F71..=0x0F84 | 0x102B..=0x103E | 0x17B4..=0x17D3
        | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200D | 0x20D0..=0x20F0 | 0x302A..=0x302F
        | 0x3099..=0x309A | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0x1F3FB..=0x1F3FF
        | 0xE0020..=0xE007F | 0xE0100..=0xE01EF)
}

/// Whether the character at `at` is the second half of a flag that starts at `start`.
fn is_flag_pair(text: &[u16], start: usize, at: usize) -> bool {
    let flag = |at: usize| (0x1F1E6..=0x1F1FF).contains(&code_point(text, at));
    at == start + 2 && flag(start) && flag(at)
}

/// Whether two points are the ends of the same range.
pub(crate) fn is_pair(start: &PointKind, end: &PointKind) -> bool {
    use PointKind::*;
    match (start, end) {
        (BookmarkStart { id, .. }, BookmarkEnd { id: other })
        | (CommentStart { id }, CommentEnd { id: other }) => id == other,
        (PermissionStart { id, .. }, PermissionEnd { id: other }) => id == other,
        (MoveStart { id, from, .. }, MoveEnd { id: other, from: f }) => id == other && from == f,
        _ => false,
    }
}

/// Text as it is typed or pasted without formatting, in the characters of a paragraph: tabs and
/// line breaks are kept, other control characters are not.
pub(crate) fn units(text: &str) -> impl Iterator<Item = u16> + '_ {
    text.encode_utf16().filter_map(|unit| match unit {
        0x0A | 0x0D | 0x2028 => Some(chars::LINE_BREAK),
        chars::TAB
        | chars::LINE_BREAK
        | chars::PAGE_BREAK
        | chars::COLUMN_BREAK
        | chars::NO_BREAK_HYPHEN
        | chars::SOFT_HYPHEN => Some(unit),
        0..0x20 | chars::OBJECT => None,
        unit => Some(unit),
    })
}
