//! What a program draws on a form or a picture box of Visual Basic 6.

use super::classic::Scale;
use super::{Change, FontStyle, FormItem};
use crate::schema::Kind;
use ferroui_visualbasic_runtime::{Call, Fault, Outcome, Value};
use std::any::Any;
use std::cell::{Ref, RefCell};
use std::rc::Rc;

/// The most marks that are kept one by one.
const MOST_MARKS: usize = 1 << 16;
/// The longest side of a layer of dots, in pixels.
const MOST_PIXELS: usize = 4096;
/// Pixels of a point.
const PIXELS: f64 = 4.0 / 3.0;

/// How lines are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    /// In pixels.
    pub width: i32,
    /// A number of `DrawStyleConstants`.
    pub style: i32,
    pub color: i32,
}

/// How an area is filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filling {
    /// A number of `FillStyleConstants`.
    pub style: i32,
    pub color: i32,
}

/// Single dots, as `PSet` leaves them, in a picture that is as large as the surface was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dots {
    pub width: usize,
    pub height: usize,
    /// Row by row with blue, green, red and the opacity of each.
    pub pixels: Vec<u8>,
}

/// Something that was drawn. Places are in points from the corner inside the edges.
#[derive(Clone)]
#[non_exhaustive]
pub enum Mark {
    Dots(Rc<Dots>),
    Line {
        from: [f64; 2],
        to: [f64; 2],
        stroke: Stroke,
    },
    /// Left, top, width and height.
    Box {
        place: [f64; 4],
        stroke: Option<Stroke>,
        filling: Option<Filling>,
    },
    /// An ellipse, or the part of it between two angles that go against the clock from the right.
    Arc {
        center: [f64; 2],
        radii: [f64; 2],
        angles: Option<[f64; 2]>,
        is_pie: [bool; 2],
        stroke: Stroke,
        filling: Option<Filling>,
    },
    Text {
        at: [f64; 2],
        text: Rc<str>,
        font: FontStyle,
        color: i32,
        back: Option<i32>,
    },
    /// A picture in a place, or a part of it.
    Picture {
        data: Rc<[u8]>,
        place: [Option<f64>; 4],
        part: Option<[f64; 4]>,
    },
    /// What a window made of marks that came before, to draw them faster.
    Kept(Rc<dyn Any>),
}

/// The marks on a surface, the first one behind the others.
#[derive(Default)]
pub struct Canvas {
    marks: RefCell<Vec<Mark>>,
}

impl Canvas {
    pub fn marks(&self) -> Ref<'_, Vec<Mark>> {
        self.marks.borrow()
    }

    pub fn clear(&self) {
        self.marks.borrow_mut().clear();
    }

    /// Replaces the first marks with what a window made of them.
    pub fn keep(&self, count: usize, kept: Rc<dyn Any>) {
        let mut marks = self.marks.borrow_mut();
        let count = count.min(marks.len());
        marks.splice(..count, [Mark::Kept(kept)]);
    }

    fn add(&self, mark: Mark) {
        let mut marks = self.marks.borrow_mut();
        if marks.len() >= MOST_MARKS {
            // No window shows them.
            marks.drain(..MOST_MARKS / 2);
        }
        marks.push(mark);
    }

    /// Adds a square dot around a place.
    fn add_dot(&self, [x, y]: [f64; 2], side: i32, color: i32, room: (f64, f64)) {
        let mut marks = self.marks.borrow_mut();
        let pixels = |points: f64| ((points * PIXELS).ceil().max(1.0) as usize).min(MOST_PIXELS);
        let (width, height) = (pixels(room.0), pixels(room.1));
        if !matches!(marks.last(), Some(Mark::Dots(dots)) if (dots.width, dots.height) == (width, height)) {
            marks.push(Mark::Dots(Rc::new(Dots { width, height, pixels: vec![0; width * height * 4] })));
        }
        let Some(Mark::Dots(dots)) = marks.last_mut() else { return };
        let dots = Rc::make_mut(dots);
        let first = |points: f64| (points * PIXELS).floor() as i64 - i64::from(side - 1) / 2;
        let (left, top) = (first(x), first(y));
        let color = [(color >> 16) as u8, (color >> 8) as u8, color as u8, 255];
        for row in top.max(0)..(top + i64::from(side)).min(height as i64) {
            for column in left.max(0)..(left + i64::from(side)).min(width as i64) {
                let at = (row as usize * width + column as usize) * 4;
                dots.pixels[at..at + 4].copy_from_slice(&color);
            }
        }
    }

    /// The color that was drawn last at a place, as far as it can be told without a window.
    fn color_at(&self, [x, y]: [f64; 2]) -> Option<i32> {
        self.marks.borrow().iter().rev().find_map(|mark| match mark {
            Mark::Dots(dots) => {
                let (column, row) = ((x * PIXELS).floor(), (y * PIXELS).floor());
                if column < 0.0 || row < 0.0 || column >= dots.width as f64 || row >= dots.height as f64 {
                    return None;
                }
                let at = (row as usize * dots.width + column as usize) * 4;
                let [blue, green, red, opacity] = *dots.pixels[at..].first_chunk::<4>()?;
                (opacity > 0).then(|| i32::from_le_bytes([red, green, blue, 0]))
            }
            Mark::Box { place: [left, top, width, height], filling: Some(filling), .. } if filling.style == 0 => {
                let is_inside = x >= *left && y >= *top && x <= left + width && y <= top + height;
                is_inside.then_some(filling.color)
            }
            Mark::Arc { center, radii, angles: None, filling: Some(filling), .. } if filling.style == 0 => {
                let (x, y) = ((x - center[0]) / radii[0].max(1e-6), (y - center[1]) / radii[1].max(1e-6));
                (x * x + y * y <= 1.0).then_some(filling.color)
            }
            _ => None,
        })
    }
}

