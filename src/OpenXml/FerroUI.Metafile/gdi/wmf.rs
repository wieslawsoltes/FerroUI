//! The records of Windows metafiles (MS-WMF). Their values are 16-bit integers, most of them from
//! the last parameter of a function to its first one.

use super::blit::Part;
use super::emf::PER_MILLIMETER;
use super::objects::{Brush, FontRecord, Object, Pen, BLACK};
use super::state::{map_mode, units_per_millimeter, DeviceSize, State};
use super::text::{option, TextRecord};
use super::{font_object, ArcKind, Device};
use crate::bitmap::{device_bitmap, Dib, Image};
use crate::bytes::{until_zero, Bytes};
use crate::font::FontMetrics;
use crate::operation::{Drawing, Mix, Output, Picture};
use crate::outline::Outline;
use crate::region::{Combine, Region};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_graphics_contracts::Color;
use std::rc::Rc;

const PLACEABLE_KEY: [u8; 4] = [0xD7, 0xCD, 0xC6, 0x9A];
const PLACEABLE_SIZE: usize = 22;
const HEADER_SIZE: usize = 18;
/// The size that a picture is made no larger than when the file does not say how large it is, in
/// 1/96 inch.
const LARGEST_GUESS: f64 = 960.0;
/// The largest picture, in 1/96 inch.
const LARGEST: f64 = 100_000.0;

/// The file without the header for its place. In an EMF+ picture two more bytes fill it up to whole
/// double words.
fn after_place(data: &[u8]) -> &[u8] {
    if !data.starts_with(&PLACEABLE_KEY) {
        return data;
    }
    let rest = data.get(PLACEABLE_SIZE..).unwrap_or_default();
    rest.strip_prefix(&[0, 0]).unwrap_or(rest)
}

/// Whether the data begins like a Windows metafile, with or without the header for its place.
pub(crate) fn is_wmf(data: &[u8]) -> bool {
    matches!(after_place(data), [1 | 2, 0, 9, 0, 0, 1 | 3, ..])
}

/// The records of a file: the number of each and its parameters.
struct Records<'a>(&'a [u8]);

impl<'a> Iterator for Records<'a> {
    type Item = (u16, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let mut bytes = Bytes::new(self.0);
        let (words, function) = (bytes.u32()?, bytes.u16()?);
        if words < 3 || function == 0 {
            return None;
        }
        let size = (words as usize).saturating_mul(2).min(self.0.len());
        let (record, rest) = self.0.split_at(size);
        self.0 = rest;
        Some((function, &record[6..]))
    }
}

/// What a file says about its place and its size.
#[derive(Debug, Default)]
struct Layout {
    /// The box and the units of an inch in the header for the place.
    place: Option<(Rect, f64)>,
    map_mode: Option<u32>,
    window_origin: Option<Point>,
    window_size: Option<Point>,
    view_origin: Option<Point>,
    view_size: Option<Point>,
    /// An enhanced metafile in the comments, with the same picture.
    enhanced: Vec<u8>,
    enhanced_size: usize,
}

impl Layout {
    fn read(data: &[u8]) -> Self {
        let mut layout = Self::default();
        if let Some(mut bytes) = data.strip_prefix(&PLACEABLE_KEY).map(Bytes::new) {
            layout.place = (|| {
                bytes.skip(2)?;
                let (left, top) = (bytes.short()?, bytes.short()?);
                let (right, bottom) = (bytes.short()?, bytes.short()?);
                let inch = f64::from(bytes.u16()?);
                Some((
                    Rect::new(left, top, right - left, bottom - top),
                    if inch > 0.0 { inch } else { 1440.0 },
                ))
            })();
        }
        for (function, parameters) in records(data) {
            let _ = layout.record(function, Bytes::new(parameters));
        }
        layout
    }

    fn record(&mut self, function: u16, mut bytes: Bytes<'_>) -> Option<()> {
        let value = match function {
            0x0103 => {
                self.map_mode.get_or_insert(u32::from(bytes.u16()?));
                return Some(());
            }
            0x0626 => return self.comment(bytes),
            0x020B => &mut self.window_origin,
            0x020C => &mut self.window_size,
            0x020D => &mut self.view_origin,
            0x020E => &mut self.view_size,
            _ => return Some(()),
        };
        let point = point(&mut bytes)?;
        let is_size = matches!(function, 0x020C | 0x020E);
        if value.is_none() && !(is_size && (point.x == 0.0 || point.y == 0.0)) {
            *value = Some(point);
        }
        Some(())
    }

