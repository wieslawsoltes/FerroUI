//! A composition evaluated at a frame: a tree of groups (transform, opacity, clips) and paint
//! operations (fills and strokes of paths, images), ready to draw.
//!
//! The order of a shape list follows Lottie: an item draws above the items after it, a fill or
//! a stroke paints the geometry of the items before it in its list (sub-groups included), and a
//! trim or a repeater modifies what is before it. Layers draw in reverse order of the list.

use crate::model::{
    BezierShape, Composition, Dash, Gradient, Layer, LayerKind, Mask, Position, ShapeItem,
    StrokeStyle, Transform, MAX_DEPTH,
};
use ferroui_base::Matrix;

/// A segment of a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Segment {
    Move([f64; 2]),
    Line([f64; 2]),
    Cubic([f64; 2], [f64; 2], [f64; 2]),
    Close,
}

/// A path of one or more figures.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Path {
    pub segments: Vec<Segment>,
}

impl Path {
    fn map(&self, matrix: &Matrix) -> Path {
        let map = |p: [f64; 2]| {
            let q = matrix.transform(ferroui_base::Point::new(p[0], p[1]));
            [q.x, q.y]
        };
        Path {
            segments: self
                .segments
                .iter()
                .map(|s| match *s {
                    Segment::Move(p) => Segment::Move(map(p)),
                    Segment::Line(p) => Segment::Line(map(p)),
                    Segment::Cubic(a, b, c) => Segment::Cubic(map(a), map(b), map(c)),
                    Segment::Close => Segment::Close,
                })
                .collect(),
        }
    }
}

/// An RGBA colour with components from 0 to 1.
pub(crate) type Rgba = [f64; 4];

/// What a fill or a stroke paints with. `opacity` is from 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Paint {
    Solid {
        color: Rgba,
        opacity: f64,
    },
    Linear {
        start: [f64; 2],
        end: [f64; 2],
        stops: Vec<(f64, Rgba)>,
        opacity: f64,
    },
    Radial {
        center: [f64; 2],
        focus: [f64; 2],
        radius: f64,
        stops: Vec<(f64, Rgba)>,
        opacity: f64,
    },
}

/// The pen of a stroke.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pen {
    pub width: f64,
    /// 1 butt, 2 round, 3 square.
    pub cap: u8,
    /// 1 miter, 2 round, 3 bevel.
    pub join: u8,
    pub miter_limit: f64,
    /// Dash and gap lengths, in the units of the path.
    pub dashes: Vec<f64>,
    pub dash_offset: f64,
}

/// A clip: the area inside `paths` (with `even_odd` the area of an odd winding).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Clip {
    pub paths: Vec<Path>,
    pub even_odd: bool,
}

/// A node of an evaluated frame, in drawing order within its parent.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Node {
    Group {
        transform: Matrix,
        opacity: f64,
        clips: Vec<Clip>,
        children: Vec<Node>,
    },
    Fill {
        paths: Vec<Path>,
        paint: Paint,
        even_odd: bool,
    },
    Stroke {
        paths: Vec<Path>,
        paint: Paint,
        pen: Pen,
    },
    Image {
        asset: String,
        width: f64,
        height: f64,
    },
}

/// The control point of a quarter circle of radius one.
const KAPPA: f64 = 0.552_284_749_830_793_6;

fn transform_matrix(transform: &Transform, frame: f64) -> (Matrix, f64) {
    let anchor = transform.anchor.point_at(frame);
    let position = match &transform.position {
        Position::Joined(p) => p.point_at(frame),
        Position::Split { x, y } => [x.scalar_at(frame), y.scalar_at(frame)],
    };
    let scale = transform.scale.point_at(frame);
    let rotation = transform.rotation.scalar_at(frame).to_radians();
    let skew = transform.skew.scalar_at(frame).to_radians();
    let skew_axis = transform.skew_axis.scalar_at(frame).to_radians();
    let mut matrix = Matrix::create_translation(-anchor[0], -anchor[1])
        * Matrix::create_scale(
            scale[0] / 100.0,
            scale.get(1).copied().unwrap_or(scale[0]) / 100.0,
        );
    if skew != 0.0 {
        matrix = matrix
            * Matrix::create_rotation(-skew_axis)
            * Matrix::create_skew(-skew, 0.0)
            * Matrix::create_rotation(skew_axis);
    }
    matrix = matrix
        * Matrix::create_rotation(rotation)
        * Matrix::create_translation(position[0], position[1]);
    let opacity = (transform.opacity.scalar_at(frame) / 100.0).clamp(0.0, 1.0);
    (matrix, opacity)
}

