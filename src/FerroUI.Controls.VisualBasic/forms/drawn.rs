//! Draws what programs of Visual Basic 6 draw on their forms, and the lines and shapes on them.

use super::look::{bevel, color_of, fill, lettering_of, pen_with, Pictures, Writing, FACE, PIXELS, SHADOW, WHITE};
use super::paint::Look;
use crate::style::brush;
use ferroui_base::media::imaging::{Bitmap, RenderTargetBitmap};
use ferroui_base::media::immutable::ImmutableDashStyle;
use ferroui_base::media::{DrawingContext, Geometry};
use ferroui_base::platform::{AlphaFormat, PixelFormats};
use ferroui_base::{PixelSize, Point, Rect, Ref, Size, Vector};
use ferroui_visualbasic_forms::{Canvas, Dots, Filling, Mark, Stroke};
use std::cell::RefCell;
use std::rc::Rc;

/// With more marks than that they become one picture.
const MANY: usize = 4_000;
/// The distance of the lines that fill an area, in pixels.
const HATCH: f64 = 8.0;
/// Pixels of such a picture for each of the screen, for screens with small ones.
const DENSITY: f64 = 2.0;

/// The pictures that were made of the dots on a surface.
#[derive(Default)]
pub(super) struct Drawn {
    dots: RefCell<Vec<(Rc<Dots>, Rc<Bitmap>)>>,
}

/// The pixels of a line, in which dashes have the lengths of Windows.
fn dashes_of(style: i32) -> Option<Rc<ImmutableDashStyle>> {
    let dashes: &[f64] = match style {
        1 => &[18.0, 6.0],
        2 => &[3.0, 3.0],
        3 => &[9.0, 6.0, 3.0, 6.0],
        4 => &[9.0, 3.0, 3.0, 3.0, 3.0, 3.0],
        _ => return None,
    };
    Some(Rc::new(ImmutableDashStyle::new(Some(dashes), 0.0)))
}

/// The sign for a timer, which only a designer shows.
pub(super) fn timer(context: &mut DrawingContext, look: &Look<'_>) {
    let area = look.area();
    fill(context, color_of(FACE), area);
    bevel(context, WHITE, SHADOW, area);
    let middle = Point::new(area.width / 2.0, area.height / 2.0);
    let (radius, black) = ((area.width * 0.3).round(), pen_with(0xFF00_0000, 1.0, None));
    let clock = Rect::new(middle.x - radius, middle.y - radius, 2.0 * radius, 2.0 * radius);
    context.draw_ellipse(Some(&brush(0xFFFF_FFFF)), Some(&black), clock);
    context.draw_line(&black, middle, Point::new(middle.x, clock.y + 2.0));
    context.draw_line(&black, middle, Point::new(middle.x + radius * 0.6, middle.y));
}

/// Draws the edge of a figure and what fills it.
fn figure(context: &mut DrawingContext, path: &str, area: Rect, stroke: Option<Stroke>, filling: Option<Filling>) {
    let Ok(geometry) = Geometry::parse(path) else { return };
    if let Some(filling) = filling {
        let color = color_of(filling.color);
        match filling.style {
            0 => context.draw_geometry(Some(&brush(color)), None, &geometry),
            1 => {}
            style => hatch(context, &geometry, area, style, color),
        }
    }
    if let Some(stroke) = stroke {
        let pen = pen_with(color_of(stroke.color), f64::from(stroke.width), dashes_of(stroke.style));
        context.draw_geometry(None, Some(&pen), &geometry);
    }
}