    /// A part of an enhanced metafile.
    fn comment(&mut self, mut bytes: Bytes<'_>) -> Option<()> {
        const COMMENT: u16 = 15;
        const ENHANCED: u32 = 1;
        if bytes.u16()? != COMMENT {
            return None;
        }
        bytes.skip(2)?;
        if bytes.take(4)? != b"WMFC" || bytes.u32()? != ENHANCED {
            return None;
        }
        // The version, the checksum, the flags and the number of parts.
        bytes.skip(14)?;
        let size = bytes.u32()? as usize;
        bytes.skip(4)?;
        self.enhanced_size = bytes.u32()? as usize;
        self.enhanced.extend_from_slice(bytes.take(size)?);
        Some(())
    }

    /// The part of the page that the picture shows.
    fn window(&self) -> Option<Rect> {
        if let Some((place, _)) = self
            .place
            .filter(|(place, _)| place.width != 0.0 && place.height != 0.0)
        {
            return Some(place);
        }
        let size = self.window_size?;
        let origin = self.window_origin.unwrap_or_default();
        Some(Rect::new(origin.x, origin.y, size.x, size.y))
    }

    /// The size of the picture that shows the window.
    fn size(&self, window: Rect) -> Size {
        if let Some((_, inch)) = self.place {
            let size = |length: f64| (length.abs() / inch * 96.0).clamp(0.1, LARGEST);
            return Size::new(size(window.width), size(window.height));
        }
        let unit = self
            .map_mode
            .and_then(units_per_millimeter)
            .map_or(1.0, |units| PER_MILLIMETER / units);
        let (width, height) = (window.width.abs() * unit, window.height.abs() * unit);
        let scale = (LARGEST_GUESS / width.max(height)).min(1.0);
        Size::new((width * scale).max(0.1), (height * scale).max(0.1))
    }
}

fn records(data: &[u8]) -> Records<'_> {
    Records(after_place(data).get(HEADER_SIZE..).unwrap_or_default())
}

/// Reads a Windows metafile, for a picture in `out`.
pub(crate) fn read(data: &[u8], fonts: &dyn FontMetrics, out: &mut Output) -> Option<Picture> {
    if !is_wmf(data) {
        return None;
    }
    let layout = Layout::read(data);
    if layout.enhanced_size > 0 && layout.enhanced.len() == layout.enhanced_size {
        if let Some(picture) = super::emf::read(&layout.enhanced, fonts, out) {
            return Some(enhanced(&layout, picture, out));
        }
    }
    let Some(window) = layout.window() else {
        // Nothing says what the picture shows: it is what is drawn.
        let side = Rect::new(0.0, 0.0, 1000.0, 1000.0);
        let unit = Size::new(side.width, side.height);
        let sketch = Output::new(data.len());
        let drawn = play(data, fonts, &layout, side, unit, Matrix::IDENTITY, sketch).bounds()?;
        if !(drawn.width > 0.0 && drawn.height > 0.0) {
            return None;
        }
        let scale = (LARGEST_GUESS / drawn.width.max(drawn.height)).min(1.0);
        let to_picture =
            Matrix::create_translation(-drawn.x, -drawn.y) * Matrix::create_scale(scale, scale);
        let output = play(data, fonts, &layout, side, unit, to_picture, out.inner());
        return Some(out.finish(output, Size::new(drawn.width * scale, drawn.height * scale)));
    };
    let size = layout.size(window);
    // A file with a viewport draws for a device of its own. The viewport is the picture.
    let origin = layout.view_origin.unwrap_or_default();
    let view = layout
        .view_size
        .unwrap_or(Point::new(size.width, size.height));
    let (left, top) = (
        origin.x.min(origin.x + view.x),
        origin.y.min(origin.y + view.y),
    );
    let to_picture = Matrix::create_translation(-left, -top)
        * Matrix::create_scale(size.width / view.x.abs(), size.height / view.y.abs());
    let output = play(data, fonts, &layout, window, size, to_picture, out.inner());
    Some(out.finish(output, size))
}

