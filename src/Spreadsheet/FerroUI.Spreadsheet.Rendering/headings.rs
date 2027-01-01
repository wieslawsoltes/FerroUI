//! The letters above the columns and the numbers beside the rows.

use crate::cache::{Appearance, Cache};
use crate::canvas::Canvas;
use crate::layout::{SheetLayout, Track};
use crate::text::Glyphs;
use ferroui_geometry::Rect;
use ferroui_spreadsheet_core::address::{column_name, RangeRef};
use ferroui_spreadsheet_core::StyleId;
use std::ops::Range;
use std::rc::Rc;

/// What a heading shows of the selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum HeadingState {
    #[default]
    Plain,
    /// Cells of it are selected.
    Active,
    /// All of it is.
    Selected,
}

/// The states of a block of headings.
pub(crate) fn states(block: Range<u32>, is_rows: bool, selection: &[RangeRef]) -> Vec<HeadingState> {
    let mut states = vec![HeadingState::Plain; block.len()];
    for range in selection {
        let (first, last, is_whole) = if is_rows {
            (range.start.row, range.end.row, range.is_whole_rows())
        } else {
            (range.start.column, range.end.column, range.is_whole_columns())
        };
        for index in first.max(block.start)..(last + 1).min(block.end) {
            let state = &mut states[(index - block.start) as usize];
            if is_whole {
                *state = HeadingState::Selected;
            } else if *state == HeadingState::Plain {
                *state = HeadingState::Active;
            }
        }
    }
    states
}

/// Draws the headings of a block. The left and top edge of the first one is the origin of the
/// canvas; `breadth` is the height of column headings and the width of row headings.
pub(crate) fn draw_headings(
    cache: &Cache,
    layout: &SheetLayout,
    block: Range<u32>,
    is_rows: bool,
    breadth: i64,
    states: &[HeadingState],
    canvas: &mut dyn Canvas,
) {
    let track: &Track = if is_rows { &layout.rows } else { &layout.columns };
    let (colors, unit) = (*cache.colors(), layout.scale.unit());
    let line = (layout.scale.density.round() as i64).max(1);
    let pixels = track.span(block.clone());
    let is_mirrored = layout.is_mirrored;
    // A rectangle from the places along and across the headings.
    let rect = |from: i64, to: i64, over: i64, under: i64| {
        let (from, to) = (from - pixels.start, to - pixels.start);
        let length = pixels.end - pixels.start;
        let (x, y) = match (is_rows, is_mirrored) {
            (true, false) => ((over, under), (from, to)),
            (true, true) => ((breadth - under, breadth - over), (from, to)),
            (false, false) => ((from, to), (over, under)),
            (false, true) => ((length - to, length - from), (over, under)),
        };
        Rect::new(x.0 as f64 * unit, y.0 as f64 * unit, (x.1 - x.0) as f64 * unit, (y.1 - y.0) as f64 * unit)
    };
    canvas.fill(&cache.brush(colors.heading), rect(pixels.start, pixels.end, 0, breadth));
    canvas.fill(&cache.brush(colors.heading_line), rect(pixels.start, pixels.end, breadth - line, breadth));
    let look: Rc<Appearance> = cache.look(StyleId::default());
    let font = &look.font;
    let mut glyphs = Glyphs::default();
    let mut next = if track.size(block.start) > 0 { Some(block.start) } else { track.next_visible(block.start) };
    while let Some(index) = next.filter(|index| *index < block.end) {
        next = track.next_visible(index);
        let (start, end) = (track.start(index), track.end_of(index));
        let (fill, ink) = match states[(index - block.start) as usize] {
            HeadingState::Plain => (None, colors.heading_ink),
            HeadingState::Active => (Some(colors.heading_active), colors.heading_active_ink),
            HeadingState::Selected => (Some(colors.heading_selected), colors.heading_selected_ink),
        };
        if let Some(fill) = fill {
            canvas.fill(&cache.brush(fill), rect(start, end, 0, breadth - line));
            canvas.fill(&cache.brush(colors.accent), rect(start, end, breadth - line, breadth));
        }
        canvas.fill(&cache.brush(colors.heading_line), rect(end - line, end, 0, breadth - line));
        // Two lines stand for hidden rows and columns.
        if next.is_some_and(|next| next != index + 1) && end - start > 4 * line {
            canvas.fill(&cache.brush(colors.heading_line), rect(end - 3 * line, end - 2 * line, 0, breadth - line));
        }
        let text = if is_rows { (index + 1).to_string() } else { column_name(index) };
        let Some(width) = cache.plain_width(font, &text) else { continue };
        let area = rect(start, end - line, 0, breadth - line);
        if width > area.width + unit || f64::from(font.ascent) * unit > area.height + 2.0 * unit {
            continue;
        }
        let whole = |length: f64| (length / unit).round() * unit;
        let height = f64::from(font.ascent + font.descent) * unit;
        let baseline = whole(area.y + (area.height - height) / 2.0 + f64::from(font.ascent) * unit);
        glyphs.add_plain(font, ink, &text, area.x + (area.width - width) / 2.0, baseline);
    }
    glyphs.draw(cache, canvas);
}
