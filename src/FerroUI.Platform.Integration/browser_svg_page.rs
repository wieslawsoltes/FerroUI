//! A recorded page as SVG (#1892): the vector form of a page in the print-only document of the
//! browser. Paths, gradients, clips, opacity, opacity masks and images map to their SVG
//! counterparts; text runs are written as the outlines of their glyphs, which the browser prints
//! as vectors. A page the writer cannot express (a text run without outlines, an image it cannot
//! encode) is an error, and the provider prints that page as an image instead.

use ferroui_base::media::{
    Color, FillRule, GeometryPath, GeometryPathSegment, GradientSpreadMethod, PenLineCap, PenLineJoin,
};
use ferroui_base::{Matrix, Point, Rect};
use ferroui_printing::{PageBrush, PageCommand, PageGlyphRun, PageGroup, PageImageData, PagePen, RecordedPage};
use std::fmt::Write;

/// What the writer needs from the platform: the outlines of a text run in the coordinates of the
/// page commands (its origin included), and the PNG of an image.
pub(crate) struct SvgResources<'a> {
    pub glyph_outline: &'a dyn Fn(&PageGlyphRun) -> Option<GeometryPath>,
    pub encode_png: &'a dyn Fn(&PageImageData) -> Option<Vec<u8>>,
    /// Writes what it can and leaves the rest out, as the PDF writer does, instead of refusing
    /// the page: for a page that cannot be printed as an image either.
    pub lenient: bool,
}

/// Why a page cannot be written as SVG.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SvgUnsupported {
    /// What the recording left out (an effect, a custom drawing, a 3D scene).
    Recording,
    /// A text run whose glyphs have no outlines (bitmap or color glyphs).
    GlyphOutlines,
    /// An image that could not be encoded.
    Image,
}

/// The name of a blend mode in style sheets: `color-dodge` for `ColorDodge`.
fn css_name(name: &str) -> String {
    let mut out = String::new();
    for letter in name.chars() {
        if letter.is_ascii_uppercase() && !out.is_empty() {
            out.push('-');
        }
        out.push(letter.to_ascii_lowercase());
    }
    out
}

struct SvgWriter<'a> {
    resources: &'a SvgResources<'a>,
    defs: String,
    body: String,
    next_id: usize,
}

/// Writes `page` as an SVG document of its size in DIPs (`viewBox`), filling its container.
pub(crate) fn write_svg_page(page: &RecordedPage, resources: &SvgResources<'_>) -> Result<String, SvgUnsupported> {
    if !page.is_complete() && !resources.lenient {
        return Err(SvgUnsupported::Recording);
    }
    let mut writer = SvgWriter { resources, defs: String::new(), body: String::new(), next_id: 0 };
    for command in &page.commands {
        writer.command(command)?;
    }
    let (width, height) = (number(page.page_size.width), number(page.page_size.height));
    let mut svg = String::with_capacity(writer.defs.len() + writer.body.len() + 256);
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100%\" height=\"100%\" viewBox=\"0 0 {width} {height}\" \
         preserveAspectRatio=\"none\">"
    );
    if !writer.defs.is_empty() {
        svg.push_str("<defs>");
        svg.push_str(&writer.defs);
        svg.push_str("</defs>");
    }
    svg.push_str(&writer.body);
    svg.push_str("</svg>");
    Ok(svg)
}