/// The picture of the enhanced metafile in the size of the other one.
fn enhanced(layout: &Layout, picture: Picture, out: &mut Output) -> Picture {
    let Some((place, _)) = layout
        .place
        .filter(|(place, _)| place.width != 0.0 && place.height != 0.0)
    else {
        return picture;
    };
    let size = layout.size(place);
    let (across, down) = (
        size.width / picture.size.width,
        size.height / picture.size.height,
    );
    if (across - 1.0).abs() < 1e-3 && (down - 1.0).abs() < 1e-3 {
        return picture;
    }
    let mut output = out.inner();
    let drawing = Drawing::Picture {
        picture: Rc::new(picture),
        matrix: Matrix::create_scale(across, down),
    };
    output.push(&Rc::new(Region::All), Mix::Cover, drawing);
    out.finish(output, size)
}

fn play(
    data: &[u8],
    fonts: &dyn FontMetrics,
    layout: &Layout,
    window: Rect,
    size: Size,
    to_picture: Matrix,
    output: Output,
) -> Output {
    let view = layout
        .view_size
        .unwrap_or(Point::new(size.width, size.height));
    let device = DeviceSize {
        pixels: Point::new(view.x.abs(), view.y.abs()),
        millimeters: Point::new(size.width / PER_MILLIMETER, size.height / PER_MILLIMETER),
    };
    let mut device = Device::new(fonts, output, device, to_picture, 1.0);
    device.state = State {
        map_mode: map_mode::ANISOTROPIC,
        window_origin: window.position(),
        window_size: Point::new(window.width, window.height),
        view_origin: layout.view_origin.unwrap_or_default(),
        view_size: view,
        ..State::default()
    };
    let mut reader = Reader {
        device,
        has_window: layout.place.is_some() || layout.window_size.is_some(),
        has_view: layout.view_size.is_some(),
    };
    for (function, parameters) in records(data) {
        // A record that is broken draws nothing.
        let _ = reader.record(function, parameters);
    }
    reader.device.out
}

struct Reader<'a> {
    device: Device<'a>,
    /// The file or its header gives the window a size.
    has_window: bool,
    has_view: bool,
}

/// A point, from y to x.
fn point(bytes: &mut Bytes<'_>) -> Option<Point> {
    let y = bytes.short()?;
    Some(Point::new(bytes.short()?, y))
}

/// Left, top, right and bottom, from the last to the first.
fn rect(bytes: &mut Bytes<'_>) -> Option<[f64; 4]> {
    let (right_bottom, left_top) = (point(bytes)?, point(bytes)?);
    Some([left_top.x, left_top.y, right_bottom.x, right_bottom.y])
}

fn points(bytes: &mut Bytes<'_>, count: usize) -> Option<Vec<Point>> {
    let count = bytes.count(u32::try_from(count).ok()?, 4)?;
    (0..count)
        .map(|_| Some(Point::new(bytes.short()?, bytes.short()?)))
        .collect()
}

/// A text with its length in front of it, filled up to an even size.
fn string<'a>(bytes: &mut Bytes<'a>, count: usize) -> Option<&'a [u8]> {
    let text = bytes.take(count)?;
    if count % 2 == 1 {
        // The last byte may be missing at the end of a file.
        let _ = bytes.skip(1);
    }
    Some(text)
}

/// The scans of a region as rectangles.
fn region(bytes: &mut Bytes<'_>) -> Option<Vec<Rect>> {
    bytes.skip(10)?;
    let count = bytes.u16()?;
    bytes.skip(10)?;
    let mut rects = Vec::new();
    for _ in 0..count {
        let (ends, top, bottom) = (bytes.u16()?, bytes.short()?, bytes.short()?);
        for _ in 0..ends / 2 {
            let (left, right) = (bytes.short()?, bytes.short()?);
            rects.push(Rect::new(
                left,
                top,
                (right - left).max(0.0),
                (bottom - top).max(0.0),
            ));
        }
        bytes.skip(2)?;
    }
    Some(rects)
}

