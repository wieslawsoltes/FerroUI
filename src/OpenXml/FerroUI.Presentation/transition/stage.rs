//! Pieces of slides that move in space.

use crate::reveal::Visible;
use ferroui_drawingml::drawing::{Group, Layer, Scene};
use ferroui_drawingml::geometry::{build_geometry, PathCommand, PathFill, ShapePath};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use ferroui_rendering_contracts::media::immutable::ImmutableSolidColorBrush;
use ferroui_rendering_contracts::media::{Color, IBrush};
use ferroui_rendering_contracts::platform::{IGeometryImpl, IPlatformRenderInterface};
use std::rc::Rc;
use std::sync::Arc;

/// A point in space: to the right, down, and toward the one who looks, from the middle of the
/// slide. The unit is the width of the slide.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Place {
    /// Turned around a vertical line; a positive angle moves the right side away.
    pub fn turn_y(self, angle: f64, at: (f64, f64)) -> Self {
        let (sin, cos) = angle.sin_cos();
        let (x, z) = (self.x - at.0, self.z - at.1);
        Self { x: at.0 + x * cos + z * sin, y: self.y, z: at.1 - x * sin + z * cos }
    }

    /// Turned around a horizontal line; a positive angle moves the bottom away.
    pub fn turn_x(self, angle: f64, at: (f64, f64)) -> Self {
        let (sin, cos) = angle.sin_cos();
        let (y, z) = (self.y - at.0, self.z - at.1);
        Self { x: self.x, y: at.0 + y * cos + z * sin, z: at.1 - y * sin + z * cos }
    }

    /// Turned in the plane of the slide, clockwise.
    pub fn turn(self, angle: f64, at: (f64, f64)) -> Self {
        let (sin, cos) = angle.sin_cos();
        let (x, y) = (self.x - at.0, self.y - at.1);
        Self { x: at.0 + x * cos - y * sin, y: at.1 + x * sin + y * cos, z: self.z }
    }

    pub fn moved(self, x: f64, y: f64, z: f64) -> Self {
        Self { x: self.x + x, y: self.y + y, z: self.z + z }
    }
}

/// How far pieces that belong together lie on each other, in pixels of the slide.
pub(super) const OVERLAP: f64 = 6.0;

/// How far the eye is from the slide, in widths of it.
const EYE: f64 = 1.6;

/// Collects what is drawn at a moment of a transition.
pub(super) struct Stage<'a> {
    pub render: &'a dyn IPlatformRenderInterface,
    pub size: Size,
    pub scene: Scene,
}

pub(super) fn solid(red: u8, green: u8, blue: u8) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(red, green, blue)))
}

impl<'a> Stage<'a> {
    pub fn new(render: &'a dyn IPlatformRenderInterface, size: Size) -> Self {
        Self { render, size, scene: Scene::new() }
    }

    pub fn area(&self) -> Rect {
        Rect::from_size(self.size)
    }

    pub fn polygon(&self, polygons: &[&[Point]]) -> Arc<dyn IGeometryImpl> {
        let mut commands = Vec::new();
        for polygon in polygons {
            for (index, point) in polygon.iter().enumerate() {
                commands.push(if index == 0 { PathCommand::MoveTo(*point) } else { PathCommand::LineTo(*point) });
            }
            commands.push(PathCommand::Close);
        }
        self.outline(&ShapePath { commands, fill: PathFill::Normal, is_stroked: false, is_extrusion_allowed: false })
    }

    pub fn outline(&self, path: &ShapePath) -> Arc<dyn IGeometryImpl> {
        build_geometry(self.render, [path], true)
    }

    pub fn rectangle(&self, area: Rect) -> Arc<dyn IGeometryImpl> {
        self.polygon(&[&[area.top_left(), area.top_right(), area.bottom_right(), area.bottom_left()]])
    }

    pub fn fill(&mut self, area: Rect, brush: Rc<dyn IBrush>, opacity: f64) {
        let mut scene = Scene::new();
        scene.geometry(&self.rectangle(area), Some(brush), None);
        self.add(&Rc::new(scene), None, None, opacity);
    }

    pub fn black(&mut self, opacity: f64) {
        self.fill(self.area(), solid(0, 0, 0), opacity);
    }

    /// Adds a scene. The clip is in its own coordinates.
    pub fn add(
        &mut self,
        content: &Rc<Scene>,
        transform: Option<Matrix>,
        clip: Option<Arc<dyn IGeometryImpl>>,
        opacity: f64,
    ) {
        if opacity <= 0.0 {
            return;
        }
        let layer = (opacity < 1.0).then_some(Layer { blend: BitmapBlendingMode::SourceOver, opacity });
        self.scene.group(Group { transform, clip, layer, content: Rc::clone(content), ..Group::default() });
    }

    pub fn whole(&mut self, content: &Rc<Scene>) {
        self.add(content, None, None, 1.0);
    }

    /// Adds a scene that is moved, and cut at the edges of its slide.
    pub fn moved(&mut self, content: &Rc<Scene>, x: f64, y: f64) {
        let clip = self.rectangle(self.area());
        self.add(content, Some(Matrix::create_translation(x, y)), Some(clip), 1.0);
    }