/// An optional argument with a number.
fn number(call: &mut Call<'_>, at: usize) -> Outcome<Option<f64>> {
    if call.has(at) {
        call.number(at).map(Some)
    } else {
        Ok(None)
    }
}

impl FormItem {
    fn here(&self) -> [f64; 2] {
        [self.own_number("CurrentX"), self.own_number("CurrentY")]
    }

    fn go_to(&self, [x, y]: [f64; 2]) {
        self.keep("CurrentX", Value::Single(x as f32));
        self.keep("CurrentY", Value::Single(y as f32));
    }

    /// A place of a program in points. A step is one from where the surface is.
    fn point_of(&self, scale: Scale, [x, y]: [f64; 2], is_step: bool) -> [f64; 2] {
        let here = self.here();
        if is_step {
            [here[0] + x / scale.x, here[1] + y / scale.y]
        } else {
            [(x - scale.left) / scale.x, (y - scale.top) / scale.y]
        }
    }

    /// The color of an argument, or the one of the surface.
    fn color_of(&self, call: &mut Call<'_>, at: usize) -> Outcome<i32> {
        if call.has(at) {
            call.long(at)
        } else {
            Ok(self.own_whole("ForeColor"))
        }
    }

    fn stroke(&self, color: i32) -> Option<Stroke> {
        let (width, style) = (self.own_whole("DrawWidth").max(1), self.own_whole("DrawStyle"));
        // Wide lines are always solid.
        let style = if width > 1 && (1..5).contains(&style) { 0 } else { style };
        (style != 5).then_some(Stroke { width, style, color })
    }

    fn filling(&self) -> Option<Filling> {
        let style = self.own_whole("FillStyle");
        (style != 1).then(|| Filling { style, color: self.own_whole("FillColor") })
    }

    fn mark(&self, mark: Mark) -> Outcome<()> {
        self.canvas().ok_or_else(|| Fault::error(438))?.add(mark);
        self.tell(Change::Marks);
        Ok(())
    }

    /// The size of a text in points.
    fn size_of(&self, text: &str) -> [f64; 2] {
        self.measure(text).unwrap_or_else(|| {
            let size = self.font().size;
            let longest = text.lines().map(|line| line.chars().count()).max().unwrap_or(0);
            [longest as f64 * size * 0.5, text.lines().count().max(1) as f64 * size * 1.25]
        })
    }