impl Reader<'_> {
    fn record(&mut self, function: u16, parameters: &[u8]) -> Option<()> {
        let mut bytes = Bytes::new(parameters);
        let device = &mut self.device;
        let state = &mut device.state;
        match function {
            0x0102 => state.is_opaque = bytes.u16()? != 1,
            0x0103 => {
                let (mut mode, size) = (u32::from(bytes.u16()?), device.size);
                if mode == map_mode::TEXT && self.has_window
                    || mode == map_mode::ISOTROPIC && !self.has_view
                {
                    // The program that draws the picture chooses its size.
                    mode = map_mode::ANISOTROPIC;
                }
                state.set_map_mode(mode, size);
            }
            0x0104 => state.mix = u32::from(bytes.u16()?),
            0x0106 => state.winding = bytes.u16()? == 2,
            0x0108 => state.char_extra = bytes.short()?,
            0x0127 => device.restore(i32::from(bytes.i16()?)),
            0x001E => device.save(),
            0x012A => {
                let rects = self.region(bytes.u16()?)?;
                self.device.invert_region(&rects);
            }
            0x012B => {
                let rects = self.region(bytes.u16()?)?;
                let brush = self.device.state.brush.clone();
                self.device.fill_region(&rects, &brush);
            }
            0x012C => {
                let number = bytes.u16()?;
                match self.region(number) {
                    Some(rects) => self.device.select(Object::Region(rects)),
                    None if number == 0 => self.device.select_clip(None),
                    None => {}
                }
            }
            0x012D | 0x0234 => device.select_number(u32::from(bytes.u16()?)),
            0x012E => state.text_align = u32::from(bytes.u16()?),
            0x01F0 => device.objects.remove(u32::from(bytes.u16()?)),
            0x0201 => device.state.back_color = device.color(bytes.u32()?),
            0x0209 => device.state.text_color = device.color(bytes.u32()?),
            0x020A => {
                let (count, extra) = (bytes.short()?, bytes.short()?);
                state.space_extra = if count != 0.0 { extra / count } else { 0.0 };
            }
            0x020B => state.window_origin = point(&mut bytes)?,
            0x020C => {
                let size = point(&mut bytes)?;
                state.set_window_size(size.x, size.y);
            }
            0x020D => state.view_origin = point(&mut bytes)?,
            0x020E => {
                let size = point(&mut bytes)?;
                state.set_view_size(size.x, size.y);
            }
            0x020F => state.window_origin += point(&mut bytes)?,
            0x0211 => state.view_origin += point(&mut bytes)?,
            0x0410 | 0x0412 => {
                let (yd, yn, xd, xn) = (
                    bytes.short()?,
                    bytes.short()?,
                    bytes.short()?,
                    bytes.short()?,
                );
                let size = if function == 0x0410 {
                    &mut state.window_size
                } else {
                    &mut state.view_size
                };
                *size = State::scaled(*size, [xn, xd, yn, yd])?;
            }
            0x0213 => device.line_to(point(&mut bytes)?),
            0x0214 => device.move_to(point(&mut bytes)?),
            0x0220 => {
                let by = point(&mut bytes)?;
                device.move_clip(by.x, by.y);
            }
            0x0228 | 0x0429 => {
                let (rects, brush) = (self.region(bytes.u16()?)?, u32::from(bytes.u16()?));
                let device = &mut self.device;
                let brush = device.brush(brush)?;
                if function == 0x0228 {
                    device.fill_region(&rects, &brush);
                } else {
                    let size = point(&mut bytes)?;
                    device.frame_region(&rects, &brush, size.x, size.y);
                }
            }
            0x0324 | 0x0325 => {
                let count = usize::try_from(bytes.i16()?).ok()?;
                let points = points(&mut bytes, count)?;
                device.polygon(&points, function == 0x0324);
            }
            0x0538 => {
                let count = bytes.u16()?;
                let counts: Vec<_> = (0..count).map(|_| bytes.u16()).collect::<Option<_>>()?;
                let mut outline = Outline::new();
                for count in counts {
                    outline.add_polygon(&points(&mut bytes, usize::from(count))?, true);
                }
                device.shape(outline, true);
            }
            0x0415 | 0x0416 => {
                let [left, top, right, bottom] = rect(&mut bytes)?;
                let how = if function == 0x0415 {
                    Combine::Exclude
                } else {
                    Combine::Intersect
                };
                device.clip_to_rect(how, left, top, right, bottom);
            }
            0x0418 => device.ellipse(rect(&mut bytes)?),
            0x041B => device.rectangle(rect(&mut bytes)?),
            0x061C => {
                let corner = point(&mut bytes)?;
                device.round_rectangle(rect(&mut bytes)?, corner.x, corner.y);
            }
            0x0817 | 0x081A | 0x0830 => {
                let kind = match function {
                    0x0817 => ArcKind::Arc,
                    0x081A => ArcKind::Pie,
                    _ => ArcKind::Chord,
                };
                let (end, start) = (point(&mut bytes)?, point(&mut bytes)?);
                device.arc(kind, rect(&mut bytes)?, start, end);
            }
            0x041F => {
                let color = device.color(bytes.u32()?);
                device.set_pixel(point(&mut bytes)?, color);
            }
            0x0521 => {
                let count = usize::try_from(bytes.i16()?).ok()?;
                let text = string(&mut bytes, count)?;
                let units = crate::codepage::decode(state.font.charset, text).units;
                let at = point(&mut bytes)?;
                device.text(TextRecord {
                    at,
                    units,
                    is_upright: true,
                    ..TextRecord::default()
                });
            }
            0x0A32 => self.ext_text_out(bytes)?,
            0x02FA..=0x02FC | 0x00F7 | 0x0142 | 0x01F9 | 0x06FF => {
                // Each object takes a number, also one that is broken.
                let object = self.object(function, bytes).unwrap_or(Object::Other);
                self.device.objects.add(object);
            }
            0x0037 => {
                // The palette changes that is selected.
                let (start, count) = (usize::from(bytes.u16()?), u32::from(bytes.u16()?));
                let colors = super::emf::palette(&mut bytes, count)?;
                let known = Rc::make_mut(&mut state.palette);
                known
                    .iter_mut()
                    .skip(start)
                    .zip(colors)
                    .for_each(|(slot, color)| *slot = color);
            }
            0x061D => {
                let operation = bytes.u32()?;
                let (size, at) = (point(&mut bytes)?, point(&mut bytes)?);
                let target = device.target(at.x, at.y, size.x, size.y);
                device.pattern_blit(target, (operation >> 16) as u8);
            }
            0x0922 | 0x0940 | 0x0B23 | 0x0B41 => self.blit(function, parameters.len(), bytes)?,
            0x0D33 => {
                let usage = u32::from(bytes.u16()?);
                let (count, first) = (u32::from(bytes.u16()?), u32::from(bytes.u16()?));
                let (from, size, at) = (point(&mut bytes)?, point(&mut bytes)?, point(&mut bytes)?);
                let dib = Dib::packed(bytes.rest(), usage, &state.palette)?;
                device.bits_to_device(dib, at, [from.x, from.y, size.x, size.y], first, count)?;
            }
            0x0F43 => {
                let (operation, usage) = (bytes.u32()?, u32::from(bytes.u16()?));
                let (part, from) = (point(&mut bytes)?, point(&mut bytes)?);
                let (size, at) = (point(&mut bytes)?, point(&mut bytes)?);
                let dib = Dib::packed(bytes.rest(), usage, &state.palette)?;
                device.stretch_bits(&dib, operation, [from.x, from.y, part.x, part.y], at, size)?;
            }
            _ => {}
        }
        Some(())
    }

    fn region(&self, number: u16) -> Option<Rc<Vec<Rect>>> {
        match self.device.objects.get(u32::from(number))? {
            Object::Region(rects) => Some(Rc::clone(rects)),
            _ => None,
        }
    }

    fn ext_text_out(&mut self, mut bytes: Bytes<'_>) -> Option<()> {
        let at = point(&mut bytes)?;
        let count = usize::try_from(bytes.i16()?).ok()?;
        let options = u32::from(bytes.u16()?) & !option::GLYPH_INDEX;
        let rect = if options & (option::OPAQUE | option::CLIPPED) != 0 {
            [
                bytes.short()?,
                bytes.short()?,
                bytes.short()?,
                bytes.short()?,
            ]
        } else {
            [0.0; 4]
        };
        let decoded =
            crate::codepage::decode(self.device.state.font.charset, string(&mut bytes, count)?);
        let advances = (count > 0 && bytes.remaining() >= count * 2).then(|| {
            let advances = (0..count)
                .filter_map(|_| bytes.short())
                .map(|x| Point::new(x, 0.0))
                .collect();
            super::text::for_units(advances, Some(&decoded.starts))
        });
        self.device.text(TextRecord {
            at,
            units: decoded.units,
            options,
            rect,
            advances,
            is_upright: true,
        });
        Some(())
    }

    fn object(&mut self, function: u16, mut bytes: Bytes<'_>) -> Option<Object> {
        let device = &mut self.device;
        Some(match function {
            0x02FA => {
                let (style, width) = (u32::from(bytes.u16()?), bytes.short()?);
                bytes.skip(2)?;
                let color = device.color(bytes.u32()?);
                Object::Pen(Rc::new(Pen::simple(style, width, color)))
            }
            0x02FB => {
                let (height, width) = (bytes.short()?, bytes.short()?);
                let escapement = bytes.short()?;
                bytes.skip(2)?;
                let weight = i32::from(bytes.i16()?);
                let flags = [bytes.u8()?, bytes.u8()?, bytes.u8()?, bytes.u8()?];
                bytes.skip(4)?;
                let name = bytes.rest();
                let end = name
                    .iter()
                    .position(|byte| *byte == 0)
                    .unwrap_or(name.len())
                    .min(32);
                let charset = if flags[3] == crate::codepage::SYMBOL_CHARSET {
                    0
                } else {
                    flags[3]
                };
                let name = until_zero(&crate::codepage::decode(charset, &name[..end]).units);
                font_object(
                    FontRecord {
                        height,
                        width,
                        escapement,
                        weight,
                        flags,
                    },
                    &name,
                )
            }
            0x02FC => {
                let (style, color, hatch) = (bytes.u16()?, bytes.u32()?, bytes.u16()?);
                let color = device.color(color);
                Object::Brush(match style {
                    0 => Brush::Solid(color),
                    2 => Brush::Hatched(u32::from(hatch).min(5), color),
                    _ => Brush::Null,
                })
            }
            0x00F7 => {
                bytes.skip(2)?;
                let count = u32::from(bytes.u16()?);
                Object::Palette(Rc::new(super::emf::palette(&mut bytes, count)?))
            }
            0x0142 => {
                const PATTERN: u16 = 3;
                let (style, usage) = (bytes.u16()?, u32::from(bytes.u16()?));
                let dib = Dib::packed(bytes.rest(), usage, &device.state.palette)?;
                let is_mono = style == PATTERN && dib.is_mono();
                Object::Brush(device.pattern_brush(dib, is_mono)?)
            }
            0x01F9 => {
                // The bitmap is there with a pointer and what is reserved behind its header.
                let colors = (
                    BLACK,
                    Color {
                        a: 0,
                        r: 0,
                        g: 0,
                        b: 0,
                    },
                );
                let pixels = device_bitmap(&mut bytes, 22, colors, &mut device.out.pixels)?;
                Object::Brush(Brush::Mono(Rc::new(Image::Pixels(pixels))))
            }
            _ => Object::Region(Rc::new(region(&mut bytes)?)),
        })
    }

    /// The bitmaps with a raster operation: in their size or in another one, of a device or not.
    fn blit(&mut self, function: u16, length: usize, mut bytes: Bytes<'_>) -> Option<()> {
        let device = &mut self.device;
        let is_stretched = matches!(function, 0x0B23 | 0x0B41);
        // Without a bitmap there is a value more, and the number of the record says its size.
        let has_bitmap = length != usize::from(function >> 8) * 2;
        let code = (bytes.u32()? >> 16) as u8;
        let part_size = if is_stretched {
            Some(point(&mut bytes)?)
        } else {
            None
        };
        let from = point(&mut bytes)?;
        if !has_bitmap {
            bytes.skip(2)?;
        }
        let (size, at) = (point(&mut bytes)?, point(&mut bytes)?);
        let target = device.target(at.x, at.y, size.x, size.y);
        if !has_bitmap {
            device.pattern_blit(target, code);
            return Some(());
        }
        let image = if matches!(function, 0x0940 | 0x0B41) {
            let mut dib = Dib::packed(bytes.rest(), 0, &device.state.palette)?;
            device.color_mono(&mut dib);
            dib.decode(&mut device.out.pixels)?
        } else {
            let colors = (device.state.text_color, device.state.back_color);
            Image::Pixels(device_bitmap(
                &mut bytes,
                0,
                colors,
                &mut device.out.pixels,
            )?)
        };
        let part = part_size.unwrap_or(size);
        let part = Part {
            x: from.x,
            y: from.y,
            width: part.x,
            height: part.y,
        };
        device.blit(&Rc::new(image), part, target, code, None);
        Some(())
    }
}
