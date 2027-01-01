//! The parts of a selected chart: a click selects one, and some can be moved.

use super::overlay::{circle, pen, polygon, HANDLE, OUTLINE, RADIUS};
use super::pointer::{far, Drag, Keys};
use super::WordCanvas;
use crate::charts::{can_move, change_chart, is_part_of};
use ferroui_base::media::DrawingContext;
use ferroui_base::{Point, Rect, Size};
use ferroui_openxml_charts::{Part, Region};
use ferroui_word_layout::ObjectPlace;
use ferroui_word_model::edit::Action;

/// The least width and height of a part.
const SMALLEST: f64 = 12.0;

/// A part of a chart that the user can move.
pub(super) struct ChartPlace {
    part: Part,
    /// In the chart.
    area: Rect,
    size: Size,
    object: ObjectPlace,
    can_resize: bool,
}

/// A part of a chart that is moved, as it was when the button went down.
pub(super) struct ChartDrag {
    place: ChartPlace,
    /// The sides that move: -1 for left or top, 1 for right or bottom. Without them all do.
    sides: Option<(i8, i8)>,
    start: Point,
    /// What is selected when the button goes up where it went down.
    then: Option<Part>,
    pub is_moving: bool,
}

impl ChartDrag {
    pub fn is_far(&self, at: Point) -> bool {
        far(self.start, at)
    }

    /// Where the part is after the pointer has moved. It stays in the chart.
    fn moved(&self, x: f64, y: f64) -> Rect {
        let (area, size) = (self.place.area, self.place.size);
        let Some(sides) = self.sides else {
            let inside = |at: f64, length: f64, all: f64| at.min(all - length).max(0.0);
            let left = inside(area.x + x, area.width, size.width);
            let top = inside(area.y + y, area.height, size.height);
            return Rect::new(left, top, area.width, area.height);
        };
        let edges = |start: f64, end: f64, by: f64, side: i8, all: f64| match side {
            -1 => ((start + by).clamp(0.0, (end - SMALLEST).max(0.0)), end),
            1 => (start, (end + by).clamp((start + SMALLEST).min(all), all)),
            _ => (start, end),
        };
        let (left, right) = edges(area.x, area.right(), x, sides.0, size.width);
        let (top, bottom) = edges(area.y, area.bottom(), y, sides.1, size.height);
        Rect::new(left, top, right - left, bottom - top)
    }
}

impl WordCanvas {
    /// A point of the control in the chart of an object.
    fn to_chart(&self, object: &ObjectPlace, at: Point) -> Option<Point> {
        let inverse = object.place.matrix.try_invert()?;
        let point = inverse.transform(self.to_page(object.page, at));
        let corner = object.place.rect.position();
        Some(Point::new(point.x - corner.x, point.y - corner.y))
    }

    /// A point of a chart in the control.
    pub(crate) fn from_chart(&self, object: &ObjectPlace, at: Point) -> Point {
        let corner = object.place.rect.position();
        let point = Point::new(at.x + corner.x, at.y + corner.y);
        self.to_canvas(object.page, object.place.matrix.transform(point))
    }

    /// The place of the selected part, when that can be moved.
    fn chart_place(&self) -> Option<ChartPlace> {
        let session = self.session()?;
        let (part, regions) = session.chart_regions()?;
        let (true, can_resize) = can_move(part) else {
            return None;
        };
        let chart = session.selected_chart()?;
        // The place of the plot area is the one between the axes.
        let area = match part {
            Part::PlotArea => chart.drawing.plot,
            _ => regions.first()?.bounds()?,
        };
        Some(ChartPlace {
            part,
            area,
            size: chart.drawing.size,
            object: self.selected_object()?,
            can_resize,
        })
    }

    /// The handles of the selected part of a chart.
    pub(super) fn chart_handles(&self) -> Vec<((i8, i8), Point)> {
        let Some(place) = self.chart_place().filter(|place| place.can_resize) else {
            return Vec::new();
        };
        let mut handles = Vec::with_capacity(8);
        let area = place.area;
        for y in -1..=1 {
            for x in -1..=1 {
                // In a low or narrow part, only the corners have room.
                let is_small =
                    |length: f64, side: i8| side == 0 && length * self.zoom.get() < 4.0 * RADIUS;
                if (x, y) == (0, 0) || is_small(area.width, x) || is_small(area.height, y) {
                    continue;
                }
                let at = Point::new(
                    area.x + area.width * f64::from(x + 1) / 2.0,
                    area.y + area.height * f64::from(y + 1) / 2.0,
                );
                handles.push(((x, y), self.from_chart(&place.object, at)));
            }
        }
        handles
    }

    pub(super) fn press_chart_handle(&self, sides: (i8, i8), at: Point) {
        self.start_chart(Some(sides), at, None);
    }

