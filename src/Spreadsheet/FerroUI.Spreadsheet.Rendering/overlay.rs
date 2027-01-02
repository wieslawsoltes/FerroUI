//! What moves over the cells: the selection, and the frames of ranges that are copied, filled or
//! meant by a formula.

use crate::cache::{Cache, Line};
use crate::canvas::Canvas;
use crate::view::ViewLayout;
use ferroui_geometry::{Point, Rect};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::style::BorderStyle;

/// The frame of a range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub range: RangeRef,
    /// `0xAARRGGBB`.
    pub color: u32,
    pub fill: Option<u32>,
    /// In device-independent pixels.
    pub thickness: f64,
    /// The dashes of a frame that moves, and where they begin: a copied range counts this up.
    pub dashes: Option<u32>,
    /// Squares in the corners: the frame can be pulled.
    pub has_handles: bool,
}

/// Everything that lies over the cells.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub selection: Vec<RangeRef>,
    /// The cell that is typed into; the selection leaves it free.
    pub active: Option<CellRef>,
    /// The square to fill cells from.
    pub has_fill_handle: bool,
    pub frames: Vec<Frame>,
}

/// The side of the square at the corner of the selection, in device-independent pixels.
pub const FILL_HANDLE: f64 = 6.0;

/// The place of the square that fills cells, where it is in the window.
pub fn fill_handle(view: &ViewLayout, range: RangeRef) -> Option<Rect> {
    let [_, _, right, bottom] = view.sheet.pixels(range);
    let place = |bands: &[crate::view::Band], position: i64| {
        bands.iter().find(|band| (band.origin + 1..=band.origin + band.length).contains(&position)).map(|band| band.place(position))
    };
    let (x, y) = (place(&view.columns, right)?, place(&view.rows, bottom)?);
    let side = (FILL_HANDLE * view.sheet.scale.density).round() as i64;
    Some(view.to_view([x - side * 2 / 3, y - side * 2 / 3, x - side * 2 / 3 + side, y - side * 2 / 3 + side]))
}

impl Overlay {
    /// Draws the part of a pane. The origin of the canvas is the corner of the window.
    pub(crate) fn draw(&self, cache: &Cache, view: &ViewLayout, column: usize, row: usize, active: RangeRef, canvas: &mut dyn Canvas) {
        let (colors, density) = (*cache.colors(), view.sheet.scale.density);
        let line = (density.round() as i64).max(1);
        let is_alone = self.selection.len() == 1;
        for range in &self.selection {
            let pixels = view.sheet.pixels(*range);
            let [left, top, right, bottom] = pixels;
            let inner = [left, top, right - line, bottom - line];
            let Some(area) = view.piece(column, row, inner) else { continue };
            let free = self.active.filter(|cell| range.contains(*cell)).map(|_| view.sheet.pixels(active));
            let brush = cache.brush(colors.selection);
            match free {
                // Around the active cell: above, at both sides, and below.
                Some([from, over, to, under]) => {
                    let (to, under) = (to - line, under - line);
                    let parts = [
                        [inner[0], inner[1], inner[2], over],
                        [inner[0], over, from, under],
                        [to, over, inner[2], under],
                        [inner[0], under, inner[2], inner[3]],
                    ];
                    if range.is_single_cell() || *range == active {
                        continue;
                    }
                    for part in parts {
                        if let Some(part) = view.piece(column, row, part) {
                            canvas.fill(&brush, view.to_view(part));
                        }
                    }
                }
                None => canvas.fill(&brush, view.to_view(area)),
            }
        }
        for range in &self.selection {
            let thickness = if is_alone { 2.0 } else { 1.0 };
            let frame = Frame { range: *range, color: colors.accent, fill: None, thickness, dashes: None, has_handles: false };
            self.draw_frame(cache, view, column, row, &frame, canvas);
        }
        if self.active.is_some() && !is_alone {
            let frame = Frame { range: active, color: colors.accent, fill: None, thickness: 1.0, dashes: None, has_handles: false };
            self.draw_frame(cache, view, column, row, &frame, canvas);
        }
        for frame in &self.frames {
            self.draw_frame(cache, view, column, row, frame, canvas);
        }
        if self.has_fill_handle && is_alone {
            if let Some(handle) = fill_handle(view, self.selection[0]) {
                canvas.fill(&cache.brush(colors.paper), handle.inflate(view.unit() * line as f64));
                canvas.fill(&cache.brush(colors.accent), handle);
            }
        }
    }

