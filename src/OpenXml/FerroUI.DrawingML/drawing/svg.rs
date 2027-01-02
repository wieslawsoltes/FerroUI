//! Scenes as SVG files.
//!
//! Letters are written as their outlines, so a file looks the same where its fonts are not
//! installed; their text is a label of the outlines. What SVG viewers do not draw alike, such as
//! soft shadows, is a picture, as in a PDF file.

use super::scene::{DrawCommand, Group, Scene};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_rendering_contracts::media::imaging::{Bitmap, BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_rendering_contracts::media::{
    Color, FillRule, GeometryPath, GeometryPathSegment, GlyphRun, IBrush, IPen, PenLineCap, PenLineJoin,
};
use ferroui_rendering_contracts::platform::{IGeometryImpl, IPlatformRenderInterface};
use std::fmt::Write;
use std::rc::Rc;

/// A number with as many digits as are seen.
struct Number(f64);

impl std::fmt::Display for Number {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = format!("{:.3}", self.0);
        let text = text.trim_end_matches('0').trim_end_matches('.');
        f.write_str(if text == "-0" { "0" } else { text })
    }
}

/// One of a matrix, which needs more digits.
struct Factor(f64);

impl std::fmt::Display for Factor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = format!("{:.6}", self.0);
        let text = text.trim_end_matches('0').trim_end_matches('.');
        f.write_str(if text == "-0" { "0" } else { text })
    }
}

/// Text for a value between quotation marks.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            character if character.is_control() => out.push(' '),
            character => out.push(character),
        }
    }
    out
}

fn base64(data: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for bytes in data.chunks(3) {
        let all = bytes.iter().enumerate().fold(0u32, |all, (index, byte)| all | u32::from(*byte) << (16 - 8 * index));
        for digit in 0..4 {
            let value = (all >> (18 - 6 * digit) & 63) as usize;
            out.push(if digit <= bytes.len() { char::from(DIGITS[value]) } else { '=' });
        }
    }
    out
}

fn path_data(path: &GeometryPath) -> String {
    let mut out = String::new();
    // Writing to a string does not fail.
    let mut add = |letter: char, points: &[Point]| {
        out.push(letter);
        for (index, point) in points.iter().enumerate() {
            let gap = if index > 0 { " " } else { "" };
            let _ = write!(out, "{gap}{},{}", Number(point.x), Number(point.y));
        }
    };
    for segment in &path.segments {
        match segment {
            GeometryPathSegment::MoveTo(point) => add('M', &[*point]),
            GeometryPathSegment::LineTo(point) => add('L', &[*point]),
            GeometryPathSegment::QuadraticTo { control, point } => add('Q', &[*control, *point]),
            GeometryPathSegment::CubicTo { control1, control2, point } => add('C', &[*control1, *control2, *point]),
            GeometryPathSegment::Close => add('Z', &[]),
        }
    }
    out
}

/// The name of a color, and its opacity where it has one.
fn paint(name: &str, color: Color, opacity: f64) -> String {
    let mut out = format!(r##" {name}="#{:02x}{:02x}{:02x}""##, color.r, color.g, color.b);
    let opacity = f64::from(color.a) / 255.0 * opacity;
    if opacity < 1.0 {
        let _ = write!(out, r#" {name}-opacity="{}""#, Number(opacity));
    }
    out
}

struct Writer<'a> {
    render: &'a dyn IPlatformRenderInterface,
    definitions: String,
    body: String,
    count: usize,
    /// The pictures that are written already, and what they are called.
    pictures: Vec<(Rc<Bitmap>, usize)>,
}

impl Scene {
    /// The scene as an SVG file of a size. Parts that SVG cannot have become pictures with `scale`
    /// pixels for each unit.
    pub fn to_svg(&self, size: Size, back: Option<Color>, scale: f64, render: &dyn IPlatformRenderInterface) -> String {
        let mut writer =
            Writer { render, definitions: String::new(), body: String::new(), count: 0, pictures: Vec::new() };
        writer.scene(&self.for_print(Rect::from_size(size), scale, render));
        let (width, height) = (Number(size.width), Number(size.height));
        let mut out = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}" height="{height}" viewBox="0 0 {width} {height}" overflow="hidden">"#
        );
        if !writer.definitions.is_empty() {
            let _ = write!(out, "<defs>{}</defs>", writer.definitions);
        }
        if let Some(back) = back {
            let _ = write!(out, r#"<rect width="{width}" height="{height}"{}/>"#, paint("fill", back, 1.0));
        }
        out.push_str(&writer.body);
        out.push_str("</svg>");
        out
    }
}

