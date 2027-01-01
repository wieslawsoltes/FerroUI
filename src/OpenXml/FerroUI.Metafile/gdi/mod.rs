//! The device context that the records of WMF and EMF files draw with.

mod blit;
pub(crate) mod emf;
mod objects;
mod paint;
mod state;
mod text;
pub(crate) mod wmf;

pub(crate) use objects::{BLACK, WHITE};

use crate::bitmap::Image;
use crate::font::FontMetrics;
use crate::operation::{Mix, Output, Stroke, Text};
use crate::outline::{Ellipse, Outline};
use crate::region::{Combine, Region};
use ferroui_drawingml::geometry::PathCommand;
use ferroui_geometry::{Matrix, Point, Rect};
use objects::{Brush, FontRecord, LogFont, Object, Objects, Pen};
use state::{DeviceSize, State};
use std::collections::HashMap;
use std::rc::Rc;

/// The raster operation of a pen that covers what is beneath.
const COPY_PEN: u32 = 13;
/// The least width of a line, in pixels of the device. A little less than a pixel looks like one.
pub(crate) const LEAST_WIDTH: f64 = 0.75;
/// The most states that are saved at a time.
const MOST_SAVED: usize = 4096;

/// The path between its brackets, and until it is used.
#[derive(Debug, Default)]
struct Path {
    /// In the coordinates of the picture.
    outline: Outline,
    texts: Vec<Text>,
    /// The path is the area of its lines with this pen.
    widened: Option<Rc<Stroke>>,
    /// Lines go on from where the last ones ended, unless the position was set since.
    is_moved: bool,
}

/// The shapes that end with the center or a chord.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArcKind {
    Arc,
    Chord,
    Pie,
}

pub(crate) struct Device<'a> {
    pub fonts: &'a dyn FontMetrics,
    pub out: Output,
    pub size: DeviceSize,
    /// From the device to the picture.
    pub to_picture: Matrix,
    /// The size of a pixel of the device in the picture, as far as lines and patterns have it.
    pub pixel: f64,
    pub state: State,
    saved: Vec<State>,
    pub objects: Objects,
    path: Option<Path>,
    is_recording_path: bool,
    /// Nothing is drawn: EMF+ records have taken over.
    pub is_muted: bool,
    /// Images of brushes, by their number and colors.
    patterns: HashMap<(usize, [u8; 4], [u8; 4]), Rc<Image>>,
    kept: Vec<Rc<Image>>,
    last_blit: Option<blit::LastBlit>,
}

impl<'a> Device<'a> {
    pub fn new(
        fonts: &'a dyn FontMetrics,
        out: Output,
        size: DeviceSize,
        to_picture: Matrix,
        pixel: f64,
    ) -> Self {
        Self {
            fonts,
            out,
            size,
            to_picture,
            pixel,
            state: State::default(),
            saved: Vec::new(),
            objects: Objects::default(),
            path: None,
            is_recording_path: false,
            is_muted: false,
            patterns: HashMap::new(),
            kept: Vec::new(),
            last_blit: None,
        }
    }

    /// From logical coordinates to the picture.
    fn matrix(&self) -> Matrix {
        self.state.matrix() * self.to_picture
    }

    fn save(&mut self) {
        if self.saved.len() < MOST_SAVED {
            self.saved.push(self.state.clone());
        }
    }

    /// Goes back to a saved state: a positive number is its place from the first one, a negative one
    /// from the last one.
    fn restore(&mut self, which: i32) {
        let count = self.saved.len();
        let index = if which < 0 {
            count.checked_sub(which.unsigned_abs() as usize)
        } else {
            (which as usize).checked_sub(1)
        };
        if let Some(state) = index.filter(|index| *index < count).and_then(|index| {
            self.saved.truncate(index + 1);
            self.saved.pop()
        }) {
            self.state = state;
        }
    }

    fn select(&mut self, object: Object) {
        match object {
            Object::Pen(pen) => self.state.pen = pen,
            Object::Brush(brush) => self.state.brush = brush,
            Object::Font(font) => self.state.font = font,
            Object::Palette(palette) => self.state.palette = palette,
            Object::Region(rects) => {
                if self.out.effort.spend(rects.len()) {
                    self.select_clip(Some(&rects));
                }
            }
            Object::Other => {}
        }
    }

    /// An object of the file, or one that every device has.
    fn object(&self, number: u32) -> Option<Object> {
        const STOCK: u32 = 0x8000_0000;
        if number & STOCK != 0 {
            objects::stock(number & !STOCK)
        } else {
            self.objects.get(number).cloned()
        }
    }

