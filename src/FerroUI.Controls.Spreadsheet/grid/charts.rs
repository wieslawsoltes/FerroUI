//! Selecting and moving the parts of a chart: a click on the selected chart selects one of them.

use super::drawings::DrawingFrame;
use super::overlay::{HANDLE, OUTLINE};
use super::pointer::{Drag, DRAG_DISTANCE};
use super::{GridRequest, SpreadsheetGrid};
use crate::charts::{object_of, with_chart_changed};
use crate::util::dashed_pen;
use ferroui_base::input::StandardCursorType;
use ferroui_base::media::DrawingContext;
use ferroui_base::{Point, Rect, Size};
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::model::GroupKind;
use ferroui_openxml_charts::{Part, Region};
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_core::Workbook;
use ferroui_spreadsheet_rendering::PaintedChart;
use std::rc::Rc;
use std::sync::Arc;

/// The least width and height of a part, in the coordinates of its chart.
const SMALLEST: f64 = 12.0;
/// The radius of the handles of a part.
const RADIUS: f64 = 3.5;
/// How many points of a long series are marked.
const MOST_MARKS: usize = 200;

/// -1, 0 or 1 across and down: a side or a corner of a part.
type Side = (i8, i8);

/// The frame of a chart or a diagram on the screen, which is always upright, and its size at 100 %.
pub(crate) struct ShownFrame {
    pub(super) frame: DrawingFrame,
    pub(super) size: Size,
}

impl ShownFrame {
    fn scale(&self) -> (f64, f64) {
        (self.frame.width / self.size.width.max(1e-6), self.frame.height / self.size.height.max(1e-6))
    }

    /// From the coordinates of the drawing to those of the grid.
    pub fn to_grid(&self, point: Point) -> Point {
        let (start, scale) = (self.frame.at(-1.0, -1.0), self.scale());
        Point::new(start.x + point.x * scale.0, start.y + point.y * scale.1)
    }

    pub fn to_drawing(&self, point: Point) -> Point {
        let (start, scale) = (self.frame.at(-1.0, -1.0), self.scale());
        Point::new((point.x - start.x) / scale.0.max(1e-6), (point.y - start.y) / scale.1.max(1e-6))
    }
}

/// The selected chart as it is on the screen.
pub(crate) struct ShownChart {
    pub id: u32,
    pub painted: Rc<PaintedChart>,
    pub frame: ShownFrame,
}

impl ShownChart {
    /// The rectangle of a part that the user can move, in the coordinates of the chart. The one of
    /// the plot area is between the axes.
    fn place_of(&self, part: Part) -> Option<Rect> {
        let drawing = &self.painted.drawing;
        match part {
            Part::PlotArea => Some(drawing.plot),
            part => drawing.places(part).first()?.bounds(),
        }
    }
}

/// A part of a chart that is moved, or sized at one of its sides.
#[derive(Clone, Debug)]
pub(super) struct ChartDrag {
    part: Part,
    /// The side that is moved; `None` for the whole part.
    side: Option<Side>,
    start: Point,
    now: Point,
    is_moved: bool,
    /// What is selected when nothing was moved.
    then: Option<Part>,
}

impl ChartDrag {
    pub fn follow(&mut self, at: Point, is_straight: bool) {
        self.is_moved |= Point::distance(at, self.start) >= DRAG_DISTANCE;
        let moved = at - self.start;
        self.now = match is_straight && self.side.is_none() {
            true if moved.x.abs() > moved.y.abs() => Point::new(at.x, self.start.y),
            true => Point::new(self.start.x, at.y),
            false => at,
        };
    }