fn color(values: &[f64]) -> Rgba {
    let scale = if values.iter().take(3).any(|v| *v > 1.0) {
        255.0
    } else {
        1.0
    };
    let c = |i: usize, d: f64| {
        (values.get(i).copied().unwrap_or(d) / if i < 3 { scale } else { 1.0 }).clamp(0.0, 1.0)
    };
    [c(0, 0.0), c(1, 0.0), c(2, 0.0), c(3, 1.0)]
}

fn bezier_path(shape: &BezierShape) -> Path {
    let count = shape.vertices.len();
    let mut segments = Vec::with_capacity(count + 2);
    if count == 0 {
        return Path::default();
    }
    segments.push(Segment::Move(shape.vertices[0]));
    let edges = if shape.closed { count } else { count - 1 };
    for k in 0..edges {
        let from = shape.vertices[k];
        let to = shape.vertices[(k + 1) % count];
        let out = shape.out_tangents[k];
        let into = shape.in_tangents[(k + 1) % count];
        if out == [0.0, 0.0] && into == [0.0, 0.0] {
            segments.push(Segment::Line(to));
        } else {
            segments.push(Segment::Cubic(
                [from[0] + out[0], from[1] + out[1]],
                [to[0] + into[0], to[1] + into[1]],
                to,
            ));
        }
    }
    if shape.closed {
        segments.push(Segment::Close);
    }
    Path { segments }
}

fn rectangle_path(center: [f64; 2], size: [f64; 2], roundness: f64) -> Path {
    let (w, h) = (size[0].abs(), size[1].abs());
    let (left, top) = (center[0] - w / 2.0, center[1] - h / 2.0);
    let (right, bottom) = (left + w, top + h);
    let r = roundness.max(0.0).min(w / 2.0).min(h / 2.0);
    if r <= 0.0 {
        return Path {
            segments: vec![
                Segment::Move([right, top]),
                Segment::Line([right, bottom]),
                Segment::Line([left, bottom]),
                Segment::Line([left, top]),
                Segment::Close,
            ],
        };
    }
    let k = r * KAPPA;
    Path {
        segments: vec![
            Segment::Move([right, top + r]),
            Segment::Line([right, bottom - r]),
            Segment::Cubic(
                [right, bottom - r + k],
                [right - r + k, bottom],
                [right - r, bottom],
            ),
            Segment::Line([left + r, bottom]),
            Segment::Cubic(
                [left + r - k, bottom],
                [left, bottom - r + k],
                [left, bottom - r],
            ),
            Segment::Line([left, top + r]),
            Segment::Cubic([left, top + r - k], [left + r - k, top], [left + r, top]),
            Segment::Line([right - r, top]),
            Segment::Cubic([right - r + k, top], [right, top + r - k], [right, top + r]),
            Segment::Close,
        ],
    }
}

fn ellipse_path(center: [f64; 2], size: [f64; 2]) -> Path {
    let (rx, ry) = (size[0].abs() / 2.0, size[1].abs() / 2.0);
    let (cx, cy) = (center[0], center[1]);
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    Path {
        segments: vec![
            Segment::Move([cx, cy - ry]),
            Segment::Cubic([cx + kx, cy - ry], [cx + rx, cy - ky], [cx + rx, cy]),
            Segment::Cubic([cx + rx, cy + ky], [cx + kx, cy + ry], [cx, cy + ry]),
            Segment::Cubic([cx - kx, cy + ry], [cx - rx, cy + ky], [cx - rx, cy]),
            Segment::Cubic([cx - rx, cy - ky], [cx - kx, cy - ry], [cx, cy - ry]),
            Segment::Close,
        ],
    }
}

