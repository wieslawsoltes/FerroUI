//! The parts of a selected chart: a click selects one, and some can be moved.

use super::overlay::{pen, ACCENT, OUTLINE};
use super::pointer::{Drag, Keys, DRAG_DISTANCE};
use super::SlideCanvas;
use ferroui_base::media::DrawingContext;
use ferroui_base::{Matrix, Point, Rect, Size};
use ferroui_openxml_charts::{Part, Region};
use ferroui_presentation::edit::{Editor, ResizeHandle};
use std::cell::Cell;

/// A part that the user can move, in the coordinates of its chart.
pub(super) struct ChartPlace {
    pub area: Rect,
    /// From the chart to the sheet.
    to_sheet: Matrix,
    size: Size,
    can_resize: bool,
}

pub(super) struct ChartDrag {
    side: Option<ResizeHandle>,
    start: Point,
    place: ChartPlace,
    /// What is selected when the pointer is released where it was pressed.
    then: Option<Part>,
    has_moved: Cell<bool>,
}

/// The least width and height of a part.
const SMALLEST: f64 = 12.0;

impl ChartDrag {
    /// Where the part is when the pointer is at a point of the sheet. It stays in the chart.
    fn moved(&self, to: Point) -> Option<Rect> {
        let back = self.place.to_sheet.try_invert()?;
        let (from, to) = (self.start * back, to * back);
        let (x, y) = (to.x - from.x, to.y - from.y);
        let (area, size) = (self.place.area, self.place.size);
        let Some(side) = self.side else {
            let inside = |at: f64, length: f64, all: f64| at.min(all - length).max(0.0);
            let (left, top) =
                (inside(area.x + x, area.width, size.width), inside(area.y + y, area.height, size.height));
            return Some(Rect::new(left, top, area.width, area.height));
        };
        let edges = |start: f64, end: f64, by: f64, side: i8, all: f64| match side {
            -1 => ((start + by).clamp(0.0, (end - SMALLEST).max(0.0)), end),
            1 => (start, (end + by).clamp((start + SMALLEST).min(all), all)),
            _ => (start, end),
        };
        let (left, right) = edges(area.x, area.right(), x, side.x, size.width);
        let (top, bottom) = edges(area.y, area.bottom(), y, side.y, size.height);
        Some(Rect::new(left, top, right - left, bottom - top))
    }
}

/// The place of the selected part, when that can be moved.
fn place_of(editor: &Editor) -> Option<ChartPlace> {
    let part = editor.chart_part()?;
    let (can_move, can_resize) = Editor::can_move_chart_part(part);
    let (regions, to_sheet) = editor.chart_regions().filter(|_| can_move)?;
    let chart = editor.laid_chart()?;
    // The place of the plot area is the one between the axes.
    let area = match part {
        Part::PlotArea => chart.drawing.plot,
        _ => regions.first()?.bounds()?,
    };
    Some(ChartPlace { area, to_sheet, size: chart.drawing.size, can_resize })
}

impl SlideCanvas {
    /// The handles of the selected part of a chart, in the control.
    pub(super) fn chart_handles(&self) -> Vec<(ResizeHandle, Point)> {
        let Some(place) = self.read(place_of).flatten().filter(|place| place.can_resize) else { return Vec::new() };
        let at = |side: ResizeHandle| {
            let (x, y) = (f64::from(side.x + 1) / 2.0, f64::from(side.y + 1) / 2.0);
            let point = Point::new(place.area.x + place.area.width * x, place.area.y + place.area.height * y);
            (side, self.to_canvas(point * place.to_sheet))
        };
        // In a low or narrow part, only the corners have room.
        let is_small = |length: f64, side: i8| side == 0 && length * self.zoom() < 4.0 * super::overlay::RADIUS;
        let fits = |side: &ResizeHandle| !is_small(place.area.width, side.x) && !is_small(place.area.height, side.y);
        ResizeHandle::ALL.into_iter().filter(fits).map(at).collect()
    }

    pub(super) fn press_chart_handle(&self, side: ResizeHandle, start: Point) {
        self.start_chart_drag(Some(side), start, None);
    }

    fn start_chart_drag(&self, side: Option<ResizeHandle>, start: Point, then: Option<Part>) {
        if let Some(place) = self.read(place_of).flatten() {
            self.start_drag(Drag::Chart(ChartDrag { side, start, place, then, has_moved: Cell::new(false) }));
        }
    }