    fn draw_frame(&self, cache: &Cache, view: &ViewLayout, column: usize, row: usize, frame: &Frame, canvas: &mut dyn Canvas) {
        let density = view.sheet.scale.density;
        let (line, thick) = ((density.round() as i64).max(1), ((frame.thickness * density).round() as i64).max(1));
        let [left, top, right, bottom] = view.sheet.pixels(frame.range);
        if left >= right || top >= bottom {
            return;
        }
        // The frame lies over the grid lines around the range: half of it is outside.
        let outside = (thick + 1) / 2;
        let (from, to) = (left - line + line.min(outside) - outside, right - line + outside);
        let (over, under) = (top - line + line.min(outside) - outside, bottom - line + outside);
        if let Some(color) = frame.fill {
            if let Some(area) = view.piece(column, row, [left, top, right - line, bottom - line]) {
                canvas.fill(&cache.brush(color), view.to_view(area));
            }
        }
        // A frame at the edge of a pane is seen although it lies just outside.
        let (across, down) = (view.columns[column], view.rows[row]);
        let (a, b) = (across.visible(), down.visible());
        let margin = thick + line;
        let clip_x = |x: i64| x.clamp(a.start - margin, a.end + margin);
        let clip_y = |y: i64| y.clamp(b.start - margin, b.end + margin);
        let sees_x = |x: i64| x >= a.start - margin && x < a.end + margin;
        let sees_y = |y: i64| y >= b.start - margin && y < b.end + margin;
        let rect = |left: i64, top: i64, right: i64, bottom: i64| {
            view.to_view([across.place(clip_x(left)), down.place(clip_y(top)), across.place(clip_x(right)), down.place(clip_y(bottom))])
        };
        let mut side = |is_vertical: bool, area: Rect, start: i64| {
            if area.width <= 0.0 || area.height <= 0.0 {
                return;
            }
            let Some(phase) = frame.dashes else {
                canvas.fill(&cache.brush(frame.color), area);
                return;
            };
            let dash = (4.0 * density).round() as i32;
            let (period, phase) = (i64::from(2 * dash), i64::from(phase) * line);
            let pen = Line { style: BorderStyle::Dashed, color: frame.color };
            let pen = cache.pen(pen, thick as i32, &[dash, dash], (start - phase).rem_euclid(period) as i32, view.unit());
            canvas.fill(&cache.brush(cache.colors().paper), area);
            let (from, to) = if is_vertical {
                let x = area.x + area.width / 2.0;
                (Point::new(x, area.y), Point::new(x, area.bottom()))
            } else {
                let y = area.y + area.height / 2.0;
                (Point::new(area.x, y), Point::new(area.right(), y))
            };
            canvas.line(&pen, from, to);
        };
        for (x, flip) in [(from, 1), (to - thick, -1)] {
            if sees_x(x) {
                side(true, rect(x, over, x + thick, under), flip * clip_y(over));
            }
        }
        for (y, flip) in [(over, -1), (under - thick, 1)] {
            if sees_y(y) {
                side(false, rect(from, y, to, y + thick), flip * clip_x(from));
            }
        }
        if frame.has_handles {
            let half = (3.0 * density).round() as i64;
            for (x, y) in [(from, over), (to, over), (from, under), (to, under)] {
                if sees_x(x) && sees_y(y) {
                    canvas.fill(&cache.brush(frame.color), rect(x - half, y - half, x + half, y + half));
                }
            }
        }
    }
}
