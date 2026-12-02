//! SVG images for FerroUI: an SVG document drawn as vectors through the drawing context.
//!
//! The document is parsed once (`usvg`, which resolves styles, `use` elements, units and, with
//! the feature `text`, text into paths) and turned into a cached drawing: a tree of groups with
//! their transforms, opacity and clip geometry, and shapes with a `StreamGeometry`, a brush
//! (solid, linear or radial gradient) and a pen. Drawing it pushes the transform that maps the
//! requested part of the image onto its destination and draws the geometry: nothing is
//! rasterised on the CPU, and the image is as sharp at every scale as its paths, on the GPU path
//! of every backend. Raster images embedded in the document are decoded once into bitmaps, which
//! the backends draw as textures. Masks and patterns are not drawn (a pattern paint draws
//! nothing).
//!
//! The input is untrusted ([`SvgImage::from_data`]): it is bounded in size, in nesting and in
//! the number of nodes its `use` elements expand to, external references (images and files) are
//! never fetched, and a malformed document is an error, never a panic.
//!
//! [`register_types`] registers the decoder for the image references of markup
//! (`<Image Source="/Assets/icon.svg"/>`, `ferroui_base::media::imaging::VectorImages`). An
//! application that does not link this crate decodes no SVG and links none of it.

use ferroui_base::{
    media::{
        imaging::{Bitmap, VectorImages},
        immutable::{
            ImmutableDashStyle, ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutablePen,
            ImmutableRadialGradientBrush, ImmutableSolidColorBrush, ImmutableTransform,
        },
        Color, DrawingContext, FillRule, Geometry, GradientSpreadMethod, IBrush, IImage,
        IImmutableBrush, IPen, PenLineCap, PenLineJoin, StreamGeometry,
    },
    platform::IGeometryContext,
    Matrix, Point, Rect, Ref, RelativePoint, RelativeScalar, RelativeUnit, Size,
};
use std::{
    any::Any,
    fmt,
    io::{self, Read},
    rc::Rc,
};
use usvg::tiny_skia_path::PathSegment;

mod limits;
pub use limits::SvgLimits;

#[cfg(all(feature = "system-fonts", not(target_arch = "wasm32")))]
use fontdb as _;

/// Why an SVG document could not be decoded.
#[derive(Debug)]
#[non_exhaustive]
pub enum SvgError {
    /// The document is larger than [`SvgLimits::max_bytes`].
    TooLarge { bytes: usize, limit: usize },
    /// The document nests deeper, or its `use` elements expand to more nodes, than the limits.
    TooComplex(String),
    /// The document is not well-formed XML or not a valid SVG document.
    Invalid(String),
}

impl fmt::Display for SvgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { bytes, limit } => {
                write!(
                    f,
                    "the SVG document has {bytes} bytes, more than the limit of {limit}"
                )
            }
            Self::TooComplex(reason) => write!(f, "the SVG document is too complex: {reason}"),
            Self::Invalid(reason) => write!(f, "the SVG document is not valid: {reason}"),
        }
    }
}

impl std::error::Error for SvgError {}

impl From<SvgError> for io::Error {
    fn from(error: SvgError) -> Self {
        io::Error::new(io::ErrorKind::InvalidData, error)
    }
}

/// A part of the cached drawing of an image.
enum SvgItem {
    Group {
        transform: Matrix,
        opacity: f64,
        clip: Option<Ref<Geometry>>,
        children: Vec<SvgItem>,
    },
    Shape {
        geometry: Ref<Geometry>,
        fill: Option<Rc<dyn IBrush>>,
        stroke: Option<Rc<dyn IPen>>,
        stroke_first: bool,
    },
    Bitmap {
        bitmap: Rc<Bitmap>,
        bounds: Rect,
    },
}

/// An SVG document as an image (`IImage`): the source of an `Image`, an `ImageIcon` or any
/// image property, drawn as vectors at every scale.
pub struct SvgImage {
    size: Size,
    root: SvgItem,
}

