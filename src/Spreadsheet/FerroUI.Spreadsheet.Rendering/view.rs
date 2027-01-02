//! Where the parts of a worksheet are in a window: headings, panes that do not scroll, and the one
//! that does.
//!
//! Places are device pixels from the corner where the worksheet begins: the left one, or the right
//! one of a worksheet that reads from the right. [`ViewLayout::to_view`] gives the rectangle in the
//! window.

use crate::layout::{SheetLayout, Track};
use ferroui_geometry::{Point, Rect, Size};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use smallvec::SmallVec;
use std::rc::Rc;

/// What the window shows of a worksheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewOptions {
    /// In device-independent pixels.
    pub size: Size,
    /// The pixels of the worksheet at the corner of the part that scrolls.
    pub scroll: (i64, i64),
    /// The pixels at the corner of the part above and at the left, where the window is split.
    pub second_scroll: (i64, i64),
    /// Which of the parts of a split window a cell is looked for in: that in front of the line
    /// between the columns, and that above the line between the rows.
    pub in_first: (bool, bool),
    pub show_headings: bool,
    /// The room for the brackets of groups at the left and above the headings, in levels.
    pub outline_levels: (u32, u32),
    /// The height of the column headings in device pixels.
    pub heading_height: i64,
}

/// A part of the window along one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    /// Where it is in the window.
    pub at: i64,
    pub length: i64,
    /// The pixel of the worksheet at its start.
    pub origin: i64,
}

impl Band {
    /// The pixels of the worksheet that are seen.
    pub fn visible(&self) -> std::ops::Range<i64> {
        self.origin..self.origin + self.length
    }

    /// The place in the window of a pixel of the worksheet.
    pub fn place(&self, position: i64) -> i64 {
        position - self.origin + self.at
    }
}

/// What is at a place of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// A cell, and whether the place is really on it or beside the last row or column.
    Cell {
        cell: CellRef,
        is_inside: bool,
    },
    ColumnHeading(u32),
    RowHeading(u32),
    /// The line behind a column, where it gets another width.
    ColumnEdge(u32),
    RowEdge(u32),
    /// The square above the row headings.
    Corner,
    /// The brackets of groups beside the rows or above the columns: the level, from 0 on, and the
    /// row or column.
    RowOutline(u32, u32),
    ColumnOutline(u32, u32),
    /// The buttons that show the groups of rows or columns down to a level, from 1 on.
    RowLevel(u32),
    ColumnLevel(u32),
}

/// The width of a level of the brackets of groups in pixels at 100 %.
pub(crate) const OUTLINE_STEP: f64 = 14.0;
/// How near to the line behind a heading the pointer has to be to move it.
const EDGE: f64 = 4.0;

/// The places of everything in a window.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewLayout {
    pub sheet: Rc<SheetLayout>,
    pub options: ViewOptions,
    /// The window in device pixels.
    pub size: (i64, i64),
    /// The room of the brackets of groups: at the left and above.
    pub outline: (i64, i64),
    /// The right edge of the row headings and the lower one of the column headings.
    pub headings: (i64, i64),
    pub columns: SmallVec<[Band; 2]>,
    pub rows: SmallVec<[Band; 2]>,
    /// The first bands do not scroll.
    pub is_frozen: (bool, bool),
}

/// The bands along one axis.
fn bands(
    track: &Track,
    (start, end): (i64, i64),
    frozen: u32,
    split: Option<i64>,
    scroll: i64,
    second: i64,
) -> SmallVec<[Band; 2]> {
    let length = (end - start).max(0);
    let mut bands = SmallVec::new();
    let (first, origin) = match split {
        _ if frozen > 0 => (track.start(frozen), 0),
        Some(at) if at > start && at < end => (at - start, second.max(0)),
        _ => (0, 0),
    };
    let first = first.clamp(0, length);
    if first > 0 {
        bands.push(Band { at: start, length: first, origin });
    }
    if length > first || bands.is_empty() {
        let origin = if frozen > 0 { scroll.max(track.start(frozen)) } else { scroll.max(0) };
        bands.push(Band { at: start + first, length: length - first, origin });
    }
    bands
}