impl SvgWriter<'_> {
    fn id(&mut self, prefix: &str) -> String {
        self.next_id += 1;
        format!("{prefix}{}", self.next_id)
    }

    fn command(&mut self, command: &PageCommand) -> Result<(), SvgUnsupported> {
        match command {
            PageCommand::Group(group) => self.group(group)?,
            PageCommand::Fill { path, brush } => {
                if path.segments.is_empty() || brush.is_transparent() {
                    return Ok(());
                }
                let paint = self.paint(brush, "fill");
                let _ = write!(
                    self.body,
                    "<path d=\"{}\" fill-rule=\"{}\"{paint}/>",
                    path_data(path),
                    fill_rule(path.fill_rule)
                );
            }
            PageCommand::Stroke { path, pen } => {
                if path.segments.is_empty() || pen.brush.is_transparent() || pen.thickness <= 0.0 {
                    return Ok(());
                }
                let paint = self.paint(&pen.brush, "stroke");
                let _ = write!(self.body, "<path d=\"{}\" fill=\"none\"{paint}{}/>", path_data(path), pen_attributes(pen));
            }
            PageCommand::Glyphs(run) => {
                if run.glyphs.is_empty() || run.brush.is_transparent() {
                    return Ok(());
                }
                let outline = match (self.resources.glyph_outline)(run) {
                    Some(outline) => outline,
                    None if self.resources.lenient => return Ok(()),
                    None => return Err(SvgUnsupported::GlyphOutlines),
                };
                if outline.segments.is_empty() {
                    // Spaces only.
                    return Ok(());
                }
                let paint = self.paint(&run.brush, "fill");
                let _ = write!(
                    self.body,
                    "<path d=\"{}\" fill-rule=\"{}\"{paint}/>",
                    path_data(&outline),
                    fill_rule(outline.fill_rule)
                );
            }
            PageCommand::Image { image, opacity, source_rect, dest_rect } => {
                self.image(image, *opacity, *source_rect, *dest_rect)?;
            }
        }
        Ok(())
    }

    fn group(&mut self, group: &PageGroup) -> Result<(), SvgUnsupported> {
        let mut attributes = String::new();
        if group.transform != Matrix::IDENTITY {
            let _ = write!(attributes, " transform=\"{}\"", transform(&group.transform));
        }
        if group.opacity < 1.0 {
            let _ = write!(attributes, " opacity=\"{}\"", number(group.opacity.clamp(0.0, 1.0)));
        }
        if let Some(blend) = group.blend_name() {
            let _ = write!(attributes, " style=\"mix-blend-mode:{}\"", css_name(blend));
        }
        if let Some(clip) = &group.clip {
            let id = self.id("c");
            let _ = write!(
                self.defs,
                "<clipPath id=\"{id}\" clipPathUnits=\"userSpaceOnUse\"><path d=\"{}\" clip-rule=\"{}\"/></clipPath>",
                path_data(&clip.path),
                fill_rule(clip.path.fill_rule)
            );
            let _ = write!(attributes, " clip-path=\"url(#{id})\"");
        }
        if let Some((brush, bounds)) = &group.opacity_mask {
            let id = self.id("m");
            let paint = self.paint(brush, "fill");
            let _ = write!(
                self.defs,
                "<mask id=\"{id}\" maskUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" style=\"mask-type:alpha\">\
                 <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{paint}/></mask>",
                number(bounds.x),
                number(bounds.y),
                number(bounds.width),
                number(bounds.height),
                number(bounds.x),
                number(bounds.y),
                number(bounds.width),
                number(bounds.height),
            );
            let _ = write!(attributes, " mask=\"url(#{id})\"");
        }
        if group.opacity <= 0.0 {
            return Ok(());
        }
        let _ = write!(self.body, "<g{attributes}>");
        for child in &group.children {
            self.command(child)?;
        }
        self.body.push_str("</g>");
        Ok(())
    }

    /// The attributes that paint with `brush` as `property` (`fill` or `stroke`); a gradient goes
    /// into the definitions.
    fn paint(&mut self, brush: &PageBrush, property: &str) -> String {
        match brush {
            PageBrush::Solid(color) => color_attributes(property, *color),
            PageBrush::LinearGradient { start, end, stops, spread } => {
                let id = self.id("g");
                let _ = write!(
                    self.defs,
                    "<linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" spreadMethod=\"{}\">",
                    number(start.x),
                    number(start.y),
                    number(end.x),
                    number(end.y),
                    spread_method(*spread)
                );
                write_stops(&mut self.defs, stops);
                self.defs.push_str("</linearGradient>");
                format!(" {property}=\"url(#{id})\"")
            }
            PageBrush::RadialGradient { center, origin, radius_x, radius_y, stops, spread } => {
                let id = self.id("g");
                // SVG's radius is circular: the ellipse is a circle of the horizontal radius scaled
                // vertically about the center, so the focus moves by the inverse scale.
                let radius_x = radius_x.max(f64::EPSILON);
                let scale_y = radius_y / radius_x;
                let focus_y = if scale_y.abs() > f64::EPSILON { center.y + (origin.y - center.y) / scale_y } else { center.y };
                let _ = write!(
                    self.defs,
                    "<radialGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"{}\" cy=\"{}\" r=\"{}\" fx=\"{}\" fy=\"{}\" spreadMethod=\"{}\"",
                    number(center.x),
                    number(center.y),
                    number(radius_x),
                    number(origin.x),
                    number(focus_y),
                    spread_method(*spread)
                );
                if (scale_y - 1.0).abs() > 1e-9 {
                    let _ = write!(
                        self.defs,
                        " gradientTransform=\"matrix(1 0 0 {} 0 {})\"",
                        number(scale_y),
                        number(center.y - center.y * scale_y)
                    );
                }
                self.defs.push('>');
                write_stops(&mut self.defs, stops);
                self.defs.push_str("</radialGradient>");
                format!(" {property}=\"url(#{id})\"")
            }
        }
    }

    fn image(&mut self, image: &PageImageData, opacity: f64, source_rect: Rect, dest_rect: Rect) -> Result<(), SvgUnsupported> {
        if image.width == 0 || image.height == 0 || dest_rect.width <= 0.0 || dest_rect.height <= 0.0 || opacity <= 0.0 {
            return Ok(());
        }
        let png = match (self.resources.encode_png)(image) {
            Some(png) => png,
            None if self.resources.lenient => return Ok(()),
            None => return Err(SvgUnsupported::Image),
        };
        let opacity = if opacity < 1.0 { format!(" opacity=\"{}\"", number(opacity)) } else { String::new() };
        // The part of the image in the source rectangle, stretched over the destination.
        let _ = write!(
            self.body,
            "<svg x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" viewBox=\"{} {} {} {}\" preserveAspectRatio=\"none\"{opacity}>\
             <image width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" href=\"data:image/png;base64,{}\"/></svg>",
            number(dest_rect.x),
            number(dest_rect.y),
            number(dest_rect.width),
            number(dest_rect.height),
            number(source_rect.x),
            number(source_rect.y),
            number(source_rect.width),
            number(source_rect.height),
            image.width,
            image.height,
            base64(&png)
        );
        Ok(())
    }
}

