//! Draws an evaluated frame through the drawing context: groups push their transform, opacity
//! and clip geometry, and fills and strokes draw `StreamGeometry` with immutable brushes and
//! pens. The drawing context is the GPU path of every backend (Skia and Vello); nothing is
//! rasterised on the CPU.

use crate::evaluate::{Clip, Node, Paint, Path, Pen, Rgba, Segment};
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::media::immutable::{
    ImmutableDashStyle, ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutablePen,
    ImmutableRadialGradientBrush, ImmutableSolidColorBrush,
};
use ferroui_base::media::{
    Color, DrawingContext, FillRule, Geometry, GradientSpreadMethod, IBrush, IImage, IPen,
    PenLineCap, PenLineJoin, PushedState, StreamGeometry,
};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::{Point, Rect, Ref, RelativePoint, RelativeScalar, RelativeUnit};
use std::rc::Rc;

/// The bitmaps of the embedded images of a document, decoded once.
pub(crate) trait ImageLookup {
    fn bitmap(&self, asset: &str) -> Option<Rc<Bitmap>>;
}

fn geometry(paths: &[Path], even_odd: bool) -> Option<Ref<Geometry>> {
    let geometry = StreamGeometry::new();
    let mut any = false;
    {
        let mut context = geometry.open();
        context.set_fill_rule(if even_odd {
            FillRule::EvenOdd
        } else {
            FillRule::NonZero
        });
        for path in paths {
            let mut open = false;
            for segment in &path.segments {
                match *segment {
                    Segment::Move(p) => {
                        if open {
                            context.end_figure(false);
                        }
                        context.begin_figure(Point::new(p[0], p[1]), true);
                        open = true;
                        any = true;
                    }
                    Segment::Line(p) if open => context.line_to(Point::new(p[0], p[1]), true),
                    Segment::Cubic(a, b, c) if open => context.cubic_bezier_to(
                        Point::new(a[0], a[1]),
                        Point::new(b[0], b[1]),
                        Point::new(c[0], c[1]),
                        true,
                    ),
                    Segment::Close if open => {
                        context.end_figure(true);
                        open = false;
                    }
                    _ => {}
                }
            }
            if open {
                context.end_figure(false);
            }
        }
    }
    any.then(|| geometry.upcast())
}

fn color(rgba: Rgba) -> Color {
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::from_argb(byte(rgba[3]), byte(rgba[0]), byte(rgba[1]), byte(rgba[2]))
}

fn absolute(p: [f64; 2]) -> Option<RelativePoint> {
    Some(RelativePoint::new(p[0], p[1], RelativeUnit::Absolute))
}

fn stops(stops: &[(f64, Rgba)]) -> Vec<ImmutableGradientStop> {
    stops
        .iter()
        .map(|(offset, rgba)| ImmutableGradientStop::new(*offset, color(*rgba)))
        .collect()
}

pub(crate) fn brush(paint: &Paint) -> Rc<dyn IBrush> {
    let origin = Some(RelativePoint::new(0.0, 0.0, RelativeUnit::Absolute));
    match paint {
        Paint::Solid { color: c, opacity } => {
            Rc::new(ImmutableSolidColorBrush::with_opacity(color(*c), *opacity))
        }
        Paint::Linear {
            start,
            end,
            stops: s,
            opacity,
        } => Rc::new(ImmutableLinearGradientBrush::new(
            &stops(s),
            *opacity,
            None,
            origin,
            GradientSpreadMethod::Pad,
            absolute(*start),
            absolute(*end),
            None,
        )),
        Paint::Radial {
            center,
            focus,
            radius,
            stops: s,
            opacity,
        } => {
            let radius = Some(RelativeScalar::new(*radius, RelativeUnit::Absolute));
            Rc::new(ImmutableRadialGradientBrush::new(
                &stops(s),
                *opacity,
                None,
                origin,
                GradientSpreadMethod::Pad,
                absolute(*center),
                absolute(*focus),
                radius,
                radius,
                None,
            ))
        }
    }
}

fn pen(paint: &Paint, pen: &Pen) -> Option<Rc<dyn IPen>> {
    let brush = brush(paint).into_immutable_brush()?;
    let width = pen.width;
    // The dashes of a pen are in units of its thickness; those of Lottie in path units.
    let dashes = (!pen.dashes.is_empty() && width > 0.0).then(|| {
        let dashes: Vec<f64> = pen.dashes.iter().map(|d| d / width).collect();
        Rc::new(ImmutableDashStyle::new(
            Some(&dashes),
            pen.dash_offset / width,
        ))
    });
    let cap = match pen.cap {
        1 => PenLineCap::Flat,
        3 => PenLineCap::Square,
        _ => PenLineCap::Round,
    };
    let join = match pen.join {
        1 => PenLineJoin::Miter,
        3 => PenLineJoin::Bevel,
        _ => PenLineJoin::Round,
    };
    Some(Rc::new(ImmutablePen::new(
        Some(brush),
        width,
        dashes,
        cap,
        join,
        pen.miter_limit.max(0.0),
    )))
}

fn push_clips(context: &mut DrawingContext<'_>, clips: &[Clip]) -> Vec<PushedState> {
    let mut pushed = Vec::with_capacity(clips.len());
    for clip in clips {
        if let Some(geometry) = geometry(&clip.paths, clip.even_odd) {
            pushed.push(context.push_geometry_clip(&geometry));
        }
    }
    pushed
}

/// Draws `nodes` in order.
pub(crate) fn draw(nodes: &[Node], context: &mut DrawingContext<'_>, images: &dyn ImageLookup) {
    for node in nodes {
        match node {
            Node::Group {
                transform,
                opacity,
                clips,
                children,
            } => {
                if *opacity <= 0.0 || children.is_empty() {
                    continue;
                }
                let transform_state =
                    (!transform.is_identity()).then(|| context.push_transform(*transform));
                let opacity_state = (*opacity < 1.0).then(|| context.push_opacity(*opacity));
                let clips = push_clips(context, clips);
                draw(children, context, images);
                // Popped in the reverse order of the pushes.
                for state in clips.into_iter().rev() {
                    context.pop(state);
                }
                if let Some(state) = opacity_state {
                    context.pop(state);
                }
                if let Some(state) = transform_state {
                    context.pop(state);
                }
            }
            Node::Fill {
                paths,
                paint,
                even_odd,
            } => {
                if let Some(geometry) = geometry(paths, *even_odd) {
                    context.draw_geometry(Some(&brush(paint)), None, &geometry);
                }
            }
            Node::Stroke {
                paths,
                paint,
                pen: p,
            } => {
                if let (Some(geometry), Some(pen)) = (geometry(paths, false), pen(paint, p)) {
                    context.draw_geometry(None, Some(&pen), &geometry);
                }
            }
            Node::Image {
                asset,
                width,
                height,
            } => {
                if let Some(bitmap) = images.bitmap(asset) {
                    let size = bitmap.size();
                    bitmap.draw(
                        context,
                        Rect::new(0.0, 0.0, size.width, size.height),
                        Rect::new(0.0, 0.0, *width, *height),
                    );
                }
            }
        }
    }
}
