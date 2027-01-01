//! Where rows and columns are, in pixels of the screen or the page.
//!
//! All positions are whole device pixels, so lines are sharp at every zoom and neighbouring tiles
//! meet without a gap. Columns are always counted from the left here; a worksheet that reads from
//! right to left is mirrored when it is drawn.

use ferroui_spreadsheet_core::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use ferroui_spreadsheet_core::worksheet::{Axis, Worksheet};
use std::ops::Range;

/// The rows or the columns of a worksheet. Neighbours of one size share an entry, so a worksheet
/// with a million rows of the default height costs nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The first index, where it starts, and the size of it and of those up to the next entry.
    pieces: Vec<(u32, i64, i32)>,
    count: u32,
    end: i64,
}

impl Track {
    /// The sizes of an axis, each changed to pixels by `to_pixels`.
    pub fn new(axis: &Axis, count: u32, to_pixels: impl Fn(f64) -> i32) -> Self {
        let default = if axis.is_hidden_by_default { 0 } else { to_pixels(axis.default_size) };
        let mut track = Self { pieces: Vec::new(), count, end: 0 };
        let mut next = 0;
        for (first, last, entry) in axis.spans() {
            track.push(next, first.min(count), default);
            let size = if entry.is_hidden { 0 } else { entry.size.map_or(default.max(i32::from(axis.is_hidden_by_default)), &to_pixels) };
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

    /// Where the row or column starts; that of the one behind the last is the end.
    pub fn start(&self, index: u32) -> i64 {
        if index >= self.count {
            return self.end;
        }
        let (first, start, size) = self.pieces[self.pieces.partition_point(|(first, ..)| *first <= index) - 1];
        start + i64::from(index - first) * i64::from(size)
    }

    /// Where the row or column ends, its grid line included.
    pub fn end_of(&self, index: u32) -> i64 {
        self.start(index) + i64::from(self.size(index))
    }

    pub fn size(&self, index: u32) -> i32 {
        if index >= self.count { 0 } else { self.pieces[self.pieces.partition_point(|(first, ..)| *first <= index) - 1].2 }
    }

    /// The row or column at a position, the nearest one outside of the worksheet.
    pub fn at(&self, position: i64) -> u32 {
        let position = position.clamp(0, (self.end - 1).max(0));
        let at = self.pieces.partition_point(|(_, start, _)| *start <= position).max(1) - 1;
        let (first, start, size) = self.pieces[at];
        if size == 0 { first } else { (first + ((position - start) / i64::from(size)) as u32).min(self.count - 1) }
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
        let end = self.end_of(index);
        (index < self.count && end < self.end).then(|| self.at(end))
    }

    /// The last row or column before `index` that is not hidden.
    pub fn previous_visible(&self, index: u32) -> Option<u32> {
        let start = self.start(index);
        (start > 0).then(|| self.at(start - 1))
    }

    /// The pixels from the start of `range` to its end.
    pub fn span(&self, range: Range<u32>) -> Range<i64> {
        self.start(range.start)..self.start(range.end)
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
        let characters =
            if pixels < digit + 5.0 { pixels / (digit + 5.0) } else { (pixels - 5.0) / digit };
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
}