/// Fills a figure with lines, as the numbers of `FillStyleConstants` from 2 on say.
fn hatch(context: &mut DrawingContext, geometry: &Ref<Geometry>, area: Rect, style: i32, color: u32) {
    let clip = context.push_geometry_clip(geometry);
    let pen = pen_with(color, 1.0, None);
    let (left, top) = ((area.x / HATCH).floor() * HATCH, (area.y / HATCH).floor() * HATCH);
    let steps = |from: f64, to: f64| {
        (0..((to - from) / HATCH).ceil().clamp(0.0, 4_096.0) as i32).map(move |at| from + f64::from(at) * HATCH)
    };
    if matches!(style, 2 | 6) {
        for y in steps(top, area.bottom()) {
            context.draw_line(&pen, Point::new(area.x, y + 0.5), Point::new(area.right(), y + 0.5));
        }
    }
    if matches!(style, 3 | 6) {
        for x in steps(left, area.right()) {
            context.draw_line(&pen, Point::new(x + 0.5, area.y), Point::new(x + 0.5, area.bottom()));
        }
    }
    let height = area.bottom() - top;
    if matches!(style, 4 | 7) {
        for x in steps(left - (height / HATCH).ceil() * HATCH, area.right()) {
            context.draw_line(&pen, Point::new(x, top), Point::new(x + height, top + height));
        }
    }
    if matches!(style, 5 | 7) {
        for x in steps(left, area.right() + height) {
            context.draw_line(&pen, Point::new(x, top), Point::new(x - height, top + height));
        }
    }
    context.pop(clip);
}

/// The path of an area with straight or round corners.
fn path_of_box(area: Rect, radius: f64) -> String {
    let (left, top, right, bottom) = (area.x, area.y, area.right(), area.bottom());
    let radius = radius.min(area.width / 2.0).min(area.height / 2.0).max(0.0);
    if radius == 0.0 {
        return format!("M{left},{top} L{right},{top} L{right},{bottom} L{left},{bottom} Z");
    }
    let turn = format!("A{radius},{radius} 0 0 1");
    format!(
        "M{},{top} L{},{top} {turn} {right},{} L{right},{} {turn} {},{bottom} L{},{bottom} {turn} {left},{} L{left},{} {turn} {},{top} Z",
        left + radius,
        right - radius,
        top + radius,
        bottom - radius,
        right - radius,
        left + radius,
        bottom - radius,
        top + radius,
        left + radius,
    )
}

fn path_of_ellipse(area: Rect) -> String {
    let (x, y) = (area.width / 2.0, area.height / 2.0);
    let middle = area.y + y;
    let half = format!("A{x},{y} 0 1 1");
    format!("M{},{middle} {half} {},{middle} {half} {},{middle} Z", area.x, area.right(), area.x)
}

/// Half a pixel for lines with an odd width, which are sharp then.
fn shift_of(width: i32) -> f64 {
    if width % 2 == 0 {
        0.0
    } else {
        0.5
    }
}

/// An arc that goes against the clock, with lines to its center where they are wanted.
fn path_of_arc(center: Point, radii: [f64; 2], [start, end]: [f64; 2], is_pie: [bool; 2]) -> String {
    let whole = std::f64::consts::TAU;
    let turn = (end - start).rem_euclid(whole);
    let at = |angle: f64| (center.x + radii[0] * angle.cos(), center.y - radii[1] * angle.sin());
    let ((from_x, from_y), (to_x, to_y)) = (at(start), at(end));
    let begin = if is_pie[0] { format!("M{},{} L{from_x},{from_y}", center.x, center.y) } else { format!("M{from_x},{from_y}") };
    let large = u8::from(turn > whole / 2.0);
    let end = match is_pie {
        [true, true] => " Z".to_owned(),
        [_, true] => format!(" L{},{}", center.x, center.y),
        _ => String::new(),
    };
    format!("{begin} A{},{} 0 {large} 0 {to_x},{to_y}{end}", radii[0], radii[1])
}

impl Drawn {
    /// Draws the marks of a canvas into the area inside the edges of its control.
    pub fn draw(&self, context: &mut DrawingContext, canvas: &Canvas, area: Rect, scale: f64, pictures: &Pictures) {
        if canvas.marks().is_empty() || area.width < 1.0 || area.height < 1.0 {
            self.dots.take();
            return;
        }
        if canvas.marks().len() > MANY {
            self.bake(canvas, area.size(), scale, pictures);
        }
        let marks = canvas.marks();
        self.dots
            .borrow_mut()
            .retain(|(own, _)| marks.iter().any(|mark| matches!(mark, Mark::Dots(dots) if Rc::ptr_eq(own, dots))));
        let clip = context.push_clip(area);
        for mark in &*marks {
            self.draw_mark(context, mark, area, scale, pictures);
        }
        context.pop(clip);
    }

