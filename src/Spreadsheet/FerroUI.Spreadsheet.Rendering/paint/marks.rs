//! What lies over cells: the corners of comments and the buttons of filters.

use super::Tile;
use crate::canvas::Canvas;
use crate::layout::SheetLayout;
use crate::shapes::Outline;
use crate::text::Glyphs;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::filter::AutoFilter;
use ferroui_spreadsheet_core::pivot::{PivotButton, PivotTable};
use ferroui_spreadsheet_core::style::{Alignment, VerticalAlignment};
use ferroui_spreadsheet_core::StyleId;

/// What the button of a filter shows.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ButtonState {
    is_filtered: bool,
    /// Whether the column is sorted, and if so, whether from the highest value down.
    order: Option<bool>,
}

fn button_state(filter: &AutoFilter, column: u32) -> Option<ButtonState> {
    let at = column - filter.range.start.column;
    let own = filter.columns.iter().find(|known| known.column == at);
    if own.is_some_and(|own| !own.show_button) {
        return None;
    }
    let key = filter.sort.iter().flat_map(|sort| &sort.keys).find(|key| key.range.start.column == column);
    Some(ButtonState { is_filtered: own.is_some_and(|own| own.criteria.is_some()), order: key.map(|key| key.is_descending) })
}

/// The pixels of the button of a filter in the cell of a header: left, top, right and bottom.
pub fn filter_button(layout: &SheetLayout, cell: CellRef) -> [i64; 4] {
    let [left, top, right, bottom] = layout.pixels(RangeRef::cell(cell));
    let scale = layout.scale.pixels();
    let (side, line) = ((16.0 * scale).round() as i64, (layout.scale.density.round() as i64).max(1));
    let (right, bottom) = (right - line - (scale.round() as i64), bottom - line - (scale.round() as i64));
    [(right - side).max(left), (bottom - side).max(top), right, bottom]
}

/// The side of a button that shows or hides what is inside of an item, and the room it takes, in
/// device-independent pixels.
const EXPAND_SIDE: f64 = 9.0;
pub(super) const EXPAND_ROOM: f64 = 13.0;

/// The pixels of the button in a label of a pivot table: left, top, right and bottom.
pub fn expand_button(layout: &SheetLayout, cell: CellRef, alignment: &Alignment) -> [i64; 4] {
    let [left, top, _, bottom] = layout.pixels(RangeRef::cell(cell));
    let scale = layout.scale.pixels();
    let pixels = |size: f64| (size * scale).round() as i64;
    let side = (pixels(EXPAND_SIDE) - 1) | 1;
    let line = pixels(20.0).min(bottom - top);
    let middle = match alignment.vertical {
        VerticalAlignment::Top => top + line / 2,
        VerticalAlignment::Center => (top + bottom) / 2,
        _ => bottom - line / 2,
    };
    let left = left + pixels(3.0) + (f64::from(alignment.indent) * (layout.scale.digit_width + 2.0) * scale).round() as i64;
    [left, middle - side / 2 - 1, left + side, middle - side / 2 - 1 + side]
}

