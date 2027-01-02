//! The records of enhanced metafiles (MS-EMF).

use super::blit::{rop3, Part};
use super::objects::{Brush, FontRecord, Object, Pen, BLACK};
use super::state::{DeviceSize, State};
use super::text::{option, TextRecord};
use super::{font_object, ArcKind, Device};
use crate::bitmap::{color_ref, pixel, Dib, Image, Pixels, CLEAR, OPAQUE};
use crate::bytes::{until_zero, Bytes};
use crate::font::FontMetrics;
use crate::operation::{Gradient, Mix, Output, Paint, Picture, Repeat, Tiles};
use crate::outline::{place, Outline};
use crate::plus::Player;
use crate::region::{Combine, Region};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_graphics_contracts::Color;
use std::rc::Rc;

/// 1/96 inch in a millimeter.
pub(crate) const PER_MILLIMETER: f64 = 96.0 / 25.4;
/// "EMF+", at the start of a comment with EMF+ records.
const PLUS_COMMENT: u32 = 0x2B46_4D45;

/// What the first record says.
#[derive(Debug)]
struct Header {
    size: Size,
    device: DeviceSize,
    to_picture: Matrix,
    pixel: f64,
}

/// Whether the data begins like an enhanced metafile.
pub(crate) fn is_emf(data: &[u8]) -> bool {
    data.get(..4) == Some(&[1, 0, 0, 0]) && data.get(40..44) == Some(b" EMF")
}

impl Header {
    fn read(data: &[u8]) -> Option<Self> {
        let mut bytes = Bytes::from(data, 8)?;
        let mut rect = || Some([bytes.long()?, bytes.long()?, bytes.long()?, bytes.long()?]);
        let (bounds, frame) = (rect()?, rect()?);
        let length = Bytes::from(data, 4)?.u32()?;
        let mut bytes = Bytes::from(data, 72)?;
        let mut pair = || Some(Point::new(bytes.long()?, bytes.long()?));
        let (pixels, mut millimeters) = (pair()?, pair()?);
        if length >= 108 {
            if let Some(mut bytes) = Bytes::from(data, 100) {
                // The same size in thousandths.
                let exact = (
                    bytes.long().unwrap_or(0.0) / 1000.0,
                    bytes.long().unwrap_or(0.0) / 1000.0,
                );
                let is_near = |a: f64, b: f64| (a - b).abs() <= 1.0;
                if is_near(exact.0, millimeters.x) && is_near(exact.1, millimeters.y) {
                    millimeters = Point::new(exact.0, exact.1);
                }
            }
        }
        let is_known =
            pixels.x > 0.0 && pixels.y > 0.0 && millimeters.x > 0.0 && millimeters.y > 0.0;
        let (pixels, millimeters) = if is_known {
            (pixels, millimeters)
        } else {
            (
                Point::new(1920.0, 1080.0),
                Point::new(1920.0, 1080.0) * (1.0 / PER_MILLIMETER),
            )
        };
        let scale = Point::new(
            millimeters.x / pixels.x * PER_MILLIMETER,
            millimeters.y / pixels.y * PER_MILLIMETER,
        );
        // The frame is in hundredths of a millimeter. Without one the picture is what is drawn on.
        let [left, top, right, bottom] = frame.map(|value| value / 100.0 * PER_MILLIMETER);
        let (left, top, right, bottom) = if right > left && bottom > top {
            (left, top, right, bottom)
        } else {
            let [left, top, right, bottom] = bounds;
            (
                left * scale.x,
                top * scale.y,
                (right + 1.0) * scale.x,
                (bottom + 1.0) * scale.y,
            )
        };
        if right <= left || bottom <= top {
            return None;
        }
        Some(Self {
            size: Size::new(right - left, bottom - top),
            device: DeviceSize {
                pixels,
                millimeters,
            },
            to_picture: Matrix::new(scale.x, 0.0, 0.0, scale.y, -left, -top),
            pixel: (scale.x * scale.y).sqrt().clamp(0.75, 1.25),
        })
    }
}