fn star_path(
    star: bool,
    center: [f64; 2],
    points: f64,
    rotation: f64,
    outer: f64,
    inner: f64,
) -> Path {
    let count = points.round().clamp(1.0, 1000.0) as usize;
    let vertices = if star { count * 2 } else { count };
    let step = std::f64::consts::TAU / vertices as f64;
    let start = rotation.to_radians() - std::f64::consts::FRAC_PI_2;
    let mut segments = Vec::with_capacity(vertices + 2);
    for i in 0..vertices {
        let radius = if star && i % 2 == 1 { inner } else { outer };
        let angle = start + step * i as f64;
        let p = [
            center[0] + radius * angle.cos(),
            center[1] + radius * angle.sin(),
        ];
        segments.push(if i == 0 {
            Segment::Move(p)
        } else {
            Segment::Line(p)
        });
    }
    segments.push(Segment::Close);
    Path { segments }
}

fn gradient_paint(gradient: &Gradient, opacity: f64, frame: f64) -> Paint {
    let values = gradient.stops.vector_at(frame);
    let count = gradient.color_stops.min(values.len() / 4);
    let alphas: Vec<(f64, f64)> = values[count * 4..]
        .chunks_exact(2)
        .map(|c| (c[0], c[1]))
        .collect();
    let alpha_at = |offset: f64| -> f64 {
        match alphas.iter().position(|(o, _)| *o >= offset) {
            None => alphas.last().map_or(1.0, |a| a.1),
            Some(0) => alphas[0].1,
            Some(i) => {
                let (o0, a0) = alphas[i - 1];
                let (o1, a1) = alphas[i];
                if o1 > o0 {
                    a0 + (a1 - a0) * (offset - o0) / (o1 - o0)
                } else {
                    a1
                }
            }
        }
    };
    let stops: Vec<(f64, Rgba)> = values[..count * 4]
        .chunks_exact(4)
        .map(|c| {
            let mut rgba = color(&[c[1], c[2], c[3], 1.0]);
            rgba[3] = alpha_at(c[0]).clamp(0.0, 1.0);
            (c[0].clamp(0.0, 1.0), rgba)
        })
        .collect();
    let start = gradient.start.point_at(frame);
    let end = gradient.end.point_at(frame);
    if gradient.radial {
        let radius = ((end[0] - start[0]).powi(2) + (end[1] - start[1]).powi(2)).sqrt();
        let length =
            (gradient.highlight_length.scalar_at(frame) / 100.0).clamp(-0.99, 0.99) * radius;
        let angle = gradient.highlight_angle.scalar_at(frame).to_radians()
            + (end[1] - start[1]).atan2(end[0] - start[0]);
        let focus = [
            start[0] + length * angle.cos(),
            start[1] + length * angle.sin(),
        ];
        Paint::Radial {
            center: start,
            focus,
            radius,
            stops,
            opacity,
        }
    } else {
        Paint::Linear {
            start,
            end,
            stops,
            opacity,
        }
    }
}

fn pen(style: &StrokeStyle, frame: f64) -> Pen {
    let mut dashes = Vec::new();
    let mut dash_offset = 0.0;
    for dash in &style.dashes {
        match dash {
            Dash::Dash(v) | Dash::Gap(v) => dashes.push(v.scalar_at(frame).max(0.0)),
            Dash::Offset(v) => dash_offset = v.scalar_at(frame),
        }
    }
    if dashes.len() % 2 == 1 {
        let copy = dashes.clone();
        dashes.extend(copy);
    }
    if dashes.iter().all(|d| *d == 0.0) {
        dashes.clear();
    }
    Pen {
        width: style.width.scalar_at(frame).max(0.0),
        cap: style.cap,
        join: style.join,
        miter_limit: style.miter_limit,
        dashes,
        dash_offset,
    }
}

