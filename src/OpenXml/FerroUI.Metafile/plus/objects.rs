//! The objects of EMF+ records: brushes, pens, paths, regions, images, fonts and the formats of text.

use crate::bitmap::{divide_by_alpha, encoded, Image, Pixel, Pixels, CLEAR, OPAQUE};
use crate::bytes::{until_zero, Bytes};
use crate::font::{Font, FontMetrics};
use crate::operation::{Output, Picture, Repeat, DEEPEST};
use crate::outline::Outline;
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_graphics_contracts::Color;
use std::cell::OnceCell;
use std::rc::Rc;

/// The flag of records and paths whose coordinates are 16-bit integers.
pub(super) const COMPRESSED: u32 = 0x4000;
/// The flag of records and paths whose points are distances from the last one.
pub(super) const RELATIVE: u32 = 0x800;

/// The most nodes of a region in one another.
const DEEPEST_REGION: u32 = 32;
/// The most dashes in the pattern of a pen, and the most colors of a gradient.
const MOST_DASHES: usize = 32;
const MOST_STOPS: usize = 256;

pub(super) enum Object {
    Brush(Brush),
    Pen(Box<Pen>),
    Path(Outline),
    Region(Node),
    Image(Rc<Image>),
    Metafile(Rc<Picture>),
    Font(PlusFont),
    Format(Format),
}

pub(super) enum Brush {
    Solid(Color),
    Hatch {
        number: u32,
        line: Color,
        ground: Color,
        image: OnceCell<Option<Rc<Image>>>,
    },
    Texture {
        image: Rc<Image>,
        repeat: Repeat,
        matrix: Matrix,
    },
    Linear(Linear),
    Path(Box<PathGradient>),
}

/// A gradient from the left to the right side of a rectangle.
pub(super) struct Linear {
    pub rect: Rect,
    pub repeat: Repeat,
    pub stops: Rc<[(f64, Color)]>,
    pub matrix: Matrix,
}

/// A gradient from the edge of a figure to its center.
pub(super) struct PathGradient {
    pub center: Point,
    /// The edge, and the color of each corner of it.
    pub edge: Vec<Point>,
    pub colors: Vec<Color>,
    pub center_color: Color,
    pub repeat: Repeat,
    pub matrix: Matrix,
    /// Colors by the way from the edge to the center, when there are more than the two.
    pub stops: Vec<(f64, Color)>,
    /// How much of the color in the center there is, by the way from the edge.
    pub blend: Vec<(f64, f64)>,
    /// The part of the figure that has the color of the center.
    pub focus: f64,
    /// The image of it, once it was drawn.
    pub image: OnceCell<Option<(Rc<Image>, Rect)>>,
}

pub(super) struct Pen {
    pub brush: Brush,
    pub width: f64,
    pub unit: u32,
    pub matrix: Matrix,
    pub start: LineCap,
    pub end: LineCap,
    pub join: u32,
    pub miter_limit: f64,
    pub dashes: Vec<f64>,
    pub dash_cap: u32,
    pub dash_offset: f64,
}

/// The end of a line.
pub(super) enum LineCap {
    Simple(u32),
    /// A figure in widths of the line, whose y axis goes on in the direction of the line.
    Shape {
        outline: Outline,
        is_filled: bool,
        length: f64,
    },
}

/// A part of a region.
pub(super) enum Node {
    Rect(Rect),
    Path(Outline),
    Empty,
    Infinite,
    Combined { how: u32, parts: Box<(Node, Node)> },
}

pub(super) struct PlusFont {
    pub font: Rc<Font>,
    pub size: f64,
    pub unit: u32,
    pub underline: bool,
    pub strike_out: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Format {
    pub flags: u32,
    /// 0 is near, 1 in the middle and 2 far.
    pub align: u32,
    pub line_align: u32,
    /// Empty room before and after a line, in em.
    pub leading: f64,
    pub trailing: f64,
    /// An "&" stands for a line below the next character, and is not shown.
    pub has_hotkeys: bool,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            flags: 0,
            align: 0,
            line_align: 0,
            leading: 1.0 / 6.0,
            trailing: 1.0 / 6.0,
            has_hotkeys: false,
        }
    }
}

pub(super) fn argb(value: u32) -> Color {
    let [b, g, r, a] = value.to_le_bytes();
    Color { a, r, g, b }
}