    pub(super) fn release_chart(&self, drag: &ChartDrag) {
        if drag.has_moved.get() {
            self.end_gesture("Move Chart Element");
        } else if let Some(part) = drag.then {
            self.edit(|editor| editor.select_chart_part(Some(part)));
        }
    }

    /// Selects the part of the selected chart at a point. `false` for the ground of the chart, by
    /// which all of it is moved.
    pub(super) fn press_chart(&self, point: Point, clicks: i32) -> bool {
        let Some(hit) = self.read(|editor| editor.chart_hit(point)).flatten() else { return false };
        if hit == Part::ChartArea {
            self.edit(|editor| editor.select_chart_part(None));
            return false;
        }
        // The legend can be dragged by its entries, so a click on one selects it at its end.
        let then = self.edit(|editor| {
            let part = if clicks > 1 { editor.chart_part() } else { None };
            let part = part.unwrap_or_else(|| editor.chart_part_for_click(hit));
            let is_entry = matches!(part, Part::LegendEntry(_)) && editor.chart_part() == Some(Part::Legend);
            if !is_entry {
                editor.select_chart_part(Some(part));
            }
            is_entry.then_some(part)
        });
        if clicks == 2 {
            let handler = self.open_handler.borrow().clone();
            let chart = self.read(|editor| editor.selected_chart()).flatten();
            if let (Some(handler), Some(chart)) = (handler, chart) {
                handler(chart);
            }
        } else {
            self.start_chart_drag(None, point, then.flatten());
        }
        self.overlay.invalidate_visual();
        true
    }

    /// Whether a click selects a part of a chart there, which is not moved.
    pub(super) fn is_on_chart_part(&self, point: Point) -> bool {
        self.read(|editor| {
            let hit = editor.chart_hit(point).filter(|hit| *hit != Part::ChartArea)?;
            let can_move = Editor::can_move_chart_part(hit).0 && editor.chart_part() == Some(hit);
            Some(!can_move)
        })
        .flatten()
        .unwrap_or(false)
    }

    pub(super) fn drag_chart(&self, drag: &ChartDrag, to: Point, keys: Keys) {
        if !drag.has_moved.get() {
            let distance = (to.x - drag.start.x).hypot(to.y - drag.start.y) * self.zoom();
            if distance < DRAG_DISTANCE {
                return;
            }
            drag.has_moved.set(true);
            self.edit(|editor| editor.begin_gesture());
        }
        let Some(mut area) = drag.moved(to) else { return };
        if keys.shift && drag.side.is_none() {
            let from = drag.place.area;
            match (area.x - from.x).abs() > (area.y - from.y).abs() {
                true => area.y = from.y,
                false => area.x = from.x,
            }
        }
        self.edit(|editor| {
            editor.update_gesture(|editor| {
                editor.place_chart_part(area);
            })
        });
    }

    /// Shows which part of a chart is selected.
    pub(super) fn draw_chart_part(&self, context: &mut DrawingContext) {
        let Some((regions, to_sheet)) = self.read(|editor| editor.chart_regions()).flatten() else { return };
        let to_canvas = |point: Point| self.to_canvas(point * to_sheet);
        let outline = pen(ACCENT, 1.0);
        // The points of a long series are not all marked.
        let count: usize = regions
            .iter()
            .map(|region| match region {
                Region::Line(points) | Region::Polygon(points) => points.len(),
                _ => 1,
            })
            .sum();
        let step = count.div_ceil(200).max(1);
        for region in &regions {
            match region {
                Region::None => {}
                Region::Rectangle(area) => {
                    let corners = [area.top_left(), area.top_right(), area.bottom_right(), area.bottom_left()];
                    super::overlay::polygon(context, &outline, &corners.map(to_canvas), true);
                }
                Region::Polygon(points) => {
                    let points: Vec<Point> = points.iter().copied().map(to_canvas).collect();
                    super::overlay::polygon(context, &outline, &points, true);
                }
                Region::Line(points) => {
                    for point in points.iter().step_by(step).chain(points.last()) {
                        super::overlay::circle(context, super::overlay::HANDLE, OUTLINE, to_canvas(*point), 3.0);
                    }
                }
            }
        }
    }
}