    /// Runs a method that draws. `None` if it is none.
    pub(crate) fn draw(&self, call: &mut Call<'_>, name: &str) -> Option<Outcome> {
        let done = |outcome: Outcome<()>| Some(outcome.map(|()| Value::Empty));
        match name {
            "Cls" => {
                let canvas = self.canvas()?;
                canvas.clear();
                self.go_to([0.0, 0.0]);
                self.tell(Change::Marks);
                done(Ok(()))
            }
            "PSet" => done(self.draw_dot(call)),
            "Line" => done(self.draw_line(call)),
            "Circle" => done(self.draw_circle(call)),
            "Print" => done(call.string(0).and_then(|text| self.print(&text))),
            "PaintPicture" => done(self.paint_picture(call)),
            "Point" => Some(self.color_at(call).map(Value::Long)),
            "Scale" => done(self.change_scale(call)),
            "ScaleX" | "ScaleY" => Some(self.convert(call, name == "ScaleX")),
            "TextWidth" | "TextHeight" => Some(call.string(0).map(|text| {
                let (scale, size) = (self.scale(), self.size_of(&text));
                let units = if name == "TextWidth" { size[0] * scale.x } else { size[1] * scale.y };
                Value::Single(units.abs() as f32)
            })),
            _ => None,
        }
    }

    fn draw_dot(&self, call: &mut Call<'_>) -> Outcome<()> {
        let flags = call.long(0)?;
        let at = self.point_of(self.scale(), [call.number(1)?, call.number(2)?], flags & 1 != 0);
        let color = self.color_of(call, 3)?;
        let canvas = self.canvas().ok_or_else(|| Fault::error(438))?;
        canvas.add_dot(at, self.own_whole("DrawWidth").clamp(1, 1024), super::plain_color(color), self.inside());
        self.go_to(at);
        self.tell(Change::Marks);
        Ok(())
    }

    /// `Line (x1, y1)-(x2, y2), color, BF`. The flags: 1 and 4 stand for `Step`, 2 for a first place
    /// that is not there, 8 for `B` and 16 for `F`.
    fn draw_line(&self, call: &mut Call<'_>) -> Outcome<()> {
        let flags = call.long(0)?;
        let scale = self.scale();
        let from =
            if flags & 2 != 0 { self.here() } else { self.point_of(scale, [call.number(1)?, call.number(2)?], flags & 1 != 0) };
        self.go_to(from);
        let to = self.point_of(scale, [call.number(3)?, call.number(4)?], flags & 4 != 0);
        let color = self.color_of(call, 5)?;
        self.go_to(to);
        if flags & 8 == 0 {
            return self.stroke(color).map_or(Ok(()), |stroke| self.mark(Mark::Line { from, to, stroke }));
        }
        let place = [from[0].min(to[0]), from[1].min(to[1]), (from[0] - to[0]).abs(), (from[1] - to[1]).abs()];
        let filling = if flags & 16 != 0 { Some(Filling { style: 0, color }) } else { self.filling() };
        self.mark(Mark::Box { place, stroke: self.stroke(color), filling })
    }

    /// `Circle (x, y), radius, color, start, end, aspect`. An angle below zero draws the line to the
    /// center as well.
    fn draw_circle(&self, call: &mut Call<'_>) -> Outcome<()> {
        let flags = call.long(0)?;
        let scale = self.scale();
        let center = self.point_of(scale, [call.number(1)?, call.number(2)?], flags & 1 != 0);
        let radius = (call.number(3)? / scale.x).abs();
        let color = self.color_of(call, 4)?;
        let (start, end) = (number(call, 5)?, number(call, 6)?);
        let aspect = number(call, 7)?.unwrap_or(1.0).abs();
        let radii = if aspect > 1.0 { [radius / aspect, radius] } else { [radius, radius * aspect] };
        let whole = std::f64::consts::TAU;
        let angles = (start.is_some() || end.is_some()).then(|| [start.unwrap_or(0.0), end.unwrap_or(whole)]);
        if angles.is_some_and(|angles| angles.iter().any(|angle| angle.abs() > whole + 1e-3)) {
            return Err(Fault::argument());
        }
        let is_pie = angles.map_or([false; 2], |angles| angles.map(|angle| angle < 0.0));
        // Only a closed figure is filled.
        let filling = if angles.is_none() || is_pie == [true; 2] { self.filling() } else { None };
        self.go_to(center);
        let stroke = self.stroke(color);
        let Some(stroke) = stroke else { return Ok(()) };
        self.mark(Mark::Arc { center, radii, angles: angles.map(|own| own.map(f64::abs)), is_pie, stroke, filling })
    }