/// The points of a path, each figure flattened to a polyline with its closed flag.
fn flatten(path: &Path) -> Vec<(Vec<[f64; 2]>, bool)> {
    const STEPS: usize = 16;
    let mut figures: Vec<(Vec<[f64; 2]>, bool)> = Vec::new();
    for segment in &path.segments {
        match *segment {
            Segment::Move(p) => figures.push((vec![p], false)),
            Segment::Line(p) => {
                if let Some(figure) = figures.last_mut() {
                    figure.0.push(p);
                }
            }
            Segment::Cubic(c1, c2, to) => {
                if let Some(figure) = figures.last_mut() {
                    let from = *figure.0.last().unwrap_or(&to);
                    for step in 1..=STEPS {
                        let t = step as f64 / STEPS as f64;
                        let u = 1.0 - t;
                        let point = |i: usize| {
                            u * u * u * from[i]
                                + 3.0 * u * u * t * c1[i]
                                + 3.0 * u * t * t * c2[i]
                                + t * t * t * to[i]
                        };
                        figure.0.push([point(0), point(1)]);
                    }
                }
            }
            Segment::Close => {
                if let Some(figure) = figures.last_mut() {
                    figure.1 = true;
                    if let Some(first) = figure.0.first().copied() {
                        figure.0.push(first);
                    }
                }
            }
        }
    }
    figures
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
}

/// The part of a polyline between the lengths `from` and `to` along it.
fn polyline_part(points: &[[f64; 2]], from: f64, to: f64, out: &mut Vec<Segment>) {
    let mut walked = 0.0;
    let mut started = false;
    for pair in points.windows(2) {
        let length = distance(pair[0], pair[1]);
        let (start, end) = (walked, walked + length);
        walked = end;
        if end < from || length == 0.0 {
            continue;
        }
        if start > to {
            break;
        }
        let at = |d: f64| {
            let t = ((d - start) / length).clamp(0.0, 1.0);
            [
                pair[0][0] + (pair[1][0] - pair[0][0]) * t,
                pair[0][1] + (pair[1][1] - pair[0][1]) * t,
            ]
        };
        if !started {
            out.push(Segment::Move(at(from.max(start))));
            started = true;
        }
        out.push(Segment::Line(at(to.min(end))));
    }
}

/// Trims paths to the part from `start` to `end` (fractions of their length, after `offset`
/// turns), each path on its own or all of them as one.
fn trim(paths: &mut [Path], start: f64, end: f64, offset: f64, individually: bool) {
    let (mut s, mut e) = (start.clamp(0.0, 1.0), end.clamp(0.0, 1.0));
    if s > e {
        std::mem::swap(&mut s, &mut e);
    }
    if s <= 0.0 && e >= 1.0 && offset.rem_euclid(1.0) == 0.0 {
        return;
    }
    let shift = offset.rem_euclid(1.0);
    let ranges = |total: f64| -> Vec<(f64, f64)> {
        let (a, b) = ((s + shift) * total, (e + shift) * total);
        if b <= total {
            vec![(a, b)]
        } else if a >= total {
            vec![(a - total, b - total)]
        } else {
            vec![(a, total), (0.0, b - total)]
        }
    };
    let flattened: Vec<Vec<(Vec<[f64; 2]>, bool)>> = paths.iter().map(flatten).collect();
    let figure_length = |figure: &(Vec<[f64; 2]>, bool)| {
        figure
            .0
            .windows(2)
            .map(|p| distance(p[0], p[1]))
            .sum::<f64>()
    };
    if individually {
        let total: f64 = flattened.iter().flatten().map(figure_length).sum();
        let wanted = ranges(total);
        let mut offset_so_far = 0.0;
        for (path, figures) in paths.iter_mut().zip(&flattened) {
            let mut segments = Vec::new();
            for figure in figures {
                let length = figure_length(figure);
                for (a, b) in &wanted {
                    let (from, to) = (a - offset_so_far, b - offset_so_far);
                    if to > 0.0 && from < length {
                        polyline_part(&figure.0, from.max(0.0), to.min(length), &mut segments);
                    }
                }
                offset_so_far += length;
            }
            path.segments = segments;
        }
    } else {
        for (path, figures) in paths.iter_mut().zip(&flattened) {
            let mut segments = Vec::new();
            for figure in figures {
                let length = figure_length(figure);
                for (a, b) in ranges(length) {
                    polyline_part(&figure.0, a, b, &mut segments);
                }
            }
            path.segments = segments;
        }
    }
}

