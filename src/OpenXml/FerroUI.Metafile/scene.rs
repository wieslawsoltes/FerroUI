//! The operations of a picture as commands of the rendering contracts.

use crate::bitmap::{Image, Pixels};
use crate::operation::{
    Cap, Drawing, Gradient, Join, Mix, Operation, Paint, Picture, Repeat, Stroke, Text, Tiles,
};
use crate::outline::Outline;
use crate::region::{Combine, Region};
use crate::text::Fonts;
use ferroui_drawingml::drawing::{DrawCommand, Group, Layer, Scene};
use ferroui_drawingml::geometry::PathCommand;
use ferroui_geometry::{
    Matrix, PixelSize, Point, Rect, RelativePoint, RelativeRect, RelativeUnit, Size, Vector,
};
use ferroui_graphics_contracts::platform::{AlphaFormat, PixelFormat};
use ferroui_rendering_contracts::media::imaging::{Bitmap, BitmapBlendingMode};
use ferroui_rendering_contracts::media::immutable::{
    ImmutableDashStyle, ImmutableGradientStop, ImmutableImageBrush, ImmutableLinearGradientBrush,
    ImmutablePen, ImmutableSolidColorBrush, ImmutableTransform,
};
use ferroui_rendering_contracts::media::{
    AlignmentX, AlignmentY, FillRule, GeometryCombineMode, GradientSpreadMethod, IBrush,
    IImmutableBrush, IPen, PenLineCap, PenLineJoin, Stretch, TileMode,
};
use ferroui_rendering_contracts::platform::{IGeometryImpl, IPlatformRenderInterface};
use std::collections::HashMap;
use std::io::Cursor;
use std::rc::Rc;
use std::sync::Arc;

type Geometry = Arc<dyn IGeometryImpl>;

/// How far something may be drawn beyond the edge of the picture before it is cut, in 1/96 inch.
/// Lines on the edge are as wide as the others.
const MARGIN: f64 = 2.0;

/// The scene of a picture.
pub(crate) fn scene(
    picture: &Picture,
    render: &dyn IPlatformRenderInterface,
    fonts: Option<&Fonts>,
) -> Scene {
    let mut painter = Painter {
        render,
        fonts,
        bitmaps: HashMap::new(),
        pictures: HashMap::new(),
        frame: Rect::default(),
    };
    painter.picture(picture)
}

/// The rectangle of a fill, larger by what goes under the next one beside it. Programs draw gradients
/// with such rectangles, and with smooth edges there would be lines between them.
fn over_the_edge(operation: &Operation, next: &Operation) -> Option<Rect> {
    // A pixel on the edge is covered whole then.
    const OVERLAP: f64 = 1.0;
    let filled = |operation: &Operation| match &operation.drawing {
        Drawing::Fill {
            outline,
            paint: Paint::Solid(color),
        } if color.a == 255 && operation.mix == Mix::Cover => outline.as_rect(),
        _ => None,
    };
    let (rect, next) = (filled(operation)?, filled(next)?);
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let (mut left, mut top, mut right, mut bottom) = (rect.x, rect.y, rect.right(), rect.bottom());
    if near(rect.x, next.x) && near(rect.width, next.width) {
        let overlap = OVERLAP.min(next.height);
        if near(bottom, next.y) {
            bottom += overlap;
        } else if near(top, next.bottom()) {
            top -= overlap;
        }
    } else if near(rect.y, next.y) && near(rect.height, next.height) {
        let overlap = OVERLAP.min(next.width);
        if near(right, next.x) {
            right += overlap;
        } else if near(left, next.right()) {
            left -= overlap;
        }
    }
    Some(Rect::new(left, top, right - left, bottom - top))
}

struct Painter<'a> {
    render: &'a dyn IPlatformRenderInterface,
    fonts: Option<&'a Fonts>,
    /// The bitmaps by the addresses of their images, which the picture keeps.
    bitmaps: HashMap<*const Image, Option<Rc<Bitmap>>>,
    /// The pictures in this one, by their addresses.
    pictures: HashMap<*const Picture, Rc<Scene>>,
    /// The picture that is drawn.
    frame: Rect,
}