    /// Makes one picture of all marks that are there.
    fn bake(&self, canvas: &Canvas, size: Size, scale: f64, pictures: &Pictures) {
        let pixels = |length: f64| (length * DENSITY).ceil().clamp(1.0, 8_192.0) as i32;
        let dpi = Vector::new(96.0 * DENSITY, 96.0 * DENSITY);
        let picture = RenderTargetBitmap::with_dpi(PixelSize::new(pixels(size.width), pixels(size.height)), dpi);
        let count = canvas.marks().len();
        {
            let mut context = picture.create_drawing_context();
            for mark in &*canvas.marks() {
                self.draw_mark(&mut context, mark, Rect::from_size(size), scale, pictures);
            }
        }
        canvas.keep(count, Rc::new(picture));
    }

    fn bitmap_of(&self, dots: &Rc<Dots>) -> Rc<Bitmap> {
        if let Some((_, known)) = self.dots.borrow().iter().find(|(own, _)| Rc::ptr_eq(own, dots)) {
            return known.clone();
        }
        let size = PixelSize::new(dots.width as i32, dots.height as i32);
        let (format, dpi) = (PixelFormats::BGRA8888, Vector::new(96.0, 96.0));
        let made = Rc::new(Bitmap::from_pixels(format, AlphaFormat::Unpremul, &dots.pixels, size, dpi, size.width * 4));
        self.dots.borrow_mut().push((dots.clone(), made.clone()));
        made
    }

    fn draw_mark(&self, context: &mut DrawingContext, mark: &Mark, area: Rect, scale: f64, pictures: &Pictures) {
        let at = |[x, y]: [f64; 2]| Point::new(area.x + (x * scale).round(), area.y + (y * scale).round());
        let whole = |[left, top, width, height]: [f64; 4]| {
            let (from, to) = (at([left, top]), at([left + width, top + height]));
            Rect::new(from.x, from.y, to.x - from.x, to.y - from.y)
        };
        match mark {
            Mark::Dots(dots) => {
                let by = scale / PIXELS;
                let size = Size::new(dots.width as f64 * by, dots.height as f64 * by);
                context.draw_image(&*self.bitmap_of(dots), Rect::new(area.x, area.y, size.width, size.height));
            }
            Mark::Line { from, to, stroke } => {
                let shift = shift_of(stroke.width);
                let place = |own: [f64; 2]| at(own) + Point::new(shift, shift);
                let pen = pen_with(color_of(stroke.color), f64::from(stroke.width), dashes_of(stroke.style));
                context.draw_line(&pen, place(*from), place(*to));
            }
            Mark::Box { place, stroke, filling } => {
                let mut place = whole(*place);
                if let Some(filling) = filling.filter(|own| own.style == 0) {
                    // The pixels of the edge belong to it.
                    fill(context, color_of(filling.color), Rect::new(place.x, place.y, place.width + 1.0, place.height + 1.0));
                }
                let shift = stroke.map_or(0.5, |own| shift_of(own.width));
                (place.x, place.y) = (place.x + shift, place.y + shift);
                let is_plain = stroke.zip(*filling).is_some_and(|(stroke, filling)| {
                    stroke.width == 1 && stroke.style == 0 && filling.style == 0 && stroke.color == filling.color
                });
                if !is_plain {
                    figure(context, &path_of_box(place, 0.0), place, *stroke, filling.filter(|own| own.style != 0));
                }
            }
            Mark::Arc { center, radii, angles, is_pie, stroke, filling } => {
                let shift = shift_of(stroke.width);
                let center = at(*center) + Point::new(shift, shift);
                let radii = radii.map(|own| own * scale);
                let area = Rect::new(center.x - radii[0], center.y - radii[1], radii[0] * 2.0, radii[1] * 2.0);
                let path = match angles {
                    Some(angles) if (angles[1] - angles[0]).rem_euclid(std::f64::consts::TAU) > 1e-6 => {
                        path_of_arc(center, radii, *angles, *is_pie)
                    }
                    _ => path_of_ellipse(area),
                };
                figure(context, &path, area, Some(*stroke), *filling);
            }
            Mark::Text { at: place, text, font, color, back } => {
                let writing = Writing { color: color_of(*color), align: 1, wraps: false, width: 0.0 };
                let layout = lettering_of(font, scale / PIXELS).lay_out(text, writing);
                let place = at(*place);
                if let Some(back) = back {
                    let width = layout.width_including_trailing_whitespace();
                    fill(context, color_of(*back), Rect::new(place.x, place.y, width, layout.height()));
                }
                layout.draw(context, place);
            }
            Mark::Picture { data, place, part } => {
                let Some(picture) = pictures.of_data(data) else { return };
                let size = picture.size();
                // Points of the picture are larger than its pixels.
                let source = part.map_or(Rect::from_size(size), |part| {
                    let [left, top, width, height] = part.map(|own| own * PIXELS);
                    Rect::new(left, top, width, height).intersect(Rect::from_size(size))
                });
                let [left, top, width, height] = *place;
                let corner = at([left.unwrap_or(0.0), top.unwrap_or(0.0)]);
                let by = scale / PIXELS;
                let width = width.map_or(source.width * by, |own| own * scale);
                let height = height.map_or(source.height * by, |own| own * scale);
                if source.width > 0.0 && source.height > 0.0 && width > 0.0 && height > 0.0 {
                    context.draw_image_with_rects(&*picture, source, Rect::new(corner.x, corner.y, width, height));
                }
            }
            Mark::Kept(kept) => {
                if let Some(picture) = kept.downcast_ref::<RenderTargetBitmap>() {
                    let size = picture.size();
                    context.draw_image(picture, Rect::new(area.x, area.y, size.width, size.height));
                }
            }
            _ => {}
        }
    }
}

