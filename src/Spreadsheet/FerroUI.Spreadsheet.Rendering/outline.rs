//! The brackets of groups of rows and columns beside the headings, with their buttons.

use crate::cache::Cache;
use crate::canvas::Canvas;
use crate::text::Glyphs;
use crate::view::{Hit, ViewLayout, OUTLINE_STEP};
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_spreadsheet_core::edit::Group;
use ferroui_spreadsheet_core::worksheet::Worksheet;
use ferroui_spreadsheet_core::StyleId;

/// The side of a button in device-independent pixels.
const BUTTON: f64 = 12.0;

impl ViewLayout {
    /// The group of rows, or of columns, whose button or bracket is at a point of the window. The
    /// flag says whether it is one of rows.
    pub fn group_at(&self, sheet: &Worksheet, point: Point) -> Option<(bool, Group)> {
        let (is_rows, level, index) = match self.hit(point) {
            Hit::RowOutline(level, row) => (true, level, row),
            Hit::ColumnOutline(level, column) => (false, level, column),
            _ => return None,
        };
        let (axis, is_after) = if is_rows { (&sheet.rows, sheet.summary_below) } else { (&sheet.columns, sheet.summary_right) };
        let mut groups = axis.groups(index.saturating_sub(1), index + 1, is_after).into_iter().filter(|group| u32::from(group.level) == level + 1);
        groups.find(|group| group.summary == index || (!group.is_collapsed && (group.first..=group.last).contains(&index))).map(|group| (is_rows, group))
    }
}

/// Draws everything in the room for the brackets.
pub(crate) fn draw(cache: &Cache, view: &ViewLayout, sheet: &Worksheet, canvas: &mut dyn Canvas) {
    let colors = *cache.colors();
    let (width, height) = view.outline;
    let line = (view.sheet.scale.density.round() as i64).max(1);
    let back = cache.brush(colors.heading);
    if width > 0 {
        canvas.fill(&back, view.to_view([0, height, width, view.size.1]));
    }
    if height > 0 {
        canvas.fill(&back, view.to_view([0, 0, view.size.0, height]));
    }
    for (is_rows, breadth) in [(true, width), (false, height)].into_iter().filter(|(_, breadth)| *breadth > 0) {
        // The line between the brackets and the headings.
        let edge = if is_rows { [breadth - line, height, breadth, view.size.1] } else { [width, breadth - line, view.size.0, breadth] };
        canvas.fill(&cache.brush(colors.heading_line), view.to_view(edge));
        draw_levels(cache, view, is_rows, canvas);
        let bands = if is_rows { &view.rows } else { &view.columns };
        for band in bands {
            let area = if is_rows { [0, band.at, breadth, band.at + band.length] } else { [band.at, 0, band.at + band.length, breadth] };
            canvas.push_clip(view.to_view(area));
            draw_groups(cache, view, sheet, is_rows, band, canvas);
            canvas.pop();
        }
    }
}

/// A rectangle from places along and across the headings.
fn place(view: &ViewLayout, is_rows: bool, along: (i64, i64), across: (i64, i64)) -> Rect {
    view.to_view(if is_rows { [across.0, along.0, across.1, along.1] } else { [along.0, across.0, along.1, across.1] })
}

/// A square with a plus, a minus or a number in it.
fn draw_button(cache: &Cache, view: &ViewLayout, area: Rect, sign: Result<bool, u32>, canvas: &mut dyn Canvas) {
    let (colors, unit) = (*cache.colors(), view.unit());
    let line = (view.sheet.scale.density.round() * unit).max(unit);
    canvas.fill(&cache.brush(colors.button_line), area);
    canvas.fill(&cache.brush(colors.button), area.inflate(-line));
    let ink = cache.brush(colors.button_ink);
    let middle = |start: f64, length: f64| ((start + (length - line) / 2.0) / unit).round() * unit;
    let (x, y) = (middle(area.x, area.width), middle(area.y, area.height));
    match sign {
        Ok(is_plus) => {
            let margin = 3.0 * line;
            canvas.fill(&ink, Rect::new(area.x + margin, y, area.width - 2.0 * margin, line));
            if is_plus {
                canvas.fill(&ink, Rect::new(x, area.y + margin, line, area.height - 2.0 * margin));
            }
        }
        Err(level) => {
            // The number is as large at every zoom.
            let look = cache.look(StyleId::default());
            let text = level.to_string();
            let Some(width) = cache.plain_width(&look.font, &text) else { return };
            let height = f64::from(look.font.ascent + look.font.descent) * unit;
            let scale = (area.height - 1.0) / height.max(1.0);
            let mut glyphs = Glyphs::default();
            glyphs.add_plain(&look.font, colors.button_ink, &text, 0.0, f64::from(look.font.ascent) * unit);
            let left = area.x + (area.width - width * scale) / 2.0;
            canvas.push_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(left, area.y + 0.5));
            glyphs.draw(cache, canvas);
            canvas.pop();
        }
    }
}