    fn select_number(&mut self, number: u32) {
        if let Some(object) = self.object(number) {
            self.select(object);
        }
    }

    // Paths.

    fn begin_path(&mut self) {
        self.path = Some(Path::default());
        self.is_recording_path = true;
    }

    fn end_path(&mut self) {
        self.is_recording_path = false;
    }

    fn abort_path(&mut self) {
        self.path = None;
        self.is_recording_path = false;
    }

    fn close_figure(&mut self) {
        if let Some(path) = self.path.as_mut().filter(|_| self.is_recording_path) {
            path.outline.close();
            path.is_moved = true;
        }
    }

    fn flatten_path(&mut self) {
        if let Some(path) = &mut self.path {
            if self.out.effort.spend(path.outline.commands.len()) {
                path.outline = path.outline.flattened();
            }
        }
    }

    fn widen_path(&mut self) {
        let stroke = self.stroke();
        if let (Some(path), Some(stroke)) = (&mut self.path, stroke) {
            path.widened = Some(Rc::new(stroke));
        }
    }

    fn finish_path(&mut self, is_filled: bool, is_stroked: bool) {
        self.is_recording_path = false;
        let Some(path) = self.path.take() else { return };
        let mut outline = path.outline;
        outline.winding = self.state.winding;
        let outline = Rc::new(outline);
        if is_filled {
            for text in path.texts {
                if let Some(paint) = self.fill_paint() {
                    self.draw_text(text, paint);
                }
            }
            match path.widened {
                Some(stroke) => {
                    if let (Some(paint), Some(mix)) = (self.fill_paint(), self.mix()) {
                        let stroke = Rc::new(Stroke {
                            paint,
                            ..Stroke::clone(&stroke)
                        });
                        self.stroke_outline(&outline, &stroke, mix);
                    }
                }
                None => self.fill_outline(&outline),
            }
        }
        if is_stroked {
            self.stroke_with_pen(&outline);
        }
    }

    fn clip_to_path(&mut self, how: Option<Combine>) {
        self.is_recording_path = false;
        let Some(path) = self.path.take() else { return };
        let mut outline = path.outline;
        outline.winding = self.state.winding;
        let region = match path.widened {
            Some(stroke) => Region::Stroke(Rc::new(outline), stroke),
            None if !path.texts.is_empty() => Region::Texts(Rc::new(path.texts)),
            None => Region::of_outline(outline),
        };
        self.clip(how, region);
    }

    // Clips.

    /// Changes the clip: by `None` the region takes its place.
    fn clip(&mut self, how: Option<Combine>, region: Region) {
        self.state.clip = match how {
            Some(how) => self.state.clip.combine(how, region, &mut self.out.effort),
            None => Rc::new(region),
        };
    }

    fn clip_to_rect(&mut self, how: Combine, left: f64, top: f64, right: f64, bottom: f64) {
        let rect = Rect::new(
            left.min(right),
            top.min(bottom),
            (right - left).abs(),
            (bottom - top).abs(),
        );
        let region = Region::of_rects(&[rect], self.matrix());
        self.clip(Some(how), region);
    }

    /// Takes rectangles in pixels of the device as the clip, or takes the clip away.
    fn select_clip(&mut self, rects: Option<&[Rect]>) {
        let region = rects.map_or(Region::All, |rects| {
            Region::of_rects(rects, self.to_picture)
        });
        self.clip(None, region);
    }

    fn move_clip(&mut self, x: f64, y: f64) {
        let matrix = self.matrix();
        let by = Point::new(
            x * matrix.m11 + y * matrix.m21,
            x * matrix.m12 + y * matrix.m22,
        );
        self.state.clip = self.state.clip.moved(by, &mut self.out.effort);
    }

    // Shapes, in logical coordinates.

    /// Draws a shape with the brush and the pen, or adds it to the path.
    fn shape(&mut self, outline: Outline, is_filled: bool) {
        let mut outline = outline.transformed(self.matrix());
        if self.is_recording_path {
            if let Some(path) = &mut self.path {
                path.outline.append(&outline);
                path.is_moved = true;
            }
            return;
        }
        outline.winding = self.state.winding;
        let outline = Rc::new(outline);
        if is_filled {
            self.fill_outline(&outline);
        }
        self.stroke_with_pen(&outline);
    }