/// A number as SVG writes it: at most 4 decimals, no trailing zeros, no negative zero.
pub(crate) fn number(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let mut text = format!("{value:.4}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    if text == "-0" {
        text = "0".to_string();
    }
    text
}

fn point(point: Point) -> String {
    format!("{} {}", number(point.x), number(point.y))
}

/// The path data of `path`.
pub(crate) fn path_data(path: &GeometryPath) -> String {
    let mut data = String::new();
    for segment in &path.segments {
        if !data.is_empty() {
            data.push(' ');
        }
        match segment {
            GeometryPathSegment::MoveTo(to) => {
                let _ = write!(data, "M{}", point(*to));
            }
            GeometryPathSegment::LineTo(to) => {
                let _ = write!(data, "L{}", point(*to));
            }
            GeometryPathSegment::QuadraticTo { control, point: to } => {
                let _ = write!(data, "Q{} {}", point(*control), point(*to));
            }
            GeometryPathSegment::CubicTo { control1, control2, point: to } => {
                let _ = write!(data, "C{} {} {}", point(*control1), point(*control2), point(*to));
            }
            GeometryPathSegment::Close => data.push('Z'),
        }
    }
    data
}

fn fill_rule(rule: FillRule) -> &'static str {
    match rule {
        FillRule::EvenOdd => "evenodd",
        FillRule::NonZero => "nonzero",
    }
}

