//! Brushes for the fills of a document.

use super::images::{make_bitmap, ImageContent};
use super::Painter;
use crate::color::{ColorContext, Rgba};
use crate::fill::{Fill, GradientFill, GradientKind, GradientPath, PatternFill, RelativeInsets, TileFlip};
use crate::geometry::{PathCommand, ShapePath};
use crate::picture::{PictureFill, PictureMode};
use ferroui_geometry::{
    Matrix, PixelSize, Point, Rect, RelativePoint, RelativeRect, RelativeScalar, RelativeUnit, Size, Vector,
};
use ferroui_openxml::units::emu_to_pixels;
use ferroui_rendering_contracts::media::imaging::Bitmap;
use ferroui_rendering_contracts::media::immutable::{
    ImmutableGradientStop, ImmutableImageBrush, ImmutableLinearGradientBrush, ImmutableRadialGradientBrush,
    ImmutableSolidColorBrush, ImmutableTransform,
};
use ferroui_rendering_contracts::media::{
    AlignmentX, AlignmentY, GradientSpreadMethod, IImmutableBrush, Stretch, TileMode,
};
use std::rc::Rc;

/// The area a fill is spread over.
#[derive(Clone, Copy, Debug)]
pub struct PaintArea<'a> {
    /// The rectangle of the shape.
    pub bounds: Rect,
    /// The bounds of the geometry that is painted, which the coordinates of a brush are relative to.
    pub target: Rect,
    /// How the shape is turned, for a fill that does not turn with it.
    pub rotation: Option<Matrix>,
    /// The outline that a gradient from the shape follows.
    pub outline: Option<&'a ShapePath>,
}

impl PaintArea<'_> {
    pub fn new(bounds: Rect) -> Self {
        Self { bounds, target: bounds, rotation: None, outline: None }
    }

    fn relative(&self, point: Point) -> RelativePoint {
        let part = |value: f64, size: f64| if size > 0.0 { value / size } else { 0.0 };
        RelativePoint::new(
            part(point.x - self.target.x, self.target.width),
            part(point.y - self.target.y, self.target.height),
            RelativeUnit::Relative,
        )
    }
}

pub fn solid_brush(color: Rgba) -> Rc<dyn IImmutableBrush> {
    Rc::new(ImmutableSolidColorBrush::new(color.to_color()))
}

/// The brush of a fill. `None` when nothing is painted.
pub fn fill_brush(
    painter: &Painter<'_>,
    fill: &Fill,
    colors: &ColorContext<'_>,
    area: &PaintArea<'_>,
) -> Option<Rc<dyn IImmutableBrush>> {
    match fill {
        Fill::None | Fill::Group => None,
        Fill::Solid(color) => {
            let color = color.resolve(colors);
            (color.alpha > 0.0).then(|| solid_brush(color))
        }
        Fill::Gradient(gradient) => gradient_brush(painter, gradient, colors, area),
        Fill::Pattern(pattern) => Some(pattern_brush(painter, pattern, colors)),
        Fill::Picture(picture) => picture_brush(painter, picture, colors, area),
    }
}

/// The colors of a gradient in the order of their positions, from 0 to 1.
fn stops(gradient: &GradientFill, colors: &ColorContext<'_>) -> Vec<(f64, Rgba)> {
    let mut stops: Vec<_> = gradient
        .stops
        .iter()
        .map(|stop| ((f64::from(stop.position) / 100_000.0).clamp(0.0, 1.0), stop.color.resolve(colors)))
        .collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    match stops[..] {
        [from, to] if from.0 < to.0 && from.1 != to.1 => between_two(from, to),
        _ => stops,
    }
}

/// The colors between the two of a gradient that has no others: PowerPoint mixes them as light, with
/// a soft start and a soft end. Measured in pictures that it made; with more than two colors it
/// mixes the numbers of each pair, as the brushes do.
fn between_two((start, from): (f64, Rgba), (end, to): (f64, Rgba)) -> Vec<(f64, Rgba)> {
    const STEPS: u32 = 24;
    const GAMMA: f64 = 2.2;
    (0..=STEPS)
        .map(|step| {
            let t = f64::from(step) / f64::from(STEPS);
            let soft = t * t * (3.0 - 2.0 * t);
            let mix = |a: f64, b: f64| (a.powf(GAMMA) * (1.0 - soft) + b.powf(GAMMA) * soft).powf(1.0 / GAMMA);
            let color = Rgba {
                red: mix(from.red, to.red),
                green: mix(from.green, to.green),
                blue: mix(from.blue, to.blue),
                alpha: from.alpha + (to.alpha - from.alpha) * soft,
            };
            (start + (end - start) * t, color)
        })
        .collect()
}