impl Writer<'_> {
    fn next(&mut self) -> usize {
        self.count += 1;
        self.count
    }

    fn scene(&mut self, scene: &Scene) {
        for command in scene.commands() {
            match command {
                DrawCommand::Geometry { geometry, brush, pen } => {
                    self.geometry(&**geometry, brush.as_ref(), pen.as_ref())
                }
                DrawCommand::Image { bitmap, opacity, source, target } => {
                    self.image(bitmap, *opacity, *source, *target)
                }
                DrawCommand::Glyphs { brush, source: Some(source), .. } => self.glyphs(source, brush),
                DrawCommand::Glyphs { source: None, .. } => {}
                DrawCommand::Group(group) => self.group(group),
            }
        }
    }

    /// The attributes that paint with a brush; a gradient becomes a definition.
    fn brush(&mut self, name: &str, brush: &dyn IBrush, bounds: Rect) -> String {
        let opacity = brush.opacity().clamp(0.0, 1.0);
        if let Some(solid) = brush.as_solid_color_brush() {
            return paint(name, solid.color(), opacity);
        }
        let Some(gradient) = brush.as_gradient_brush() else { return format!(r#" {name}="none""#) };
        let id = self.next();
        let end = if let Some(linear) = brush.as_linear_gradient_brush() {
            let (start, end) = (linear.start_point().to_pixels_rect(bounds), linear.end_point().to_pixels_rect(bounds));
            let _ = write!(
                self.definitions,
                r#"<linearGradient id="g{id}" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}">"#,
                Number(start.x),
                Number(start.y),
                Number(end.x),
                Number(end.y)
            );
            "</linearGradient>"
        } else if let Some(radial) = brush.as_radial_gradient_brush() {
            let center = radial.center().to_pixels_rect(bounds);
            let origin = radial.gradient_origin().to_pixels_rect(bounds);
            let (width, height) = (radial.radius_x().to_value(bounds.width), radial.radius_y().to_value(bounds.height));
            let (width, height) = (width.max(1e-6), height.max(1e-6));
            // A circle that is made as wide and as high as the gradient.
            let _ = write!(
                self.definitions,
                r#"<radialGradient id="g{id}" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" fx="{}" fy="{}" gradientTransform="matrix({} 0 0 {} {} {})">"#,
                Factor((origin.x - center.x) / width),
                Factor((origin.y - center.y) / height),
                Factor(width),
                Factor(height),
                Factor(center.x),
                Factor(center.y)
            );
            "</radialGradient>"
        } else {
            return format!(r#" {name}="none""#);
        };
        for stop in gradient.gradient_stops().iter() {
            let (offset, color) = (Factor(stop.offset().clamp(0.0, 1.0)), paint("stop-color", stop.color(), 1.0));
            // The opacity of a stop has a name that is not made of the one of its color.
            let color = color.replace("stop-color-opacity", "stop-opacity");
            let _ = write!(self.definitions, r#"<stop offset="{offset}"{color}/>"#);
        }
        self.definitions.push_str(end);
        let opacity = if opacity < 1.0 { format!(r#" {name}-opacity="{}""#, Number(opacity)) } else { String::new() };
        format!(r##" {name}="url(#g{id})"{opacity}"##)
    }

    fn pen(&mut self, pen: &dyn IPen, bounds: Rect) -> Option<String> {
        let brush = pen.brush().filter(|_| pen.thickness() > 0.0)?;
        let mut out = self.brush("stroke", &*brush, bounds);
        let width = pen.thickness();
        let _ = write!(out, r#" stroke-width="{}""#, Number(width));
        match pen.line_cap() {
            PenLineCap::Round => out.push_str(r#" stroke-linecap="round""#),
            PenLineCap::Square => out.push_str(r#" stroke-linecap="square""#),
            _ => {}
        }
        match pen.line_join() {
            PenLineJoin::Round => out.push_str(r#" stroke-linejoin="round""#),
            PenLineJoin::Bevel => out.push_str(r#" stroke-linejoin="bevel""#),
            _ => {
                let _ = write!(out, r#" stroke-miterlimit="{}""#, Number(pen.miter_limit().max(1.0)));
            }
        }
        if let Some((style, dashes)) = pen.dash_style().and_then(|style| Some((style.clone(), style.dashes()?))) {
            if !dashes.is_empty() {
                let dashes: Vec<String> = dashes.iter().map(|dash| Number(dash * width).to_string()).collect();
                let _ = write!(out, r#" stroke-dasharray="{}""#, dashes.join(" "));
                if style.offset() != 0.0 {
                    let _ = write!(out, r#" stroke-dashoffset="{}""#, Number(style.offset() * width));
                }
            }
        }
        Some(out)
    }

    fn path(&mut self, path: &GeometryPath, attributes: &str) {
        if path.segments.is_empty() {
            return;
        }
        let rule = if path.fill_rule == FillRule::EvenOdd { r#" fill-rule="evenodd""# } else { "" };
        let _ = write!(self.body, r#"<path d="{}"{rule}{attributes}/>"#, path_data(path));
    }

    fn geometry(&mut self, geometry: &dyn IGeometryImpl, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>) {
        let Some(data) = geometry.try_get_path_data() else { return };
        let bounds = geometry.bounds();
        let fill = brush.map(|brush| self.brush("fill", &**brush, bounds));
        let stroke = pen.and_then(|pen| self.pen(&**pen, bounds));
        match (fill, stroke) {
            // Most shapes have one path for both.
            (Some(fill), Some(stroke)) if data.fill == data.stroke => {
                if let Some(path) = &data.fill {
                    self.path(path, &format!("{fill}{stroke}"));
                }
            }
            (fill, stroke) => {
                if let Some((path, fill)) = data.fill.as_ref().zip(fill) {
                    self.path(path, &fill);
                }
                if let Some((path, stroke)) = data.stroke.as_ref().zip(stroke) {
                    self.path(path, &format!(r#" fill="none"{stroke}"#));
                }
            }
        }
    }

    fn glyphs(&mut self, run: &Rc<GlyphRun>, brush: &Rc<dyn IBrush>) {
        let outlines = self.render.build_glyph_run_geometry(run);
        let Some(path) = outlines.try_get_path_data().and_then(|data| data.fill) else { return };
        let mut attributes = self.brush("fill", &**brush, run.bounds());
        let text = String::from_utf16_lossy(run.characters().span());
        if !text.trim().is_empty() {
            let _ = write!(attributes, r#" role="img" aria-label="{}""#, escaped(&text));
        }
        self.path(&path, &attributes);
    }

    /// A picture, which is in the file once.
    fn picture(&mut self, bitmap: &Rc<Bitmap>) -> Option<usize> {
        if let Some((_, known)) = self.pictures.iter().find(|(known, _)| Rc::ptr_eq(known, bitmap)) {
            return Some(*known);
        }
        let mut data = Vec::new();
        bitmap.save(&mut data, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default())).ok()?;
        let (id, size) = (self.next(), bitmap.pixel_size());
        let _ = write!(
            self.definitions,
            r#"<image id="i{id}" width="{}" height="{}" preserveAspectRatio="none" xlink:href="data:image/png;base64,{}"/>"#,
            size.width,
            size.height,
            base64(&data)
        );
        self.pictures.push((Rc::clone(bitmap), id));
        Some(id)
    }

    fn image(&mut self, bitmap: &Rc<Bitmap>, opacity: f64, source: Rect, target: Rect) {
        if source.width <= 0.0 || source.height <= 0.0 {
            return;
        }
        let Some(id) = self.picture(bitmap) else { return };
        let (x, y) = (target.width / source.width, target.height / source.height);
        let place = format!(
            "matrix({} 0 0 {} {} {})",
            Factor(x),
            Factor(y),
            Factor(target.x - source.x * x),
            Factor(target.y - source.y * y)
        );
        let opacity = if opacity < 1.0 { format!(r#" opacity="{}""#, Number(opacity)) } else { String::new() };
        let size = bitmap.pixel_size();
        let is_whole = source == Rect::new(0.0, 0.0, f64::from(size.width), f64::from(size.height));
        if is_whole {
            let _ = write!(self.body, r##"<use xlink:href="#i{id}" transform="{place}"{opacity}/>"##);
            return;
        }
        // The part that is seen is cut out before the picture is made as large as its place.
        let clip = self.next();
        let _ = write!(
            self.definitions,
            r#"<clipPath id="c{clip}"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath>"#,
            Number(source.x),
            Number(source.y),
            Number(source.width),
            Number(source.height)
        );
        let _ = write!(
            self.body,
            r##"<g transform="{place}" clip-path="url(#c{clip})"{opacity}><use xlink:href="#i{id}"/></g>"##
        );
    }

    fn group(&mut self, group: &Group) {
        let mut attributes = String::new();
        if let Some(Matrix { m11, m12, m21, m22, m31, m32, .. }) = group.transform {
            let [a, b, c, d, e, f] = [m11, m12, m21, m22, m31, m32].map(Factor);
            let _ = write!(attributes, r#" transform="matrix({a} {b} {c} {d} {e} {f})""#);
        }
        if let Some(path) = group.clip.as_ref().and_then(|clip| clip.try_get_path_data()?.fill) {
            let id = self.next();
            let rule = if path.fill_rule == FillRule::EvenOdd { r#" clip-rule="evenodd""# } else { "" };
            let _ =
                write!(self.definitions, r#"<clipPath id="c{id}"><path d="{}"{rule}/></clipPath>"#, path_data(&path));
            let _ = write!(attributes, r##" clip-path="url(#c{id})""##);
        }
        let mut opacity = group.layer.map_or(1.0, |layer| layer.opacity);
        // The masks that are left are of one color.
        if let Some(solid) = group.mask.as_ref().and_then(|(mask, _)| mask.as_solid_color_brush()) {
            opacity *= f64::from(solid.color().a) / 255.0 * solid.opacity();
        }
        if opacity < 1.0 {
            let _ = write!(attributes, r#" opacity="{}""#, Number(opacity));
        }
        if attributes.is_empty() {
            return self.scene(&group.content);
        }
        let _ = write!(self.body, "<g{attributes}>");
        self.scene(&group.content);
        self.body.push_str("</g>");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_bytes_are_short() {
        assert_eq!([1.0, 0.125, -0.0001, 20.5].map(|number| Number(number).to_string()), ["1", "0.125", "0", "20.5"]);
        assert_eq!([&b"M"[..], b"Ma", b"Man"].map(base64), ["TQ==", "TWE=", "TWFu"]);
        assert_eq!(escaped("a<b & \"c\"\u{1}"), "a&lt;b &amp; &quot;c&quot; ");
    }
}
