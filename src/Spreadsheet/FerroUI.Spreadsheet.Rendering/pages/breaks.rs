//! Page Break Preview: the lines between pages over the cells.

use super::plan::{PageArea, PageBand, PageBreaks, PageEdge};
use crate::cache::{Cache, Line};
use crate::canvas::Canvas;
use crate::layout::Track;
use crate::text::{Glyphs, Side, TextOptions};
use crate::view::ViewLayout;
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_spreadsheet_core::address::RangeRef;
use ferroui_spreadsheet_core::style::BorderStyle;
use ferroui_spreadsheet_core::StyleId;
use std::ops::Range;

/// How near to a line the pointer has to be to move it, in device-independent pixels.
const NEAR: f64 = 4.0;
/// The thickness of the lines, and the length of the dashes of those that Excel found itself.
const THICKNESS: f64 = 2.0;
const DASH: f64 = 7.0;

impl PageArea {
    /// The pages that are seen between two positions, as places in `bands`.
    fn seen(bands: &[PageBand], track: &Track, pixels: &Range<i64>) -> Range<usize> {
        let first = bands.partition_point(|band| track.start(band.lines.end) <= pixels.start);
        let end = bands.partition_point(|band| track.start(band.lines.start) < pixels.end);
        first..end.max(first)
    }
}

/// A part of a pane for lines: clips them, and turns positions of the worksheet into places.
struct Lines<'a> {
    cache: &'a Cache,
    view: &'a ViewLayout,
    pane: (usize, usize),
    thickness: i64,
    color: u32,
}

impl Lines<'_> {
    /// Draws a line along a side of a row or column, from one position to another.
    fn draw(&self, is_row: bool, at: i64, along: &Range<i64>, is_dashed: bool, canvas: &mut dyn Canvas) {
        let (first, last) = (at - self.thickness / 2 - 1, at - self.thickness / 2 - 1 + self.thickness);
        let area = if is_row { [along.start, first, along.end, last] } else { [first, along.start, last, along.end] };
        let Some(piece) = self.view.piece(self.pane.0, self.pane.1, area) else { return };
        let place = self.view.to_view(piece);
        if !is_dashed {
            canvas.fill(&self.cache.brush(self.color), place);
            return;
        }
        // The dashes stay where they are when the worksheet scrolls.
        let dash = (DASH * self.view.sheet.scale.density).round() as i32;
        let (band, start) =
            if is_row { (self.view.columns[self.pane.0], piece[0]) } else { (self.view.rows[self.pane.1], piece[1]) };
        let phase = (start - band.at + band.origin).rem_euclid(i64::from(dash + dash / 2)) as i32;
        let pen = Line { style: BorderStyle::Dashed, color: self.color };
        let pen = self.cache.pen(pen, self.thickness as i32, &[dash, dash / 2], phase, self.view.unit());
        let (from, to) = if is_row {
            let y = place.y + place.height / 2.0;
            let (from, to) = (Point::new(place.x, y), Point::new(place.right(), y));
            if self.view.sheet.is_mirrored {
                (to, from)
            } else {
                (from, to)
            }
        } else {
            let x = place.x + place.width / 2.0;
            (Point::new(x, place.y), Point::new(x, place.bottom()))
        };
        canvas.line(&pen, from, to);
    }
}

/// What is left of some rectangles without another one.
fn without(areas: Vec<[i64; 4]>, [left, top, right, bottom]: [i64; 4]) -> Vec<[i64; 4]> {
    let mut rest = Vec::new();
    for [a, b, c, d] in areas {
        let (from, to, over, under) = (left.clamp(a, c), right.clamp(a, c), top.clamp(b, d), bottom.clamp(b, d));
        let parts = [[a, b, c, over], [a, over, from, under], [to, over, c, under], [a, under, c, d]];
        rest.extend(parts.into_iter().filter(|[a, b, c, d]| a < c && b < d));
    }
    rest
}