    /// Draws lines that go on from the current position.
    fn continue_with(&mut self, commands: &[PathCommand], end: Option<Point>) {
        let (matrix, position) = (self.matrix(), self.state.position);
        if let Some(path) = self.path.as_mut().filter(|_| self.is_recording_path) {
            let from = crate::outline::place(position, matrix);
            let goes_on = !path.is_moved
                && path.outline.last_point() == Some(from)
                && !matches!(path.outline.commands.last(), Some(PathCommand::Close));
            if !goes_on {
                path.outline.move_to(from);
            }
            path.is_moved = false;
            let moved = commands
                .iter()
                .map(|command| command.map(|point| crate::outline::place(point, matrix)));
            path.outline.commands.extend(moved);
        } else {
            let mut outline = Outline::new();
            outline.move_to(position);
            outline.commands.extend_from_slice(commands);
            self.shape(outline, false);
        }
        if let Some(end) = end {
            self.state.position = end;
        }
    }

    fn move_to(&mut self, to: Point) {
        self.state.position = to;
        if let Some(path) = &mut self.path {
            path.is_moved = true;
        }
    }

    fn line_to(&mut self, to: Point) {
        self.continue_with(&[PathCommand::LineTo(to)], Some(to));
    }

    fn polyline_to(&mut self, points: &[Point]) {
        let commands: Vec<_> = points.iter().copied().map(PathCommand::LineTo).collect();
        self.continue_with(&commands, points.last().copied());
    }

    fn beziers_to(&mut self, points: &[Point]) {
        let mut curves = Outline::new();
        curves.add_beziers(points);
        let end = curves.last_point();
        self.continue_with(&curves.commands, end);
    }

    fn polygon(&mut self, points: &[Point], is_closed: bool) {
        self.shape(Outline::polygon(points, is_closed), is_closed);
    }

    fn beziers(&mut self, points: &[Point]) {
        let Some((first, others)) = points.split_first() else {
            return;
        };
        let mut outline = Outline::new();
        outline.move_to(*first);
        outline.add_beziers(others);
        self.shape(outline, false);
    }

    /// Lines, curves and moves by the types of the points.
    fn poly_draw(&mut self, points: &[Point], kinds: &[u8]) {
        const CLOSE: u8 = 1;
        const LINE: u8 = 2;
        const BEZIER: u8 = 4;
        const MOVE: u8 = 6;
        let mut outline = Outline::new();
        outline.move_to(self.state.position);
        let mut at = 0;
        while let (Some(point), Some(kind)) = (points.get(at), kinds.get(at)) {
            let mut last = *kind;
            match kind & !CLOSE {
                MOVE => outline.move_to(*point),
                LINE => outline.line_to(*point),
                BEZIER => {
                    let (Some([a, b, to]), Some(end)) = (points.get(at..at + 3), kinds.get(at + 2))
                    else {
                        break;
                    };
                    outline.curve_to(*a, *b, *to);
                    last = *end;
                    at += 2;
                }
                _ => break,
            }
            if last & CLOSE != 0 && kind & !CLOSE != MOVE {
                outline.close();
            }
            at += 1;
        }
        let end = outline.last_point();
        self.shape(outline, false);
        if let Some(end) = end {
            self.state.position = end;
        }
    }

    /// The box of a shape for a pen that draws inside of it.
    fn inside(&self, [left, top, right, bottom]: [f64; 4]) -> [f64; 4] {
        let pen = &self.state.pen;
        if pen.kind() != Pen::INSIDE_FRAME {
            return [left, top, right, bottom];
        }
        let across = (pen.width.abs() / 2.0)
            .min((right - left).abs() / 2.0)
            .copysign(right - left);
        let down = (pen.width.abs() / 2.0)
            .min((bottom - top).abs() / 2.0)
            .copysign(bottom - top);
        [left + across, top + down, right - across, bottom - down]
    }

    fn rectangle(&mut self, area: [f64; 4]) {
        let [left, top, right, bottom] = self.inside(area);
        self.shape(Outline::rectangle(left, top, right, bottom), true);
    }

    fn round_rectangle(&mut self, area: [f64; 4], width: f64, height: f64) {
        let [left, top, right, bottom] = self.inside(area);
        self.shape(
            Outline::round_rectangle(left, top, right, bottom, width, height),
            true,
        );
    }

    fn ellipse(&mut self, area: [f64; 4]) {
        let [left, top, right, bottom] = self.inside(area);
        self.shape(
            Outline::ellipse(Ellipse::within(left, top, right, bottom)),
            true,
        );
    }

    /// The start and the sweep of an arc between two lines from the center.
    fn arc_angles(&self, ellipse: Ellipse, start: Point, end: Point) -> (f64, f64) {
        use std::f64::consts::TAU;
        let (from, to) = (ellipse.angle_to(start), ellipse.angle_to(end));
        // The direction is the one that is seen: it turns round with the axes of the page.
        let page = self.state.page();
        let is_mirrored = page.m11 * page.m22 < 0.0;
        let sweep = if self.state.is_clockwise != is_mirrored {
            (to - from).rem_euclid(TAU)
        } else {
            -(from - to).rem_euclid(TAU)
        };
        // An arc that ends where it starts is the whole ellipse.
        (from, if sweep == 0.0 { TAU } else { sweep })
    }