/// Evaluates a shape list: the nodes in list order (the first draws on top) and the geometry of
/// the list for the paints of the list that contains it.
fn shapes(items: &[ShapeItem], frame: f64, depth: usize) -> (Vec<Node>, Vec<Path>) {
    let mut nodes: Vec<Node> = Vec::new();
    let mut geometry: Vec<Path> = Vec::new();
    if depth > MAX_DEPTH {
        return (nodes, geometry);
    }
    for item in items {
        match item {
            ShapeItem::Group { items, transform } => {
                let (matrix, opacity) = transform_matrix(transform, frame);
                let (mut children, child_geometry) = shapes(items, frame, depth + 1);
                children.reverse();
                geometry.extend(child_geometry.iter().map(|p| p.map(&matrix)));
                if !children.is_empty() && opacity > 0.0 {
                    nodes.push(Node::Group {
                        transform: matrix,
                        opacity,
                        clips: Vec::new(),
                        children,
                    });
                }
            }
            ShapeItem::Rectangle {
                position,
                size,
                roundness,
                ..
            } => {
                geometry.push(rectangle_path(
                    position.point_at(frame),
                    size.point_at(frame),
                    roundness.scalar_at(frame),
                ));
            }
            ShapeItem::Ellipse { position, size, .. } => {
                geometry.push(ellipse_path(position.point_at(frame), size.point_at(frame)));
            }
            ShapeItem::Path { shape, .. } => geometry.push(bezier_path(&shape.at(frame))),
            ShapeItem::Star {
                star,
                position,
                points,
                rotation,
                outer_radius,
                inner_radius,
            } => {
                geometry.push(star_path(
                    *star,
                    position.point_at(frame),
                    points.scalar_at(frame),
                    rotation.scalar_at(frame),
                    outer_radius.scalar_at(frame),
                    inner_radius.scalar_at(frame),
                ));
            }
            ShapeItem::Fill {
                color: c,
                opacity,
                even_odd,
            } => {
                let opacity = (opacity.scalar_at(frame) / 100.0).clamp(0.0, 1.0);
                if opacity > 0.0 && !geometry.is_empty() {
                    let paint = Paint::Solid {
                        color: color(&c.vector_at(frame)),
                        opacity,
                    };
                    nodes.push(Node::Fill {
                        paths: geometry.clone(),
                        paint,
                        even_odd: *even_odd,
                    });
                }
            }
            ShapeItem::Stroke { color: c, style } => {
                let opacity = (style.opacity.scalar_at(frame) / 100.0).clamp(0.0, 1.0);
                let pen = pen(style, frame);
                if opacity > 0.0 && pen.width > 0.0 && !geometry.is_empty() {
                    let paint = Paint::Solid {
                        color: color(&c.vector_at(frame)),
                        opacity,
                    };
                    nodes.push(Node::Stroke {
                        paths: geometry.clone(),
                        paint,
                        pen,
                    });
                }
            }
            ShapeItem::GradientFill {
                gradient,
                opacity,
                even_odd,
            } => {
                let opacity = (opacity.scalar_at(frame) / 100.0).clamp(0.0, 1.0);
                if opacity > 0.0 && !geometry.is_empty() {
                    let paint = gradient_paint(gradient, opacity, frame);
                    nodes.push(Node::Fill {
                        paths: geometry.clone(),
                        paint,
                        even_odd: *even_odd,
                    });
                }
            }
            ShapeItem::GradientStroke { gradient, style } => {
                let opacity = (style.opacity.scalar_at(frame) / 100.0).clamp(0.0, 1.0);
                let pen = pen(style, frame);
                if opacity > 0.0 && pen.width > 0.0 && !geometry.is_empty() {
                    let paint = gradient_paint(gradient, opacity, frame);
                    nodes.push(Node::Stroke {
                        paths: geometry.clone(),
                        paint,
                        pen,
                    });
                }
            }
            ShapeItem::Trim {
                start,
                end,
                offset,
                individually,
            } => {
                let s = start.scalar_at(frame) / 100.0;
                let e = end.scalar_at(frame) / 100.0;
                let o = offset.scalar_at(frame) / 360.0;
                trim(&mut geometry, s, e, o, *individually);
            }
            ShapeItem::Repeater {
                copies,
                offset,
                transform,
                start_opacity,
                end_opacity,
            } => {
                let count = copies.scalar_at(frame).round().clamp(0.0, 1000.0) as usize;
                let first = offset.scalar_at(frame);
                let (step, _) = transform_matrix(transform, frame);
                let (so, eo) = (
                    start_opacity.scalar_at(frame) / 100.0,
                    end_opacity.scalar_at(frame) / 100.0,
                );
                let original_nodes = std::mem::take(&mut nodes);
                let original_geometry = std::mem::take(&mut geometry);
                for copy in 0..count {
                    let index = first + copy as f64;
                    let matrix = power(&step, index);
                    let t = if count > 1 {
                        copy as f64 / (count - 1) as f64
                    } else {
                        0.0
                    };
                    let opacity = (so + (eo - so) * t).clamp(0.0, 1.0);
                    geometry.extend(original_geometry.iter().map(|p| p.map(&matrix)));
                    // The later copies draw above the earlier ones.
                    nodes.insert(
                        0,
                        Node::Group {
                            transform: matrix,
                            opacity,
                            clips: Vec::new(),
                            children: rev(&original_nodes),
                        },
                    );
                }
            }
            ShapeItem::Merge | ShapeItem::Transform(_) => {}
        }
    }
    (nodes, geometry)
}