fn color_at(stops: &[(f64, Rgba)], position: f64) -> Rgba {
    let next = stops.partition_point(|(stop, _)| *stop < position);
    match (next.checked_sub(1).and_then(|index| stops.get(index)), stops.get(next)) {
        (Some((from, a)), Some((to, b))) => {
            let t = (position - from) / (to - from).max(f64::EPSILON);
            let mix = |a: f64, b: f64| a + (b - a) * t;
            Rgba {
                red: mix(a.red, b.red),
                green: mix(a.green, b.green),
                blue: mix(a.blue, b.blue),
                alpha: mix(a.alpha, b.alpha),
            }
        }
        (Some((_, color)), None) | (None, Some((_, color))) => *color,
        (None, None) => Rgba::BLACK,
    }
}

fn gradient_brush(
    painter: &Painter<'_>,
    gradient: &GradientFill,
    colors: &ColorContext<'_>,
    area: &PaintArea<'_>,
) -> Option<Rc<dyn IImmutableBrush>> {
    let colors = stops(gradient, colors);
    let (_, first) = colors.first()?;
    if colors.iter().all(|(_, color)| color == first) {
        return Some(solid_brush(*first));
    }
    let to_stops = |colors: &[(f64, Rgba)]| -> Vec<ImmutableGradientStop> {
        colors.iter().map(|(position, color)| ImmutableGradientStop::new(*position, color.to_color())).collect()
    };
    // A gradient that stays upright covers the turned shape and is turned back.
    let (bounds, turn_back) = match area.rotation.filter(|_| gradient.rotates_with_shape == Some(false)) {
        Some(rotation) => (area.bounds.transform_to_aabb(rotation), rotation.try_invert()),
        None => (area.bounds, None),
    };
    let tile = gradient.tile.within(bounds);
    let center = tile.center();
    let spread = match gradient.flip {
        TileFlip::None => GradientSpreadMethod::Pad,
        _ => GradientSpreadMethod::Reflect,
    };
    let place = |point: Point| area.relative(turn_back.map_or(point, |matrix| point * matrix));
    match gradient.kind {
        GradientKind::Linear { angle, is_scaled } => {
            let mut angle = (f64::from(angle) / 60_000.0).to_radians();
            if is_scaled && tile.width > 0.0 {
                // The gradient of a square, stretched with it to the shape: its lines of one color
                // are stretched, and the gradient goes across them.
                angle = (angle.sin() * tile.width).atan2(angle.cos() * tile.height);
            }
            let (sin, cos) = angle.sin_cos();
            // The first and the last color go through the corners.
            let half = ((tile.width * cos).abs() + (tile.height * sin).abs()) / 2.0;
            let end = |sign: f64| place(Point::new(center.x + sign * half * cos, center.y + sign * half * sin));
            Some(Rc::new(ImmutableLinearGradientBrush::new(
                &to_stops(&colors),
                1.0,
                None,
                None,
                spread,
                Some(end(-1.0)),
                Some(end(1.0)),
                None,
            )))
        }
        GradientKind::Path { path: GradientPath::Circle, fill_to } => {
            let focus = fill_to.within(bounds).center();
            let radius =
                [(tile.x, tile.y), (tile.right(), tile.y), (tile.x, tile.bottom()), (tile.right(), tile.bottom())]
                    .iter()
                    .map(|(x, y)| f64::hypot(x - focus.x, y - focus.y))
                    .fold(0.0, f64::max);
            let origin = place(focus);
            let scalar =
                |size: f64| RelativeScalar::new(if size > 0.0 { radius / size } else { 0.0 }, RelativeUnit::Relative);
            Some(Rc::new(ImmutableRadialGradientBrush::new(
                &to_stops(&colors),
                1.0,
                None,
                None,
                spread,
                Some(origin),
                Some(origin),
                Some(scalar(area.target.width)),
                Some(scalar(area.target.height)),
                None,
            )))
        }
        GradientKind::Path { .. } => {
            let (bitmap, source) = gradient_image(painter, gradient, &colors, area)?;
            Some(stretched_brush(bitmap, source, area))
        }
    }
}

