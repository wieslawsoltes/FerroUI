//! EMF+ records (MS-EMFPLUS), which are in the comments of enhanced metafiles.

mod brush;
mod objects;
mod text;

use crate::bytes::Bytes;
use crate::font::FontMetrics;
use crate::operation::{Drawing, Mix, Output, Paint};
use crate::outline::{Ellipse, Outline};
use crate::region::{Combine, Region};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_graphics_contracts::Color;
use objects::{argb, matrix, points, rect, rect_of, Brush, Node, Object, Pen, COMPRESSED};
use std::rc::Rc;

/// The places for objects.
const MOST_OBJECTS: usize = 256;
/// The most states that are saved at a time.
const MOST_SAVED: usize = 1024;

/// The flag of a fill whose color stands in the place of the number of a brush.
const IS_COLOR: u32 = 0x8000;
/// The flag of a change of the transform that comes after the others.
const APPEND: u32 = 0x2000;

mod unit {
    pub const WORLD: u32 = 0;
    pub const POINT: u32 = 3;
    pub const INCH: u32 = 4;
    pub const DOCUMENT: u32 = 5;
    pub const MILLIMETER: u32 = 6;
}

#[derive(Clone, Debug)]
struct State {
    world: Matrix,
    /// The size of a unit of the page in pixels of the device.
    page: f64,
    /// From the page to the device, by the containers this state is in.
    container: Matrix,
    clip: Rc<Region>,
}

/// An object whose data goes on in the next records.
struct Pending {
    flags: u32,
    size: usize,
    data: Vec<u8>,
}

/// Plays the EMF+ records of a file.
pub(crate) struct Player {
    size: Size,
    /// From the device to the picture.
    to_picture: Matrix,
    /// The size of a pixel of the device in the picture, as far as lines and patterns have it.
    pixel: f64,
    /// The pixels in an inch.
    dpi: f64,
    state: State,
    saved: Vec<(u32, State)>,
    objects: Vec<Option<Rc<Object>>>,
    pending: Option<Pending>,
    origin: Point,
}

impl Player {
    pub fn new(size: Size, to_picture: Matrix, pixel: f64) -> Self {
        Self {
            size,
            to_picture,
            pixel,
            dpi: 96.0,
            state: State {
                world: Matrix::IDENTITY,
                page: 1.0,
                container: Matrix::IDENTITY,
                clip: Rc::new(Region::All),
            },
            saved: Vec::new(),
            objects: Vec::new(),
            pending: None,
            origin: Point::default(),
        }
    }

    /// Plays the records of a comment. Says whether the EMF records behind it draw: they do after
    /// a record that asks for it.
    pub fn play(&mut self, data: &[u8], out: &mut Output, fonts: &dyn FontMetrics) -> bool {
        const GET_DEVICE: u16 = 0x4004;
        const OBJECT: u16 = 0x4008;
        const GOES_ON: u32 = 0x8000;
        let mut is_open = false;
        let mut rest = data;
        loop {
            let mut bytes = Bytes::new(rest);
            let (Some(kind), Some(flags)) = (bytes.u16(), bytes.u16()) else {
                break;
            };
            let (Some(size), Some(length)) = (bytes.u32(), bytes.u32()) else {
                break;
            };
            let (size, length) = (size as usize, length as usize);
            if size < 12 {
                break;
            }
            let (record, others) = rest.split_at(size.min(rest.len()));
            let (data, flags) = (&record[12..], u32::from(flags));
            is_open = kind == GET_DEVICE;
            // A record that is broken draws nothing.
            let _ = if kind == OBJECT && flags & GOES_ON != 0 {
                self.part_of_object(flags & !GOES_ON, length, data, out, fonts)
            } else {
                self.record(kind, flags, &data[..length.min(data.len())], out, fonts)
            };
            rest = others;
        }
        is_open
    }

    /// From the coordinates of the page to the picture.
    fn page_matrix(&self) -> Matrix {
        Matrix::create_scale(self.state.page, self.state.page)
            * self.state.container
            * self.to_picture
    }

    /// From the coordinates of the records to the picture.
    fn matrix(&self) -> Matrix {
        self.state.world * self.page_matrix()
    }

    /// The pixels of a unit of length.
    fn unit_size(&self, number: u32) -> f64 {
        match number {
            unit::POINT => self.dpi / 72.0,
            unit::INCH => self.dpi,
            unit::DOCUMENT => self.dpi / 300.0,
            unit::MILLIMETER => self.dpi / 25.4,
            _ => 1.0,
        }
    }

