//! What lies over cells: the corners of comments and the buttons of filters.

use super::Tile;
use crate::canvas::Canvas;
use crate::layout::SheetLayout;
use crate::shapes::Outline;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::filter::AutoFilter;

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
    Some(ButtonState {
        is_filtered: own.is_some_and(|own| own.criteria.is_some()),
        order: key.map(|key| key.is_descending),
    })
}

/// The pixels of the button of a filter in the cell of a header: left, top, right and bottom.
pub fn filter_button(layout: &SheetLayout, cell: CellRef) -> [i64; 4] {
    let [left, top, right, bottom] = layout.pixels(RangeRef::cell(cell));
    let scale = layout.scale.pixels();
    let (side, line) = ((16.0 * scale).round() as i64, (layout.scale.density.round() as i64).max(1));
    let (right, bottom) = (right - line - (scale.round() as i64), bottom - line - (scale.round() as i64));
    [(right - side).max(left), (bottom - side).max(top), right, bottom]
}

impl Tile<'_> {
    pub(super) fn draw_marks(&self, canvas: &mut dyn Canvas) {
        if self.painter.options.buttons {
            self.draw_buttons(canvas);
        }
        if self.painter.options.comments {
            self.draw_comments(canvas);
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
                outline.polygon(&[(inner, area.y), (edge, area.y), (edge, area.bottom()), ((edge + inner) / 2.0, middle), (inner, middle)]);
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
        let cache = self.painter.cache;
        let colors = *cache.colors();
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
                let area = filter_button(self.painter.layout, CellRef::new(row, column));
                if area[0] >= area[2] || area[1] >= area[3] {
                    continue;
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
                    outline.polygon(&place(&[(-3.0, tip), (-5.5, neck), (-3.6, neck), (-3.6, -tip), (-2.4, -tip), (-2.4, neck), (-0.5, neck)]));
                }
                canvas.geometry(Some(&cache.brush(colors.button_ink)), None, &outline.finish());
            }
        }
    }
}