/// A gradient towards a rectangle or towards the outline of the shape, which no brush of the
/// contracts draws: an image, and the part of it that is stretched over the shape. `None` for the
/// gradients that have a brush.
pub(super) fn path_gradient(
    painter: &Painter<'_>,
    gradient: &GradientFill,
    colors: &ColorContext<'_>,
    area: &PaintArea<'_>,
) -> Option<(Rc<Bitmap>, Rect)> {
    gradient_image(painter, gradient, &stops(gradient, colors), area)
}

fn gradient_image(
    painter: &Painter<'_>,
    gradient: &GradientFill,
    colors: &[(f64, Rgba)],
    area: &PaintArea<'_>,
) -> Option<(Rc<Bitmap>, Rect)> {
    let GradientKind::Path { path, fill_to } = gradient.kind else { return None };
    if path == GradientPath::Circle || colors.is_empty() {
        return None;
    }
    let tile = gradient.tile.within(area.bounds);
    let outline = area.outline.filter(|_| path == GradientPath::Shape).map(flatten);
    // The focus is a part of the shape also when the tile is larger: in the preset from a corner the
    // tile has its center there.
    let inner = fill_to.within(area.bounds);
    let distance = PathDistance { outline: outline.filter(|outline| !is_box(outline, tile)), tile, inner };
    Some(draw_gradient(painter, colors, &distance, area))
}

/// The outline as lines.
fn flatten(path: &ShapePath) -> Vec<(Point, Point)> {
    const STEPS: u32 = 12;
    let mut lines = Vec::new();
    let (mut start, mut current) = (Point::new(0.0, 0.0), Point::new(0.0, 0.0));
    for command in &path.commands {
        match *command {
            PathCommand::MoveTo(to) => {
                start = to;
                current = to;
            }
            PathCommand::LineTo(to) => {
                lines.push((current, to));
                current = to;
            }
            PathCommand::CubicTo(a, b, to) => {
                let from = current;
                for step in 1..=STEPS {
                    let t = f64::from(step) / f64::from(STEPS);
                    let s = 1.0 - t;
                    let mix = |p0: f64, p1: f64, p2: f64, p3: f64| {
                        s * s * s * p0 + 3.0 * s * s * t * p1 + 3.0 * s * t * t * p2 + t * t * t * p3
                    };
                    let next = Point::new(mix(from.x, a.x, b.x, to.x), mix(from.y, a.y, b.y, to.y));
                    lines.push((current, next));
                    current = next;
                }
            }
            PathCommand::Close => {
                lines.push((current, start));
                current = start;
            }
        }
    }
    lines
}

/// Whether the outline is the rectangle itself, for which there is a shorter way.
fn is_box(lines: &[(Point, Point)], tile: Rect) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    lines.iter().all(|(a, b)| {
        (near(a.x, b.x) && (near(a.x, tile.x) || near(a.x, tile.right())))
            || (near(a.y, b.y) && (near(a.y, tile.y) || near(a.y, tile.bottom())))
    })
}

/// How far a point is on the way from the inner rectangle of a path gradient to the outline.
struct PathDistance {
    outline: Option<Vec<(Point, Point)>>,
    tile: Rect,
    inner: Rect,
}

impl PathDistance {
    fn at(&self, point: Point) -> f64 {
        let inner = self.inner;
        if let Some(lines) = &self.outline {
            let center = inner.center();
            let (dx, dy) = (point.x - center.x, point.y - center.y);
            // Where the ray from the centre through the point leaves the shape, in lengths of the
            // way to the point.
            let reach = lines
                .iter()
                .filter_map(|(a, b)| {
                    let (ex, ey) = (b.x - a.x, b.y - a.y);
                    let cross = dx * ey - dy * ex;
                    if cross.abs() < 1e-12 {
                        return None;
                    }
                    let (ax, ay) = (a.x - center.x, a.y - center.y);
                    let along = (ax * ey - ay * ex) / cross;
                    let across = (ax * dy - ay * dx) / cross;
                    (along > 0.0 && (-1e-6..=1.0 + 1e-6).contains(&across)).then_some(along)
                })
                .fold(0.0, f64::max);
            return if reach > 0.0 { (1.0 / reach).min(1.0) } else { 0.0 };
        }
        let side = |value: f64, low: f64, inner_low: f64, inner_high: f64, high: f64| {
            if value < inner_low {
                (inner_low - value) / (inner_low - low).max(1e-9)
            } else if value > inner_high {
                (value - inner_high) / (high - inner_high).max(1e-9)
            } else {
                0.0
            }
        };
        let tile = self.tile;
        side(point.x, tile.x, inner.x, inner.right(), tile.right())
            .max(side(point.y, tile.y, inner.y, inner.bottom(), tile.bottom()))
            .min(1.0)
    }
}