fn color(bytes: &mut Bytes<'_>) -> Option<Color> {
    bytes.u32().map(argb)
}

pub(super) fn point(bytes: &mut Bytes<'_>) -> Option<Point> {
    Some(Point::new(bytes.f32()?, bytes.f32()?))
}

pub(super) fn rect(bytes: &mut Bytes<'_>) -> Option<Rect> {
    Some(Rect::new(
        bytes.f32()?,
        bytes.f32()?,
        bytes.f32()?,
        bytes.f32()?,
    ))
}

/// A rectangle of integers or of numbers.
pub(super) fn rect_of(bytes: &mut Bytes<'_>, flags: u32) -> Option<Rect> {
    if flags & COMPRESSED == 0 {
        return rect(bytes);
    }
    Some(Rect::new(
        bytes.short()?,
        bytes.short()?,
        bytes.short()?,
        bytes.short()?,
    ))
}

pub(super) fn matrix(bytes: &mut Bytes<'_>) -> Option<Matrix> {
    Some(Matrix::new(
        bytes.f32()?,
        bytes.f32()?,
        bytes.f32()?,
        bytes.f32()?,
        bytes.f32()?,
        bytes.f32()?,
    ))
}

fn floats(bytes: &mut Bytes<'_>, count: u32) -> Option<Vec<f64>> {
    (0..bytes.count(count, 4)?).map(|_| bytes.f32()).collect()
}

/// A distance of 7 or 15 bits, by the first bit.
fn distance(bytes: &mut Bytes<'_>) -> Option<f64> {
    let first = bytes.u8()?;
    if first & 0x80 == 0 {
        return Some(f64::from(((first << 1) as i8) >> 1));
    }
    let value = u16::from_be_bytes([first, bytes.u8()?]);
    Some(f64::from(((value << 1) as i16) >> 1))
}

/// Points in one of the three forms the flags tell.
pub(super) fn points(bytes: &mut Bytes<'_>, count: u32, flags: u32) -> Option<Vec<Point>> {
    if flags & RELATIVE != 0 {
        let mut at = Point::default();
        let count = bytes.count(count, 2)?;
        let mut next = || {
            at += Point::new(distance(bytes)?, distance(bytes)?);
            Some(at)
        };
        return (0..count).map(|_| next()).collect();
    }
    if flags & COMPRESSED != 0 {
        let count = bytes.count(count, 4)?;
        return (0..count)
            .map(|_| Some(Point::new(bytes.short()?, bytes.short()?)))
            .collect();
    }
    let count = bytes.count(count, 8)?;
    (0..count).map(|_| point(bytes)).collect()
}

impl Object {
    /// The object of a record by its kind.
    pub fn read(kind: u32, data: &[u8], out: &mut Output, fonts: &dyn FontMetrics) -> Option<Self> {
        let mut bytes = Bytes::new(data);
        Some(match kind {
            1 => Object::Brush(brush(&mut bytes, out)?),
            2 => Object::Pen(Box::new(pen(&mut bytes, out)?)),
            3 => Object::Path(path(&mut bytes)?),
            4 => {
                bytes.skip(8)?;
                Object::Region(node(&mut bytes, DEEPEST_REGION)?)
            }
            5 => image(&mut bytes, out, fonts)?,
            6 => Object::Font(font(&mut bytes)?),
            7 => Object::Format(format(&mut bytes)?),
            _ => return None,
        })
    }
}

/// How a brush goes on behind its end.
fn repeat(mode: u32) -> Repeat {
    match mode {
        1 => Repeat::FlipX,
        2 => Repeat::FlipY,
        3 => Repeat::FlipXY,
        4 => Repeat::Once,
        _ => Repeat::Tile,
    }
}

mod brush_flag {
    pub const PATH: u32 = 1;
    pub const TRANSFORM: u32 = 2;
    pub const COLORS: u32 = 4;
    pub const BLEND: u32 = 8 | 0x10;
    pub const FOCUS: u32 = 0x40;
}