fn spread_method(spread: GradientSpreadMethod) -> &'static str {
    match spread {
        GradientSpreadMethod::Pad => "pad",
        GradientSpreadMethod::Reflect => "reflect",
        GradientSpreadMethod::Repeat => "repeat",
    }
}

/// `matrix(a b c d e f)` of a matrix of row vectors (`x' = x m11 + y m21 + m31`).
pub(crate) fn transform(matrix: &Matrix) -> String {
    format!(
        "matrix({} {} {} {} {} {})",
        number(matrix.m11),
        number(matrix.m12),
        number(matrix.m21),
        number(matrix.m22),
        number(matrix.m31),
        number(matrix.m32)
    )
}

fn color_attributes(property: &str, color: Color) -> String {
    let mut attributes = format!(" {property}=\"#{:02x}{:02x}{:02x}\"", color.r, color.g, color.b);
    if color.a < 255 {
        let _ = write!(attributes, " {property}-opacity=\"{}\"", number(f64::from(color.a) / 255.0));
    }
    attributes
}

fn write_stops(out: &mut String, stops: &[ferroui_printing::PageGradientStop]) {
    for stop in stops {
        let color = stop.color;
        let _ = write!(
            out,
            "<stop offset=\"{}\" stop-color=\"#{:02x}{:02x}{:02x}\"",
            number(stop.offset.clamp(0.0, 1.0)),
            color.r,
            color.g,
            color.b
        );
        if color.a < 255 {
            let _ = write!(out, " stop-opacity=\"{}\"", number(f64::from(color.a) / 255.0));
        }
        out.push_str("/>");
    }
}

fn pen_attributes(pen: &PagePen) -> String {
    let mut attributes = format!(" stroke-width=\"{}\"", number(pen.thickness));
    match pen.line_cap {
        PenLineCap::Flat => {}
        PenLineCap::Round => attributes.push_str(" stroke-linecap=\"round\""),
        PenLineCap::Square => attributes.push_str(" stroke-linecap=\"square\""),
    }
    match pen.line_join {
        PenLineJoin::Miter => {
            let _ = write!(attributes, " stroke-miterlimit=\"{}\"", number(pen.miter_limit.max(1.0)));
        }
        PenLineJoin::Bevel => attributes.push_str(" stroke-linejoin=\"bevel\""),
        PenLineJoin::Round => attributes.push_str(" stroke-linejoin=\"round\""),
    }
    if let Some(dashes) = pen.dashes.as_ref().filter(|dashes| !dashes.is_empty()) {
        let lengths: Vec<String> = dashes.iter().map(|dash| number((dash * pen.thickness).max(0.0))).collect();
        let _ = write!(attributes, " stroke-dasharray=\"{}\"", lengths.join(" "));
        if pen.dash_offset != 0.0 {
            let _ = write!(attributes, " stroke-dashoffset=\"{}\"", number(pen.dash_offset * pen.thickness));
        }
    }
    attributes
}