/// Draws a gradient into a small image whose outermost pixels are at the edge of the shape. The part
/// it gives leaves out the outer half of them, which stretching would repeat.
fn draw_gradient(
    painter: &Painter<'_>,
    colors: &[(f64, Rgba)],
    distance: &PathDistance,
    area: &PaintArea<'_>,
) -> (Rc<Bitmap>, Rect) {
    let pixels = |size: f64| (size.ceil() as i32).clamp(2, 256);
    let size = PixelSize::new(pixels(area.bounds.width), pixels(area.bounds.height));
    let mut data = Vec::with_capacity(size.width as usize * size.height as usize * 4);
    for row in 0..size.height {
        for column in 0..size.width {
            let at = |index: i32, count: i32, start: f64, length: f64| {
                start + f64::from(index) / f64::from(count - 1) * length
            };
            let point = Point::new(
                at(column, size.width, area.bounds.x, area.bounds.width),
                at(row, size.height, area.bounds.y, area.bounds.height),
            );
            let color = color_at(colors, distance.at(point)).to_color();
            data.extend([color.r, color.g, color.b, color.a]);
        }
    }
    let bitmap = Rc::new(make_bitmap(painter.render, size, &mut data, DPI));
    (bitmap, Rect::new(0.5, 0.5, f64::from(size.width) - 1.0, f64::from(size.height) - 1.0))
}

const DPI: Vector = Vector::new(96.0, 96.0);

/// A brush that stretches a part of an image, in pixels, over the shape.
fn stretched_brush(bitmap: Rc<Bitmap>, source: Rect, area: &PaintArea<'_>) -> Rc<dyn IImmutableBrush> {
    let (from, to) = (area.relative(area.bounds.position()).point, area.relative(area.bounds.bottom_right()).point);
    let destination = RelativeRect::new(from.x, from.y, to.x - from.x, to.y - from.y, RelativeUnit::Relative);
    let size = bitmap.pixel_size();
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let source = RelativeRect::new(
        source.x / width,
        source.y / height,
        source.width / width,
        source.height / height,
        RelativeUnit::Relative,
    );
    Rc::new(ImmutableImageBrush::new(
        Some(bitmap),
        AlignmentX::Left,
        AlignmentY::Top,
        Some(destination),
        1.0,
        None,
        RelativePoint::default(),
        Some(source),
        Stretch::Fill,
        TileMode::None,
        None,
    ))
}

/// A brush that repeats a whole image, whose first tile is `first`. The tile of the brush is as
/// large as the image and a transform gives it its size: a backend makes tiles of whole pixels.
fn tiled_brush(bitmap: Rc<Bitmap>, first: Rect, tile_mode: TileMode) -> Rc<dyn IImmutableBrush> {
    let size = bitmap.pixel_size();
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let transform =
        Matrix::create_scale(first.width / width, first.height / height) * Matrix::create_translation(first.x, first.y);
    Rc::new(ImmutableImageBrush::new(
        Some(bitmap),
        AlignmentX::Left,
        AlignmentY::Top,
        Some(RelativeRect::new(0.0, 0.0, width, height, RelativeUnit::Absolute)),
        1.0,
        Some(Rc::new(ImmutableTransform::new(transform))),
        RelativePoint::new(0.0, 0.0, RelativeUnit::Absolute),
        None,
        Stretch::Fill,
        tile_mode,
        None,
    ))
}

/// The side of a tile of a pattern, in device-independent pixels.
const PATTERN_SIZE: f64 = 8.0;

fn pattern_brush(painter: &Painter<'_>, pattern: &PatternFill, colors: &ColorContext<'_>) -> Rc<dyn IImmutableBrush> {
    let (foreground, background) =
        (pattern.foreground.resolve(colors).to_color(), pattern.background.resolve(colors).to_color());
    // Each dot is a square of pixels, so that it keeps its edges when the slide is scaled.
    const DOT: usize = 4;
    const SIDE: usize = 8 * DOT;
    let rows = pattern.kind.rows();
    let mut data = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let is_set = rows[y / DOT] & (0x80 >> (x / DOT)) != 0;
            let color = if is_set { foreground } else { background };
            data.extend([color.r, color.g, color.b, color.a]);
        }
    }
    let size = PixelSize::new(SIDE as i32, SIDE as i32);
    let bitmap = Rc::new(make_bitmap(painter.render, size, &mut data, DPI));
    tiled_brush(bitmap, Rect::new(0.0, 0.0, PATTERN_SIZE, PATTERN_SIZE), TileMode::Tile)
}