    /// Where the part is now, in the coordinates of the chart, in which it stays.
    fn area(&self, chart: &ShownChart) -> Option<Rect> {
        let (area, size) = (chart.place_of(self.part)?, chart.frame.size);
        let (from, to) = (chart.frame.to_drawing(self.start), chart.frame.to_drawing(self.now));
        let (x, y) = (to.x - from.x, to.y - from.y);
        let Some((across, down)) = self.side else {
            let inside = |at: f64, length: f64, all: f64| at.min(all - length).max(0.0);
            let (left, top) = (inside(area.x + x, area.width, size.width), inside(area.y + y, area.height, size.height));
            return Some(Rect::new(left, top, area.width, area.height));
        };
        let edges = |start: f64, end: f64, by: f64, side: i8, all: f64| match side {
            -1 => ((start + by).clamp(0.0, (end - SMALLEST).max(0.0)), end),
            1 => (start, (end + by).clamp((start + SMALLEST).min(all), all.max(start + SMALLEST))),
            _ => (start, end),
        };
        let (left, right) = edges(area.x, area.right(), x, across, size.width);
        let (top, bottom) = edges(area.y, area.bottom(), y, down, size.height);
        Some(Rect::new(left, top, right - left, bottom - top))
    }
}

impl SpreadsheetGrid {
    /// A chart of the worksheet as it is drawn.
    pub(crate) fn painted_chart(&self, id: u32) -> Option<Rc<PaintedChart>> {
        self.scene.borrow_mut().as_mut()?.painted(id)?.chart.clone()
    }

    /// The selected drawing, when it is one chart.
    pub(crate) fn shown_chart(&self) -> Option<ShownChart> {
        let [id] = self.selected_drawings()[..] else { return None };
        let (painted, frame) = (self.painted_chart(id)?, self.frame_of(id)?);
        let frame = ShownFrame { frame, size: painted.drawing.size };
        Some(ShownChart { id, painted, frame })
    }

    /// The selected part of the selected chart; `None` while the chart is selected as a whole.
    pub fn chart_part(&self) -> Option<Part> {
        let part = self.chart_part.get()?;
        let [id] = self.selected_drawings()[..] else { return None };
        self.painted_chart(id)?.drawing.has_part(part).then_some(part)
    }

    /// The selected point of a waterfall chart: the number of its series, its own, and whether it is a
    /// sum that begins at zero.
    pub(crate) fn chart_total(&self) -> Option<(usize, u32, bool)> {
        let Part::Point { group: 0, series, point } = self.chart_part()? else { return None };
        let chart = self.painted_chart(self.selected_drawings().first().copied()?)?;
        let group = chart.space.chart.plot.groups.first().filter(|group| group.kind == GroupKind::Waterfall)?;
        let point = u32::try_from(point).ok()?;
        Some((series, point, group.series.get(series)?.layout().totals.contains(&point)))
    }

    /// Selects a part of the selected chart, or the chart as a whole.
    pub fn select_chart_part(&self, part: Option<Part>) {
        let part = part.filter(|part| *part != Part::ChartArea);
        if self.chart_part.replace(part) != part {
            self.update_overlay();
            self.raise_state();
        }
    }

    /// The parts of the selected chart from the back to the front, each once. The points of a series,
    /// its labels and the entries of the legend are in theirs.
    pub fn chart_parts(&self) -> Vec<Part> {
        self.shown_chart().map_or_else(Vec::new, |chart| chart.painted.drawing.whole_parts())
    }

    /// The handle of the selected part at a point.
    fn part_handle_at(&self, chart: &ShownChart, at: Point) -> Option<Side> {
        self.part_handles(chart)?.into_iter().find(|(_, place)| Point::distance(*place, at) <= RADIUS + 2.0).map(|(side, _)| side)
    }

    /// The handles of the selected part, when it can be given a size.
    fn part_handles(&self, chart: &ShownChart) -> Option<Vec<(Side, Point)>> {
        let part = self.chart_part().filter(|part| part.can_move().1 && !self.is_read_only.get())?;
        let area = chart.place_of(part)?;
        let scale = chart.frame.scale();
        // In a low or narrow part, only the corners have room.
        let has_room = |(across, down): Side| {
            (across != 0 || area.width * scale.0 > 6.0 * RADIUS) && (down != 0 || area.height * scale.1 > 6.0 * RADIUS)
        };
        let at = |(across, down): Side| {
            let (x, y) = (f64::from(across + 1) / 2.0, f64::from(down + 1) / 2.0);
            let place = Point::new(area.x + area.width * x, area.y + area.height * y);
            ((across, down), chart.frame.to_grid(place))
        };
        Some(super::drawings::HANDLES.into_iter().filter(|side| has_room(*side)).map(at).collect())
    }