fn rev(nodes: &[Node]) -> Vec<Node> {
    nodes.iter().rev().cloned().collect()
}

/// The matrix applied `n` times (n rounded towards zero; a negative n inverts).
fn power(matrix: &Matrix, n: f64) -> Matrix {
    let count = n.trunc() as i64;
    let base = if count < 0 {
        matrix.try_invert().unwrap_or(Matrix::IDENTITY)
    } else {
        *matrix
    };
    let mut result = Matrix::IDENTITY;
    for _ in 0..count.unsigned_abs().min(1000) {
        result = result * base;
    }
    result
}

fn mask_clip(mask: &Mask, frame: f64, bounds: [f64; 2]) -> Option<Clip> {
    let path = bezier_path(&mask.shape.at(frame));
    let outside = rectangle_path(
        [bounds[0] / 2.0, bounds[1] / 2.0],
        [bounds[0] * 4.0 + 1e4, bounds[1] * 4.0 + 1e4],
        0.0,
    );
    match (mask.mode, mask.inverted) {
        ('n', _) => None,
        ('s', false) | ('a', true) | ('i', true) => Some(Clip {
            paths: vec![outside, path],
            even_odd: true,
        }),
        _ => Some(Clip {
            paths: vec![path],
            even_odd: false,
        }),
    }
}

/// The fill geometry of a layer (in its own space), for a matte.
fn matte_geometry(nodes: &[Node], matrix: &Matrix, out: &mut Vec<Path>) {
    for node in nodes {
        match node {
            Node::Group {
                transform,
                children,
                ..
            } => matte_geometry(children, &(*transform * *matrix), out),
            Node::Fill { paths, .. } => out.extend(paths.iter().map(|p| p.map(matrix))),
            Node::Stroke { .. } | Node::Image { .. } => {}
        }
    }
}

struct Context<'a> {
    composition: &'a Composition,
}

