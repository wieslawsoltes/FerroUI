//! Comments on paper: beside their cells as on the screen, or listed on pages at the end.

use crate::cache::Cache;
use crate::canvas::Canvas;
use crate::layout::{SheetLayout, PIXELS_PER_POINT};
use crate::shapes::Outline;
use crate::text::{CellText, Glyphs, Side, TextOptions};
use ferroui_geometry::{Point, Rect};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::style::{BorderStyle, Font};
use ferroui_spreadsheet_core::worksheet::{Comment, TextRun};
use ferroui_spreadsheet_core::{StyleId, Worksheet};
use std::ops::Range;
use std::sync::Arc;

/// The place for the words before the texts of a list, and the space between two comments.
const LABEL: f64 = 84.0;
const GAP: f64 = 10.0;

/// The text of a note, or what everybody said in a conversation.
fn text_of(comment: &Comment) -> String {
    if comment.thread.is_empty() {
        return comment.text.text.to_string();
    }
    comment.thread.iter().map(|entry| format!("{}: {}", entry.author, entry.text)).collect::<Vec<_>>().join("\n")
}

fn text(cache: &Cache, text: &str, width: f64, is_bold: bool) -> CellText {
    let look = cache.look(StyleId::default());
    let font = is_bold.then(|| {
        let known = cache.normal_font();
        Arc::new(Font { bold: true, ..known })
    });
    let runs = [TextRun { length: text.len() as u32, font }];
    let options = TextOptions { runs: Some(&runs), width: Some(width.max(1.0)), ..TextOptions::default() };
    cache.text(text, &look, cache.colors().ink, options)
}

/// The cell and its comment as they are in the list, with the height in the units of the canvas.
fn entry(cache: &Cache, cell: CellRef, comment: &Comment, width: f64) -> (CellText, CellText, f64) {
    let words = text(cache, "Cell:\nComment:", LABEL, true);
    let said = text(cache, &format!("{cell}\n{}", text_of(comment)), width - LABEL, false);
    let height = f64::from(words.height().max(said.height())) * cache.unit();
    (words, said, height)
}

/// The comments on each page of a list: places in `comments`.
pub(super) fn split(cache: &Cache, comments: &[(CellRef, Comment)], (width, height): (f64, f64)) -> Vec<Range<usize>> {
    let (mut pages, mut first, mut used) = (Vec::new(), 0, 0.0);
    for (index, (cell, comment)) in comments.iter().enumerate() {
        let own = entry(cache, *cell, comment, width).2;
        if index > first && used + own > height {
            pages.push(first..index);
            (first, used) = (index, 0.0);
        }
        used += own + GAP;
    }
    if first < comments.len() {
        pages.push(first..comments.len());
    }
    pages
}

/// Draws a part of the list with its corner at 0, 0.
pub(super) fn draw_list(cache: &Cache, comments: &[(CellRef, Comment)], width: f64, canvas: &mut dyn Canvas) {
    let (mut glyphs, unit, mut y) = (Glyphs::default(), cache.unit(), 0.0_f64);
    for (cell, comment) in comments {
        let (words, said, height) = entry(cache, *cell, comment, width);
        let top = (y / unit).round();
        words.place(&mut glyphs, Side::Left, (0.0, LABEL), top, 0.0, unit);
        said.place(&mut glyphs, Side::Left, (LABEL, width - LABEL), top, 0.0, unit);
        y += height + GAP;
    }
    glyphs.draw(cache, canvas);
}

/// The size of a note that was not moved, in points.
const NOTE: (f64, f64) = (108.0, 59.25);

/// Draws the notes that stay on the worksheet. The corner of `range` is the origin of the canvas.
pub(crate) fn draw_notes(cache: &Cache, sheet: &Worksheet, layout: &SheetLayout, range: RangeRef, canvas: &mut dyn Canvas) {
    let unit = layout.scale.unit();
    let [left, top, right, bottom] = layout.pixels(range);
    let seen = Rect::new(0.0, 0.0, (right - left) as f64 * unit, (bottom - top) as f64 * unit);
    let zoom = layout.scale.zoom;
    for (cell, comment) in sheet.comments.iter().filter(|(_, comment)| comment.is_visible && comment.thread.is_empty()) {
        let [cell_left, cell_top, cell_right, _] = layout.pixels(sheet.merge_at(*cell).unwrap_or(RangeRef::cell(*cell)));
        let across = |x: i64| (if layout.is_mirrored { right - x } else { x - left }) as f64 * unit;
        let (start, end, y) = (across(cell_left), across(cell_right), (cell_top - top) as f64 * unit);
        let points = PIXELS_PER_POINT * zoom;
        let area = match comment.bounds {
            Some([x, above, width, height]) => {
                Rect::new(start.min(end) + x * points, y + above * points, width * points, height * points)
            }
            None => {
                let (width, height) = (NOTE.0 * points, NOTE.1 * points);
                let x = if layout.is_mirrored { end - 12.0 * zoom - width } else { end + 12.0 * zoom };
                Rect::new(x, (y - 8.0 * zoom).max(0.0), width, height)
            }
        };
        let edge = if area.x > end { area.x } else { area.right() };
        if !seen.intersects(area.inflate(2.0)) {
            continue;
        }
        let ink = crate::cache::Line { style: BorderStyle::Thin, color: cache.colors().ink };
        let thickness = (layout.scale.density * 0.75).round().max(1.0) as i32;
        let pen = cache.pen(ink, thickness, &[], 0, unit);
        canvas.line(&pen, Point::new(end, y), Point::new(edge, area.y.max(y) + 4.0 * zoom));
        let mut shape = Outline::new(&*cache.render);
        shape.polygon(&[(area.x, area.y), (area.right(), area.y), (area.right(), area.bottom()), (area.x, area.bottom())]);
        canvas.geometry(Some(&cache.brush(0xFFFF_FFE1)), Some(&pen), &shape.finish());
        let pad = 3.0 * zoom;
        let look = cache.look(StyleId::default());
        let options = TextOptions {
            runs: comment.text.runs.as_deref(),
            width: Some((area.width - 2.0 * pad).max(1.0)),
            ..TextOptions::default()
        };
        let text = cache.text(&comment.text.text, &look, cache.colors().ink, options);
        let mut glyphs = Glyphs::default();
        text.place(&mut glyphs, Side::Left, (area.x + pad, area.width - 2.0 * pad), ((area.y + pad) / unit).round(), 0.0, unit);
        canvas.push_clip(area);
        glyphs.draw(cache, canvas);
        canvas.pop();
    }
}