/// Standard base64 with padding, for data URIs.
pub(crate) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(ALPHABET[(triple >> 18) as usize & 63] as char);
        out.push(ALPHABET[(triple >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { ALPHABET[(triple >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { ALPHABET[triple as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::media::imaging::BitmapBlendingMode;
    use ferroui_base::Size;
    use ferroui_printing::{PageClip, PageGradientStop};
    use std::rc::Rc;

    fn rect_path(x: f64, y: f64, width: f64, height: f64) -> GeometryPath {
        GeometryPath {
            fill_rule: FillRule::NonZero,
            segments: vec![
                GeometryPathSegment::MoveTo(Point::new(x, y)),
                GeometryPathSegment::LineTo(Point::new(x + width, y)),
                GeometryPathSegment::LineTo(Point::new(x + width, y + height)),
                GeometryPathSegment::LineTo(Point::new(x, y + height)),
                GeometryPathSegment::Close,
            ],
        }
    }

    fn page(commands: Vec<PageCommand>) -> RecordedPage {
        RecordedPage { page_size: Size::new(816.0, 1056.0), commands, unsupported: Vec::new() }
    }

    fn write(page: &RecordedPage) -> Result<String, SvgUnsupported> {
        let outline = |_: &PageGlyphRun| None;
        let png = |_: &PageImageData| Some(vec![1u8, 2, 3]);
        write_svg_page(page, &SvgResources { glyph_outline: &outline, encode_png: &png, lenient: false })
    }

    #[test]
    fn numbers_are_short() {
        assert_eq!("1", number(1.0));
        assert_eq!("0.5", number(0.5));
        assert_eq!("0.3333", number(1.0 / 3.0));
        assert_eq!("0", number(-0.00001));
        assert_eq!("-2.25", number(-2.25));
        assert_eq!("0", number(f64::NAN));
    }

    #[test]
    fn base64_pads() {
        assert_eq!("", base64(b""));
        assert_eq!("Zg==", base64(b"f"));
        assert_eq!("Zm8=", base64(b"fo"));
        assert_eq!("Zm9v", base64(b"foo"));
        assert_eq!("+/8=", base64(&[0xfb, 0xff]));
    }

    #[test]
    fn a_page_is_an_svg_of_its_size_with_its_paths() {
        let svg = write(&page(vec![PageCommand::Fill {
            path: rect_path(10.0, 20.0, 30.0, 40.0),
            brush: PageBrush::Solid(Color::from_argb(128, 255, 0, 16)),
        }]))
        .unwrap();
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100%\" height=\"100%\" viewBox=\"0 0 816 1056\""));
        assert!(svg.contains("<path d=\"M10 20 L40 20 L40 60 L10 60 Z\" fill-rule=\"nonzero\" fill=\"#ff0010\" fill-opacity=\"0.502\"/>"));
        assert!(!svg.contains("<defs>"));
        assert!(svg.ends_with("</svg>"));
    }

    #[test]
    fn groups_keep_their_transform_clip_opacity_and_mask() {
        let group = PageGroup {
            transform: Matrix::create_translation(5.0, 6.0),
            clip: Some(PageClip { path: rect_path(0.0, 0.0, 100.0, 50.0) }),
            opacity: 0.5,
            blend: BitmapBlendingMode::ColorDodge,
            opacity_mask: Some((PageBrush::Solid(Color::from_argb(255, 0, 0, 0)), Rect::new(0.0, 0.0, 100.0, 50.0))),
            children: vec![PageCommand::Fill { path: rect_path(0.0, 0.0, 1.0, 1.0), brush: PageBrush::Solid(Color::from_argb(255, 0, 0, 0)) }],
        };
        let svg = write(&page(vec![PageCommand::Group(group)])).unwrap();
        assert!(svg.contains("<g transform=\"matrix(1 0 0 1 5 6)\" opacity=\"0.5\" style=\"mix-blend-mode:color-dodge\" clip-path=\"url(#c1)\" mask=\"url(#m2)\">"));
        assert!(svg.contains("<clipPath id=\"c1\" clipPathUnits=\"userSpaceOnUse\"><path d=\"M0 0 L100 0 L100 50 L0 50 Z\" clip-rule=\"nonzero\"/></clipPath>"));
        assert!(svg.contains("<mask id=\"m2\" maskUnits=\"userSpaceOnUse\""));
        assert!(svg.contains("style=\"mask-type:alpha\""));
    }

    #[test]
    fn gradients_and_pens_are_definitions_and_attributes() {
        let stops = vec![
            PageGradientStop { offset: 0.0, color: Color::from_argb(255, 255, 0, 0) },
            PageGradientStop { offset: 1.0, color: Color::from_argb(0, 0, 0, 255) },
        ];
        let svg = write(&page(vec![
            PageCommand::Stroke {
                path: rect_path(0.0, 0.0, 10.0, 10.0),
                pen: PagePen {
                    brush: PageBrush::LinearGradient {
                        start: Point::new(0.0, 0.0),
                        end: Point::new(10.0, 0.0),
                        stops: stops.clone(),
                        spread: GradientSpreadMethod::Reflect,
                    },
                    thickness: 2.0,
                    line_cap: PenLineCap::Round,
                    line_join: PenLineJoin::Bevel,
                    miter_limit: 10.0,
                    dashes: Some(vec![2.0, 1.0]),
                    dash_offset: 0.5,
                },
            },
            PageCommand::Fill {
                path: rect_path(0.0, 0.0, 10.0, 10.0),
                brush: PageBrush::RadialGradient {
                    center: Point::new(50.0, 50.0),
                    origin: Point::new(50.0, 60.0),
                    radius_x: 20.0,
                    radius_y: 10.0,
                    stops,
                    spread: GradientSpreadMethod::Pad,
                },
            },
        ]))
        .unwrap();
        assert!(svg.contains("<linearGradient id=\"g1\" gradientUnits=\"userSpaceOnUse\" x1=\"0\" y1=\"0\" x2=\"10\" y2=\"0\" spreadMethod=\"reflect\"><stop offset=\"0\" stop-color=\"#ff0000\"/><stop offset=\"1\" stop-color=\"#0000ff\" stop-opacity=\"0\"/></linearGradient>"));
        assert!(svg.contains("fill=\"none\" stroke=\"url(#g1)\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"bevel\" stroke-dasharray=\"4 2\" stroke-dashoffset=\"1\""));
        // The ellipse: a circle of radius 20 scaled by a half about the center; the focus 10
        // below the center is 20 below in the circle.
        assert!(svg.contains("<radialGradient id=\"g2\" gradientUnits=\"userSpaceOnUse\" cx=\"50\" cy=\"50\" r=\"20\" fx=\"50\" fy=\"70\" spreadMethod=\"pad\" gradientTransform=\"matrix(1 0 0 0.5 0 25)\">"));
    }

    #[test]
    fn images_are_inline_pngs_cropped_to_their_source() {
        let image = PageImageData { width: 4, height: 2, rgba: Rc::from(vec![255u8; 32]) };
        let svg = write(&page(vec![PageCommand::Image {
            image,
            opacity: 0.25,
            source_rect: Rect::new(1.0, 0.0, 2.0, 2.0),
            dest_rect: Rect::new(10.0, 10.0, 20.0, 20.0),
        }]))
        .unwrap();
        assert!(svg.contains("<svg x=\"10\" y=\"10\" width=\"20\" height=\"20\" viewBox=\"1 0 2 2\" preserveAspectRatio=\"none\" opacity=\"0.25\"><image width=\"4\" height=\"2\" preserveAspectRatio=\"none\" href=\"data:image/png;base64,AQID\"/></svg>"));
    }

    #[test]
    fn a_page_with_what_svg_cannot_express_is_refused() {
        let mut incomplete = page(Vec::new());
        incomplete.unsupported.push("effect");
        assert_eq!(Err(SvgUnsupported::Recording), write(&incomplete));

        let image = PageImageData { width: 1, height: 1, rgba: Rc::from(vec![0u8; 4]) };
        let outline = |_: &PageGlyphRun| None;
        let no_png = |_: &PageImageData| None;
        let page = page(vec![PageCommand::Image {
            image,
            opacity: 1.0,
            source_rect: Rect::new(0.0, 0.0, 1.0, 1.0),
            dest_rect: Rect::new(0.0, 0.0, 1.0, 1.0),
        }]);
        assert_eq!(
            Err(SvgUnsupported::Image),
            write_svg_page(&page, &SvgResources { glyph_outline: &outline, encode_png: &no_png, lenient: false })
        );

        // Leniently, the page is written without what it cannot express.
        let lenient = SvgResources { glyph_outline: &outline, encode_png: &no_png, lenient: true };
        let svg = write_svg_page(&page, &lenient).unwrap();
        assert!(!svg.contains("<image"));
        assert!(write_svg_page(&incomplete, &lenient).is_ok());
    }

    #[test]
    fn transforms_are_svg_matrices_of_row_vectors() {
        let matrix = Matrix::create_scale(2.0, 3.0) * Matrix::create_translation(4.0, 5.0);
        assert_eq!("matrix(2 0 0 3 4 5)", transform(&matrix));
    }
}