impl Context<'_> {
    fn layer_matrix(&self, layers: &[Layer], layer: &Layer, frame: f64, depth: usize) -> Matrix {
        let (matrix, _) = transform_matrix(&layer.transform, frame);
        match layer.parent {
            Some(parent) if depth < MAX_DEPTH => {
                match layers.iter().find(|l| l.index == Some(parent)) {
                    Some(parent_layer) => {
                        matrix * self.layer_matrix(layers, parent_layer, frame, depth + 1)
                    }
                    None => matrix,
                }
            }
            _ => matrix,
        }
    }

    fn content(&self, layer: &Layer, frame: f64, depth: usize) -> Vec<Node> {
        match &layer.kind {
            LayerKind::Shape { items } => {
                let (mut nodes, _) = shapes(items, frame, 0);
                nodes.reverse();
                nodes
            }
            LayerKind::Solid {
                color: c,
                width,
                height,
            } => vec![Node::Fill {
                paths: vec![rectangle_path(
                    [width / 2.0, height / 2.0],
                    [*width, *height],
                    0.0,
                )],
                paint: Paint::Solid {
                    color: *c,
                    opacity: 1.0,
                },
                even_odd: false,
            }],
            LayerKind::Precomposition {
                reference,
                time_remap,
            } => {
                let Some(layers) = self.composition.precompositions.get(reference) else {
                    return Vec::new();
                };
                let local = match time_remap {
                    Some(remap) => remap.scalar_at(frame) * self.composition.frame_rate,
                    None => {
                        (frame - layer.start_time)
                            / if layer.time_stretch == 0.0 {
                                1.0
                            } else {
                                layer.time_stretch
                            }
                    }
                };
                self.layers(layers, local, depth + 1)
            }
            LayerKind::Image { reference } => match self.composition.images.get(reference) {
                Some(image) if image.data.is_some() => {
                    vec![Node::Image {
                        asset: reference.clone(),
                        width: image.width,
                        height: image.height,
                    }]
                }
                _ => Vec::new(),
            },
            LayerKind::Null | LayerKind::Unsupported => Vec::new(),
        }
    }

    /// The nodes of a list of layers at `frame`, bottom layer first.
    fn layers(&self, layers: &[Layer], frame: f64, depth: usize) -> Vec<Node> {
        let mut nodes = Vec::new();
        if depth > MAX_DEPTH {
            return nodes;
        }
        let bounds = [self.composition.width, self.composition.height];
        for (index, layer) in layers.iter().enumerate().rev() {
            if layer.hidden || layer.is_matte || frame < layer.in_point || frame >= layer.out_point
            {
                continue;
            }
            let (_, opacity) = transform_matrix(&layer.transform, frame);
            if opacity <= 0.0 {
                continue;
            }
            let matrix = self.layer_matrix(layers, layer, frame, 0);
            let children = self.content(layer, frame, depth);
            if children.is_empty() {
                continue;
            }
            let mut clips: Vec<Clip> = layer
                .masks
                .iter()
                .filter_map(|m| mask_clip(m, frame, bounds))
                .collect();
            if let LayerKind::Precomposition { reference, .. } = &layer.kind {
                let _ = reference;
                clips.push(Clip {
                    paths: vec![rectangle_path(
                        [bounds[0] / 2.0, bounds[1] / 2.0],
                        bounds,
                        0.0,
                    )],
                    even_odd: false,
                });
            }
            let mut node = Node::Group {
                transform: matrix,
                opacity,
                clips,
                children,
            };
            // A track matte (alpha, or inverted alpha) from the matte layer above: the area of its
            // fills. Luma mattes are treated as alpha mattes.
            if let (Some(mode), Some(matte)) = (
                layer.matte_mode,
                index.checked_sub(1).and_then(|i| layers.get(i)),
            ) {
                if matte.is_matte && frame >= matte.in_point && frame < matte.out_point {
                    let matte_matrix = self.layer_matrix(layers, matte, frame, 0);
                    let mut paths = Vec::new();
                    matte_geometry(
                        &self.content(matte, frame, depth),
                        &matte_matrix,
                        &mut paths,
                    );
                    let inverted = mode == 2 || mode == 4;
                    let clip = if inverted {
                        let mut all = vec![rectangle_path(
                            [bounds[0] / 2.0, bounds[1] / 2.0],
                            [bounds[0] * 4.0 + 1e4, bounds[1] * 4.0 + 1e4],
                            0.0,
                        )];
                        all.extend(paths);
                        Clip {
                            paths: all,
                            even_odd: true,
                        }
                    } else {
                        Clip {
                            paths,
                            even_odd: false,
                        }
                    };
                    node = Node::Group {
                        transform: Matrix::IDENTITY,
                        opacity: 1.0,
                        clips: vec![clip],
                        children: vec![node],
                    };
                }
            }
            nodes.push(node);
        }
        nodes
    }
}