/// The places across of a button in the column of a level, which counts from 0.
fn across(view: &ViewLayout, level: u32) -> (i64, i64) {
    let density = view.sheet.scale.density;
    let side = (BUTTON * density).round() as i64;
    let start = ((f64::from(level) * OUTLINE_STEP + 1.0) * density).round() as i64;
    (start, start + side)
}

/// The buttons that show all groups down to a level, beside the headings of the other direction.
fn draw_levels(cache: &Cache, view: &ViewLayout, is_rows: bool, canvas: &mut dyn Canvas) {
    let levels = if is_rows { view.options.outline_levels.0 } else { view.options.outline_levels.1 };
    let (start, end) = if is_rows { (view.outline.1, view.headings.1) } else { (view.outline.0, view.headings.0) };
    for level in 0..=levels {
        let (from, to) = across(view, level);
        let along = ((start + end - (to - from)) / 2).max(start);
        if end - start < to - from {
            return;
        }
        draw_button(cache, view, place(view, is_rows, (along, along + to - from), (from, to)), Err(level + 1), canvas);
    }
}

fn draw_groups(cache: &Cache, view: &ViewLayout, sheet: &Worksheet, is_rows: bool, band: &crate::view::Band, canvas: &mut dyn Canvas) {
    let (track, axis, is_after) = if is_rows {
        (&view.sheet.rows, &sheet.rows, sheet.summary_below)
    } else {
        (&view.sheet.columns, &sheet.columns, sheet.summary_right)
    };
    let seen = band.visible();
    let (first, last) = (track.at(seen.start), track.at((seen.end - 1).max(seen.start)));
    let ink = cache.brush(cache.colors().heading_ink);
    let line = (view.sheet.scale.density.round() as i64).max(1);
    // A group also reaches to its button, which can be seen where its rows are not.
    let groups = axis.groups(first.saturating_sub(1), last.saturating_add(1), is_after);
    for group in &groups {
        let (from, to) = across(view, u32::from(group.level) - 1);
        let middle = (from + to - line) / 2;
        let button = (to - from).min(i64::from(track.size(group.summary)));
        let center = band.place((track.start(group.summary) + track.end_of(group.summary)) / 2);
        let (start, end) = (band.place(track.start(group.first)), band.place(track.end_of(group.last)));
        if end > start {
            let along = if is_after { (start + 2 * line, center) } else { (center, end - 2 * line) };
            canvas.fill(&ink, place(view, is_rows, along, (middle, middle + line)));
            let tip = if is_after { (along.0, along.0 + line) } else { (along.1 - line, along.1) };
            canvas.fill(&ink, place(view, is_rows, tip, (middle, middle + 4 * line)));
        }
        if button > 4 * line {
            let along = (center - button / 2, center - button / 2 + button);
            let middle = (from + to - button) / 2;
            draw_button(cache, view, place(view, is_rows, along, (middle, middle + button)), Ok(group.is_collapsed || end == start), canvas);
        }
    }
    // A dot beside each row that is in a group, behind its innermost bracket.
    for index in first..=last {
        let level = u32::from(axis.get(index).outline_level);
        let is_button = groups.iter().any(|group| group.summary == index && u32::from(group.level) == level + 1);
        if level == 0 || is_button || track.size(index) < 3 * line as i32 {
            continue;
        }
        let (from, to) = across(view, level);
        let (middle, center) = ((from + to) / 2 - line, band.place((track.start(index) + track.end_of(index)) / 2) - line);
        canvas.fill(&ink, place(view, is_rows, (center, center + 2 * line), (middle, middle + 2 * line)));
    }
}