/// Reads an enhanced metafile, for a picture in `out`.
pub(crate) fn read(data: &[u8], fonts: &dyn FontMetrics, out: &mut Output) -> Option<Picture> {
    if !is_emf(data) {
        return None;
    }
    let header = Header::read(data)?;
    let device = Device::new(
        fonts,
        out.inner(),
        header.device,
        header.to_picture,
        header.pixel,
    );
    let mut reader = Reader {
        device,
        plus: None,
        size: header.size,
    };
    let mut rest = data;
    while let Some(size) = Bytes::new(rest)
        .take(8)
        .map(|head| u32::from_le_bytes([head[4], head[5], head[6], head[7]]))
    {
        let kind = u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]);
        const END: u32 = 14;
        if size < 8 || kind == END {
            break;
        }
        let size = (size as usize).min(rest.len());
        // A record that is broken draws nothing.
        let _ = reader.record(kind, &rest[..size]);
        rest = &rest[size..];
    }
    Some(out.finish(reader.device.out, header.size))
}

struct Reader<'a> {
    device: Device<'a>,
    /// The EMF+ records of the file, when there are some.
    plus: Option<Player>,
    size: Size,
}

fn rect(bytes: &mut Bytes<'_>) -> Option<[f64; 4]> {
    Some([bytes.long()?, bytes.long()?, bytes.long()?, bytes.long()?])
}

fn point(bytes: &mut Bytes<'_>) -> Option<Point> {
    Some(Point::new(bytes.long()?, bytes.long()?))
}

fn matrix(bytes: &mut Bytes<'_>) -> Option<Matrix> {
    Some(Matrix::new(
        bytes.f32()?,
        bytes.f32()?,
        bytes.f32()?,
        bytes.f32()?,
        bytes.f32()?,
        bytes.f32()?,
    ))
}

/// Points of 32 or 16 bits.
fn points(bytes: &mut Bytes<'_>, count: u32, is_short: bool) -> Option<Vec<Point>> {
    let count = bytes.count(count, if is_short { 4 } else { 8 })?;
    let mut read = || {
        Some(if is_short {
            Point::new(bytes.short()?, bytes.short()?)
        } else {
            Point::new(bytes.long()?, bytes.long()?)
        })
    };
    (0..count).map(|_| read()).collect()
}

/// The rectangles of a region.
pub(super) fn region_data(bytes: &mut Bytes<'_>) -> Option<Vec<Rect>> {
    let header = bytes.u32()? as usize;
    bytes.skip(4)?;
    let count = bytes.u32()?;
    bytes.skip(header.checked_sub(12)?)?;
    let count = bytes.count(count, 16)?;
    let mut read = || {
        let [left, top, right, bottom] = rect(bytes)?;
        Some(Rect::new(
            left,
            top,
            (right - left).max(0.0),
            (bottom - top).max(0.0),
        ))
    };
    (0..count).map(|_| read()).collect()
}

fn combine_mode(mode: u32) -> Option<Option<Combine>> {
    Some(match mode {
        1 => Some(Combine::Intersect),
        2 => Some(Combine::Union),
        3 => Some(Combine::Xor),
        4 => Some(Combine::Exclude),
        5 => None,
        _ => return None,
    })
}

/// The two parts of a bitmap in a record.
fn bitmap<'a>(record: &'a [u8], bytes: &mut Bytes<'_>) -> Option<(&'a [u8], &'a [u8])> {
    let mut part = || {
        let (offset, size) = (bytes.u32()? as usize, bytes.u32()? as usize);
        Some((offset, size))
    };
    let ((info, info_size), (bits, bits_size)) = (part()?, part()?);
    let cut = |offset: usize, size: usize| {
        let data = record.get(offset..)?;
        Some(&data[..size.min(data.len())])
    };
    if info_size == 0 {
        return None;
    }
    Some((cut(info, info_size)?, cut(bits, bits_size)?))
}