fn absolute(point: Point) -> RelativePoint {
    RelativePoint::new(point.x, point.y, RelativeUnit::Absolute)
}

/// From the unit square to a rectangle.
fn from_unit(rect: Rect) -> Matrix {
    Matrix::new(rect.width, 0.0, 0.0, rect.height, rect.x, rect.y)
}

impl Painter<'_> {
    fn picture(&mut self, picture: &Picture) -> Scene {
        let frame = Rect::from_size(picture.size);
        let before = std::mem::replace(&mut self.frame, frame.inflate(MARGIN));
        let mut scene = Scene::new();
        let operations = &picture.operations;
        let mut first = 0;
        while first < operations.len() {
            // What has the same clip is drawn in one group.
            let clip = &operations[first].clip;
            let count = operations[first..]
                .iter()
                .take_while(|next| Rc::ptr_eq(&next.clip, clip))
                .count();
            let mut content = self.operations(&operations[first..first + count]);
            first += count;
            if content.is_empty() {
                continue;
            }
            let clips = self.clips(clip);
            for geometry in clips.into_iter().rev() {
                let group = Group {
                    clip: Some(geometry),
                    content: Rc::new(content),
                    ..Group::default()
                };
                content = Scene::new();
                content.group(group);
            }
            scene.append(&content);
        }
        let bounds = scene.bounds();
        if !self.frame.contains_rect(bounds) {
            let clip = Some(self.render.create_rectangle_geometry(frame));
            let mut cut = Scene::new();
            cut.group(Group {
                clip,
                content: Rc::new(scene),
                ..Group::default()
            });
            scene = cut;
        }
        self.frame = before;
        scene
    }

    fn operations(&mut self, operations: &[Operation]) -> Scene {
        let mut scene = Scene::new();
        let mut rest = operations;
        while let Some((operation, others)) = rest.split_first() {
            rest = others;
            let mut content = Scene::new();
            let mut pen = None;
            // A fill and the line around it are one command.
            if let (Drawing::Fill { outline, .. }, Some(next)) =
                (&operation.drawing, others.first())
            {
                if let Drawing::Stroke {
                    outline: line,
                    stroke,
                } = &next.drawing
                {
                    if Rc::ptr_eq(outline, line)
                        && stroke.stretch.is_none()
                        && next.mix == operation.mix
                    {
                        pen = self.pen(stroke, Matrix::IDENTITY);
                        rest = &others[1..];
                    }
                }
            }
            match others
                .first()
                .and_then(|next| over_the_edge(operation, next))
            {
                Some(rect) if pen.is_none() => {
                    let Drawing::Fill { paint, .. } = &operation.drawing else {
                        continue;
                    };
                    let brush = self.brush(paint, Matrix::IDENTITY);
                    content.geometry(&self.render.create_rectangle_geometry(rect), brush, None);
                }
                _ => self.draw(&operation.drawing, pen, &mut content),
            }
            let blend = match operation.mix {
                Mix::Cover => {
                    scene.append(&content);
                    continue;
                }
                Mix::Multiply => BitmapBlendingMode::Multiply,
                Mix::Screen => BitmapBlendingMode::Screen,
                Mix::Difference => BitmapBlendingMode::Difference,
            };
            let layer = Some(Layer {
                blend,
                opacity: 1.0,
            });
            scene.group(Group {
                layer,
                content: Rc::new(content),
                ..Group::default()
            });
        }
        scene
    }

    fn draw(&mut self, drawing: &Drawing, pen: Option<Rc<dyn IPen>>, scene: &mut Scene) {
        match drawing {
            Drawing::Fill { outline, paint } => {
                let brush = self.brush(paint, Matrix::IDENTITY);
                scene.geometry(&self.geometry(outline), brush, pen);
            }
            Drawing::Stroke { outline, stroke } => match stroke.stretch.and_then(|stretch| {
                let back = stretch.try_invert()?;
                Some((stretch, back))
            }) {
                // The line is drawn where the pen is round, and stretched with it.
                Some((stretch, back)) => {
                    let pen = self.pen(stroke, back);
                    let mut content = Scene::new();
                    content.geometry(&self.geometry(&outline.transformed(back)), None, pen);
                    scene.transformed(&Rc::new(content), stretch);
                }
                None => {
                    let pen = self.pen(stroke, Matrix::IDENTITY);
                    scene.geometry(&self.geometry(outline), None, pen);
                }
            },
            Drawing::Image {
                image,
                source,
                target,
                opacity,
            } => {
                let Some(bitmap) = self.bitmap(image) else {
                    return;
                };
                let size = bitmap.pixel_size();
                // The image may have another size than the file says.
                let (across, down) = (
                    f64::from(size.width) / f64::from(image.width().max(1)),
                    f64::from(size.height) / f64::from(image.height().max(1)),
                );
                let source = Rect::new(
                    source.x * across,
                    source.y * down,
                    source.width * across,
                    source.height * down,
                );
                let is_upright =
                    target.m12 == 0.0 && target.m21 == 0.0 && target.m11 > 0.0 && target.m22 > 0.0;
                let unit = Rect::new(0.0, 0.0, 1.0, 1.0);
                if is_upright {
                    let target = unit.transform_to_aabb(*target);
                    scene.push(DrawCommand::Image {
                        bitmap,
                        opacity: *opacity,
                        source,
                        target,
                    });
                } else {
                    let mut content = Scene::new();
                    content.push(DrawCommand::Image {
                        bitmap,
                        opacity: *opacity,
                        source,
                        target: source,
                    });
                    if let Some(to_unit) = from_unit(source).try_invert() {
                        scene.transformed(&Rc::new(content), to_unit * *target);
                    }
                }
            }
            Drawing::Text { text, paint } => self.text(text, paint, scene),
            Drawing::Picture { picture, matrix } => {
                let content = match self.pictures.get(&Rc::as_ptr(picture)) {
                    Some(known) => Rc::clone(known),
                    None => {
                        let content = Rc::new(self.picture(picture));
                        self.pictures
                            .insert(Rc::as_ptr(picture), Rc::clone(&content));
                        content
                    }
                };
                scene.transformed(&content, *matrix);
            }
        }
    }

    fn text(&mut self, text: &Text, paint: &Paint, scene: &mut Scene) {
        let Some(fonts) = self.fonts else { return };
        let matrix = Matrix::create_scale(text.stretch, 1.0) * text.matrix;
        let Some(back) = matrix.try_invert() else {
            return;
        };
        let Some(brush) = self.brush(paint, back) else {
            return;
        };
        let glyphs = fonts.glyphs(text);
        let mut content = Scene::new();
        for run in &glyphs.runs {
            content.glyphs(run.platform_impl_with(self.render), Rc::clone(&brush));
        }
        for line in &glyphs.lines {
            content.geometry(
                &self.render.create_rectangle_geometry(*line),
                Some(Rc::clone(&brush)),
                None,
            );
        }
        scene.transformed(&Rc::new(content), matrix);
    }

    /// The paint as a brush. `back` leads from the picture to where the brush is used.
    fn brush(&mut self, paint: &Paint, back: Matrix) -> Option<Rc<dyn IBrush>> {
        self.immutable_brush(paint, back)
            .map(|brush| brush as Rc<dyn IBrush>)
    }

    fn immutable_brush(&mut self, paint: &Paint, back: Matrix) -> Option<Rc<dyn IImmutableBrush>> {
        Some(match paint {
            Paint::Solid(color) => Rc::new(ImmutableSolidColorBrush::new(*color)),
            Paint::Gradient(gradient) => Rc::new(linear_brush(gradient, back)),
            Paint::Tiles(tiles) => Rc::new(tiled_brush(self.bitmap(&tiles.image)?, tiles, back)),
        })
    }

    fn pen(&mut self, stroke: &Stroke, back: Matrix) -> Option<Rc<dyn IPen>> {
        let brush = self.immutable_brush(&stroke.paint, back)?;
        let dashes = (!stroke.dashes.is_empty()).then(|| {
            Rc::new(ImmutableDashStyle::new(
                Some(&stroke.dashes),
                stroke.dash_offset,
            ))
        });
        let cap = match stroke.cap {
            Cap::Flat => PenLineCap::Flat,
            Cap::Square => PenLineCap::Square,
            Cap::Round => PenLineCap::Round,
        };
        let join = match stroke.join {
            Join::Miter => PenLineJoin::Miter,
            Join::Bevel => PenLineJoin::Bevel,
            Join::Round => PenLineJoin::Round,
        };
        Some(Rc::new(ImmutablePen::new(
            Some(brush),
            stroke.width,
            dashes,
            cap,
            join,
            stroke.miter_limit,
        )))
    }

    fn bitmap(&mut self, image: &Rc<Image>) -> Option<Rc<Bitmap>> {
        let render = self.render;
        let make = || {
            let bitmap = match &**image {
                Image::Pixels(pixels) => load_pixels(render, pixels)?,
                Image::Encoded { data, .. } => {
                    Bitmap::from_impl(render.load_bitmap(&mut Cursor::new(&**data)).ok()?)
                }
            };
            Some(Rc::new(bitmap))
        };
        self.bitmaps
            .entry(Rc::as_ptr(image))
            .or_insert_with(make)
            .clone()
    }

    fn geometry(&self, outline: &Outline) -> Geometry {
        if let Some(rect) = outline.as_rect() {
            return self.render.create_rectangle_geometry(rect);
        }
        let mut builder = self.render.create_stream_geometry_builder(None);
        builder.set_fill_rule(if outline.winding {
            FillRule::NonZero
        } else {
            FillRule::EvenOdd
        });
        let (mut is_open, mut start) = (false, Point::default());
        for command in &outline.commands {
            // After a close, the next figure goes on from where the last one began.
            if !is_open && !matches!(command, PathCommand::MoveTo(_) | PathCommand::Close) {
                builder.begin_figure(start, true);
                is_open = true;
            }
            match *command {
                PathCommand::MoveTo(to) => {
                    if is_open {
                        builder.end_figure(false);
                        is_open = false;
                    }
                    start = to;
                }
                PathCommand::LineTo(to) => builder.line_to(to, true),
                PathCommand::CubicTo(a, b, to) => builder.cubic_bezier_to(a, b, to, true),
                PathCommand::Close => {
                    if is_open {
                        builder.end_figure(true);
                        is_open = false;
                    }
                }
            }
        }
        if is_open {
            builder.end_figure(false);
        }
        let geometry = builder.to_geometry();
        builder.dispose();
        geometry
    }

    /// The clips that come to a region together.
    fn clips(&mut self, region: &Region) -> Vec<Geometry> {
        match region {
            Region::All => Vec::new(),
            Region::Combined {
                how: Combine::Intersect,
                first,
                second,
                ..
            } => {
                let mut clips = self.clips(first);
                clips.extend(self.clips(second));
                clips
            }
            region => vec![self.region(region)],
        }
    }

    fn region(&mut self, region: &Region) -> Geometry {
        match region {
            Region::All => self.render.create_rectangle_geometry(self.frame),
            Region::Rects(rects) => match rects[..] {
                [rect] => self.render.create_rectangle_geometry(rect),
                _ => {
                    let mut outline = Outline {
                        winding: true,
                        ..Outline::default()
                    };
                    rects
                        .iter()
                        .for_each(|rect| outline.append(&Outline::of_rect(*rect)));
                    self.geometry(&outline)
                }
            },
            Region::Outline(outline) => self.geometry(outline),
            Region::Stroke(outline, stroke) => {
                // Only the form of the line counts.
                let stroke = Stroke {
                    paint: Paint::Solid(crate::gdi::BLACK),
                    ..Stroke::clone(stroke)
                };
                match self.pen(&stroke, Matrix::IDENTITY) {
                    Some(pen) => self.geometry(outline).get_widened_geometry(&*pen),
                    None => self.geometry(outline),
                }
            }
            Region::Texts(texts) => {
                let mut letters: Vec<Geometry> = Vec::new();
                for text in texts.iter() {
                    let Some(fonts) = self.fonts else { continue };
                    let matrix = Matrix::create_scale(text.stretch, 1.0) * text.matrix;
                    for run in fonts.glyphs(text).runs {
                        letters.push(
                            self.render
                                .build_glyph_run_geometry(&run)
                                .with_transform(matrix),
                        );
                    }
                }
                self.render
                    .create_geometry_group(FillRule::NonZero, &letters)
            }
            Region::Combined {
                how, first, second, ..
            } => {
                let (first, second) = (self.region(first), self.region(second));
                let how = match how {
                    Combine::Intersect => GeometryCombineMode::Intersect,
                    Combine::Union => GeometryCombineMode::Union,
                    Combine::Xor => GeometryCombineMode::Xor,
                    Combine::Exclude => GeometryCombineMode::Exclude,
                };
                self.render.create_combined_geometry(how, first, second)
            }
        }
    }
}

