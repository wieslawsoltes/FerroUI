//! Where rows and columns are, in pixels of the screen or the page.
//!
//! All positions are whole device pixels, so lines are sharp at every zoom and neighbouring tiles
//! meet without a gap. Columns are always counted from the left here; a worksheet that reads from
//! right to left is mirrored when it is drawn.

use ferroui_spreadsheet_core::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use ferroui_spreadsheet_core::worksheet::{Axis, Worksheet};
use std::ops::Range;

/// The rows or the columns of a worksheet. Neighbours of one size share an entry, so a worksheet
/// with a million rows of the default height costs nothing. There can be gaps between them, where
/// the margins of pages are.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The first index, where it starts, and the size of it and of those up to the next entry.
    pieces: Vec<(u32, i64, i32)>,
    /// The first ones behind gaps, with the length of all gaps up to there.
    gaps: Vec<(u32, i64)>,
    count: u32,
    end: i64,
}

impl Track {
    /// The sizes of an axis, each changed to pixels by `to_pixels`.
    pub fn new(axis: &Axis, count: u32, to_pixels: impl Fn(f64) -> i32) -> Self {
        let default = if axis.is_hidden_by_default { 0 } else { to_pixels(axis.default_size) };
        let mut track = Self { pieces: Vec::new(), gaps: Vec::new(), count, end: 0 };
        let mut next = 0;
        for (first, last, entry) in axis.spans() {
            track.push(next, first.min(count), default);
            let size = if entry.is_hidden {
                0
            } else {
                entry.size.map_or(default.max(i32::from(axis.is_hidden_by_default)), &to_pixels)
            };
            next = (last + 1).min(count);
            track.push(first, next, size);
        }
        track.push(next, count, default);
        track
    }

    fn push(&mut self, first: u32, end: u32, size: i32) {
        if first >= end {
            return;
        }
        if self.pieces.last().is_none_or(|(_, _, known)| *known != size) {
            self.pieces.push((first, self.end, size));
        }
        self.end += i64::from(end - first) * i64::from(size);
    }

    /// One row or column of a size at a place, and nothing beside it.
    fn single(start: i64, size: i32) -> Self {
        Self { pieces: vec![(0, start, size)], gaps: Vec::new(), count: 1, end: start + i64::from(size) }
    }

    /// Begins some rows or columns at other places, which are in the order of their indexes. None of
    /// them comes to lie over the one before it.
    #[must_use]
    pub fn with_gaps(&self, starts: impl IntoIterator<Item = (u32, i64)>) -> Self {
        let mut track = Self { pieces: Vec::with_capacity(self.pieces.len()), gaps: Vec::new(), count: self.count, end: 0 };
        let mut starts = starts.into_iter().filter(|(index, _)| *index < self.count).peekable();
        for (at, (first, _, size)) in self.pieces.iter().enumerate() {
            let (mut next, end) = (*first, self.pieces.get(at + 1).map_or(self.count, |piece| piece.0));
            while next < end {
                if let Some((_, start)) = starts.next_if(|(index, _)| *index <= next) {
                    let before = track.gaps.last().map_or(0, |gap| gap.1);
                    track.gaps.push((next, before + (start - track.end).max(0)));
                    track.end = track.end.max(start);
                    track.pieces.push((next, track.end, *size));
                }
                let until = starts.peek().map_or(end, |(index, _)| (*index).min(end));
                track.push(next, until, *size);
                next = until;
            }
        }
        track
    }

    /// The rows or columns around one without a gap between them.
    pub fn without_gap(&self, index: u32) -> Range<u32> {
        let at = self.gaps.partition_point(|(first, _)| *first <= index);
        let first = if at > 0 { self.gaps[at - 1].0 } else { 0 };
        first..self.gaps.get(at).map_or(self.count, |gap| gap.0)
    }

    pub fn has_gaps(&self) -> bool {
        !self.gaps.is_empty()
    }