    fn object(&self, number: u32) -> Option<Rc<Object>> {
        self.objects.get(number as usize)?.clone()
    }

    fn save(&mut self, number: u32) {
        if self.saved.len() < MOST_SAVED {
            self.saved.push((number, self.state.clone()));
        }
    }

    fn restore(&mut self, number: u32) {
        if let Some(index) = self.saved.iter().rposition(|(saved, _)| *saved == number) {
            self.state = self.saved.swap_remove(index).1;
            self.saved.truncate(index);
        }
    }

    /// Goes on in a container: its coordinates are pixels again.
    fn begin_container(&mut self, inner: Matrix) {
        let page = Matrix::create_scale(self.state.page, self.state.page);
        self.state.container = inner * self.state.world * page * self.state.container;
        self.state.world = Matrix::IDENTITY;
        self.state.page = 1.0;
    }

    fn change_world(&mut self, change: Matrix, flags: u32) {
        let world = self.state.world;
        self.state.world = if flags & APPEND != 0 {
            world * change
        } else {
            change * world
        };
    }

    /// The brush of a fill: a color, or the number of an object.
    fn paint(&self, number: u32, flags: u32, out: &mut Output) -> Option<Paint> {
        if flags & IS_COLOR != 0 {
            return Some(Paint::Solid(argb(number)));
        }
        match &*self.object(number)? {
            Object::Brush(brush) => self.brush_paint(brush, out),
            _ => None,
        }
    }

    fn brush_paint(&self, brush: &Brush, out: &mut Output) -> Option<Paint> {
        let at = Point::new(
            self.origin.x * self.to_picture.m11 + self.to_picture.m31,
            self.origin.y * self.to_picture.m22 + self.to_picture.m32,
        );
        brush::paint(brush, self.matrix(), self.pixel, at, out)
    }

    fn fill(&self, outline: &Outline, paint: Paint, out: &mut Output) {
        if out.has_points(outline.commands.len()) {
            out.fill(
                &self.state.clip,
                Mix::Cover,
                &Rc::new(outline.transformed(self.matrix())),
                paint,
            );
        }
    }

    fn draw(&self, outline: &Outline, number: u32, out: &mut Output) -> Option<()> {
        let object = self.object(number)?;
        let Object::Pen(pen) = &*object else {
            return None;
        };
        if !out.has_points(outline.commands.len()) {
            return None;
        }
        self.draw_with(outline.transformed(self.matrix()), pen, out)
    }

    /// Draws lines that are in the picture already.
    fn draw_with(&self, mut outline: Outline, pen: &Pen, out: &mut Output) -> Option<()> {
        let paint = self.brush_paint(&pen.brush, out)?;
        let scale = (self.to_picture.m11 * self.to_picture.m22).abs().sqrt();
        let unit = (pen.unit != unit::WORLD).then(|| self.unit_size(pen.unit) * scale);
        let mut stroke = brush::stroke(
            pen,
            paint,
            self.matrix(),
            unit,
            self.pixel * crate::gdi::LEAST_WIDTH,
        );
        out.limit_dashes(&mut stroke, &outline);
        let [filled, drawn] = brush::line_ends(pen, &mut outline, stroke.width, out);
        if !drawn.is_empty() {
            outline.append(&drawn);
        }
        let paint = stroke.paint.clone();
        out.stroke(
            &self.state.clip,
            Mix::Cover,
            &Rc::new(outline),
            &Rc::new(stroke),
        );
        out.fill(&self.state.clip, Mix::Cover, &Rc::new(filled), paint);
        Some(())
    }

    /// A part of an object that goes on in the next record.
    fn part_of_object(
        &mut self,
        name: u32,
        length: usize,
        data: &[u8],
        out: &mut Output,
        fonts: &dyn FontMetrics,
    ) -> Option<()> {
        let second = Bytes::new(data).u32()? as usize;
        // Files have the size of the data first and then that of the whole object. The
        // specification has the two the other way round.
        let (size, part) = if length <= data.len() {
            (second, data.get(4..length)?)
        } else {
            (length, &data[4..][..second.min(data.len() - 4)])
        };
        let pending = match self.pending.take() {
            Some(mut pending) if pending.flags == name && pending.size == size => {
                pending.data.extend_from_slice(part);
                pending
            }
            _ => Pending {
                flags: name,
                size,
                data: part.to_vec(),
            },
        };
        if pending.data.len() >= size {
            return self.set_object(name, &pending.data, out, fonts);
        }
        self.pending = Some(pending);
        Some(())
    }