    /// What a press on the selected chart does to its parts. `false` for the ground of the chart, by
    /// which all of it is moved.
    pub(super) fn press_chart(&self, at: Point, clicks: i32) -> bool {
        let Some(chart) = self.shown_chart() else { return false };
        let drag = |part, side, then| Drag::Chart(ChartDrag { part, side, start: at, now: at, is_moved: false, then });
        if let (Some(part), Some(side)) = (self.chart_part(), self.part_handle_at(&chart, at)) {
            self.start_drag(drag(part, Some(side), None));
            return true;
        }
        if self.press_field_button(at) {
            return true;
        }
        let Some(hit) = chart.painted.drawing.hit(chart.frame.to_drawing(at)).filter(|hit| *hit != Part::ChartArea) else {
            self.select_chart_part(None);
            return false;
        };
        let now = self.chart_part();
        if let Some(now) = now.filter(|_| clicks > 1) {
            if clicks == 2 && now.whole() == hit.whole() {
                self.request(&GridRequest::OpenDrawing(chart.id));
            }
            return true;
        }
        let part = hit.for_click(now);
        // The legend can be dragged by its entries, so a click on one selects it at its end.
        let is_entry = matches!(part, Part::LegendEntry(_)) && now == Some(Part::Legend);
        if !is_entry {
            self.select_chart_part(Some(part));
        }
        let moved = part.whole();
        if moved.can_move().0 && !self.is_read_only.get() {
            self.start_drag(drag(moved, None, is_entry.then_some(part)));
        } else if is_entry {
            self.select_chart_part(Some(part));
        }
        true
    }

    /// Opens the menu of a field whose button on the selected chart is pressed.
    pub(super) fn press_field_button(&self, at: Point) -> bool {
        let Some(chart) = self.shown_chart() else { return false };
        let Some((button, area)) = chart.painted.drawing.button_at(chart.frame.to_drawing(at)) else { return false };
        let field = chart.painted.space.field_buttons.get(button).and_then(|button| button.field);
        if let Some(field) = field.filter(|_| !self.is_read_only.get()) {
            let (start, end) = (chart.frame.to_grid(area.top_left()), chart.frame.to_grid(area.bottom_right()));
            self.request(&GridRequest::ChartField(field, Rect::from_points(start, end)));
        }
        true
    }

    /// What a press of the other button selects in the selected chart.
    pub(super) fn press_chart_right(&self, at: Point) {
        let Some(chart) = self.shown_chart() else { return };
        let hit = chart.painted.drawing.hit(chart.frame.to_drawing(at)).filter(|hit| *hit != Part::ChartArea);
        let now = self.chart_part();
        if now.is_none() || now.map(Part::whole) != hit.map(Part::whole) {
            self.select_chart_part(hit.map(Part::whole));
        }
    }

    pub(super) fn chart_cursor(&self, at: Point) -> Option<StandardCursorType> {
        let chart = self.shown_chart()?;
        if let Some(side) = self.part_handle_at(&chart, at) {
            return Some(match side {
                (0, _) => StandardCursorType::SizeNorthSouth,
                (_, 0) => StandardCursorType::SizeWestEast,
                (across, down) if across == down => StandardCursorType::BottomRightCorner,
                _ => StandardCursorType::BottomLeftCorner,
            });
        }
        let hit = chart.painted.drawing.hit(chart.frame.to_drawing(at)).filter(|hit| *hit != Part::ChartArea)?;
        let can_move = hit.whole().can_move().0 && self.chart_part() == Some(hit.whole());
        Some(if can_move { StandardCursorType::SizeAll } else { StandardCursorType::Arrow })
    }

    pub(super) fn release_chart(&self, drag: &ChartDrag) {
        if !drag.is_moved {
            if drag.then.is_some() {
                self.select_chart_part(drag.then);
            }
            return;
        }
        let Some(chart) = self.shown_chart() else { return };
        let Some(area) = drag.area(&chart).map(|area| chart.painted.drawing.fractions(area)) else { return };
        self.change_shown_chart("Move Chart Element", |editor| {
            editor.set_layout(drag.part, Some(area));
        });
    }