impl Reader<'_> {
    fn record(&mut self, kind: u32, record: &[u8]) -> Option<()> {
        let mut bytes = Bytes::from(record, 8)?;
        let device = &mut self.device;
        let state = &mut device.state;
        match kind {
            // Lines and shapes. The numbers from 85 on have points of 16 bits.
            2..=6 | 85..=89 => {
                let is_short = kind >= 85;
                bytes.skip(16)?;
                let count = bytes.u32()?;
                let points = points(&mut bytes, count, is_short)?;
                match if is_short { kind - 83 } else { kind } {
                    2 => device.beziers(&points),
                    3 => device.polygon(&points, true),
                    4 => device.polygon(&points, false),
                    5 => device.beziers_to(&points),
                    _ => device.polyline_to(&points),
                }
            }
            7 | 8 | 90 | 91 => {
                bytes.skip(16)?;
                let (count, total) = (bytes.u32()?, bytes.u32()?);
                let count = bytes.count(count, 4)?;
                let counts: Option<Vec<_>> = (0..count).map(|_| bytes.u32()).collect();
                let points = points(&mut bytes, total, kind >= 90)?;
                let is_closed = matches!(kind, 8 | 91);
                let mut outline = Outline::new();
                let mut rest = &*points;
                for count in counts? {
                    let (figure, others) = rest.split_at_checked(count as usize)?;
                    outline.add_polygon(figure, is_closed);
                    rest = others;
                }
                device.shape(outline, is_closed);
            }
            9 => state.set_window_size(bytes.long()?, bytes.long()?),
            10 => state.window_origin = point(&mut bytes)?,
            11 => state.set_view_size(bytes.long()?, bytes.long()?),
            12 => state.view_origin = point(&mut bytes)?,
            13 => state.brush_origin = point(&mut bytes)?,
            15 => {
                let (at, color) = (point(&mut bytes)?, bytes.u32()?);
                let color = device.color(color);
                device.set_pixel(at, color);
            }
            17 => {
                let (mode, size) = (bytes.u32()?, device.size);
                state.set_map_mode(mode, size);
            }
            18 => state.is_opaque = bytes.u32()? != 1,
            19 => state.winding = bytes.u32()? == 2,
            20 => state.mix = bytes.u32()?,
            22 => state.text_align = bytes.u32()?,
            24 => device.state.text_color = device.color(bytes.u32()?),
            25 => device.state.back_color = device.color(bytes.u32()?),
            26 => device.move_clip(bytes.long()?, bytes.long()?),
            27 => device.move_to(point(&mut bytes)?),
            29 | 30 => {
                let [left, top, right, bottom] = rect(&mut bytes)?;
                let how = if kind == 29 {
                    Combine::Exclude
                } else {
                    Combine::Intersect
                };
                device.clip_to_rect(how, left, top, right, bottom);
            }
            31 | 32 => {
                let parts = rect(&mut bytes)?;
                let size = if kind == 31 {
                    &mut state.view_size
                } else {
                    &mut state.window_size
                };
                *size = State::scaled(*size, parts)?;
            }
            33 => device.save(),
            34 => device.restore(bytes.i32()?),
            35 => state.world = matrix(&mut bytes)?,
            36 => {
                let change = matrix(&mut bytes)?;
                match bytes.u32()? {
                    1 => state.world = Matrix::IDENTITY,
                    2 => state.world = change * state.world,
                    3 => state.world *= change,
                    4 => state.world = change,
                    _ => {}
                }
            }
            37 => device.select_number(bytes.u32()?),
            38..=40 | 48..=50 | 82 | 93..=95 | 99 | 122 => self.object(kind, record, bytes)?,
            41 => {
                let (center, radius) = (point(&mut bytes)?, f64::from(bytes.u32()?));
                device.angle_arc(center, radius, bytes.f32()?, bytes.f32()?);
            }
            42 => device.ellipse(rect(&mut bytes)?),
            43 => device.rectangle(rect(&mut bytes)?),
            44 => device.round_rectangle(rect(&mut bytes)?, bytes.long()?, bytes.long()?),
            45..=47 => {
                let kind = [ArcKind::Arc, ArcKind::Chord, ArcKind::Pie][kind as usize - 45];
                device.arc(
                    kind,
                    rect(&mut bytes)?,
                    point(&mut bytes)?,
                    point(&mut bytes)?,
                );
            }
            54 => device.line_to(point(&mut bytes)?),
            55 => device.arc_to(rect(&mut bytes)?, point(&mut bytes)?, point(&mut bytes)?),
            56 | 92 => {
                bytes.skip(16)?;
                let count = bytes.u32()?;
                let points = points(&mut bytes, count, kind == 92)?;
                device.poly_draw(&points, bytes.take(points.len())?);
            }
            57 => state.is_clockwise = bytes.u32()? == 2,
            58 => state.miter_limit = f64::from(bytes.u32()?),
            59 => device.begin_path(),
            60 => device.end_path(),
            61 => device.close_figure(),
            62 => device.finish_path(true, false),
            63 => device.finish_path(true, true),
            64 => device.finish_path(false, true),
            65 => device.flatten_path(),
            66 => device.widen_path(),
            67 => device.clip_to_path(combine_mode(bytes.u32()?)?),
            68 => device.abort_path(),
            70 => self.comment(bytes)?,
            71..=74 => {
                bytes.skip(20)?;
                let brush = if kind <= 72 { Some(bytes.u32()?) } else { None };
                let (width, height) = if kind == 72 {
                    (bytes.long()?, bytes.long()?)
                } else {
                    (0.0, 0.0)
                };
                let rects = region_data(&mut bytes)?;
                let brush = match brush {
                    Some(number) => device.brush(number)?,
                    None => device.state.brush.clone(),
                };
                match kind {
                    72 => device.frame_region(&rects, &brush, width, height),
                    73 => device.invert_region(&rects),
                    _ => device.fill_region(&rects, &brush),
                }
            }
            75 => {
                let (size, mode) = (bytes.u32()?, bytes.u32()?);
                let how = combine_mode(mode)?;
                if size == 0 {
                    device.select_clip(None);
                } else {
                    let rects = region_data(&mut bytes)?;
                    let region = Region::of_rects(&rects, device.to_picture);
                    device.clip(how, region);
                }
            }
            76..=81 | 114 | 116 => self.bitmap(kind, record, bytes)?,
            83 | 84 => {
                bytes.skip(16)?;
                let is_upright = bytes.u32()? == 1;
                bytes.skip(8)?;
                self.text(record, &mut bytes, kind == 84, is_upright)?;
            }
            96 | 97 => {
                bytes.skip(16)?;
                let is_upright = bytes.u32()? == 1;
                bytes.skip(8)?;
                let count = bytes.u32()?;
                for _ in 0..bytes.count(count, 40)? {
                    self.text(record, &mut bytes, kind == 97, is_upright)?;
                }
            }
            108 => {
                let (at, count, options) = (point(&mut bytes)?, bytes.u32()?, bytes.u32()?);
                let is_upright = bytes.u32()? == 1;
                bytes.skip(8)?;
                let rect = if options & option::NO_RECT == 0 {
                    rect(&mut bytes)?
                } else {
                    [0.0; 4]
                };
                let units = if options & option::SMALL_CHARS != 0 {
                    bytes
                        .take(count as usize)?
                        .iter()
                        .map(|byte| u16::from(*byte))
                        .collect()
                } else {
                    bytes.utf16(count as usize)?
                };
                device.text(TextRecord {
                    at,
                    units,
                    options,
                    rect,
                    advances: None,
                    is_upright,
                });
            }
            118 => self.gradient_fill(bytes)?,
            120 => {
                let (extra, count) = (bytes.long()?, bytes.long()?);
                state.space_extra = if count != 0.0 { extra / count } else { 0.0 };
            }
            _ => {}
        }
        Some(())
    }

    fn comment(&mut self, mut bytes: Bytes<'_>) -> Option<()> {
        let size = bytes.u32()? as usize;
        let data = &bytes.rest()[..size.min(bytes.remaining())];
        let mut bytes = Bytes::new(data);
        if bytes.u32()? == PLUS_COMMENT {
            let device = &mut self.device;
            let plus = self
                .plus
                .get_or_insert_with(|| Player::new(self.size, device.to_picture, device.pixel));
            // EMF records draw again between a record that asks for it and the next one of EMF+.
            device.is_muted = !plus.play(bytes.rest(), &mut device.out, device.fonts);
        }
        Some(())
    }

    fn text(
        &mut self,
        record: &[u8],
        bytes: &mut Bytes<'_>,
        is_wide: bool,
        is_upright: bool,
    ) -> Option<()> {
        let (at, count) = (point(bytes)?, bytes.u32()?);
        let (offset, options) = (bytes.u32()? as usize, bytes.u32()?);
        let rect = rect(bytes)?;
        let spaces = bytes.u32()? as usize;
        // The texts of a record may all have the same place.
        if !self.device.out.has_points(count as usize) {
            return None;
        }
        let mut starts = None;
        let units = if count == 0 {
            Vec::new()
        } else {
            let mut text = Bytes::from(record, offset)?;
            if is_wide || options & option::GLYPH_INDEX != 0 {
                text.utf16(count as usize)?
            } else {
                let decoded = crate::codepage::decode(
                    self.device.state.font.charset,
                    text.take(count as usize)?,
                );
                starts = Some(decoded.starts);
                decoded.units
            }
        };
        let advances = if spaces == 0 || units.is_empty() {
            None
        } else {
            Bytes::from(record, spaces)
        }
        .and_then(|mut spaces| {
            let has_y = options & option::WITH_Y != 0;
            let count = spaces.count(count, if has_y { 8 } else { 4 })?;
            let mut read = || {
                Some(Point::new(
                    spaces.long()?,
                    if has_y { spaces.long()? } else { 0.0 },
                ))
            };
            (0..count).map(|_| read()).collect::<Option<Vec<_>>>()
        });
        let advances = advances.map(|advances| super::text::for_units(advances, starts.as_deref()));
        self.device.text(TextRecord {
            at,
            units,
            options,
            rect,
            advances,
            is_upright,
        });
        Some(())
    }

    fn object(&mut self, kind: u32, record: &[u8], mut bytes: Bytes<'_>) -> Option<()> {
        let number = bytes.u32()?;
        let device = &mut self.device;
        let object = match kind {
            38 => {
                let (style, width) = (bytes.u32()?, bytes.long()?);
                bytes.skip(4)?;
                let color = device.color(bytes.u32()?);
                Object::Pen(Rc::new(Pen::simple(style, width, color)))
            }
            39 => {
                let (style, color, hatch) = (bytes.u32()?, bytes.u32()?, bytes.u32()?);
                let color = device.color(color);
                Object::Brush(match style {
                    0 => Brush::Solid(color),
                    2 => Brush::Hatched(hatch.min(5), color),
                    _ => Brush::Null,
                })
            }
            40 => {
                device.objects.remove(number);
                return Some(());
            }
            48 => {
                device.select_number(number);
                return Some(());
            }
            49 => {
                bytes.skip(2)?;
                let count = bytes.u16()?;
                Object::Palette(Rc::new(palette(&mut bytes, u32::from(count))?))
            }
            50 => {
                let (start, count) = (bytes.u32()? as usize, bytes.u32()?);
                let colors = palette(&mut bytes, count)?;
                if let Some(Object::Palette(known)) = device.objects.get(number) {
                    let mut known = Vec::clone(known);
                    for (slot, color) in known.iter_mut().skip(start).zip(colors) {
                        *slot = color;
                    }
                    device
                        .objects
                        .set(number, Object::Palette(Rc::new(known)))?;
                }
                return Some(());
            }
            82 => {
                let record = font_record(&mut bytes)?;
                let name = bytes.utf16(32.min(bytes.remaining() / 2))?;
                font_object(record, &until_zero(&name))
            }
            93 | 94 => {
                let usage = bytes.u32()?;
                let (info, bits) = bitmap(record, &mut bytes)?;
                let dib = Dib::parted(info, bits, usage, &device.state.palette)?;
                Object::Brush(device.pattern_brush(dib, kind == 93)?)
            }
            95 => {
                let picture = bitmap(record, &mut bytes);
                // The offsets are there without a bitmap as well.
                let mut bytes = Bytes::from(record, 28)?;
                let (style, width, kind) = (bytes.u32()?, f64::from(bytes.u32()?), bytes.u32()?);
                let (color, hatch, count) = (bytes.u32()?, bytes.u32()?, bytes.u32()?);
                let dashes = match style & 0xF {
                    Pen::USER_STYLE => {
                        let count = bytes.count(count, 4)?.min(32);
                        (0..count)
                            .map(|_| bytes.u32().map(f64::from))
                            .collect::<Option<_>>()?
                    }
                    _ => Vec::new(),
                };
                let solid = Brush::Solid(device.color(color));
                let brush = match (kind, picture) {
                    (1, _) => Brush::Null,
                    (2, _) => Brush::Hatched(hatch.min(5), device.color(color)),
                    (3 | 5 | 6, Some((info, bits))) => {
                        let dib = Dib::parted(info, bits, 0, &device.state.palette);
                        dib.and_then(|dib| device.pattern_brush(dib, false))
                            .unwrap_or(solid)
                    }
                    _ => solid,
                };
                Object::Pen(Rc::new(Pen {
                    style,
                    width,
                    brush,
                    dashes,
                    is_extended: true,
                }))
            }
            _ => Object::Other,
        };
        device.objects.set(number, object)
    }

    fn bitmap(&mut self, kind: u32, record: &[u8], mut bytes: Bytes<'_>) -> Option<()> {
        const MASK_BLIT: u32 = 78;
        const PARALLELOGRAM_BLIT: u32 = 79;
        const BITS_TO_DEVICE: u32 = 80;
        const STRETCH_BITS: u32 = 81;
        const ALPHA_BLEND: u32 = 114;
        const TRANSPARENT_BLIT: u32 = 116;
        let device = &mut self.device;
        bytes.skip(16)?;
        if matches!(kind, BITS_TO_DEVICE | STRETCH_BITS) {
            let (at, part) = (point(&mut bytes)?, rect(&mut bytes)?);
            let (info, bits) = bitmap(record, &mut bytes)?;
            let usage = bytes.u32()?;
            let dib = Dib::parted(info, bits, usage, &device.state.palette)?;
            if kind == STRETCH_BITS {
                let (rop, size) = (bytes.u32()?, point(&mut bytes)?);
                return device.stretch_bits(&dib, rop, part, at, size);
            }
            let (first, count) = (bytes.u32()?, bytes.u32()?);
            return device.bits_to_device(dib, at, part, first, count);
        }
        let target = if kind == PARALLELOGRAM_BLIT {
            let (a, b, c) = (point(&mut bytes)?, point(&mut bytes)?, point(&mut bytes)?);
            Matrix::new(b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y, a.x, a.y) * device.matrix()
        } else {
            let [x, y, width, height] = rect(&mut bytes)?;
            device.target(x, y, width, height)
        };
        let mut bytes = Bytes::from(record, if kind == PARALLELOGRAM_BLIT { 48 } else { 40 })?;
        // The raster operation, or the color or the opacity that stands in its place.
        let operation = if kind == PARALLELOGRAM_BLIT {
            0xCC_0020
        } else {
            bytes.u32()?
        };
        let code = (operation >> 16) as u8;
        let (x, y) = (bytes.long()?, bytes.long()?);
        let (mut width, mut height) = if kind == PARALLELOGRAM_BLIT {
            (bytes.long()?, bytes.long()?)
        } else {
            let mut size = Bytes::from(record, 32)?;
            (size.long()?, size.long()?)
        };
        let of_source = matrix(&mut bytes).unwrap_or(Matrix::IDENTITY);
        bytes.skip(4)?;
        let usage = bytes.u32()?;
        let picture = bitmap(record, &mut bytes);
        if matches!(kind, 77 | ALPHA_BLEND | TRANSPARENT_BLIT) {
            let mut size = Bytes::from(record, 100)?;
            (width, height) = (size.long()?, size.long()?);
        }
        let Some((info, bits)) = picture else {
            if !matches!(kind, ALPHA_BLEND | TRANSPARENT_BLIT) {
                device.pattern_blit(target, code);
            }
            return Some(());
        };
        let part = Part {
            x: x * of_source.m11 + of_source.m31,
            y: y * of_source.m22 + of_source.m32,
            width: width * of_source.m11,
            height: height * of_source.m22,
        };
        let mut dib = Dib::parted(info, bits, usage, &device.state.palette)?;
        if kind == ALPHA_BLEND {
            let [_, _, opacity, format] = operation.to_le_bytes();
            let has_alpha = format & 1 != 0;
            if has_alpha {
                dib.use_alpha();
            }
            let mut image = dib.decode(&mut device.out.pixels)?;
            if let (Image::Pixels(pixels), true) = (&mut image, has_alpha) {
                pixels
                    .data
                    .iter_mut()
                    .for_each(crate::bitmap::divide_by_alpha);
            }
            device.draw_image(&Rc::new(image), part, target, f64::from(opacity) / 255.0);
            return Some(());
        }
        device.color_mono(&mut dib);
        let mut image = dib.decode(&mut device.out.pixels)?;
        if kind == TRANSPARENT_BLIT {
            let key = pixel(device.color(operation));
            if let Image::Pixels(pixels) = &mut image {
                pixels
                    .data
                    .iter_mut()
                    .filter(|pixel| **pixel == key)
                    .for_each(|pixel| *pixel = CLEAR);
            }
            device.draw_image(&Rc::new(image), part, target, 1.0);
            return Some(());
        }
        let image = Rc::new(image);
        let mask = if matches!(kind, MASK_BLIT | PARALLELOGRAM_BLIT) {
            let (x, y, usage) = (bytes.long()?, bytes.long()?, bytes.u32()?);
            let mask = bitmap(record, &mut bytes)
                .and_then(|(info, bits)| Dib::parted(info, bits, usage, &[BLACK, super::WHITE]))
                .and_then(|dib| dib.decode(&mut device.out.pixels));
            match mask {
                Some(Image::Pixels(mask)) => Some((
                    mask,
                    Part {
                        x,
                        y,
                        width,
                        height,
                    },
                )),
                _ => None,
            }
        } else {
            None
        };
        match &mask {
            Some((mask, part_of_mask)) => {
                // The operation of the pixels where the mask is black.
                let other = if kind == MASK_BLIT {
                    (operation >> 24) as u8
                } else {
                    rop3::NO_OPERATION
                };
                device.blit(
                    &image,
                    part,
                    target,
                    code,
                    Some((mask, *part_of_mask, other)),
                );
            }
            None => device.blit(&image, part, target, code, None),
        }
        Some(())
    }

    fn gradient_fill(&mut self, mut bytes: Bytes<'_>) -> Option<()> {
        bytes.skip(16)?;
        let (corners, shapes, mode) = (bytes.u32()?, bytes.u32()?, bytes.u32()?);
        let corners = bytes.count(corners, 16)?;
        let matrix = self.device.matrix();
        let mut vertex = || {
            let at = point(&mut bytes)?;
            let mut channel = || Some((bytes.u16()? >> 8) as u8);
            let (r, g, b) = (channel()?, channel()?, channel()?);
            bytes.skip(2)?;
            Some((place(at, matrix), Color { a: OPAQUE, r, g, b }))
        };
        let vertices: Vec<_> = (0..corners).map(|_| vertex()).collect::<Option<_>>()?;
        let is_triangle = mode == 2;
        for _ in 0..bytes.count(shapes, if is_triangle { 12 } else { 8 })? {
            let mut next = || Some(vertices.get(bytes.u32()? as usize).copied());
            if is_triangle {
                if let (Some(a), Some(b), Some(c)) = (next()?, next()?, next()?) {
                    self.triangle([a, b, c]);
                }
            } else if let (Some((a, first)), Some((b, last))) = (next()?, next()?) {
                let to = if mode == 0 {
                    Point::new(b.x, a.y)
                } else {
                    Point::new(a.x, b.y)
                };
                let gradient = Gradient {
                    from: a,
                    to,
                    stops: Rc::new([(0.0, first), (1.0, last)]),
                    repeat: Repeat::Once,
                    matrix: Matrix::IDENTITY,
                };
                let outline = Rc::new(Outline::rectangle(a.x, a.y, b.x, b.y));
                self.device
                    .fill_with(&outline, Paint::Gradient(Rc::new(gradient)), Mix::Cover);
            }
        }
        Some(())
    }

    /// A triangle with a color in each corner: an image of the colors, seen through the triangle.
    fn triangle(&mut self, corners: [(Point, Color); 3]) -> Option<()> {
        const SIDE: u32 = 32;
        let outline = Outline::polygon(&corners.map(|(point, _)| point), true);
        let bounds = outline.bounds()?;
        let [(a, _), (b, _), (c, _)] = corners;
        let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
        if area == 0.0 {
            return None;
        }
        let mut pixels = Pixels::clear(SIDE, SIDE, &mut self.device.out.pixels)?;
        for (y, row) in pixels.rows_mut().enumerate() {
            for (x, pixel) in row.iter_mut().enumerate() {
                let part = |index: usize| (index as f64 + 0.5) / f64::from(SIDE);
                let (x, y) = (
                    bounds.x + part(x) * bounds.width,
                    bounds.y + part(y) * bounds.height,
                );
                let of_b = ((x - a.x) * (c.y - a.y) - (c.x - a.x) * (y - a.y)) / area;
                let of_c = ((b.x - a.x) * (y - a.y) - (x - a.x) * (b.y - a.y)) / area;
                let shares = [1.0 - of_b - of_c, of_b, of_c];
                let mix = |channel: fn(Color) -> u8| {
                    let sum: f64 = corners
                        .iter()
                        .zip(shares)
                        .map(|((_, color), share)| f64::from(channel(*color)) * share)
                        .sum();
                    sum.round().clamp(0.0, 255.0) as u8
                };
                *pixel = [
                    mix(|color| color.r),
                    mix(|color| color.g),
                    mix(|color| color.b),
                    OPAQUE,
                ];
            }
        }
        let side = f64::from(SIDE);
        let matrix = Matrix::create_scale(bounds.width / side, bounds.height / side)
            * Matrix::create_translation(bounds.x, bounds.y);
        let tiles = Tiles {
            image: Rc::new(Image::Pixels(pixels)),
            matrix,
            repeat: Repeat::Once,
        };
        self.device
            .fill_with(&Rc::new(outline), Paint::Tiles(Rc::new(tiles)), Mix::Cover);
        Some(())
    }
}

/// The colors of a palette.
pub(super) fn palette(bytes: &mut Bytes<'_>, count: u32) -> Option<Vec<Color>> {
    let count = bytes.count(count, 4)?.min(65_536);
    (0..count).map(|_| bytes.u32().map(color_ref)).collect()
}

fn font_record(bytes: &mut Bytes<'_>) -> Option<FontRecord> {
    let (height, width, escapement) = (bytes.long()?, bytes.long()?, bytes.long()?);
    bytes.skip(4)?;
    let weight = bytes.i32()?;
    let flags = [bytes.u8()?, bytes.u8()?, bytes.u8()?, bytes.u8()?];
    bytes.skip(4)?;
    Some(FontRecord {
        height,
        width,
        escapement,
        weight,
        flags,
    })
}