impl fmt::Debug for SvgImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SvgImage")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl SvgImage {
    /// Decodes an SVG document with the default [`SvgLimits`].
    pub fn from_data(bytes: &[u8]) -> Result<Self, SvgError> {
        Self::from_data_with_limits(bytes, &SvgLimits::default())
    }

    /// Decodes an SVG document within `limits`. External references are not fetched: an
    /// `<image>` that names a file or an address draws nothing; an embedded (`data:`) image is
    /// decoded.
    pub fn from_data_with_limits(bytes: &[u8], limits: &SvgLimits) -> Result<Self, SvgError> {
        limits.check(bytes)?;
        #[allow(unused_mut)]
        let mut options = usvg::Options {
            image_href_resolver: usvg::ImageHrefResolver {
                resolve_string: Box::new(|_, _| None),
                ..Default::default()
            },
            resources_dir: None,
            max_depth: limits.max_depth,
            ..Default::default()
        };
        // The fonts of the system are read only for a document with text, which usvg turns into
        // paths: a document of paths alone loads none.
        #[cfg(feature = "text")]
        if contains(bytes, b"<text") {
            options.fontdb = fonts::system_fonts();
        }
        let tree = usvg::Tree::from_data(bytes, &options)
            .map_err(|error| SvgError::Invalid(error.to_string()))?;
        let size = Size::new(
            f64::from(tree.size().width()),
            f64::from(tree.size().height()),
        );
        Ok(Self {
            size,
            root: group(tree.root()),
        })
    }

    /// Reads and decodes an SVG document from a stream, at most [`SvgLimits::max_bytes`] of it.
    pub fn from_stream(stream: &mut dyn io::Read) -> Result<Self, SvgError> {
        let limits = SvgLimits::default();
        let mut bytes = Vec::new();
        stream
            .take(limits.max_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| SvgError::Invalid(error.to_string()))?;
        Self::from_data_with_limits(&bytes, &limits)
    }

    /// The size of the document (its `width` and `height`, or its view box), in device
    /// independent pixels.
    pub fn size(&self) -> Size {
        self.size
    }
}

/// Registers the decoder of SVG documents for the image references of markup and of
/// `VectorImages::decode_stream`. Call it once on the UI thread before loading documents that
/// name `.svg` images.
pub fn register_types() {
    VectorImages::register(decode);
}

/// The decoder registered by [`register_types`].
pub fn decode(bytes: &[u8]) -> io::Result<Rc<dyn IImage>> {
    Ok(Rc::new(SvgImage::from_data(bytes)?))
}

#[cfg(feature = "text")]
fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|window| window == needle)
}

#[cfg(feature = "text")]
mod fonts {
    use std::sync::{Arc, OnceLock};

    /// The fonts of the system, for the text of a document. Without the feature `system-fonts`
    /// (and always in the browser, which has none) the database is empty and text draws nothing.
    pub(super) fn system_fonts() -> Arc<usvg::fontdb::Database> {
        static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
        FONTS
            .get_or_init(|| {
                #[allow(unused_mut)]
                let mut fonts = usvg::fontdb::Database::new();
                #[cfg(all(feature = "system-fonts", not(target_arch = "wasm32")))]
                fonts.load_system_fonts();
                Arc::new(fonts)
            })
            .clone()
    }
}

fn matrix(transform: usvg::Transform) -> Matrix {
    Matrix::new(
        f64::from(transform.sx),
        f64::from(transform.ky),
        f64::from(transform.kx),
        f64::from(transform.sy),
        f64::from(transform.tx),
        f64::from(transform.ty),
    )
}

fn group(source: &usvg::Group) -> SvgItem {
    let children = source.children().iter().filter_map(node).collect();
    SvgItem::Group {
        transform: matrix(source.transform()),
        opacity: f64::from(source.opacity().get()),
        clip: source.clip_path().map(clip_geometry),
        children,
    }
}

fn node(source: &usvg::Node) -> Option<SvgItem> {
    match source {
        usvg::Node::Group(source) => Some(group(source)),
        usvg::Node::Path(source) => shape(source),
        usvg::Node::Text(source) => Some(group(source.flattened())),
        usvg::Node::Image(source) => image(source),
    }
}

/// The geometry of a path, with every point mapped by `transform`.
fn geometry(
    path: &usvg::tiny_skia_path::Path,
    rule: FillRule,
    transform: usvg::Transform,
) -> Ref<Geometry> {
    let geometry = StreamGeometry::new();
    {
        let mut context = geometry.open();
        context.set_fill_rule(rule);
        append_path(&mut context, path, transform);
    }
    geometry.upcast()
}