    fn object_record(
        &mut self,
        name: u32,
        data: &[u8],
        out: &mut Output,
        fonts: &dyn FontMetrics,
    ) -> Option<()> {
        match self.pending.take() {
            Some(mut pending) if pending.flags == name => {
                pending.data.extend_from_slice(data);
                self.set_object(name, &pending.data, out, fonts)
            }
            _ => self.set_object(name, data, out, fonts),
        }
    }

    fn set_object(
        &mut self,
        name: u32,
        data: &[u8],
        out: &mut Output,
        fonts: &dyn FontMetrics,
    ) -> Option<()> {
        let (kind, number) = (name >> 8, (name & 0xFF) as usize);
        let object = Object::read(kind, data, out, fonts).map(Rc::new);
        if self.objects.len() <= number {
            self.objects.resize(MOST_OBJECTS, None);
        }
        self.objects[number] = object;
        Some(())
    }

    /// The part of the picture that a region is.
    fn region(&self, node: &Node, out: &mut Output) -> Rc<Region> {
        if !out.effort.spend(10) {
            return Rc::new(Region::All);
        }
        Rc::new(match node {
            Node::Rect(rect) => Region::of_rects(&[*rect], self.matrix()),
            Node::Path(path) => {
                if !out.has_points(path.commands.len()) {
                    return Rc::new(Region::All);
                }
                Region::of_outline(path.transformed(self.matrix()))
            }
            Node::Empty => Region::empty(),
            Node::Infinite => Region::All,
            Node::Combined { how, parts } => {
                let (first, second) = (self.region(&parts.0, out), self.region(&parts.1, out));
                return combine(&first, *how, &second, out);
            }
        })
    }

    fn clip(&mut self, flags: u32, region: &Rc<Region>, out: &mut Output) {
        self.state.clip = combine(&self.state.clip, flags >> 8 & 0xF, region, out);
    }

    /// An arc of an ellipse by its angles in degrees.
    fn arc(outline: &mut Outline, rect: Rect, start: f64, sweep: f64) {
        let ellipse = Ellipse::of(rect);
        if sweep.abs() >= 360.0 {
            return outline.add_arc(
                ellipse,
                ellipse.angle_of(start.to_radians()),
                std::f64::consts::TAU,
            );
        }
        let from = ellipse.angle_of(start.to_radians());
        let to = ellipse.angle_of((start + sweep).to_radians());
        outline.add_arc(ellipse, from, to - from);
    }

    fn rectangles(bytes: &mut Bytes<'_>, flags: u32) -> Option<Outline> {
        let count = bytes.u32()?;
        let size = if flags & COMPRESSED != 0 { 8 } else { 16 };
        let mut outline = Outline {
            winding: true,
            ..Outline::default()
        };
        for _ in 0..bytes.count(count, size)? {
            outline.append(&Outline::of_rect(rect_of(bytes, flags)?));
        }
        Some(outline)
    }