    fn arc(
        &mut self,
        kind: ArcKind,
        [left, top, right, bottom]: [f64; 4],
        start: Point,
        end: Point,
    ) {
        let ellipse = Ellipse::within(left, top, right, bottom);
        if ellipse.radius.x == 0.0 || ellipse.radius.y == 0.0 {
            return;
        }
        let (from, sweep) = self.arc_angles(ellipse, start, end);
        let mut outline = Outline::new();
        if kind == ArcKind::Pie {
            outline.move_to(ellipse.center);
        }
        outline.add_arc(ellipse, from, sweep);
        if kind != ArcKind::Arc {
            outline.close();
        }
        self.shape(outline, kind != ArcKind::Arc);
    }

    /// An arc with a line to it from the current position.
    fn arc_to(&mut self, [left, top, right, bottom]: [f64; 4], start: Point, end: Point) {
        let ellipse = Ellipse::within(left, top, right, bottom);
        if ellipse.radius.x == 0.0 || ellipse.radius.y == 0.0 {
            return;
        }
        let (from, sweep) = self.arc_angles(ellipse, start, end);
        self.add_arc_to(ellipse, from, sweep);
    }

    fn add_arc_to(&mut self, ellipse: Ellipse, from: f64, sweep: f64) {
        let mut arc = Outline::new();
        arc.move_to(self.state.position);
        arc.add_arc(ellipse, from, sweep);
        let end = arc.last_point();
        self.continue_with(&arc.commands[1..], end);
    }

    /// An arc of a circle, by angles in degrees against the clock.
    fn angle_arc(&mut self, center: Point, radius: f64, start: f64, sweep: f64) {
        let circle = Ellipse {
            center,
            radius: Point::new(radius, radius),
        };
        self.add_arc_to(circle, -start.to_radians(), -sweep.to_radians());
    }

    fn set_pixel(&mut self, at: Point, color: ferroui_graphics_contracts::Color) {
        let at = crate::outline::place(at, self.matrix());
        let outline = Rc::new(Outline::rectangle(
            at.x,
            at.y,
            at.x + self.pixel,
            at.y + self.pixel,
        ));
        self.fill_with(&outline, crate::operation::Paint::Solid(color), Mix::Cover);
    }

    // Regions, in logical coordinates.

    fn region_outline(&mut self, rects: &[Rect]) -> Rc<Outline> {
        // A file draws a region as often as it likes.
        let rects = if self.out.has_points(rects.len() * 5) {
            rects
        } else {
            &[]
        };
        let mut outline = Outline {
            winding: true,
            ..Outline::default()
        };
        for rect in rects {
            outline.append(&Outline::of_rect(*rect));
        }
        Rc::new(outline.transformed(self.matrix()))
    }

    fn fill_region(&mut self, rects: &[Rect], brush: &Brush) {
        let outline = self.region_outline(rects);
        if let (Some(paint), Some(mix)) = (self.brush_paint(brush), self.mix()) {
            self.fill_with(&outline, paint, mix);
        }
    }

    fn invert_region(&mut self, rects: &[Rect]) {
        let outline = self.region_outline(rects);
        self.fill_with(
            &outline,
            crate::operation::Paint::Solid(WHITE),
            Mix::Difference,
        );
    }

    /// Draws the edge of a region, inside of it.
    fn frame_region(&mut self, rects: &[Rect], brush: &Brush, width: f64, height: f64) {
        if !self.out.effort.spend(rects.len()) {
            return;
        }
        // The inner part is what stays in the region when it moves by the edge to each side.
        let all = Rc::new(Region::Rects(rects.to_vec()));
        let mut inner = Rc::clone(&all);
        for (x, y) in [(width, 0.0), (-width, 0.0), (0.0, height), (0.0, -height)] {
            let moved = all.moved(Point::new(x, y), &mut self.out.effort);
            inner = inner.combine(
                Combine::Intersect,
                Region::clone(&moved),
                &mut self.out.effort,
            );
        }
        let edge = all.combine(
            Combine::Exclude,
            Region::clone(&inner),
            &mut self.out.effort,
        );
        if let Region::Rects(rects) = &*edge {
            self.fill_region(rects, brush);
        }
    }
}

/// Keeps the parts of the font records together.
fn font_object(record: FontRecord, name: &str) -> Object {
    Object::Font(Rc::new(LogFont::new(record, name)))
}