    pub fn visible(&mut self, content: &Rc<Scene>, visible: &Visible) {
        // The clip stays where it is while what is in it moves.
        let clip = visible.clip.as_ref().map(|clip| self.outline(clip));
        if visible.offset.x == 0.0 && visible.offset.y == 0.0 {
            return self.add(content, None, clip, visible.opacity);
        }
        let mut moved = Scene::new();
        moved.transformed(content, Matrix::create_translation(visible.offset.x, visible.offset.y));
        self.add(&Rc::new(moved), None, clip, visible.opacity);
    }

    /// Where a point of the slide is when nothing moves.
    pub fn place(&self, point: Point) -> Place {
        let width = self.size.width;
        Place { x: point.x / width - 0.5, y: (point.y - self.size.height / 2.0) / width, z: 0.0 }
    }

    /// The height of the slide in units of its width.
    pub fn height(&self) -> f64 {
        self.size.height / self.size.width
    }

    /// Where a place is seen.
    pub fn project(&self, place: Place) -> Point {
        let scale = EYE / (EYE - place.z).max(0.05) * self.size.width;
        Point::new(self.size.width / 2.0 + place.x * scale, self.size.height / 2.0 + place.y * scale)
    }

    /// Adds a part of a scene on a plane in space. `place` says where its points are, and `shade`
    /// how dark it is, from 0 to 1. Nothing is added when its back is seen.
    pub fn plane(&mut self, content: &Rc<Scene>, part: Rect, place: &dyn Fn(Place) -> Place, shade: f64, opacity: f64) {
        let corner = |x: f64, y: f64| Point::new(part.x + part.width * x, part.y + part.height * y);
        let to = |point: Point| place(self.place(point));
        let [a, b, c, d] = [corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)].map(to);
        let corners = [a, b, c, d].map(|place| self.project(place));
        let cross = (corners[1].x - corners[0].x) * (corners[3].y - corners[0].y)
            - (corners[1].y - corners[0].y) * (corners[3].x - corners[0].x);
        if cross <= 0.01 || [a, b, c, d].iter().any(|place| place.z >= EYE - 0.1) {
            return;
        }
        // Triangles are mapped exactly at their corners; more of them follow the perspective.
        let steps = |from: Place, to: Place| ((from.z - to.z).abs() * 20.0).ceil().clamp(1.0, 14.0) as u32;
        let (columns, rows) = (steps(a, b).max(steps(d, c)), steps(a, d).max(steps(b, c)));
        let is_flat = [a, b, c, d].iter().all(|place| (place.z - a.z).abs() < 1e-6);
        let mut pieces = Scene::new();
        let brush = (shade > 0.0).then(|| solid(0, 0, 0));
        let mut put = |source: [Point; 3], clip: &[Point]| {
            let Some(matrix) = mapping(source, source.map(|point| self.project(to(point)))) else { return };
            let clip = self.polygon(&[clip]);
            pieces.group(Group {
                transform: Some(matrix),
                clip: Some(clip),
                content: Rc::clone(content),
                ..Group::default()
            });
        };
        if is_flat {
            put(
                [part.top_left(), part.top_right(), part.bottom_left()],
                &[part.top_left(), part.top_right(), part.bottom_right(), part.bottom_left()],
            );
        } else {
            let (width, height) = (1.0 / f64::from(columns), 1.0 / f64::from(rows));
            // Each piece reaches a little under the next ones: no seam is seen between them.
            let (over_x, over_y) = (OVERLAP / part.width.max(1.0), OVERLAP / part.height.max(1.0));
            for column in 0..columns {
                for row in 0..rows {
                    let (x, y) = (f64::from(column) * width, f64::from(row) * height);
                    let (right, bottom) = (x + width, y + height);
                    let (far_x, far_y) = ((right + over_x).min(1.0), (bottom + over_y).min(1.0));
                    let one = [corner(x, y), corner(right, y), corner(x, bottom)];
                    let (near_x, near_y) = ((x + over_x).min(1.0), (y + over_y).min(1.0));
                    put(
                        one,
                        &[
                            corner(x, y),
                            corner(far_x, y),
                            corner(far_x, near_y),
                            corner(near_x, far_y),
                            corner(x, far_y),
                        ],
                    );
                    let two = [corner(right, bottom), corner(x, bottom), corner(right, y)];
                    put(
                        two,
                        &[
                            corner(right, y),
                            corner(far_x, y),
                            corner(far_x, far_y),
                            corner(x, far_y),
                            corner(x, bottom),
                        ],
                    );
                }
            }
        }
        if let Some(brush) = brush {
            let mut dark = Scene::new();
            dark.geometry(&self.polygon(&[&corners]), Some(brush), None);
            let layer = Layer { blend: BitmapBlendingMode::SourceOver, opacity: shade.min(1.0) };
            pieces.group(Group { layer: Some(layer), content: Rc::new(dark), ..Group::default() });
        }
        self.add(&Rc::new(pieces), None, None, opacity);
    }
}

/// The affine transform that takes three points to three others.
pub(super) fn mapping(from: [Point; 3], to: [Point; 3]) -> Option<Matrix> {
    let base = |points: [Point; 3]| {
        let [origin, x, y] = points;
        Matrix::new(x.x - origin.x, x.y - origin.y, y.x - origin.x, y.y - origin.y, origin.x, origin.y)
    };
    Some(base(from).try_invert()? * base(to))
}