    /// The length of the gaps before a position.
    fn gaps_before(&self, position: i64) -> i64 {
        let at = self.gaps.partition_point(|(first, _)| self.start(*first) <= position);
        if at > 0 {
            self.gaps[at - 1].1
        } else {
            0
        }
    }

    /// The length of the rows or columns between two positions, without the gaps.
    pub fn length(&self, from: i64, to: i64) -> i64 {
        to - from - (self.gaps_before(to) - self.gaps_before(from))
    }

    /// The position that lies so far behind another one, the gaps not counted.
    pub fn after(&self, from: i64, length: i64) -> i64 {
        let place = from - self.gaps_before(from) + length;
        let at = self.gaps.partition_point(|(first, before)| self.start(*first) - before <= place);
        place + if at > 0 { self.gaps[at - 1].1 } else { 0 }
    }

    fn piece_of(&self, index: u32) -> usize {
        self.pieces.partition_point(|(first, ..)| *first <= index) - 1
    }

    /// The first index behind those of a piece.
    fn end_of_piece(&self, at: usize) -> u32 {
        self.pieces.get(at + 1).map_or(self.count, |piece| piece.0)
    }

    /// Where the row or column starts; that of the one behind the last is the end.
    pub fn start(&self, index: u32) -> i64 {
        if index >= self.count {
            return self.end;
        }
        let (first, start, size) = self.pieces[self.piece_of(index)];
        start + i64::from(index - first) * i64::from(size)
    }

    /// Where the row or column ends, its grid line included.
    pub fn end_of(&self, index: u32) -> i64 {
        self.start(index) + i64::from(self.size(index))
    }

    pub fn size(&self, index: u32) -> i32 {
        if index >= self.count {
            0
        } else {
            self.pieces[self.piece_of(index)].2
        }
    }

    /// The row or column at a position: the one before a gap, and the nearest one outside of the
    /// worksheet.
    pub fn at(&self, position: i64) -> u32 {
        let position = position.clamp(0, (self.end - 1).max(0));
        let mut at = self.pieces.partition_point(|(_, start, _)| *start <= position).max(1) - 1;
        if self.pieces[at].2 == 0 {
            // A gap behind hidden ones.
            at = self.pieces[..at].iter().rposition(|piece| piece.2 > 0).unwrap_or(at);
        }
        let (first, start, size) = self.pieces[at];
        if size == 0 {
            return first;
        }
        let steps = (position - start).max(0) / i64::from(size);
        u32::try_from(steps).map_or(u32::MAX, |steps| first.saturating_add(steps)).min(self.end_of_piece(at) - 1)
    }

    /// Where the last one ends.
    pub fn end(&self) -> i64 {
        self.end
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    /// The next row or column after `index` that is not hidden.
    pub fn next_visible(&self, index: u32) -> Option<u32> {
        if index >= self.count {
            return None;
        }
        let at = self.piece_of(index);
        if self.pieces[at].2 > 0 && index + 1 < self.end_of_piece(at) {
            return Some(index + 1);
        }
        self.pieces[at + 1..].iter().find(|piece| piece.2 > 0).map(|piece| piece.0)
    }

    /// The last row or column before `index` that is not hidden.
    pub fn previous_visible(&self, index: u32) -> Option<u32> {
        let index = index.min(self.count);
        let at = self.piece_of(index.min(self.count - 1));
        if self.pieces[at].2 > 0 && index > self.pieces[at].0 {
            return Some(index - 1);
        }
        let before = self.pieces[..at].iter().rposition(|piece| piece.2 > 0)?;
        Some(self.end_of_piece(before) - 1)
    }

    /// The pixels from the start of `range` to its end.
    pub fn span(&self, range: Range<u32>) -> Range<i64> {
        let start = self.start(range.start);
        start..if range.is_empty() { start } else { self.end_of(range.end - 1) }
    }
}

/// What the sizes of a worksheet are measured with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    /// The zoom, 1 for 100 %.
    pub zoom: f64,
    /// Device pixels for one device-independent pixel.
    pub density: f64,
    /// The width of the widest digit of the normal font, in pixels at 100 %.
    pub digit_width: f64,
}