/// The nodes of `composition` at `frame`, in drawing order.
pub(crate) fn evaluate(composition: &Composition, frame: f64) -> Vec<Node> {
    Context { composition }.layers(&composition.layers, frame, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_with_roundness_have_four_arcs() {
        let path = rectangle_path([10.0, 10.0], [20.0, 10.0], 2.0);
        assert_eq!(
            path.segments
                .iter()
                .filter(|s| matches!(s, Segment::Cubic(..)))
                .count(),
            4
        );
        assert_eq!(path.segments.first(), Some(&Segment::Move([20.0, 7.0])));
        let sharp = rectangle_path([10.0, 10.0], [20.0, 10.0], 0.0);
        assert_eq!(sharp.segments.len(), 5);
    }

    #[test]
    fn stars_alternate_their_radii() {
        let path = star_path(true, [0.0, 0.0], 5.0, 0.0, 10.0, 5.0);
        // Ten vertices and the close.
        assert_eq!(path.segments.len(), 11);
        // The first vertex is straight up: x is cos(-90 degrees), zero up to rounding.
        let Segment::Move([x, y]) = &path.segments[0] else { panic!("{:?}", path.segments[0]) };
        assert!(x.abs() < 1e-9 && (y + 10.0).abs() < 1e-9, "{:?}", path.segments[0]);
    }

    #[test]
    fn trim_keeps_the_part_of_the_length() {
        let mut paths = vec![Path {
            segments: vec![Segment::Move([0.0, 0.0]), Segment::Line([100.0, 0.0])],
        }];
        trim(&mut paths, 0.25, 0.5, 0.0, false);
        assert_eq!(
            paths[0].segments,
            vec![Segment::Move([25.0, 0.0]), Segment::Line([50.0, 0.0])]
        );
        // An offset that wraps splits the range.
        let mut paths = vec![Path {
            segments: vec![Segment::Move([0.0, 0.0]), Segment::Line([100.0, 0.0])],
        }];
        trim(&mut paths, 0.0, 0.5, 0.75, false);
        assert_eq!(
            paths[0].segments,
            vec![
                Segment::Move([75.0, 0.0]),
                Segment::Line([100.0, 0.0]),
                Segment::Move([0.0, 0.0]),
                Segment::Line([25.0, 0.0])
            ]
        );
    }

    #[test]
    fn matrices_apply_anchor_scale_rotation_and_position() {
        let mut transform = Transform::default();
        transform.anchor = crate::model::Animated::Static(vec![10.0, 0.0]);
        transform.scale = crate::model::Animated::Static(vec![200.0, 200.0]);
        transform.rotation = crate::model::Animated::Static(vec![90.0]);
        transform.position = Position::Joined(crate::model::Animated::Static(vec![5.0, 5.0]));
        let (matrix, opacity) = transform_matrix(&transform, 0.0);
        let p = matrix.transform(ferroui_base::Point::new(11.0, 0.0));
        // (11 - 10) * 2 = 2 along x, rotated a quarter turn clockwise to +y, then moved.
        assert!(
            (p.x - 5.0).abs() < 1e-9 && (p.y - 7.0).abs() < 1e-9,
            "{p:?}"
        );
        assert_eq!(opacity, 1.0);
    }
}