    fn start_chart(&self, sides: Option<(i8, i8)>, start: Point, then: Option<Part>) {
        let Some(place) = self.chart_place().filter(|_| !self.is_read_only()) else {
            return;
        };
        self.start_drag(Drag::Chart(Box::new(ChartDrag {
            place,
            sides,
            start,
            then,
            is_moving: false,
        })));
    }

    /// The part of the selected chart at a point.
    fn chart_hit(&self, object: &ObjectPlace, at: Point) -> Option<Part> {
        let session = self.session()?;
        if session.read(|editor| editor.selected_object())? != object.position {
            return None;
        }
        let chart = session.selected_chart()?;
        chart.drawing.hit(self.to_chart(object, at)?)
    }

    /// Selects the part of the selected chart at a point. `false` for the ground of the chart, by
    /// which all of it is moved, for another object, and when the click opens something.
    pub(super) fn press_chart(&self, object: &ObjectPlace, at: Point, clicks: i32) -> bool {
        let (Some(hit), Some(session)) = (self.chart_hit(object, at), self.session()) else {
            return false;
        };
        if hit == Part::ChartArea {
            session.select_chart_part(None);
            return false;
        }
        let part = session.chart_part_for_click(hit);
        if clicks == 2 {
            // The first click has selected it already, and a third one would go on to a point.
            if !session
                .chart_part()
                .is_some_and(|now| now == part || is_part_of(part, now))
            {
                session.select_chart_part(Some(part));
            }
            return false;
        }
        // The legend can be dragged by its entries, so a click on one selects it at its end.
        let is_entry =
            matches!(part, Part::LegendEntry(_)) && session.chart_part() == Some(Part::Legend);
        if !is_entry {
            session.select_chart_part(Some(part));
        }
        self.start_chart(None, at, is_entry.then_some(part));
        true
    }

    /// Whether a click selects a part of a chart there, which is not moved.
    pub(super) fn is_on_chart_part(&self, object: &ObjectPlace, at: Point) -> bool {
        let hit = self.chart_hit(object, at);
        hit.filter(|hit| *hit != Part::ChartArea)
            .is_some_and(|hit| {
                let now = self.session().and_then(|session| session.chart_part());
                !(can_move(hit).0 && now == Some(hit))
            })
    }

    pub(super) fn drag_chart(&self, drag: &ChartDrag, to: Point, keys: Keys) {
        let object = &drag.place.object;
        let points = (self.to_chart(object, drag.start), self.to_chart(object, to));
        let (Some(from), Some(to)) = points else {
            return;
        };
        let (mut x, mut y) = (to.x - from.x, to.y - from.y);
        if keys.shift && drag.sides.is_none() {
            // Along one axis only.
            match x.abs() > y.abs() {
                true => y = 0.0,
                false => x = 0.0,
            }
        }
        let (area, size) = (drag.moved(x, y), drag.place.size);
        let area = Rect::new(
            area.x / size.width,
            area.y / size.height,
            area.width / size.width,
            area.height / size.height,
        );
        self.edit(|editor| {
            editor.update_gesture(Action::Object, |editor| {
                let part = drag.place.part;
                change_chart(editor, |_, chart| chart.set_layout(part, Some(area)));
            })
        });
    }

    pub(super) fn release_chart(&self, drag: &ChartDrag) {
        if drag.is_moving {
            self.edit(|editor| editor.end_gesture());
        } else if let (Some(part), Some(session)) = (drag.then, self.session()) {
            session.select_chart_part(Some(part));
        }
    }

    /// Shows which part of a chart is selected.
    pub(super) fn draw_chart_part(&self, context: &mut DrawingContext, object: &ObjectPlace) {
        let regions = self.session().and_then(|session| session.chart_regions());
        let Some((part, regions)) = regions else {
            return;
        };
        let (_, has_handles) = can_move(part);
        let to_canvas = |point: Point| self.from_chart(object, point);
        let outline = pen(OUTLINE, 1.0);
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
                    let corners = [
                        area.top_left(),
                        area.top_right(),
                        area.bottom_right(),
                        area.bottom_left(),
                    ];
                    let corners = corners.map(to_canvas);
                    polygon(context, &outline, &corners, true);
                    if regions.len() <= 100 && !has_handles {
                        for corner in corners {
                            circle(context, HANDLE, OUTLINE, corner, 2.5);
                        }
                    }
                }
                Region::Polygon(points) => {
                    let points: Vec<Point> = points.iter().copied().map(to_canvas).collect();
                    polygon(context, &outline, &points, true);
                }
                Region::Line(points) => {
                    for point in points.iter().step_by(step).chain(points.last()) {
                        circle(context, HANDLE, OUTLINE, to_canvas(*point), 3.0);
                    }
                }
            }
        }
    }
}