fn append_path(
    context: &mut impl IGeometryContext,
    path: &usvg::tiny_skia_path::Path,
    transform: usvg::Transform,
) {
    let point = |point: usvg::tiny_skia_path::Point| {
        let mut mapped = point;
        transform.map_point(&mut mapped);
        Point::new(f64::from(mapped.x), f64::from(mapped.y))
    };
    let mut open = false;
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(to) => {
                if open {
                    context.end_figure(false);
                }
                context.begin_figure(point(to), true);
                open = true;
            }
            PathSegment::LineTo(to) => context.line_to(point(to), true),
            PathSegment::QuadTo(control, to) => {
                context.quadratic_bezier_to(point(control), point(to), true)
            }
            PathSegment::CubicTo(first, second, to) => {
                context.cubic_bezier_to(point(first), point(second), point(to), true)
            }
            PathSegment::Close => {
                if open {
                    context.end_figure(true);
                    open = false;
                }
            }
        }
    }
    if open {
        context.end_figure(false);
    }
}

/// The clip of a group: the union of the paths of its clip path, in the space of the group.
fn clip_geometry(clip: &usvg::ClipPath) -> Ref<Geometry> {
    fn collect(
        group: &usvg::Group,
        transform: usvg::Transform,
        context: &mut impl IGeometryContext,
    ) {
        let transform = transform.pre_concat(group.transform());
        for child in group.children() {
            match child {
                usvg::Node::Group(child) => collect(child, transform, context),
                usvg::Node::Path(path) if path.is_visible() => {
                    append_path(context, path.data(), transform)
                }
                usvg::Node::Text(text) => collect(text.flattened(), transform, context),
                _ => {}
            }
        }
    }
    let geometry = StreamGeometry::new();
    {
        let mut context = geometry.open();
        context.set_fill_rule(FillRule::NonZero);
        collect(clip.root(), clip.transform(), &mut context);
    }
    geometry.upcast()
}

fn shape(path: &usvg::Path) -> Option<SvgItem> {
    if !path.is_visible() {
        return None;
    }
    let rule = match path.fill().map(usvg::Fill::rule) {
        Some(usvg::FillRule::EvenOdd) => FillRule::EvenOdd,
        _ => FillRule::NonZero,
    };
    let fill = path
        .fill()
        .and_then(|fill| brush(fill.paint(), f64::from(fill.opacity().get())))
        .map(|brush| brush as Rc<dyn IBrush>);
    let stroke = path.stroke().and_then(pen);
    if fill.is_none() && stroke.is_none() {
        return None;
    }
    Some(SvgItem::Shape {
        geometry: geometry(path.data(), rule, usvg::Transform::identity()),
        fill,
        stroke,
        stroke_first: path.paint_order() == usvg::PaintOrder::StrokeAndFill,
    })
}