    fn record(
        &mut self,
        kind: u16,
        flags: u32,
        data: &[u8],
        out: &mut Output,
        fonts: &dyn FontMetrics,
    ) -> Option<()> {
        const WINDING: u32 = 0x2000;
        const CLOSED: u32 = 0x2000;
        let mut bytes = Bytes::new(data);
        let number = flags & 0xFF;
        match kind {
            0x4001 => {
                bytes.skip(8)?;
                let dpi = f64::from(bytes.u32()?);
                if (10.0..=10_000.0).contains(&dpi) {
                    self.dpi = dpi;
                }
            }
            0x4008 => self.object_record(flags, data, out, fonts)?,
            0x4009 => {
                let color = argb(bytes.u32()?);
                if color.a != 0 {
                    let all = Outline::rectangle(0.0, 0.0, self.size.width, self.size.height);
                    out.fill(
                        &self.state.clip,
                        Mix::Cover,
                        &Rc::new(all),
                        Paint::Solid(color),
                    );
                }
            }
            0x400A => {
                let brush = bytes.u32()?;
                let outline = Self::rectangles(&mut bytes, flags)?;
                self.fill(&outline, self.paint(brush, flags, out)?, out);
            }
            0x400B => self.draw(&Self::rectangles(&mut bytes, flags)?, number, out)?,
            0x400C => {
                let (brush, count) = (bytes.u32()?, bytes.u32()?);
                let outline = Outline::polygon(&points(&mut bytes, count, flags)?, true);
                self.fill(&outline, self.paint(brush, flags, out)?, out);
            }
            0x400D => {
                let count = bytes.u32()?;
                let outline =
                    Outline::polygon(&points(&mut bytes, count, flags)?, flags & CLOSED != 0);
                self.draw(&outline, number, out)?;
            }
            0x400E => {
                let brush = bytes.u32()?;
                let outline = Outline::ellipse(Ellipse::of(rect_of(&mut bytes, flags)?));
                self.fill(&outline, self.paint(brush, flags, out)?, out);
            }
            0x400F => self.draw(
                &Outline::ellipse(Ellipse::of(rect_of(&mut bytes, flags)?)),
                number,
                out,
            )?,
            0x4010..=0x4012 => {
                let brush = if kind == 0x4010 {
                    Some(bytes.u32()?)
                } else {
                    None
                };
                let (start, sweep) = (bytes.f32()?, bytes.f32()?);
                let rect = rect_of(&mut bytes, flags)?;
                let mut outline = Outline::new();
                if kind != 0x4012 {
                    outline.move_to(rect.center());
                }
                Self::arc(&mut outline, rect, start, sweep);
                if kind != 0x4012 {
                    outline.close();
                }
                match brush {
                    Some(brush) => self.fill(&outline, self.paint(brush, flags, out)?, out),
                    None => self.draw(&outline, number, out)?,
                }
            }
            0x4013 => {
                let paint = self.paint(bytes.u32()?, flags, out)?;
                let object = self.object(number)?;
                let Object::Region(node) = &*object else {
                    return None;
                };
                let region = self.region(node, out);
                let clip = self.state.clip.combine(
                    Combine::Intersect,
                    Region::clone(&region),
                    &mut out.effort,
                );
                // The clip does the rest.
                let area = region.bounds().unwrap_or(Rect::new(
                    0.0,
                    0.0,
                    self.size.width,
                    self.size.height,
                ));
                out.fill(&clip, Mix::Cover, &Rc::new(Outline::of_rect(area)), paint);
            }
            0x4014 => {
                let paint = self.paint(bytes.u32()?, flags, out)?;
                let object = self.object(number)?;
                let Object::Path(path) = &*object else {
                    return None;
                };
                self.fill(path, paint, out);
            }
            0x4015 => {
                let object = self.object(number)?;
                let Object::Path(path) = &*object else {
                    return None;
                };
                self.draw(path, bytes.u32()?, out)?;
            }
            0x4016 | 0x4017 => {
                let brush = if kind == 0x4016 {
                    Some(bytes.u32()?)
                } else {
                    None
                };
                let (tension, count) = (bytes.f32()?, bytes.u32()?);
                let points = points(&mut bytes, count, flags)?;
                let mut outline =
                    Outline::spline(&points, spline_tension(tension), true, 0, usize::MAX);
                outline.winding = flags & WINDING != 0;
                match brush {
                    Some(brush) => self.fill(&outline, self.paint(brush, flags, out)?, out),
                    None => self.draw(&outline, number, out)?,
                }
            }
            0x4018 => {
                let (tension, first, pieces) = (bytes.f32()?, bytes.u32()?, bytes.u32()?);
                let count = bytes.u32()?;
                let points = points(&mut bytes, count, flags)?;
                let (first, pieces) = (first as usize, pieces as usize);
                let outline =
                    Outline::spline(&points, spline_tension(tension), false, first, pieces);
                self.draw(&outline, number, out)?;
            }
            0x4019 => {
                let count = bytes.u32()?;
                let points = points(&mut bytes, count, flags)?;
                let mut outline = Outline::new();
                let (first, others) = points.split_first()?;
                outline.move_to(*first);
                outline.add_beziers(others);
                self.draw(&outline, number, out)?;
            }
            0x401A | 0x401B => {
                bytes.skip(8)?;
                let source = rect(&mut bytes)?;
                let target = if kind == 0x401A {
                    let rect = rect_of(&mut bytes, flags)?;
                    Matrix::new(rect.width, 0.0, 0.0, rect.height, rect.x, rect.y)
                } else {
                    let count = bytes.u32()?;
                    let points = points(&mut bytes, count, flags)?;
                    let [a, b, c, ..] = points[..] else {
                        return None;
                    };
                    Matrix::new(b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y, a.x, a.y)
                };
                self.image(number, source, target * self.matrix(), out)?;
            }
            0x401C => self.draw_string(flags, bytes, out, fonts)?,
            0x401D => self.origin = Point::new(bytes.long()?, bytes.long()?),
            0x4025 => self.save(bytes.u32()?),
            0x4026 | 0x4029 => self.restore(bytes.u32()?),
            0x4027 => {
                let (to, from) = (rect(&mut bytes)?, rect(&mut bytes)?);
                self.save(bytes.u32()?);
                let scale = self.unit_size(number);
                let (across, down) = (
                    to.width / (from.width * scale),
                    to.height / (from.height * scale),
                );
                let inner = Matrix::create_translation(-from.x * scale, -from.y * scale)
                    * Matrix::create_scale(across, down)
                    * Matrix::create_translation(to.x, to.y);
                self.begin_container(inner);
            }
            0x4028 => {
                self.save(bytes.u32()?);
                self.begin_container(Matrix::IDENTITY);
            }
            0x402A => self.state.world = matrix(&mut bytes)?,
            0x402B => self.state.world = Matrix::IDENTITY,
            0x402C => self.change_world(matrix(&mut bytes)?, flags),
            0x402D => self.change_world(
                Matrix::create_translation(bytes.f32()?, bytes.f32()?),
                flags,
            ),
            0x402E => self.change_world(Matrix::create_scale(bytes.f32()?, bytes.f32()?), flags),
            0x402F => self.change_world(Matrix::create_rotation(bytes.f32()?.to_radians()), flags),
            0x4030 => self.state.page = bytes.f32()? * self.unit_size(number),
            0x4031 => self.state.clip = Rc::new(Region::All),
            0x4032 => {
                let region = Region::of_rects(&[rect(&mut bytes)?], self.matrix());
                self.clip(flags, &Rc::new(region), out);
            }
            0x4033 => {
                let object = self.object(number)?;
                let Object::Path(path) = &*object else {
                    return None;
                };
                if out.has_points(path.commands.len()) {
                    let region = Region::of_outline(path.transformed(self.matrix()));
                    self.clip(flags, &Rc::new(region), out);
                }
            }
            0x4034 => {
                let object = self.object(number)?;
                let Object::Region(node) = &*object else {
                    return None;
                };
                let region = self.region(node, out);
                self.clip(flags, &region, out);
            }
            0x4035 => {
                let (x, y, matrix) = (bytes.f32()?, bytes.f32()?, self.matrix());
                let by = Point::new(
                    x * matrix.m11 + y * matrix.m21,
                    x * matrix.m12 + y * matrix.m22,
                );
                self.state.clip = self.state.clip.moved(by, &mut out.effort);
            }
            0x4036 => self.draw_driver_string(flags, bytes, out, fonts)?,
            _ => {}
        }
        Some(())
    }