impl Tile<'_> {
    pub(super) fn draw_marks(&self, canvas: &mut dyn Canvas) {
        if self.painter.options.buttons {
            self.draw_buttons(canvas);
        }
        if self.painter.options.comments {
            self.draw_comments(canvas);
        }
        self.draw_problems(canvas);
    }

    /// The corners where a line of text begins.
    fn draw_problems(&self, canvas: &mut dyn Canvas) {
        let size = (5.0 * self.painter.layout.scale.pixels()).round() as i64;
        let mut outline: Option<Outline> = None;
        for cell in self.painter.problems {
            let range = self.painter.sheet.merge_at(*cell).unwrap_or(RangeRef::cell(*cell));
            let [left, top, right, bottom] = self.painter.layout.pixels(range);
            let size = size.min(right - left).min(bottom - top);
            let corner = [left, top, left + size, top + size];
            if size <= 0 || self.space.cut(corner) != Some(corner) {
                continue;
            }
            let area = self.space.rect(corner);
            let (edge, inner) = if self.space.is_mirrored { (area.right(), area.x) } else { (area.x, area.right()) };
            let outline = outline.get_or_insert_with(|| Outline::new(&*self.painter.cache.render));
            outline.polygon(&[(edge, area.y), (inner, area.y), (edge, area.bottom())]);
        }
        if let Some(mut outline) = outline {
            let color = self.painter.cache.colors().warning;
            canvas.geometry(Some(&self.painter.cache.brush(color)), None, &outline.finish());
        }
    }

    fn draw_comments(&self, canvas: &mut dyn Canvas) {
        let colors = *self.painter.cache.colors();
        let (first, last) = (self.range.start.row, self.range.end.row);
        let comments = self.painter.sheet.comments.range(CellRef::new(first, 0)..=CellRef::new(last, u32::MAX));
        let size = (5.0 * self.painter.layout.scale.pixels()).round() as i64;
        // The triangles of a color are one outline.
        let mut outlines: [Option<Outline>; 2] = [None, None];
        for (cell, comment) in comments {
            let range = self.painter.sheet.merge_at(*cell).unwrap_or(RangeRef::cell(*cell));
            let [left, top, right, bottom] = self.painter.layout.pixels(range);
            let right = right - self.grid;
            let size = size.min(right - left).min(bottom - top);
            let corner = [right - size, top, right, top + size];
            if size <= 0 || self.space.cut(corner) != Some(corner) {
                continue;
            }
            let area = self.space.rect(corner);
            // The corner is the one where a line of text ends.
            let (edge, inner) = if self.space.is_mirrored { (area.x, area.right()) } else { (area.right(), area.x) };
            let is_thread = !comment.thread.is_empty();
            let outline = outlines[usize::from(is_thread)].get_or_insert_with(|| Outline::new(&*self.painter.cache.render));
            if is_thread {
                let middle = area.y + area.height * 0.55;
                outline.polygon(&[
                    (inner, area.y),
                    (edge, area.y),
                    (edge, area.bottom()),
                    ((edge + inner) / 2.0, middle),
                    (inner, middle),
                ]);
            } else {
                outline.polygon(&[(inner, area.y), (edge, area.y), (edge, area.bottom())]);
            }
        }
        for (outline, color) in outlines.into_iter().zip([colors.note, colors.thread]) {
            if let Some(mut outline) = outline {
                canvas.geometry(Some(&self.painter.cache.brush(color)), None, &outline.finish());
            }
        }
    }

    fn draw_buttons(&self, canvas: &mut dyn Canvas) {
        for filter in self.painter.sheet.filters() {
            let row = filter.range.start.row;
            if !self.own_rows().any(|at| self.rows[at] == row) {
                continue;
            }
            for at in self.own_columns() {
                let column = self.columns[at];
                if !(filter.range.start.column..=filter.range.end.column).contains(&column) {
                    continue;
                }
                let Some(state) = button_state(filter, column) else { continue };
                self.draw_button(filter_button(self.painter.layout, CellRef::new(row, column)), state, canvas);
            }
        }
        for table in self.painter.sheet.pivots.iter().filter(|table| table.whole_range().intersects(&self.range)) {
            if table.is_empty() {
                self.draw_empty_pivot(table, canvas);
                continue;
            }
            // Only the rows above the first value and the columns of labels have buttons.
            let body = CellRef::new(table.range.start.row + table.header_rows, table.range.start.column + table.label_columns);
            for row in self
                .own_rows()
                .map(|at| self.rows[at])
                .filter(|row| table.whole_range().start.row <= *row && *row <= table.range.end.row)
            {
                for column in self.own_columns().map(|at| self.columns[at]) {
                    if row >= body.row && column >= body.column {
                        break;
                    }
                    let cell = CellRef::new(row, column);
                    match table.button_at(cell) {
                        Some(PivotButton::Expand { is_collapsed, .. }) => self.draw_expand_button(cell, is_collapsed, canvas),
                        Some(button) => {
                            let (is_filtered, order) = table.button_state(button);
                            self.draw_button(
                                filter_button(self.painter.layout, cell),
                                ButtonState { is_filtered, order },
                                canvas,
                            );
                        }
                        None => {}
                    }
                }
            }
        }
    }

    fn draw_button(&self, area: [i64; 4], state: ButtonState, canvas: &mut dyn Canvas) {
        let cache = self.painter.cache;
        let colors = *cache.colors();
        if area[0] >= area[2] || area[1] >= area[3] {
            return;
        }
        let line = self.grid;
        let inner = [area[0] + line, area[1] + line, area[2] - line, area[3] - line];
        canvas.fill(&cache.brush(colors.button_line), self.space.rect(area));
        canvas.fill(&cache.brush(colors.button), self.space.rect(inner));
        let area = self.space.rect(area);
        let (x, y, size) = (area.x + area.width / 2.0, area.y + area.height / 2.0, area.width.min(area.height) / 16.0);
        let place = |points: &[(f64, f64)]| points.iter().map(|(px, py)| (x + px * size, y + py * size)).collect::<Vec<_>>();
        let mut outline = Outline::new(&*cache.render);
        if state.is_filtered {
            outline.polygon(&place(&[(-5.0, -4.5), (3.0, -4.5), (0.0, -1.0), (0.0, 4.5), (-2.0, 3.0), (-2.0, -1.0)]));
        }
        let (left, width) = if state.is_filtered || state.order.is_some() { (1.5, 4.0) } else { (-3.5, 7.0) };
        outline.polygon(&place(&[(left, 0.0), (left + width, 0.0), (left + width / 2.0, width / 2.0)]));
        if let Some(is_descending) = state.order.filter(|_| !state.is_filtered) {
            let tip = if is_descending { 4.5 } else { -4.5 };
            let neck = if is_descending { 1.0 } else { -1.0 };
            outline.polygon(&place(&[
                (-3.0, tip),
                (-5.5, neck),
                (-3.6, neck),
                (-3.6, -tip),
                (-2.4, -tip),
                (-2.4, neck),
                (-0.5, neck),
            ]));
        }
        canvas.geometry(Some(&cache.brush(colors.button_ink)), None, &outline.finish());
    }

    fn draw_expand_button(&self, cell: CellRef, is_collapsed: bool, canvas: &mut dyn Canvas) {
        let cache = self.painter.cache;
        let colors = *cache.colors();
        let [left, top, right, bottom] = expand_button(self.painter.layout, cell, &self.painter.slot_alone(cell).look.alignment);
        let end = self.painter.layout.pixels(RangeRef::cell(cell))[2] - self.grid;
        if right > end || bottom - top < 5 * self.grid {
            return;
        }
        let line = self.grid;
        let rect = |area: [i64; 4]| self.space.rect(area);
        canvas.fill(&cache.brush(colors.button_line), rect([left, top, right, bottom]));
        canvas.fill(&cache.brush(colors.button), rect([left + line, top + line, right - line, bottom - line]));
        let ink = cache.brush(colors.button_ink);
        let (x, y) = ((left + right - line) / 2, (top + bottom - line) / 2);
        canvas.fill(&ink, rect([left + 2 * line, y, right - 2 * line, y + line]));
        if is_collapsed {
            canvas.fill(&ink, rect([x, top + 2 * line, x + line, bottom - 2 * line]));
        }
    }

    /// A pivot table without fields says what to do with it.
    fn draw_empty_pivot(&self, table: &PivotTable, canvas: &mut dyn Canvas) {
        const HINT: &str = "To build a report, choose fields from the PivotTable Fields list";
        let cache = self.painter.cache;
        let colors = *cache.colors();
        let [left, top, right, bottom] = self.painter.layout.pixels(table.whole_range());
        let Some(visible) = self.space.cut([left, top, right, bottom]) else { return };
        canvas.push_clip(self.space.rect(visible));
        let line = self.grid;
        let (outer, inner) = ([left, top, right, bottom], [left + line, top + line, right - 2 * line, bottom - 2 * line]);
        if inner[0] < inner[2] && inner[1] < inner[3] {
            canvas.fill(&cache.brush(colors.button_line), self.space.rect(outer));
            canvas.fill(&cache.brush(colors.paper), self.space.rect(inner));
        }
        let area = self.space.rect(inner);
        let (look, unit) = (cache.look(StyleId::default()), self.space.unit);
        let (room, height) = (area.width - 16.0 * unit, f64::from(look.font.line) * unit);
        let mut glyphs = Glyphs::default();
        let mut write = |text: &str, line: f64| {
            let width = cache.plain_width(&look.font, text).unwrap_or(0.0);
            let baseline = area.y + line * height + f64::from(look.font.ascent) * unit;
            glyphs.add_plain(&look.font, colors.button_ink, text, area.x + (area.width - width) / 2.0, baseline);
        };
        write(&table.name, 2.0);
        let (mut text, mut at) = (String::new(), 5.0);
        for word in HINT.split(' ') {
            let longer = if text.is_empty() { word.to_owned() } else { format!("{text} {word}") };
            if !text.is_empty() && cache.plain_width(&look.font, &longer).is_some_and(|width| width > room) {
                write(&text, at);
                at += 1.0;
                text = word.to_owned();
            } else {
                text = longer;
            }
        }
        write(&text, at);
        glyphs.draw(cache, canvas);
        canvas.pop();
    }
}