fn linear_brush(gradient: &Gradient, back: Matrix) -> ImmutableLinearGradientBrush {
    let stops: Vec<_> = gradient
        .stops
        .iter()
        .map(|(position, color)| ImmutableGradientStop::new(*position, *color))
        .collect();
    let spread = match gradient.repeat {
        Repeat::Once => GradientSpreadMethod::Pad,
        Repeat::Tile => GradientSpreadMethod::Repeat,
        Repeat::FlipX | Repeat::FlipY | Repeat::FlipXY => GradientSpreadMethod::Reflect,
    };
    ImmutableLinearGradientBrush::new(
        &stops,
        1.0,
        Some(Rc::new(ImmutableTransform::new(gradient.matrix * back))),
        Some(absolute(Point::default())),
        spread,
        Some(absolute(gradient.from)),
        Some(absolute(gradient.to)),
        None,
    )
}

fn tiled_brush(bitmap: Rc<Bitmap>, tiles: &Tiles, back: Matrix) -> ImmutableImageBrush {
    let size = bitmap.pixel_size();
    let (width, height) = (
        f64::from(tiles.image.width()),
        f64::from(tiles.image.height()),
    );
    // The image may have another size than the file says, or the file says none.
    let size = Size::new(
        if width > 0.0 {
            width
        } else {
            f64::from(size.width)
        },
        if height > 0.0 {
            height
        } else {
            f64::from(size.height)
        },
    );
    ImmutableImageBrush::new(
        Some(bitmap),
        AlignmentX::Left,
        AlignmentY::Top,
        Some(RelativeRect::new(
            0.0,
            0.0,
            size.width,
            size.height,
            RelativeUnit::Absolute,
        )),
        1.0,
        Some(Rc::new(ImmutableTransform::new(tiles.matrix * back))),
        absolute(Point::default()),
        None,
        Stretch::Fill,
        match tiles.repeat {
            Repeat::Tile => TileMode::Tile,
            Repeat::FlipX => TileMode::FlipX,
            Repeat::FlipY => TileMode::FlipY,
            Repeat::FlipXY => TileMode::FlipXY,
            Repeat::Once => TileMode::None,
        },
        None,
    )
}

fn load_pixels(render: &dyn IPlatformRenderInterface, pixels: &Pixels) -> Option<Bitmap> {
    let size = PixelSize::new(
        i32::try_from(pixels.width).ok()?,
        i32::try_from(pixels.height).ok()?,
    );
    let times = |value: u8, alpha: u8| ((u16::from(value) * u16::from(alpha) + 127) / 255) as u8;
    let data: Vec<u8> = pixels
        .data
        .iter()
        .flat_map(|[red, green, blue, alpha]| {
            [
                times(*red, *alpha),
                times(*green, *alpha),
                times(*blue, *alpha),
                *alpha,
            ]
        })
        .collect();
    let stride = size.width.checked_mul(4)?;
    Some(Bitmap::from_impl(render.load_bitmap_from_pixels(
        PixelFormat::RGBA8888,
        AlphaFormat::Premul,
        &data,
        size,
        Vector::new(96.0, 96.0),
        stride,
    )))
}