    /// Draws a part of an image to where `target` takes the unit square.
    fn image(&self, number: u32, source: Rect, target: Matrix, out: &mut Output) -> Option<()> {
        match &*self.object(number)? {
            Object::Image(image) => {
                let drawing = Drawing::Image {
                    image: Rc::clone(image),
                    source,
                    target,
                    opacity: 1.0,
                };
                out.push(&self.state.clip, Mix::Cover, drawing);
            }
            Object::Metafile(picture) => {
                // The whole picture goes to the place of the part.
                let size = picture.size;
                let matrix = Matrix::create_scale(1.0 / size.width, 1.0 / size.height) * target;
                let drawing = Drawing::Picture {
                    picture: Rc::clone(picture),
                    matrix,
                };
                out.push(&self.state.clip, Mix::Cover, drawing);
            }
            _ => return None,
        }
        Some(())
    }
}

/// The tension of the records as that of the outlines, where 1 gives a third of the way between
/// the neighbours of a point.
fn spline_tension(tension: f64) -> f64 {
    tension.clamp(-10.0, 10.0)
}

/// Combines regions by the numbers of EMF+.
fn combine(first: &Rc<Region>, how: u32, second: &Rc<Region>, out: &mut Output) -> Rc<Region> {
    let how = match how {
        1 => Combine::Intersect,
        2 => Combine::Union,
        3 => Combine::Xor,
        4 => Combine::Exclude,
        // The second one without the first one.
        5 => return second.combine(Combine::Exclude, Region::clone(first), &mut out.effort),
        _ => return Rc::clone(second),
    };
    first.combine(how, Region::clone(second), &mut out.effort)
}

/// A color that is not seen.
fn is_clear(color: Color) -> bool {
    color.a == 0
}