impl Scale {
    /// Device pixels for one pixel at 100 %.
    pub fn pixels(&self) -> f64 {
        self.zoom * self.density
    }

    /// The length of a device pixel on the canvas.
    pub fn unit(&self) -> f64 {
        1.0 / self.density
    }

    /// The pixels at 100 % of a column, from its width in characters with the padding, as a file
    /// has it.
    pub fn column_pixels(&self, width: f64) -> f64 {
        let digit = self.digit_width.max(1.0);
        ((256.0 * width.clamp(0.0, 255.0) + (128.0 / digit).trunc()) / 256.0 * digit).trunc()
    }

    /// The width in characters of a column that is so many pixels wide at 100 %.
    pub fn column_width(&self, pixels: f64) -> f64 {
        (pixels.max(0.0) / self.digit_width.max(1.0) * 256.0).round() / 256.0
    }

    /// The width as the dialog of Excel shows it: without the padding of five pixels.
    pub fn shown_width(&self, width: f64) -> f64 {
        let (digit, pixels) = (self.digit_width.max(1.0), self.column_pixels(width));
        let characters = if pixels < digit + 5.0 { pixels / (digit + 5.0) } else { (pixels - 5.0) / digit };
        (characters * 100.0 + 0.5).trunc() / 100.0
    }

    /// The width with its padding, from the one a person types into the dialog.
    pub fn width_of_shown(&self, shown: f64) -> f64 {
        let digit = self.digit_width.max(1.0);
        let pixels = if shown < 1.0 { shown * (digit + 5.0) } else { shown * digit + 5.0 };
        self.column_width(pixels.round())
    }

    fn whole(&self, pixels: f64) -> i32 {
        let size = (pixels * self.pixels()).round() as i32;
        // What is not hidden can be seen.
        size.max(i32::from(pixels > 0.0))
    }
}

/// Points to pixels at 100 %.
pub const PIXELS_PER_POINT: f64 = 96.0 / 72.0;

/// The rows and columns of a worksheet on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetLayout {
    pub rows: Track,
    pub columns: Track,
    pub scale: Scale,
    pub is_mirrored: bool,
}

impl SheetLayout {
    pub fn new(sheet: &Worksheet, scale: Scale) -> Self {
        // A worksheet that shows its formulas has wider columns.
        let factor = if sheet.view.show_formulas { 2.0 } else { 1.0 };
        Self {
            rows: Track::new(&sheet.rows, MAX_ROWS, |height| scale.whole(height * PIXELS_PER_POINT)),
            columns: Track::new(&sheet.columns, MAX_COLUMNS, |width| scale.whole(scale.column_pixels(width) * factor)),
            scale,
            is_mirrored: sheet.view.right_to_left,
        }
    }

    /// The place of the chart of a chart sheet: like one cell, which is in the middle of a window where
    /// it is smaller than that. The sizes are device pixels.
    pub fn of_chart(size: (i32, i32), window: (i64, i64), scale: Scale) -> Self {
        let track = |size: i32, window: i64| Track::single(((window - i64::from(size)) / 2).max(0), size);
        Self { rows: track(size.1, window.1), columns: track(size.0, window.0), scale, is_mirrored: false }
    }

    /// The same rows and columns with some of them at other places.
    #[must_use]
    pub fn with_gaps(&self, rows: impl IntoIterator<Item = (u32, i64)>, columns: impl IntoIterator<Item = (u32, i64)>) -> Self {
        Self { rows: self.rows.with_gaps(rows), columns: self.columns.with_gaps(columns), ..*self }
    }