impl PageBreaks {
    /// Draws the part of a pane. The origin of the canvas is the corner of the window.
    pub(crate) fn draw(&self, cache: &Cache, view: &ViewLayout, column: usize, row: usize, canvas: &mut dyn Canvas) {
        let (colors, density) = (*cache.colors(), view.sheet.scale.density);
        let (across, down) = (view.columns[column].visible(), view.rows[row].visible());
        let end = (view.sheet.columns.end(), view.sheet.rows.end());
        let mut outside = vec![[across.start, down.start, across.end.min(end.0), down.end.min(end.1)]];
        for area in &self.areas {
            outside = without(outside, view.sheet.pixels(area.range));
        }
        for part in outside {
            if let Some(part) = view.piece(column, row, part) {
                canvas.fill(&cache.brush(colors.page_outside), view.to_view(part));
            }
        }
        let lines =
            Lines { cache, view, pane: (column, row), thickness: (THICKNESS * density).round() as i64, color: colors.page_line };
        let (rows, columns) = (&view.sheet.rows, &view.sheet.columns);
        for area in &self.areas {
            let [left, top, right, bottom] = view.sheet.pixels(area.range);
            let seen_rows = PageArea::seen(&area.rows, rows, &down);
            let seen_columns = PageArea::seen(&area.columns, columns, &across);
            if left >= across.end || right < across.start || top >= down.end || bottom < down.start {
                continue;
            }
            for page_row in seen_rows.clone() {
                for page_column in seen_columns.clone() {
                    let number = if self.over_then_down {
                        page_row * area.columns.len() + page_column
                    } else {
                        page_column * area.rows.len() + page_row
                    };
                    let (x, y) =
                        (columns.span(area.columns[page_column].lines.clone()), rows.span(area.rows[page_row].lines.clone()));
                    let page = [x.start, y.start, x.end, y.end];
                    draw_number(cache, view, (column, row), page, area.pages_before + number + 1, canvas);
                }
            }
            for (is_row, bands, seen, track, along) in
                [(true, &area.rows, seen_rows, rows, left..right), (false, &area.columns, seen_columns, columns, top..bottom)]
            {
                for band in &bands[seen.start.max(1).min(seen.end)..seen.end] {
                    lines.draw(is_row, track.start(band.lines.start), &along, !band.is_manual, canvas);
                }
            }
            for (is_row, at, along) in
                [(true, top, left..right), (true, bottom, left..right), (false, left, top..bottom), (false, right, top..bottom)]
            {
                lines.draw(is_row, at.max(lines.thickness / 2 + 1), &along, false, canvas);
            }
        }
    }

    /// The line at a point of the window.
    pub(crate) fn edge_at(&self, view: &ViewLayout, point: Point) -> Option<PageEdge> {
        let position = view.cells_at(point)?;
        let near = (NEAR * view.sheet.scale.density).round() as i64;
        for (index, area) in self.areas.iter().enumerate() {
            let [left, top, right, bottom] = view.sheet.pixels(area.range);
            for (is_rows, at, start, end, along, track, bands) in [
                (false, position.0, left, right, (position.1, top, bottom), &view.sheet.columns, &area.columns),
                (true, position.1, top, bottom, (position.0, left, right), &view.sheet.rows, &area.rows),
            ] {
                if along.0 < along.1 - near || along.0 > along.2 + near || at < start - near || at > end + near {
                    continue;
                }
                let is_near = |line: i64| (line - at).abs() <= near;
                let next = bands.partition_point(|band| track.start(band.lines.start) < at);
                // The break is found where a page is so small that both are near.
                for band in bands[next.saturating_sub(1).max(1).min(bands.len())..].iter().take(2) {
                    if is_near(track.start(band.lines.start)) {
                        return Some(PageEdge::Break { is_rows, line: band.lines.start });
                    }
                }
                if is_near(start) || is_near(end) {
                    return Some(PageEdge::Side { is_rows, is_end: !is_near(start), area: index });
                }
            }
        }
        None
    }

    /// The cells that are printed.
    pub fn ranges(&self) -> impl Iterator<Item = RangeRef> + '_ {
        self.areas.iter().map(|area| area.range)
    }
}

/// Writes the number of a page over its middle.
fn draw_number(cache: &Cache, view: &ViewLayout, pane: (usize, usize), page: [i64; 4], number: usize, canvas: &mut dyn Canvas) {
    let Some(piece) = view.piece(pane.0, pane.1, page) else { return };
    let (across, down) = (view.columns[pane.0], view.rows[pane.1]);
    let area = view.to_view([across.place(page[0]), down.place(page[1]), across.place(page[2]), down.place(page[3])]);
    draw_words(cache, &format!("Page {number}"), area, view.to_view(piece), (0.5, 0.25), cache.colors().page_ink, canvas);
}

/// Writes some words as large as a part of the width or of the height of an area, in its middle.
pub(super) fn draw_words(
    cache: &Cache,
    words: &str,
    area: Rect,
    clip: Rect,
    (width, height): (f64, f64),
    color: u32,
    canvas: &mut dyn Canvas,
) {
    let text = cache.text(words, &cache.look(StyleId::default()), color, TextOptions::default());
    let own = (text.width().max(1.0), f64::from(text.height().max(1)) * cache.unit());
    let scale = (area.width * width / own.0).min(area.height * height / own.1);
    if scale * own.1 < 3.0 {
        return;
    }
    let mut glyphs = Glyphs::default();
    text.place(&mut glyphs, Side::Left, (0.0, own.0), 0.0, 0.0, cache.unit());
    let corner = (area.x + (area.width - own.0 * scale) / 2.0, area.y + (area.height - own.1 * scale) / 2.0);
    canvas.push_clip(clip);
    canvas.push_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(corner.0, corner.1));
    glyphs.draw(cache, canvas);
    canvas.pop();
    canvas.pop();
}