/// Positions from 0 to 1, each with a value.
fn blend_of<T>(
    bytes: &mut Bytes<'_>,
    mut value: impl FnMut(&mut Bytes<'_>) -> Option<T>,
) -> Option<Vec<(f64, T)>> {
    let count = bytes.u32()?;
    bytes.count(count, 8)?;
    let positions = floats(bytes, count)?;
    let parts = positions
        .into_iter()
        .take(MOST_STOPS)
        .map(|position| Some((position.clamp(0.0, 1.0), value(bytes)?)));
    parts.collect()
}

/// A color between two others.
pub(super) fn between(from: Color, to: Color, share: f64) -> Color {
    let mix = |a: u8, b: u8| {
        (f64::from(a) + (f64::from(b) - f64::from(a)) * share)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color {
        a: mix(from.a, to.a),
        r: mix(from.r, to.r),
        g: mix(from.g, to.g),
        b: mix(from.b, to.b),
    }
}

fn brush(bytes: &mut Bytes<'_>, out: &mut Output) -> Option<Brush> {
    bytes.skip(4)?;
    Some(match bytes.u32()? {
        0 => Brush::Solid(color(bytes)?),
        1 => Brush::Hatch {
            number: bytes.u32()?,
            line: color(bytes)?,
            ground: color(bytes)?,
            image: OnceCell::new(),
        },
        2 => {
            let (flags, mode) = (bytes.u32()?, bytes.u32()?);
            let matrix = if flags & brush_flag::TRANSFORM != 0 {
                matrix(bytes)?
            } else {
                Matrix::IDENTITY
            };
            bytes.skip(4)?;
            let image = Rc::new(if bytes.u32()? == 1 {
                bitmap(bytes, out)?
            } else {
                return None;
            });
            Brush::Texture {
                image,
                repeat: repeat(mode),
                matrix,
            }
        }
        3 => Brush::Path(Box::new(path_gradient(bytes)?)),
        4 => {
            let (flags, mode) = (bytes.u32()?, bytes.u32()?);
            let (rect, from, to) = (rect(bytes)?, color(bytes)?, color(bytes)?);
            bytes.skip(8)?;
            let matrix = if flags & brush_flag::TRANSFORM != 0 {
                matrix(bytes)?
            } else {
                Matrix::IDENTITY
            };
            let mut stops = if flags & brush_flag::COLORS != 0 {
                blend_of(bytes, color)?
            } else if flags & brush_flag::BLEND != 0 {
                let blend = blend_of(bytes, |bytes| bytes.f32())?;
                blend
                    .into_iter()
                    .map(|(at, share)| (at, between(from, to, share)))
                    .collect()
            } else {
                Vec::new()
            };
            if stops.is_empty() {
                stops = vec![(0.0, from), (1.0, to)];
            }
            Brush::Linear(Linear {
                rect,
                repeat: repeat(mode),
                stops: stops.into(),
                matrix,
            })
        }
        _ => return None,
    })
}

fn path_gradient(bytes: &mut Bytes<'_>) -> Option<PathGradient> {
    let (flags, mode) = (bytes.u32()?, bytes.u32()?);
    let (center_color, center) = (color(bytes)?, point(bytes)?);
    let count = bytes.u32()?;
    let colors: Vec<_> = (0..bytes.count(count, 4)?)
        .map(|_| color(bytes))
        .collect::<Option<_>>()?;
    let edge = if flags & brush_flag::PATH != 0 {
        let size = bytes.u32()? as usize;
        let outline = path(&mut Bytes::new(bytes.take(size)?))?.flattened();
        let first = outline.commands.iter().skip(1).position(|command| {
            matches!(command, ferroui_drawingml::geometry::PathCommand::MoveTo(_))
        });
        let end = first.map_or(outline.commands.len(), |first| first + 1);
        outline.commands[..end]
            .iter()
            .filter_map(crate::outline::end_of)
            .collect()
    } else {
        let count = bytes.u32()?;
        points(bytes, count, 0)?
    };
    let matrix = if flags & brush_flag::TRANSFORM != 0 {
        matrix(bytes)?
    } else {
        Matrix::IDENTITY
    };
    let stops = if flags & brush_flag::COLORS != 0 {
        blend_of(bytes, color)?
    } else {
        Vec::new()
    };
    let blend = if flags & brush_flag::BLEND != 0 && stops.is_empty() {
        blend_of(bytes, |bytes| bytes.f32())?
    } else {
        Vec::new()
    };
    let focus = if flags & brush_flag::FOCUS != 0 {
        bytes.skip(4)?;
        f64::midpoint(bytes.f32()?, bytes.f32()?).clamp(0.0, 0.99)
    } else {
        0.0
    };
    Some(PathGradient {
        center,
        edge,
        colors,
        center_color,
        repeat: repeat(mode),
        matrix,
        stops,
        blend,
        focus,
        image: OnceCell::new(),
    })
}

fn pen(bytes: &mut Bytes<'_>, out: &mut Output) -> Option<Pen> {
    const TRANSFORM: u32 = 1;
    const START_CAP: u32 = 2;
    const END_CAP: u32 = 4;
    const JOIN: u32 = 8;
    const MITER_LIMIT: u32 = 0x10;
    const LINE_STYLE: u32 = 0x20;
    const DASH_CAP: u32 = 0x40;
    const DASH_OFFSET: u32 = 0x80;
    const DASHES: u32 = 0x100;
    const ALIGNMENT: u32 = 0x200;
    const COMPOUND: u32 = 0x400;
    const CUSTOM_START: u32 = 0x800;
    const CUSTOM_END: u32 = 0x1000;
    bytes.skip(8)?;
    let (flags, unit, width) = (bytes.u32()?, bytes.u32()?, bytes.f32()?);
    let has = |flag: u32| flags & flag != 0;
    let matrix = if has(TRANSFORM) {
        matrix(bytes)?
    } else {
        Matrix::IDENTITY
    };
    let mut start = LineCap::Simple(if has(START_CAP) { bytes.u32()? } else { 0 });
    let mut end = LineCap::Simple(if has(END_CAP) { bytes.u32()? } else { 0 });
    let join = if has(JOIN) { bytes.u32()? } else { 0 };
    let miter_limit = if has(MITER_LIMIT) { bytes.f32()? } else { 10.0 };
    let style = if has(LINE_STYLE) { bytes.u32()? } else { 0 };
    let dash_cap = if has(DASH_CAP) { bytes.u32()? } else { 0 };
    let dash_offset = if has(DASH_OFFSET) { bytes.f32()? } else { 0.0 };
    let mut dashes = match style {
        1 => vec![3.0, 1.0],
        2 => vec![1.0, 1.0],
        3 => vec![3.0, 1.0, 1.0, 1.0],
        4 => vec![3.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        _ => Vec::new(),
    };
    if has(DASHES) {
        let count = bytes.u32()?;
        dashes = floats(bytes, count)?;
        dashes.truncate(MOST_DASHES);
    }
    if has(ALIGNMENT) {
        bytes.skip(4)?;
    }
    if has(COMPOUND) {
        let count = bytes.u32()?;
        floats(bytes, count)?;
    }
    for (flag, cap) in [(CUSTOM_START, &mut start), (CUSTOM_END, &mut end)] {
        if has(flag) {
            let size = bytes.u32()? as usize;
            let data = bytes.take(size)?;
            if let Some(shape) = custom_cap(&mut Bytes::new(data)) {
                *cap = shape;
            }
        }
    }
    let brush = brush(bytes, out)?;
    Some(Pen {
        brush,
        width,
        unit,
        matrix,
        start,
        end,
        join,
        miter_limit,
        dashes,
        dash_cap,
        dash_offset,
    })
}

fn custom_cap(bytes: &mut Bytes<'_>) -> Option<LineCap> {
    const ARROW: u32 = 1;
    bytes.skip(4)?;
    if bytes.u32()? == ARROW {
        let (width, height, inset) = (bytes.f32()?, bytes.f32()?, bytes.f32()?);
        let is_filled = bytes.u32()? != 0;
        bytes.skip(16)?;
        let scale = bytes.f32()?;
        let corner = |x: f64, y: f64| Point::new(x * scale, y * scale);
        let mut corners = vec![
            corner(width / 2.0, -height),
            corner(0.0, 0.0),
            corner(-width / 2.0, -height),
        ];
        if is_filled {
            corners.push(corner(0.0, inset - height));
        }
        let length = if is_filled {
            ((height - inset) * scale).max(0.0)
        } else {
            0.0
        };
        return Some(LineCap::Shape {
            outline: Outline::polygon(&corners, is_filled),
            is_filled,
            length,
        });
    }
    const FILL: u32 = 1;
    const LINE: u32 = 2;
    let flags = bytes.u32()?;
    bytes.skip(24)?;
    let scale = bytes.f32()?;
    bytes.skip(16)?;
    if flags & (FILL | LINE) == 0 {
        return None;
    }
    let size = bytes.u32()? as usize;
    let outline =
        path(&mut Bytes::new(bytes.take(size)?))?.transformed(Matrix::create_scale(scale, scale));
    Some(LineCap::Shape {
        outline,
        is_filled: flags & FILL != 0,
        length: 0.0,
    })
}

/// A path: its points, and what each of them is.
fn path(bytes: &mut Bytes<'_>) -> Option<Outline> {
    const RUN_LENGTHS: u32 = 0x1000;
    const CLOSE: u8 = 0x80;
    bytes.skip(4)?;
    let (count, flags) = (bytes.u32()?, bytes.u32()?);
    let points = points(bytes, count, flags)?;
    let mut kinds = Vec::with_capacity(points.len());
    if flags & RUN_LENGTHS != 0 {
        while kinds.len() < points.len() {
            let (run, kind) = (bytes.u8()? & 0x3F, bytes.u8()?);
            if run == 0 {
                return None;
            }
            kinds.extend(std::iter::repeat_n(
                kind,
                usize::from(run).min(points.len() - kinds.len()),
            ));
        }
    } else {
        kinds.extend_from_slice(bytes.take(points.len())?);
    }
    let mut outline = Outline::new();
    let mut at = 0;
    while let (Some(point), Some(kind)) = (points.get(at), kinds.get(at)) {
        let mut last = *kind;
        match kind & 0x7 {
            0 => outline.move_to(*point),
            1 => outline.line_to(*point),
            3 => {
                let Some([a, b, to]) = points.get(at..at + 3) else {
                    break;
                };
                outline.curve_to(*a, *b, *to);
                at += 2;
                last = kinds[at];
            }
            _ => return None,
        }
        if last & CLOSE != 0 {
            outline.close();
        }
        at += 1;
    }
    Some(outline)
}

fn node(bytes: &mut Bytes<'_>, depth: u32) -> Option<Node> {
    Some(match bytes.u32()? {
        how @ 1..=5 => {
            let depth = depth.checked_sub(1)?;
            Node::Combined {
                how,
                parts: Box::new((node(bytes, depth)?, node(bytes, depth)?)),
            }
        }
        0x1000_0000 => Node::Rect(rect(bytes)?),
        0x1000_0001 => {
            let size = bytes.u32()? as usize;
            Node::Path(path(&mut Bytes::new(bytes.take(size)?))?)
        }
        0x1000_0002 => Node::Empty,
        0x1000_0003 => Node::Infinite,
        _ => return None,
    })
}

fn image(bytes: &mut Bytes<'_>, out: &mut Output, fonts: &dyn FontMetrics) -> Option<Object> {
    bytes.skip(4)?;
    match bytes.u32()? {
        1 => Some(Object::Image(Rc::new(bitmap(bytes, out)?))),
        2 if out.depth <= DEEPEST => {
            bytes.skip(4)?;
            let size = bytes.u32()? as usize;
            let data = bytes.rest();
            let data = &data[..size.min(data.len())];
            Some(Object::Metafile(Rc::new(Picture::read(data, fonts, out)?)))
        }
        _ => None,
    }
}

/// Reads the pixel with a number from a row.
type ReadPixel<'a> = Box<dyn Fn(&[u8], usize) -> Option<Pixel> + 'a>;

fn bitmap(bytes: &mut Bytes<'_>, out: &mut Output) -> Option<Image> {
    const COMPRESSED_FILE: u32 = 1;
    const INDEXED: u32 = 0x1_0000;
    let (width, height, stride) = (bytes.i32()?, bytes.i32()?, bytes.i32()?);
    let (format, kind) = (bytes.u32()?, bytes.u32()?);
    if kind == COMPRESSED_FILE {
        // The image has its size in itself; the record may leave it out.
        return encoded(
            bytes.rest(),
            width.max(0).unsigned_abs(),
            height.max(0).unsigned_abs(),
        );
    }
    let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    let mut palette = Vec::new();
    if format & INDEXED != 0 {
        bytes.skip(4)?;
        let count = bytes.u32()?;
        for _ in 0..bytes.count(count, 4)? {
            let Color { a, r, g, b } = color(bytes)?;
            palette.push([r, g, b, a]);
        }
    }
    let depth = (format >> 8 & 0xFF) as usize;
    let stride = usize::try_from(stride).ok().filter(|stride| *stride > 0)?;
    let mut pixels = Pixels::clear(width, height, &mut out.pixels)?;
    let of_index = |index: u8| palette.get(usize::from(index)).copied().unwrap_or(CLEAR);
    let five = |value: u16, shift: u32| ((value >> shift & 31) * 255 / 31) as u8;
    let read: ReadPixel<'_> = match format & 0xFF {
        1..=3 if matches!(depth, 1 | 4 | 8) => Box::new(move |row, x| {
            let per_byte = 8 / depth;
            let shift = 8 - depth * (x % per_byte + 1);
            let mask = ((1u16 << depth) - 1) as u8;
            Some(of_index(row.get(x / per_byte)? >> shift & mask))
        }),
        5..=7 => Box::new(move |row, x| {
            let value = u16::from_le_bytes([*row.get(x * 2)?, *row.get(x * 2 + 1)?]);
            Some(match format & 0xFF {
                6 => {
                    let green = ((value >> 5 & 63) * 255 / 63) as u8;
                    [five(value, 11), green, five(value, 0), OPAQUE]
                }
                7 if value & 0x8000 == 0 => CLEAR,
                _ => [five(value, 10), five(value, 5), five(value, 0), OPAQUE],
            })
        }),
        8 => Box::new(|row, x| {
            row.get(x * 3..x * 3 + 3)
                .map(|bytes| [bytes[2], bytes[1], bytes[0], OPAQUE])
        }),
        9..=11 => Box::new(move |row, x| {
            let [b, g, r, a]: [u8; 4] = row.get(x * 4..x * 4 + 4)?.try_into().ok()?;
            let mut pixel = [r, g, b, if format & 0xFF == 9 { OPAQUE } else { a }];
            if format & 0xFF == 11 {
                divide_by_alpha(&mut pixel);
            }
            Some(pixel)
        }),
        // 16 bits in a channel, of which the values from 0 to 1 take 13.
        12..=14 => Box::new(move |row, x| {
            let size = depth / 8;
            let data = row.get(x * size..(x + 1) * size)?;
            let channel = |at: usize| {
                let value = data.get(at * 2..at * 2 + 2)?;
                let linear = f64::from(u16::from_le_bytes([value[0], value[1]])) / 8192.0;
                Some((linear.min(1.0).powf(1.0 / 2.2) * 255.0).round() as u8)
            };
            let alpha = data.get(6..8).map_or(OPAQUE, |value| {
                (u32::from(u16::from_le_bytes([value[0], value[1]])).min(8192) * 255 / 8192) as u8
            });
            Some([channel(2)?, channel(1)?, channel(0)?, alpha])
        }),
        _ => return None,
    };
    for (row, data) in pixels.rows_mut().zip(bytes.rest().chunks(stride)) {
        for (x, pixel) in row.iter_mut().enumerate() {
            *pixel = read(data, x).unwrap_or(CLEAR);
        }
    }
    drop(read);
    Some(Image::Pixels(pixels))
}

fn font(bytes: &mut Bytes<'_>) -> Option<PlusFont> {
    const BOLD: u32 = 1;
    const ITALIC: u32 = 2;
    const UNDERLINE: u32 = 4;
    const STRIKE_OUT: u32 = 8;
    bytes.skip(4)?;
    let (size, unit, style) = (bytes.f32()?, bytes.u32()?, bytes.u32()?);
    bytes.skip(4)?;
    let count = bytes.u32()? as usize;
    let family = until_zero(&bytes.utf16(count)?);
    let font = Font {
        is_symbol: matches!(
            &*family,
            "Symbol" | "Wingdings" | "Wingdings 2" | "Wingdings 3" | "Webdings"
        ),
        family: if family.is_empty() {
            "Arial".into()
        } else {
            family.into()
        },
        weight: if style & BOLD != 0 { 700 } else { 400 },
        italic: style & ITALIC != 0,
    };
    Some(PlusFont {
        font: Rc::new(font),
        size,
        unit,
        underline: style & UNDERLINE != 0,
        strike_out: style & STRIKE_OUT != 0,
    })
}

fn format(bytes: &mut Bytes<'_>) -> Option<Format> {
    bytes.skip(4)?;
    let flags = bytes.u32()?;
    bytes.skip(4)?;
    let (align, line_align) = (bytes.u32()?, bytes.u32()?);
    bytes.skip(12)?;
    let has_hotkeys = bytes.u32()? != 0;
    let (leading, trailing) = (bytes.f32()?, bytes.f32()?);
    Some(Format {
        flags,
        align,
        line_align,
        leading,
        trailing,
        has_hotkeys,
    })
}
