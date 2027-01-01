//! Small outlines that are drawn many times: icons, arrows and corners.

use ferroui_geometry::{Point, Size};
use ferroui_rendering_contracts::media::SweepDirection;
use ferroui_rendering_contracts::platform::{IGeometryImpl, IPlatformRenderInterface};
use std::sync::Arc;

/// Collects figures for one geometry.
pub(crate) struct Outline {
    builder: Box<dyn ferroui_rendering_contracts::platform::IStreamGeometryBuilder>,
}

impl Outline {
    pub fn new(render: &dyn IPlatformRenderInterface) -> Self {
        Self { builder: render.create_stream_geometry_builder(None) }
    }

    pub fn polygon(&mut self, points: &[(f64, f64)]) -> &mut Self {
        self.figure(points, true)
    }

    /// A line through points, to be stroked.
    pub fn line(&mut self, points: &[(f64, f64)]) -> &mut Self {
        self.figure(points, false)
    }

    fn figure(&mut self, points: &[(f64, f64)], is_closed: bool) -> &mut Self {
        if let Some(((x, y), others)) = points.split_first() {
            self.builder.begin_figure(Point::new(*x, *y), is_closed);
            for (x, y) in others {
                self.builder.line_to(Point::new(*x, *y), true);
            }
            self.builder.end_figure(is_closed);
        }
        self
    }

    pub fn circle(&mut self, x: f64, y: f64, radius: f64) -> &mut Self {
        let size = Size::new(radius, radius);
        self.builder.begin_figure(Point::new(x - radius, y), true);
        for to in [x + radius, x - radius] {
            self.builder.arc_to(Point::new(to, y), size, 0.0, false, SweepDirection::Clockwise, true);
        }
        self.builder.end_figure(true);
        self
    }

    /// A slice of a circle that begins at the top and goes clockwise; `share` is below 1.
    pub fn slice(&mut self, x: f64, y: f64, radius: f64, share: f64) -> &mut Self {
        let (sin, cos) = (share * std::f64::consts::TAU).sin_cos();
        self.builder.begin_figure(Point::new(x, y), true);
        self.builder.line_to(Point::new(x, y - radius), true);
        let to = Point::new(x + radius * sin, y - radius * cos);
        self.builder.arc_to(to, Size::new(radius, radius), 0.0, share > 0.5, SweepDirection::Clockwise, true);
        self.builder.end_figure(true);
        self
    }

    pub fn rounded(&mut self, [left, top, right, bottom]: [f64; 4], radius: f64) -> &mut Self {
        let size = Size::new(radius, radius);
        self.builder.begin_figure(Point::new(left + radius, top), true);
        let corners = [
            ((right - radius, top), (right, top + radius)),
            ((right, bottom - radius), (right - radius, bottom)),
            ((left + radius, bottom), (left, bottom - radius)),
            ((left, top + radius), (left + radius, top)),
        ];
        for ((x, y), (to_x, to_y)) in corners {
            self.builder.line_to(Point::new(x, y), true);
            self.builder.arc_to(Point::new(to_x, to_y), size, 0.0, false, SweepDirection::Clockwise, true);
        }
        self.builder.end_figure(true);
        self
    }

    pub fn finish(&mut self) -> Arc<dyn IGeometryImpl> {
        let geometry = self.builder.to_geometry();
        self.builder.dispose();
        geometry
    }
}