/// A part of an image, in parts of its size, and the rectangle it is drawn into.
pub(super) fn crop(insets: RelativeInsets, target: Rect) -> (Rect, Rect) {
    let part = |value: i32| f64::from(value) / 100_000.0;
    let (left, top, right, bottom) = (part(insets.left), part(insets.top), part(insets.right), part(insets.bottom));
    let (width, height) = (1.0 - left - right, 1.0 - top - bottom);
    if width <= 0.0 || height <= 0.0 {
        return (Rect::new(0.0, 0.0, 1.0, 1.0), target);
    }
    // A negative inset leaves a margin in the target; only what the image has is drawn.
    let source = Rect::from_points(
        Point::new(left.max(0.0), top.max(0.0)),
        Point::new(1.0 - right.max(0.0), 1.0 - bottom.max(0.0)),
    );
    let place = |x: f64, y: f64| {
        Point::new(target.x + (x - left) / width * target.width, target.y + (y - top) / height * target.height)
    };
    (source, Rect::from_points(place(source.x, source.y), place(source.right(), source.bottom())))
}

/// A tile of a picture fill: the part of the image, the rectangle of the first tile, and how the
/// others follow.
pub(super) fn tile(picture: &PictureFill, natural: Size, bounds: Rect) -> Option<(Rect, TileMode)> {
    let Some(PictureMode::Tile { offset, scale, flip, alignment }) = picture.mode else { return None };
    let (source, _) = crop(picture.crop, bounds);
    let width = natural.width * source.width * f64::from(scale.0) / 100_000.0;
    let height = natural.height * source.height * f64::from(scale.1) / 100_000.0;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let (fx, fy) = alignment.fraction();
    let first = Rect::new(
        bounds.x + (bounds.width - width) * fx + emu_to_pixels(offset.0),
        bounds.y + (bounds.height - height) * fy + emu_to_pixels(offset.1),
        width,
        height,
    );
    let mode = match flip {
        TileFlip::None => TileMode::Tile,
        TileFlip::Horizontal => TileMode::FlipX,
        TileFlip::Vertical => TileMode::FlipY,
        TileFlip::Both => TileMode::FlipXY,
    };
    Some((first, mode))
}

fn picture_brush(
    painter: &Painter<'_>,
    picture: &PictureFill,
    colors: &ColorContext<'_>,
    area: &PaintArea<'_>,
) -> Option<Rc<dyn IImmutableBrush>> {
    let content = painter.picture_in(&picture.blip, colors)?;
    let natural = painter.natural_size(&picture.blip, &content);
    let ImageContent::Bitmap(bitmap) = content else { return None };
    if let Some((first, mode)) = tile(picture, natural, area.bounds) {
        // Twice the size of the tile is enough for a slide on a dense display.
        let largest = Size::new(first.width * 2.0, first.height * 2.0);
        let bitmap = painter.images.part(&bitmap, crop(picture.crop, first).0, largest, painter.render);
        return Some(tiled_brush(bitmap, first, mode));
    }
    let insets = match picture.mode {
        Some(PictureMode::Stretch(insets)) => insets,
        _ => RelativeInsets::ZERO,
    };
    let (source, destination) = crop(picture.crop, insets.within(area.bounds));
    let size = bitmap.pixel_size();
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let source = Rect::new(source.x * width, source.y * height, source.width * width, source.height * height);
    Some(stretched_brush(bitmap, source, &PaintArea { bounds: destination, ..*area }))
}

/// A brush from opaque to clear along a line of a rectangle, for a reflection.
pub(super) fn fade_brush(from: Point, to: Point, stops: &[(f64, f64)], area: Rect) -> Rc<dyn IImmutableBrush> {
    let area = PaintArea::new(area);
    let stops: Vec<_> = stops
        .iter()
        .map(|(position, alpha)| {
            ImmutableGradientStop::new(*position, Rgba { alpha: *alpha, ..Rgba::BLACK }.to_color())
        })
        .collect();
    Rc::new(ImmutableLinearGradientBrush::new(
        &stops,
        1.0,
        None::<Rc<ImmutableTransform>>,
        None,
        GradientSpreadMethod::Pad,
        Some(area.relative(from)),
        Some(area.relative(to)),
        None,
    ))
}