    /// Changes the selected chart as one step.
    pub(crate) fn change_shown_chart(&self, name: &'static str, change: impl FnOnce(&mut ChartEditor<'_>)) -> bool {
        let (Some(session), &[id]) = (self.session(), &self.selected_drawings()[..]) else { return false };
        if self.is_read_only.get() {
            return false;
        }
        let object = self.read(|_, sheet| sheet.drawings.iter().find(|drawing| drawing.id == id).and_then(object_of).cloned());
        let Some(object) = object.flatten().and_then(|object| with_chart_changed(&object, change)) else { return false };
        let (sheet, content) = (session.active_sheet(), DrawingContent::Other(Arc::new(object)));
        let change =
            |workbook: &mut Workbook| workbook.change_drawings(sheet, &[id], |drawing| drawing.content = content.clone());
        session.edit(name, None, change).is_some()
    }

    /// Deletes the selected part of the chart. Says whether one was selected.
    pub(super) fn delete_chart_part(&self) -> bool {
        let Some(part) = self.chart_part() else { return false };
        if self.change_shown_chart("Delete", |editor| {
            editor.delete(part);
        }) {
            self.select_chart_part(None);
        }
        true
    }

    /// Selects the next part of the chart or the one before it; with `in_series`, the next point of
    /// the series that is selected.
    pub(super) fn step_chart_part(&self, is_back: bool, in_series: bool) -> bool {
        let Some(chart) = self.shown_chart() else { return false };
        let now = self.chart_part().unwrap_or(Part::ChartArea);
        let next = chart.painted.drawing.next_part(now, is_back, in_series);
        self.select_chart_part(next);
        true
    }

    /// Shows which part of the chart is selected, and where it is dragged to.
    pub(super) fn draw_chart_part(&self, context: &mut DrawingContext, accent: u32) {
        let (Some(part), Some(chart)) = (self.chart_part(), self.shown_chart()) else { return };
        let (pen, edge) = (dashed_pen(accent, 1.0, &[]), dashed_pen(OUTLINE, 1.0, &[]));
        let handle = crate::util::brush(HANDLE);
        let regions = chart.painted.drawing.places(part);
        let count: usize = regions
            .iter()
            .map(|region| match region {
                Region::Line(points) | Region::Polygon(points) => points.len(),
                _ => 1,
            })
            .sum();
        let step = count.div_ceil(MOST_MARKS).max(1);
        let polygon = |context: &mut DrawingContext, points: &[Point]| {
            for (at, point) in points.iter().enumerate() {
                context.draw_line(&pen, chart.frame.to_grid(*point), chart.frame.to_grid(points[(at + 1) % points.len()]));
            }
        };
        for region in &regions {
            match region {
                Region::None => {}
                Region::Rectangle(area) => {
                    polygon(context, &[area.top_left(), area.top_right(), area.bottom_right(), area.bottom_left()]);
                }
                Region::Polygon(points) => polygon(context, points),
                Region::Line(points) => {
                    for point in points.iter().step_by(step).chain(points.last()) {
                        context.draw_ellipse_at(Some(&handle), Some(&edge), chart.frame.to_grid(*point), 3.0, 3.0);
                    }
                }
            }
        }
        for (_, place) in self.part_handles(&chart).unwrap_or_default() {
            context.draw_ellipse_at(Some(&handle), Some(&edge), place, RADIUS, RADIUS);
        }
        let dragged = match &*self.drag.borrow() {
            Drag::Chart(drag) if drag.is_moved => drag.area(&chart),
            _ => None,
        };
        if let Some(area) = dragged {
            let area = Rect::from_points(chart.frame.to_grid(area.top_left()), chart.frame.to_grid(area.bottom_right()));
            context.draw_rectangle(None, Some(&dashed_pen(accent, 1.5, &[3.0, 2.0])), area, 0.0, 0.0, &Default::default());
        }
    }
}