fn color(color: usvg::Color, opacity: f32) -> Color {
    Color::from_argb(
        (opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
        color.red,
        color.green,
        color.blue,
    )
}

fn stops(stops: &[usvg::Stop]) -> Vec<ImmutableGradientStop> {
    stops
        .iter()
        .map(|stop| {
            ImmutableGradientStop::new(
                f64::from(stop.offset().get()),
                color(stop.color(), stop.opacity().get()),
            )
        })
        .collect()
}

fn spread(method: usvg::SpreadMethod) -> GradientSpreadMethod {
    match method {
        usvg::SpreadMethod::Pad => GradientSpreadMethod::Pad,
        usvg::SpreadMethod::Reflect => GradientSpreadMethod::Reflect,
        usvg::SpreadMethod::Repeat => GradientSpreadMethod::Repeat,
    }
}

fn absolute(x: f32, y: f32) -> RelativePoint {
    RelativePoint::new(f64::from(x), f64::from(y), RelativeUnit::Absolute)
}

/// The gradient transform of usvg applies in the space of the path, from its origin.
fn gradient_transform(transform: usvg::Transform) -> Option<Rc<ImmutableTransform>> {
    (!transform.is_identity()).then(|| Rc::new(ImmutableTransform::new(matrix(transform))))
}

fn brush(paint: &usvg::Paint, opacity: f64) -> Option<Rc<dyn IImmutableBrush>> {
    let origin = Some(RelativePoint::new(0.0, 0.0, RelativeUnit::Absolute));
    match paint {
        usvg::Paint::Color(value) => Some(Rc::new(ImmutableSolidColorBrush::with_opacity(
            color(*value, 1.0),
            opacity,
        )) as Rc<dyn IImmutableBrush>),
        usvg::Paint::LinearGradient(gradient) => Some(Rc::new(ImmutableLinearGradientBrush::new(
            &stops(gradient.stops()),
            opacity,
            gradient_transform(gradient.transform()),
            origin,
            spread(gradient.spread_method()),
            Some(absolute(gradient.x1(), gradient.y1())),
            Some(absolute(gradient.x2(), gradient.y2())),
            None,
        ))),
        usvg::Paint::RadialGradient(gradient) => {
            let radius = Some(RelativeScalar::new(
                f64::from(gradient.r().get()),
                RelativeUnit::Absolute,
            ));
            Some(Rc::new(ImmutableRadialGradientBrush::new(
                &stops(gradient.stops()),
                opacity,
                gradient_transform(gradient.transform()),
                origin,
                spread(gradient.spread_method()),
                Some(absolute(gradient.cx(), gradient.cy())),
                Some(absolute(gradient.fx(), gradient.fy())),
                radius,
                radius,
                None,
            )))
        }
        usvg::Paint::Pattern(_) => None,
    }
}

fn pen(stroke: &usvg::Stroke) -> Option<Rc<dyn IPen>> {
    let brush = brush(stroke.paint(), f64::from(stroke.opacity().get()))?;
    let width = f64::from(stroke.width().get());
    // The dashes of a pen are in units of its thickness; those of SVG in user units.
    let dashes = stroke.dasharray().filter(|_| width > 0.0).map(|dashes| {
        let dashes: Vec<f64> = dashes.iter().map(|dash| f64::from(*dash) / width).collect();
        Rc::new(ImmutableDashStyle::new(
            Some(&dashes),
            f64::from(stroke.dashoffset()) / width,
        ))
    });
    let cap = match stroke.linecap() {
        usvg::LineCap::Butt => PenLineCap::Flat,
        usvg::LineCap::Round => PenLineCap::Round,
        usvg::LineCap::Square => PenLineCap::Square,
    };
    let join = match stroke.linejoin() {
        usvg::LineJoin::Miter | usvg::LineJoin::MiterClip => PenLineJoin::Miter,
        usvg::LineJoin::Round => PenLineJoin::Round,
        usvg::LineJoin::Bevel => PenLineJoin::Bevel,
    };
    Some(Rc::new(ImmutablePen::new(
        Some(brush),
        width,
        dashes,
        cap,
        join,
        f64::from(stroke.miterlimit().get()),
    )))
}

fn image(source: &usvg::Image) -> Option<SvgItem> {
    if !source.is_visible() {
        return None;
    }
    let bytes = match source.kind() {
        usvg::ImageKind::PNG(bytes)
        | usvg::ImageKind::JPEG(bytes)
        | usvg::ImageKind::GIF(bytes)
        | usvg::ImageKind::WEBP(bytes) => bytes.clone(),
        usvg::ImageKind::SVG(tree) => return Some(group(tree.root())),
    };
    let bitmap = Bitmap::from_stream(&mut io::Cursor::new(bytes.as_slice())).ok()?;
    let size = source.size();
    Some(SvgItem::Bitmap {
        bitmap: Rc::new(bitmap),
        bounds: Rect::new(0.0, 0.0, f64::from(size.width()), f64::from(size.height())),
    })
}

fn draw_item(item: &SvgItem, context: &mut DrawingContext<'_>) {
    match item {
        SvgItem::Group {
            transform,
            opacity,
            clip,
            children,
        } => {
            if *opacity <= 0.0 {
                return;
            }
            // Each push is popped in the reverse order: a state left on the stack would move what
            // the caller draws after the image, and its own pop would fail.
            let transform = (!transform.is_identity()).then(|| context.push_transform(*transform));
            let opacity = (*opacity < 1.0).then(|| context.push_opacity(*opacity));
            let clip = clip.as_ref().map(|clip| context.push_geometry_clip(clip));
            for child in children {
                draw_item(child, context);
            }
            for state in [clip, opacity, transform].into_iter().flatten() {
                context.pop(state);
            }
        }
        SvgItem::Shape {
            geometry,
            fill,
            stroke,
            stroke_first,
        } => {
            if *stroke_first {
                context.draw_geometry(None, stroke.as_ref(), geometry);
                context.draw_geometry(fill.as_ref(), None, geometry);
            } else {
                context.draw_geometry(fill.as_ref(), stroke.as_ref(), geometry);
            }
        }
        SvgItem::Bitmap { bitmap, bounds } => {
            let size = bitmap.size();
            bitmap.draw(
                context,
                Rect::new(0.0, 0.0, size.width, size.height),
                *bounds,
            );
        }
    }
}

impl IImage for SvgImage {
    fn size(&self) -> Size {
        self.size
    }

    /// Maps `source` (in the units of the icon) onto `destination` and draws the geometry there,
    /// clipped to `destination`.
    fn draw(&self, context: &mut DrawingContext<'_>, source: Rect, destination: Rect) {
        if source.width <= 0.0
            || source.height <= 0.0
            || destination.width <= 0.0
            || destination.height <= 0.0
        {
            return;
        }
        let scale_x = destination.width / source.width;
        let scale_y = destination.height / source.height;
        let placement = Matrix::new(
            scale_x,
            0.0,
            0.0,
            scale_y,
            destination.x - source.x * scale_x,
            destination.y - source.y * scale_y,
        );
        let clip = context.push_clip(destination);
        let placement = context.push_transform(placement);
        draw_item(&self.root, context);
        context.pop(placement);
        context.pop(clip);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::media::PlatformDrawingContext;
    use ferroui_base::rendering::testing::{DrawingLog, MockDrawingContextImpl};

    fn record(image: &dyn IImage, source: Rect, destination: Rect) -> DrawingLog {
        let log = DrawingLog::new();
        let mut platform_impl = MockDrawingContextImpl::new(log.clone());
        let mut core = PlatformDrawingContext::borrowed(&mut platform_impl);
        let mut context = DrawingContext::new(&mut core);
        image.draw(&mut context, source, destination);
        context.dispose();
        log
    }

    const ICON: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
        <defs><linearGradient id="g" x1="0" y1="0" x2="16" y2="0" gradientUnits="userSpaceOnUse">
            <stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></linearGradient></defs>
        <rect x="1" y="1" width="14" height="14" fill="url(#g)" stroke="#000000" stroke-width="2"/>
        <g opacity="0.5"><circle cx="8" cy="8" r="3" fill="#00ff00"/></g>
    </svg>"##;

    /// The document is drawn as geometry with its brushes and pen, under the transform that
    /// maps it onto the destination: no bitmap is drawn for a vector image, at any scale.
    #[test]
    fn a_vector_image_is_drawn_as_geometry_and_never_as_a_bitmap() {
        let image = SvgImage::from_data(ICON).expect("the image parses");
        assert_eq!(image.size(), Size::new(16.0, 16.0));
        for destination in [
            Rect::new(10.0, 20.0, 32.0, 32.0),
            Rect::new(0.0, 0.0, 512.0, 512.0),
        ] {
            let log = record(&image, Rect::new(0.0, 0.0, 16.0, 16.0), destination);
            let entries = log.entries();
            assert_eq!(log.count("DrawBitmap"), 0, "{entries:?}");
            assert_eq!(
                log.count("DrawGeometry"),
                2,
                "the rectangle and the circle: {entries:?}"
            );
            assert_eq!(
                log.count("PushOpacity"),
                1,
                "the group opacity: {entries:?}"
            );
            assert_eq!(
                log.count("PushClip"),
                1,
                "clipped to the destination: {entries:?}"
            );
        }
    }

    /// Every state the image pushes is popped: a state the caller pushed before drawing it pops
    /// after it (`Image::render` pops its render options).
    #[test]
    fn drawing_pops_every_state_it_pushes() {
        let image = SvgImage::from_data(ICON).expect("the image parses");
        let log = DrawingLog::new();
        let mut platform_impl = MockDrawingContextImpl::new(log.clone());
        let mut core = PlatformDrawingContext::borrowed(&mut platform_impl);
        let mut context = DrawingContext::new(&mut core);
        let outer = context.push_opacity(0.5);
        image.draw(
            &mut context,
            Rect::new(0.0, 0.0, 16.0, 16.0),
            Rect::new(0.0, 0.0, 32.0, 32.0),
        );
        context.pop(outer);
        context.dispose();
        let entries = log.entries();
        assert_eq!(log.count("PushClip"), log.count("PopClip"), "{entries:?}");
        assert_eq!(
            log.count("PushOpacity"),
            log.count("PopOpacity"),
            "{entries:?}"
        );
    }

    /// Malformed input fails with an error, never a panic.
    #[test]
    fn malformed_documents_fail_without_a_panic() {
        let cases: [&[u8]; 8] = [
            b"",
            b"not xml at all",
            b"<svg",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"><rect></svg>",
            b"<html/>",
            &[0xff, 0xfe, 0x00, 0x3c],
            b"<!DOCTYPE svg [<!ENTITY a \"&a;\">]><svg>&a;</svg>",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"-5\" height=\"nan\"/>",
        ];
        for bytes in cases {
            assert!(
                SvgImage::from_data(bytes).is_err(),
                "{:?}",
                String::from_utf8_lossy(bytes)
            );
        }
    }

    /// The bounds of an untrusted document: its size, its nesting and the expansion of its
    /// `use` elements.
    #[test]
    fn documents_beyond_the_limits_are_refused() {
        let limits = SvgLimits::new(64, 128, 1_000_000);
        let error = SvgImage::from_data_with_limits(ICON, &limits).unwrap_err();
        assert!(matches!(error, SvgError::TooLarge { .. }), "{error}");

        let mut deep =
            String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4">"#);
        deep.push_str(&"<g>".repeat(200));
        deep.push_str(&"</g>".repeat(200));
        deep.push_str("</svg>");
        let error = SvgImage::from_data(deep.as_bytes()).unwrap_err();
        assert!(matches!(error, SvgError::TooComplex(_)), "{error}");

        // Thirty levels of two `use` elements of the level below: 2^30 elements once expanded.
        let mut bomb = String::from(concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink""#,
            r#" width="4" height="4"><defs><rect id="l0" width="1" height="1"/>"#,
        ));
        for level in 1..=30 {
            let below = level - 1;
            bomb.push_str(&format!(
                r##"<g id="l{level}"><use href="#l{below}"/><use xlink:href="#l{below}"/></g>"##
            ));
        }
        bomb.push_str(r##"</defs><use href="#l30"/></svg>"##);
        let error = SvgImage::from_data(bomb.as_bytes()).unwrap_err();
        assert!(matches!(error, SvgError::TooComplex(_)), "{error}");

        // A `use` that references itself or its ancestor is not an error: it adds nothing.
        let cycle = concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4">"#,
            r##"<g id="a"><use href="#a"/><rect width="1" height="1"/></g></svg>"##,
        );
        assert!(SvgImage::from_data(cycle.as_bytes()).is_ok());
    }

    /// External references are never fetched: an image that names a file draws nothing; one
    /// embedded in the document is decoded.
    #[test]
    fn external_references_are_not_fetched() {
        let external = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">
            <image href="/etc/passwd" width="8" height="8"/>
            <image href="https://example.invalid/x.png" width="8" height="8"/>
        </svg>"#;
        let image = SvgImage::from_data(external).expect("parses");
        let log = record(
            &image,
            Rect::new(0.0, 0.0, 8.0, 8.0),
            Rect::new(0.0, 0.0, 8.0, 8.0),
        );
        assert_eq!(log.count("DrawBitmap"), 0);
        assert_eq!(log.count("DrawGeometry"), 0);
    }

    /// The registered decoder turns the bytes of a document into an image, and the stream form
    /// reads at most the limit.
    #[test]
    fn the_registered_decoder_decodes_documents() {
        register_types();
        let decoder = VectorImages::decoder().expect("registered");
        let image = decoder(ICON).expect("decodes");
        assert_eq!(image.size(), Size::new(16.0, 16.0));
        assert!(decoder(b"<svg").is_err());
        let image = VectorImages::decode_stream(&mut &ICON[..]).expect("decodes");
        assert_eq!(image.size(), Size::new(16.0, 16.0));
        let image = SvgImage::from_stream(&mut &ICON[..]).expect("decodes");
        assert_eq!(image.size(), Size::new(16.0, 16.0));
    }
}