/// How the edge of a line or a shape is drawn.
fn stroke_of(look: &Look<'_>) -> Option<Stroke> {
    let width = look.item.whole("BorderWidth").clamp(1, 1_024);
    let style = match look.item.whole("BorderStyle") {
        0 => return None,
        style @ 2..=5 if width == 1 => style - 1,
        _ => 0,
    };
    Some(Stroke { width, style, color: look.item.whole("BorderColor") })
}

/// The space that a line needs around its ends, in pixels.
pub(super) fn space_of_line(width: i32) -> f64 {
    (f64::from(width.clamp(1, 1_024)) / 2.0).ceil() + 1.0
}

pub(super) fn line(context: &mut DrawingContext, look: &Look<'_>) {
    let Some(stroke) = stroke_of(look) else { return };
    let item = look.item;
    let (left, top) = (item.number("Left"), item.number("Top"));
    let space = space_of_line(stroke.width);
    let shift = shift_of(stroke.width) + space;
    let at = |x: &str, y: &str| {
        let place = |own: f64| (own * look.scale).round() + shift;
        Point::new(place(item.number(x) - left), place(item.number(y) - top))
    };
    let pen = pen_with(color_of(stroke.color), f64::from(stroke.width), dashes_of(stroke.style));
    context.draw_line(&pen, at("X1", "Y1"), at("X2", "Y2"));
}

pub(super) fn shape(context: &mut DrawingContext, look: &Look<'_>) {
    let item = look.item;
    let stroke = stroke_of(look);
    let mut area = Rect::from_size(look.size);
    let kind = item.whole("Shape");
    if matches!(kind, 1 | 3 | 5) {
        let side = area.width.min(area.height);
        area = Rect::new(((area.width - side) / 2.0).round(), ((area.height - side) / 2.0).round(), side, side);
    }
    let area = super::look::shrink(area, stroke.map_or(0.0, |own| f64::from(own.width) / 2.0));
    let path = match kind {
        2 | 3 => path_of_ellipse(area),
        4 | 5 => path_of_box(area, (area.width.min(area.height) / 8.0).round().max(2.0)),
        _ => path_of_box(area, 0.0),
    };
    if item.whole("BackStyle") == 1 {
        figure(context, &path, area, None, Some(Filling { style: 0, color: item.whole("BackColor") }));
    }
    figure(context, &path, area, stroke, Some(Filling { style: item.whole("FillStyle"), color: item.whole("FillColor") }));
}