impl ViewLayout {
    /// `frozen` rows and columns stay; `split` are the places in the window, in device pixels, of the
    /// line between rows and of that between columns. They are used where nothing is frozen.
    pub fn new(sheet: Rc<SheetLayout>, options: ViewOptions, frozen: (u32, u32), split: (Option<i64>, Option<i64>)) -> Self {
        let scale = sheet.scale;
        let size = (
            (options.size.width * scale.density).round().max(0.0) as i64,
            (options.size.height * scale.density).round().max(0.0) as i64,
        );
        // The brackets are as large at every zoom.
        let outline =
            |levels: u32| if levels == 0 { 0 } else { (f64::from(levels + 1) * OUTLINE_STEP * scale.density).round() as i64 };
        let outline = (outline(options.outline_levels.0), outline(options.outline_levels.1));
        let top = outline.1 + if options.show_headings { options.heading_height } else { 0 };
        let rows = bands(&sheet.rows, (top, size.1), frozen.0, split.0, options.scroll.1, options.second_scroll.1);
        let left = outline.0
            + if options.show_headings {
                let last = rows.iter().map(|band| sheet.rows.at(band.origin + band.length)).max().unwrap_or(0) + 1;
                let digits = last.ilog10().max(2) + 1;
                ((f64::from(digits) * scale.digit_width + 10.0) * scale.pixels()).round() as i64
            } else {
                0
            };
        let columns = bands(&sheet.columns, (left, size.0), frozen.1, split.1, options.scroll.0, options.second_scroll.0);
        Self { sheet, options, size, outline, headings: (left, top), columns, rows, is_frozen: (frozen.0 > 0, frozen.1 > 0) }
    }

    /// The length of a device pixel in the window.
    pub fn unit(&self) -> f64 {
        self.sheet.scale.unit()
    }

    /// A rectangle in the window from left, top, right and bottom in pixels.
    pub fn to_view(&self, [left, top, right, bottom]: [i64; 4]) -> Rect {
        let (left, right) = if self.sheet.is_mirrored { (self.size.0 - right, self.size.0 - left) } else { (left, right) };
        let unit = self.unit();
        Rect::new(left as f64 * unit, top as f64 * unit, (right - left) as f64 * unit, (bottom - top) as f64 * unit)
    }

    /// The pixels of a point in the window.
    pub fn to_pixels(&self, point: Point) -> (i64, i64) {
        let density = self.sheet.scale.density;
        let x = (point.x * density).floor() as i64;
        (if self.sheet.is_mirrored { self.size.0 - 1 - x } else { x }, (point.y * density).floor() as i64)
    }