    /// The pixels of a range: left, top, right and bottom.
    pub fn pixels(&self, range: RangeRef) -> [i64; 4] {
        [
            self.columns.start(range.start.column),
            self.rows.start(range.start.row),
            self.columns.end_of(range.end.column),
            self.rows.end_of(range.end.row),
        ]
    }

    pub fn cell_at(&self, x: i64, y: i64) -> CellRef {
        CellRef::new(self.rows.at(y), self.columns.at(x))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_spreadsheet_core::worksheet::AxisEntry;
    use ferroui_spreadsheet_core::SheetId;

    const SCALE: Scale = Scale { zoom: 1.0, density: 1.0, digit_width: 7.0 };

    #[test]
    fn columns_have_the_widths_of_excel() {
        assert_eq!(SCALE.column_pixels(9.140_625), 64.0);
        assert_eq!(SCALE.shown_width(9.140_625), 8.43);
        assert_eq!(SCALE.column_pixels(SCALE.width_of_shown(20.0)), 145.0);
        assert_eq!(SCALE.shown_width(SCALE.width_of_shown(0.5)), 0.5);
    }

    #[test]
    fn positions_and_indexes_match() {
        let mut sheet = Worksheet::new(SheetId(1), "a");
        let rows = std::sync::Arc::make_mut(&mut sheet.rows);
        rows.set(2, 3, AxisEntry { size: Some(30.0), ..Default::default() });
        rows.set(5, 9, AxisEntry { is_hidden: true, ..Default::default() });
        let layout = SheetLayout::new(&sheet, SCALE);
        let rows = &layout.rows;
        assert_eq!([0, 1, 2, 3, 4, 5, 10, 11].map(|row| rows.start(row)), [0, 20, 40, 80, 120, 140, 140, 160]);
        assert_eq!([0, 19, 20, 79, 80, 139, 140, 160].map(|y| rows.at(y)), [0, 0, 1, 2, 3, 4, 10, 11]);
        assert_eq!(rows.at(i64::MAX), MAX_ROWS - 1);
        assert_eq!(rows.start(MAX_ROWS), rows.end());
        assert_eq!(layout.pixels(RangeRef::new(CellRef::new(2, 1), CellRef::new(5, 2))), [64, 40, 192, 140]);
    }

    #[test]
    fn rows_can_have_gaps() {
        let mut sheet = Worksheet::new(SheetId(1), "a");
        std::sync::Arc::make_mut(&mut sheet.rows).set(5, 9, AxisEntry { is_hidden: true, ..Default::default() });
        let layout = SheetLayout::new(&sheet, SCALE);
        let rows = layout.rows.with_gaps([(0, 30), (10, 200), (12, 100)]);
        assert_eq!([0, 4, 5, 10, 11, 12].map(|row| rows.start(row)), [30, 110, 130, 200, 220, 240]);
        assert_eq!([0, 30, 49, 50, 130, 199, 200, 239, 240].map(|y| rows.at(y)), [0, 0, 0, 1, 4, 4, 10, 11, 12]);
        assert_eq!([0, 9, 10, 12].map(|row| rows.without_gap(row)), [0..10, 0..10, 10..12, 12..MAX_ROWS]);
        assert_eq!([4, 7, 11].map(|row| rows.next_visible(row)), [Some(10), Some(10), Some(12)]);
        assert_eq!([0, 1, 10, MAX_ROWS].map(|row| rows.previous_visible(row)), [None, Some(0), Some(4), Some(MAX_ROWS - 1)]);
        assert_eq!(rows.span(0..10), 30..130);
        assert_eq!(rows.next_visible(MAX_ROWS - 1), None);
        assert_eq!((rows.length(40, 120), rows.length(120, 210), rows.length(120, 250)), (80, 20, 60));
        assert_eq!((rows.after(40, 80), rows.after(120, 20), rows.after(120, 60)), (120, 210, 250));
    }
}