    /// `Print`: the text goes on at `CurrentX` and `CurrentY`.
    fn print(&self, text: &str) -> Outcome<()> {
        let font = self.font();
        let color = self.own_whole("ForeColor");
        let back = (!self.own("FontTransparent").to_bool()?).then(|| self.own_whole("BackColor"));
        let height = self.size_of("X")[1];
        let mut at = self.here();
        let mut lines = text.split("\r\n").peekable();
        while let Some(line) = lines.next() {
            if !line.is_empty() {
                self.mark(Mark::Text { at, text: line.into(), font: font.clone(), color, back })?;
            }
            at = if lines.peek().is_some() { [0.0, at[1] + height] } else { [at[0] + self.size_of(line)[0], at[1]] };
        }
        // An empty line has no width.
        if text.ends_with("\r\n") {
            at[0] = 0.0;
        }
        self.go_to(at);
        Ok(())
    }

    fn paint_picture(&self, call: &mut Call<'_>) -> Outcome<()> {
        let data = super::picture_of(call.argument(0)).ok_or_else(|| Fault::described(481, "Invalid picture"))?;
        let scale = self.scale();
        let [left, top] = self.point_of(scale, [call.number(1)?, call.number(2)?], false);
        let width = number(call, 3)?.map(|own| own / scale.x);
        let height = number(call, 4)?.map(|own| own / scale.y);
        let first = [number(call, 5)?, number(call, 6)?];
        let size = [number(call, 7)?, number(call, 8)?];
        let part = (first.iter().chain(&size).any(Option::is_some)).then(|| {
            let units = [scale.x, scale.y, scale.x, scale.y];
            let values =
                [first[0].unwrap_or(0.0), first[1].unwrap_or(0.0), size[0].unwrap_or(f64::MAX), size[1].unwrap_or(f64::MAX)];
            std::array::from_fn(|at| values[at] / units[at])
        });
        self.mark(Mark::Picture { data, place: [Some(left), Some(top), width, height], part })
    }

    fn color_at(&self, call: &mut Call<'_>) -> Outcome<i32> {
        let at = self.point_of(self.scale(), [call.number(0)?, call.number(1)?], false);
        let (width, height) = self.inside();
        if at[0] < 0.0 || at[1] < 0.0 || at[0] >= width || at[1] >= height {
            return Ok(-1);
        }
        let drawn = self.canvas().and_then(|canvas| canvas.color_at(at));
        Ok(super::plain_color(drawn.unwrap_or_else(|| self.own_whole("BackColor"))))
    }

    /// `Scale`, `Scale (x1, y1)-(x2, y2)`
    fn change_scale(&self, call: &mut Call<'_>) -> Outcome<()> {
        if !call.has(4) {
            self.set_scale(None);
            return Ok(());
        }
        let corners = [call.number(1)?, call.number(2)?, call.number(3)?, call.number(4)?];
        if corners[0] == corners[2] || corners[1] == corners[3] {
            return Err(Fault::argument());
        }
        self.set_scale(Some(corners));
        Ok(())
    }

    /// `ScaleX` and `ScaleY`: a length in other units.
    fn convert(&self, call: &mut Call<'_>, is_across: bool) -> Outcome {
        let length = call.number(0)?;
        let mut units = |at: usize| -> Outcome<f64> {
            let scale = match if call.has(at) { Some(call.long(at)?) } else { None } {
                None if at == 1 => Scale::of(8),
                None | Some(0) => Some(self.scale()),
                Some(mode) => Scale::of(mode),
            };
            let scale = scale.ok_or_else(Fault::argument)?;
            Ok(if is_across { scale.x } else { scale.y })
        };
        let (from, to) = (units(1)?, units(2)?);
        Ok(Value::Single((length / from * to) as f32))
    }

    /// Stores a value without telling a window.
    pub(super) fn keep(&self, name: &str, value: Value) {
        let Some(at) = self.class().find(name) else { return };
        debug_assert!(self.class().properties[at].kind != Kind::Object, "an object is not kept");
        let old = std::mem::replace(&mut self.0.values.borrow_mut()[at], value);
        drop(old);
    }
}