    /// The panes: a band of columns and one of rows, with the pixels they have in the window.
    pub fn panes(&self) -> impl Iterator<Item = (usize, usize, [i64; 4])> + '_ {
        self.rows.iter().enumerate().flat_map(move |(row, down)| {
            self.columns.iter().enumerate().map(move |(column, across)| {
                (column, row, [across.at, down.at, across.at + across.length, down.at + down.length])
            })
        })
    }

    /// The cells that are seen in a pane, also in part.
    pub fn visible(&self, column: usize, row: usize) -> RangeRef {
        let (across, down) = (self.columns[column].visible(), self.rows[row].visible());
        RangeRef::new(self.sheet.cell_at(across.start, down.start), self.sheet.cell_at(across.end - 1, down.end - 1))
    }

    /// The band that shows a position of the worksheet. Where both parts of a split window can show
    /// it, it is the one that the view is for.
    fn band_of(bands: &[Band], is_frozen: bool, in_first: bool, position: i64) -> usize {
        let is_first = if is_frozen { position < bands[0].origin + bands[0].length } else { in_first };
        usize::from(bands.len() > 1 && !is_first)
    }

    /// Whether a point is in the first band of the columns, and of the rows, of a split window.
    pub fn pane_at(&self, point: Point) -> (bool, bool) {
        let (x, y) = self.to_pixels(point);
        let is_first = |bands: &[Band], is_frozen: bool, at: i64| bands.len() > 1 && !is_frozen && at < bands[1].at;
        (is_first(&self.columns, self.is_frozen.1, x), is_first(&self.rows, self.is_frozen.0, y))
    }

    /// Whether a point is on a line that splits the window: between columns, and between rows.
    pub fn split_line_at(&self, point: Point) -> (bool, bool) {
        let (x, y) = self.to_pixels(point);
        let near = (EDGE * self.sheet.scale.density).round() as i64;
        let is_on = |bands: &[Band], is_frozen: bool, at: i64| {
            bands.len() > 1 && !is_frozen && (bands[1].at - 2 * near..=bands[1].at + near).contains(&at)
        };
        (is_on(&self.columns, self.is_frozen.1, x), is_on(&self.rows, self.is_frozen.0, y))
    }

    /// The bands that scroll: those of the part that the view is for.
    pub fn scrolled(&self) -> (Band, Band) {
        let band = |bands: &[Band], is_frozen: bool, in_first: bool| bands[Self::band_of(bands, is_frozen, in_first, i64::MAX)];
        let (across, down) = self.options.in_first;
        (band(&self.columns, self.is_frozen.1, across), band(&self.rows, self.is_frozen.0, down))
    }

    /// The bands in which one place is at one point only, those of the columns and of the rows: the
    /// frozen ones with that which scrolls, and one of a split window.
    pub fn single(&self) -> (SmallVec<[Band; 2]>, SmallVec<[Band; 2]>) {
        let (across, down) = self.scrolled();
        let bands = |bands: &SmallVec<[Band; 2]>, is_frozen: bool, band: Band| {
            if is_frozen {
                bands.clone()
            } else {
                smallvec::smallvec![band]
            }
        };
        (bands(&self.columns, self.is_frozen.1, across), bands(&self.rows, self.is_frozen.0, down))
    }

    /// Where a range would be if its pane had no edges: for an editor over a cell.
    pub fn place(&self, range: RangeRef) -> Rect {
        let [left, top, right, bottom] = self.sheet.pixels(range);
        let column = |at: i64| self.columns[Self::band_of(&self.columns, self.is_frozen.1, self.options.in_first.0, at)];
        let row = |at: i64| self.rows[Self::band_of(&self.rows, self.is_frozen.0, self.options.in_first.1, at)];
        // A range over both panes ends in the second one.
        let (across, down, across_end, down_end) = (column(left), row(top), column(right - 1), row(bottom - 1));
        self.to_view([across.place(left), down.place(top), across_end.place(right), down_end.place(bottom)])
    }

    /// The pixels in the window of the part of a rectangle of the worksheet that a pane shows.
    pub fn piece(&self, column: usize, row: usize, [left, top, right, bottom]: [i64; 4]) -> Option<[i64; 4]> {
        let (across, down) = (self.columns[column], self.rows[row]);
        let (a, b) = (across.visible(), down.visible());
        let area = [left.max(a.start), top.max(b.start), right.min(a.end), bottom.min(b.end)];
        (area[0] < area[2] && area[1] < area[3])
            .then(|| [across.place(area[0]), down.place(area[1]), across.place(area[2]), down.place(area[3])])
    }

    /// The position in the worksheet of a place in the window. Places outside of the panes belong to
    /// the nearest one.
    fn position(bands: &[Band], place: i64) -> i64 {
        let band = bands.iter().rev().find(|band| place >= band.at).unwrap_or(&bands[0]);
        place - band.at + band.origin
    }

    /// The position in the worksheet of a point over the cells.
    pub fn cells_at(&self, point: Point) -> Option<(i64, i64)> {
        let (x, y) = self.to_pixels(point);
        (x >= self.headings.0 && y >= self.headings.1).then(|| (Self::position(&self.columns, x), Self::position(&self.rows, y)))
    }

    /// The row or column whose line behind the heading is near to a position.
    fn edge(&self, track: &Track, position: i64) -> Option<u32> {
        let near = (EDGE * self.sheet.scale.density).round() as i64;
        let index = track.at(position);
        let behind = position - track.end_of(index);
        if -behind <= near.min(i64::from(track.size(index)) / 3) {
            // Between two pages there is nothing.
            return (behind <= near).then_some(index);
        }
        // Behind the line: the column before, or a hidden one that gets its width back.
        (index > 0 && position - track.start(index) < near.min(i64::from(track.size(index)) / 3)).then(|| index - 1)
    }

    /// What is at a point of the window.
    pub fn hit(&self, point: Point) -> Hit {
        let (x, y) = self.to_pixels(point);
        let (position_x, position_y) = (Self::position(&self.columns, x), Self::position(&self.rows, y));
        let (columns, rows) = (&self.sheet.columns, &self.sheet.rows);
        let (left, top) = self.headings;
        let level = |place: i64| (place as f64 / (OUTLINE_STEP * self.sheet.scale.density)).max(0.0) as u32;
        match (x < left, y < top) {
            (true, true) => match (x < self.outline.0, y < self.outline.1) {
                (true, false) => Hit::RowLevel(level(x).min(self.options.outline_levels.0) + 1),
                (false, true) => Hit::ColumnLevel(level(y).min(self.options.outline_levels.1) + 1),
                _ => Hit::Corner,
            },
            (true, false) if x < self.outline.0 => Hit::RowOutline(level(x), rows.at(position_y)),
            (false, true) if y < self.outline.1 => Hit::ColumnOutline(level(y), columns.at(position_x)),
            (true, false) => match self.edge(rows, position_y) {
                Some(row) => Hit::RowEdge(row),
                None => Hit::RowHeading(rows.at(position_y)),
            },
            (false, true) => match self.edge(columns, position_x) {
                Some(column) => Hit::ColumnEdge(column),
                None => Hit::ColumnHeading(columns.at(position_x)),
            },
            (false, false) => {
                let cell = self.sheet.cell_at(position_x, position_y);
                let is_in = |track: &Track, index: u32, at: i64| track.start(index) <= at && at < track.end_of(index);
                let is_inside = is_in(columns, cell.column, position_x) && is_in(rows, cell.row, position_y);
                Hit::Cell { cell, is_inside }
            }
        }
    }

    /// The scroll position that shows a range, as near as possible to the present one.
    pub fn scroll_to(&self, range: RangeRef) -> (i64, i64) {
        let [left, top, right, bottom] = self.sheet.pixels(range);
        let (across, down) = self.scrolled();
        let along = |bands: &[Band], is_frozen: bool, band: Band, track: &Track, start: i64, end: i64| {
            if is_frozen && bands.len() > 1 && start < bands[0].length {
                return band.origin;
            }
            if start < band.origin {
                // With the margin of the page that begins here.
                let index = track.at(start);
                let is_first = track.has_gaps() && track.without_gap(index).start == index;
                if is_first {
                    track.previous_visible(index).map_or(0, |before| track.end_of(before))
                } else {
                    start
                }
            } else if end > band.origin + band.length {
                // Begins with a whole row or column.
                let first = track.at((end - band.length).min(start).max(0));
                let first = if track.start(first) < end - band.length && track.start(first) < start { first + 1 } else { first };
                track.start(first).min(start)
            } else {
                band.origin
            }
        };
        (
            along(&self.columns, self.is_frozen.1, across, &self.sheet.columns, left, right),
            along(&self.rows, self.is_frozen.0, down, &self.sheet.rows, top, bottom),
        )
    }

    /// The cell a page further up, down, left or right.
    pub fn page(&self, from: CellRef, across: i32, down: i32) -> CellRef {
        let step = |band: Band, track: &Track, index: u32, pages: i32| {
            let length = band.length.max(1);
            if pages == 0 {
                index
            } else {
                track.at(track.start(index) + i64::from(pages) * length)
            }
        };
        let (band_across, band_down) = self.scrolled();
        let row = step(band_down, &self.sheet.rows, from.row, down);
        let column = step(band_across, &self.sheet.columns, from.column, across);
        CellRef::new(row.min(MAX_ROWS - 1), column.min(MAX_COLUMNS - 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Scale;
    use ferroui_spreadsheet_core::{SheetId, Worksheet};

    fn view(mirrored: bool, scroll: (i64, i64), frozen: (u32, u32)) -> ViewLayout {
        let mut sheet = Worksheet::new(SheetId(1), "a");
        sheet.view.right_to_left = mirrored;
        let layout = SheetLayout::new(&sheet, Scale { zoom: 1.0, density: 1.0, digit_width: 7.0 });
        let options = ViewOptions {
            size: Size::new(800.0, 600.0),
            scroll,
            second_scroll: (0, 0),
            in_first: (false, false),
            show_headings: true,
            outline_levels: (0, 0),
            heading_height: 20,
        };
        ViewLayout::new(Rc::new(layout), options, frozen, (None, None))
    }

    #[test]
    fn finds_cells_and_headings() {
        let view = view(false, (0, 0), (0, 0));
        assert_eq!(view.headings, (31, 20));
        assert_eq!(view.hit(Point::new(32.0, 21.0)), Hit::Cell { cell: CellRef::new(0, 0), is_inside: true });
        assert_eq!(view.hit(Point::new(60.0, 5.0)), Hit::ColumnHeading(0));
        assert_eq!(view.hit(Point::new(94.0, 5.0)), Hit::ColumnEdge(0));
        assert_eq!(view.hit(Point::new(96.0, 5.0)), Hit::ColumnEdge(0));
        assert_eq!(view.hit(Point::new(5.0, 50.0)), Hit::RowHeading(1));
        assert_eq!(view.hit(Point::new(5.0, 5.0)), Hit::Corner);
        assert_eq!(view.place(RangeRef::cell(CellRef::new(1, 1))), Rect::new(95.0, 40.0, 64.0, 20.0));
    }

    #[test]
    fn frozen_cells_stay() {
        let view = view(false, (640, 2000), (1, 2));
        assert_eq!(view.panes().count(), 4);
        assert_eq!(view.hit(Point::new(40.0, 25.0)), Hit::Cell { cell: CellRef::new(0, 0), is_inside: true });
        assert_eq!(view.hit(Point::new(31.0 + 128.0, 40.0)), Hit::Cell { cell: CellRef::new(100, 10), is_inside: true });
        assert_eq!(view.place(RangeRef::cell(CellRef::new(100, 10))).top_left(), Point::new(159.0, 40.0));
        // A frozen cell needs no scrolling, one behind the edge does.
        assert_eq!(view.scroll_to(RangeRef::cell(CellRef::new(0, 0))), (640, 2000));
        assert_eq!(view.scroll_to(RangeRef::cell(CellRef::new(50, 5))), (320, 1000));
        let (x, y) = view.scroll_to(RangeRef::cell(CellRef::new(200, 50)));
        assert!(x % 64 == 0 && y % 20 == 0 && x + 641 >= 51 * 64 && y + 560 >= 201 * 20);
    }

    #[test]
    fn split_windows_have_parts_that_scroll_by_themselves() {
        let sheet =
            Rc::new(SheetLayout::new(&Worksheet::new(SheetId(1), "a"), Scale { zoom: 1.0, density: 1.0, digit_width: 7.0 }));
        let options = ViewOptions {
            size: Size::new(800.0, 600.0),
            scroll: (640, 2000),
            second_scroll: (64, 0),
            in_first: (false, false),
            show_headings: true,
            outline_levels: (0, 0),
            heading_height: 20,
        };
        let with = |in_first| ViewLayout::new(sheet.clone(), ViewOptions { in_first, ..options }, (0, 0), (Some(220), Some(351)));
        let view = with((false, false));
        assert_eq!(view.panes().count(), 4);
        // The same cells can be seen in two parts: they are looked for in the one that is used.
        assert_eq!(view.hit(Point::new(40.0, 25.0)), Hit::Cell { cell: CellRef::new(0, 1), is_inside: true });
        assert_eq!(view.hit(Point::new(360.0, 25.0)), Hit::Cell { cell: CellRef::new(0, 10), is_inside: true });
        assert_eq!(view.hit(Point::new(360.0, 225.0)), Hit::Cell { cell: CellRef::new(100, 10), is_inside: true });
        let first = RangeRef::cell(CellRef::new(0, 1));
        assert_eq!(with((true, true)).place(first).top_left(), Point::new(31.0, 20.0));
        assert_eq!(view.place(first).top_left(), Point::new(351.0 - 9.0 * 64.0, 220.0 - 2000.0));
        assert_eq!(view.pane_at(Point::new(40.0, 300.0)), (true, false));
        assert_eq!(view.split_line_at(Point::new(349.0, 300.0)), (true, false));
        // Each part scrolls as little as it has to.
        assert_eq!(with((true, true)).scroll_to(first), (64, 0));
        assert_eq!(view.scroll_to(first), (64, 0));
        assert_eq!(with((true, true)).scroll_to(RangeRef::cell(CellRef::new(10, 1))), (64, 20));
        // A line beyond the window splits nothing.
        let view = ViewLayout::new(sheet.clone(), options, (0, 0), (Some(20), Some(900)));
        assert_eq!(view.panes().count(), 1);
    }

    #[test]
    fn mirrored_sheets_begin_at_the_right() {
        let view = view(true, (0, 0), (0, 0));
        assert_eq!(view.place(RangeRef::cell(CellRef::new(0, 0))), Rect::new(800.0 - 31.0 - 64.0, 20.0, 64.0, 20.0));
        assert_eq!(view.hit(Point::new(799.0 - 32.0, 21.0)), Hit::Cell { cell: CellRef::new(0, 0), is_inside: true });
        assert_eq!(view.hit(Point::new(795.0, 30.0)), Hit::RowHeading(0));
    }
}
