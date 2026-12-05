//! A Lottie composition compiled once into a tree of composition visuals whose properties are
//! animated by the compositor, as LottieGen compiles a document for WinUI.
//!
//! The document is evaluated at each of its frames. The frames are cut into segments in which the
//! evaluated tree keeps its structure (the same groups, paints and clips); each segment becomes a
//! subtree shown only during its frames. In a segment:
//!
//! - a group is a container visual: its transform as `Offset`, `Scale` and `RotationAngle` (and a
//!   constant shear as `TransformMatrix`), its opacity as `Opacity`, its first clip as a
//!   geometric clip and the others as nested container visuals;
//! - a fill or a stroke is a shape visual with one sprite shape: its colour, opacity and stroke
//!   width are animated; a geometry or a gradient that changes (a morph, a trim) is one shape
//!   visual per distinct value, each visible during its frames;
//! - an image is a shape visual filled with the surface of the image.
//!
//! Every animation is a key frame animation over the duration of the document, paused and bound
//! to the `Progress` of the root, with a key frame at each frame where the value does not follow
//! a straight line. The compositor interpolates between the frames and draws on the GPU path of
//! the backend; nothing is evaluated or drawn per frame on the UI thread.

use crate::animated_visual::PROGRESS_PROPERTY;
use crate::codegen::{linear_easing, path, properties};
use crate::evaluate::{evaluate, Clip, Node, Paint, Path, Pen, Rgba, Segment};
use crate::model::Composition;
use ferroui_base::media::Color;
use ferroui_base::rendering::composition::animations::{ExpressionAnimation, ICompositionAnimation};
use ferroui_base::rendering::composition::{
    CompositionMappingMode, CompositionStrokeCap, CompositionStrokeLineJoin,
    CompositionVisual, Compositor, ICompositionObjectAnimations, LoadedImageSurface,
};
use ferroui_base::{Matrix, Vector, Vector3D};
use std::rc::Rc;
use std::time::Duration;

/// The most frames a document is evaluated at; a longer document is sampled evenly.
const MAX_SAMPLES: usize = 900;

/// Half the side of the area a shape visual shows its shape in: shape visuals clip their shapes to
/// their size, and the shapes of a document may lie anywhere around the origin of their group.
const AREA: f64 = 100_000.0;

/// Compiles `composition` into a tree on `compositor`; the root's property set holds `Progress`.
pub(crate) fn compile(composition: &Composition, compositor: &Rc<Compositor>) -> Rc<CompositionVisual> {
    let root = compositor.create_container_visual();
    root.set_size(Vector::new(composition.width, composition.height));
    let root_properties = properties(&*root);
    root_properties.insert_scalar(PROGRESS_PROPERTY, 0.0);
    let progress = compositor.create_expression_animation_with("root.Progress");
    progress.set_reference_parameter("root", root_properties.clone());

    let length = (composition.out_point - composition.in_point).max(0.0);
    let count = (length.ceil() as usize).clamp(1, MAX_SAMPLES);
    let step = if count > 1 { length / count as f64 } else { 0.0 };
    let frames: Vec<f64> = (0..count).map(|k| composition.in_point + k as f64 * step).collect();
    let keys: Vec<f32> = (0..=count).map(|k| k as f32 / count as f32).collect();
    let duration = if composition.frame_rate > 0.0 {
        Duration::from_secs_f64(length / composition.frame_rate)
    } else {
        Duration::ZERO
    };
    let compiler = Compiler { c: compositor, composition, progress, keys, duration };

    let trees: Vec<Vec<Node>> = frames.iter().map(|frame| evaluate(composition, *frame)).collect();
    let signatures: Vec<String> = trees.iter().map(|nodes| signature(nodes)).collect();
    let mut start = 0;
    let single = signatures.iter().all(|s| *s == signatures[0]);
    while start < trees.len() {
        let mut end = start + 1;
        while end < trees.len() && signatures[end] == signatures[start] {
            end += 1;
        }
        let segment = compiler.c.create_container_visual();
        if !single {
            compiler.visible_during(&*segment, &[(start, end)]);
        }
        let per_frame: Vec<&[Node]> = trees[start..end].iter().map(|nodes| nodes.as_slice()).collect();
        compiler.nodes(&segment, &per_frame, start);
        root.children().insert_at_top(segment);
        start = end;
    }
    root
}

/// The structure of an evaluated frame: what must not change within a segment.
fn signature(nodes: &[Node]) -> String {
    let mut out = String::new();
    write_signature(nodes, &mut out);
    out
}

fn write_signature(nodes: &[Node], out: &mut String) {
    for node in nodes {
        match node {
            Node::Group { clips, children, .. } => {
                out.push_str("G[");
                for clip in clips {
                    out.push_str(&clip_data(clip));
                    out.push('|');
                }
                out.push_str("](");
                write_signature(children, out);
                out.push(')');
            }
            Node::Fill { paint, .. } => {
                out.push('F');
                out.push(paint_kind(paint));
            }
            Node::Stroke { paint, .. } => {
                out.push('S');
                out.push(paint_kind(paint));
            }
            Node::Image { asset, .. } => {
                out.push_str("I:");
                out.push_str(asset);
                out.push(';');
            }
        }
    }
}

fn paint_kind(paint: &Paint) -> char {
    match paint {
        Paint::Solid { .. } => 's',
        Paint::Linear { .. } => 'l',
        Paint::Radial { .. } => 'r',
    }
}

/// The path data of `paths` in the path mini-language (`F0` even-odd, `F1` non-zero).
fn path_data(paths: &[Path], even_odd: bool) -> String {
    use std::fmt::Write;
    let mut out = String::from(if even_odd { "F0" } else { "F1" });
    for p in paths {
        let mut open = false;
        for segment in &p.segments {
            match *segment {
                Segment::Move(a) => {
                    let _ = write!(out, " M {},{}", a[0], a[1]);
                    open = true;
                }
                Segment::Line(a) if open => {
                    let _ = write!(out, " L {},{}", a[0], a[1]);
                }
                Segment::Cubic(a, b, c) if open => {
                    let _ = write!(out, " C {},{} {},{} {},{}", a[0], a[1], b[0], b[1], c[0], c[1]);
                }
                Segment::Close if open => {
                    out.push_str(" Z");
                    open = false;
                }
                _ => {}
            }
        }
    }
    out
}

fn has_figures(data: &str) -> bool {
    data.contains('M')
}

fn clip_data(clip: &Clip) -> String {
    path_data(&clip.paths, clip.even_odd)
}

fn color(rgba: Rgba, opacity: f64) -> Color {
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::from_argb(byte(rgba[3] * opacity), byte(rgba[0]), byte(rgba[1]), byte(rgba[2]))
}

/// The parts of a paint and a pen a shape cannot animate: one shape per distinct value.
fn variant_key(paths: &[Path], even_odd: bool, paint: &Paint, pen: Option<&Pen>) -> String {
    let mut key = path_data(paths, even_odd);
    match paint {
        Paint::Solid { .. } => {}
        other => key.push_str(&format!("|{other:?}")),
    }
    if let Some(pen) = pen {
        let width = pen.width.max(f64::MIN_POSITIVE);
        let dashes: Vec<f64> = pen.dashes.iter().map(|d| d / width).collect();
        key.push_str(&format!(
            "|{} {} {} {:?} {}",
            pen.cap,
            pen.join,
            pen.miter_limit,
            dashes,
            pen.dash_offset / width
        ));
    }
    key
}

/// An affine transform as composition visual properties: `M = K * S * R * T` with the shear `K`
/// applied first (row vectors, as FerroUI's matrices).
#[derive(Clone, Copy)]
struct Decomposed {
    scale_x: f64,
    scale_y: f64,
    rotation: f64,
    offset_x: f64,
    offset_y: f64,
    shear: f64,
}

fn decompose(m: &Matrix) -> Decomposed {
    let (a, b, c, d) = (m.m11, m.m12, m.m21, m.m22);
    let scale_x = a.hypot(b);
    if scale_x <= f64::EPSILON {
        return Decomposed { scale_x: 0.0, scale_y: 0.0, rotation: 0.0, offset_x: m.m31, offset_y: m.m32, shear: 0.0 };
    }
    Decomposed {
        scale_x,
        scale_y: (a * d - b * c) / scale_x,
        rotation: b.atan2(a),
        offset_x: m.m31,
        offset_y: m.m32,
        shear: (a * c + b * d) / (scale_x * scale_x),
    }
}

struct Compiler<'a> {
    c: &'a Rc<Compositor>,
    composition: &'a Composition,
    progress: Rc<ExpressionAnimation>,
    /// The progress of each sampled frame, and of the end of the document after the last.
    keys: Vec<f32>,
    duration: Duration,
}

impl Compiler<'_> {
    /// Starts `animation` on `property` of `target`, paused and driven by the root's progress.
    fn bind(&self, target: &dyn ICompositionObjectAnimations, property: &str, animation: &dyn ICompositionAnimation) {
        target.start_animation(property, animation);
        if let Some(controller) = target.try_get_animation_controller(property) {
            controller.pause();
            controller.start_animation("Progress", &*self.progress);
        }
    }

    /// The indices of the frames a key frame is needed at: the first, the last, and every frame
    /// whose value does not lie on the line through its neighbours.
    fn needed(&self, first: usize, values: &[Vec<f64>]) -> Vec<usize> {
        let n = values.len();
        let mut out = Vec::new();
        for i in 0..n {
            if i == 0 || i + 1 == n {
                out.push(i);
                continue;
            }
            let (t0, t1, t2) = (
                self.keys[first + i - 1] as f64,
                self.keys[first + i] as f64,
                self.keys[first + i + 1] as f64,
            );
            let w = if t2 > t0 { (t1 - t0) / (t2 - t0) } else { 0.0 };
            let off_line = values[i].iter().enumerate().any(|(k, v)| {
                let expected = values[i - 1][k] + (values[i + 1][k] - values[i - 1][k]) * w;
                (v - expected).abs() > 1e-6 * (1.0 + v.abs())
            });
            if off_line {
                out.push(i);
            }
        }
        out
    }

    fn constant(values: &[Vec<f64>]) -> bool {
        values.iter().all(|v| v.iter().zip(&values[0]).all(|(a, b)| (a - b).abs() <= 1e-9 * (1.0 + a.abs())))
    }

    /// Sets or animates a scalar property over the frames from `first`.
    fn scalar(&self, target: &dyn ICompositionObjectAnimations, property: &str, first: usize, values: &[f64], set: impl FnOnce(f32)) {
        let rows: Vec<Vec<f64>> = values.iter().map(|v| vec![*v]).collect();
        if Self::constant(&rows) {
            set(values[0] as f32);
            return;
        }
        let animation = self.c.create_scalar_key_frame_animation();
        animation.set_duration(self.duration);
        let easing = linear_easing();
        for i in self.needed(first, &rows) {
            animation.insert_key_frame_with_easing(self.keys[first + i], values[i] as f32, easing.clone());
        }
        self.bind(target, property, &*animation);
    }

    /// Sets or animates a `Vector3D` property (x, y, with `z`) over the frames from `first`.
    fn vector3d(&self, target: &dyn ICompositionObjectAnimations, property: &str, first: usize, values: &[[f64; 2]], z: f64, set: impl FnOnce(Vector3D)) {
        let rows: Vec<Vec<f64>> = values.iter().map(|v| v.to_vec()).collect();
        if Self::constant(&rows) {
            set(Vector3D::new(values[0][0], values[0][1], z));
            return;
        }
        let animation = self.c.create_vector3d_key_frame_animation();
        animation.set_duration(self.duration);
        let easing = linear_easing();
        for i in self.needed(first, &rows) {
            animation.insert_key_frame_with_easing(
                self.keys[first + i],
                Vector3D::new(values[i][0], values[i][1], z),
                easing.clone(),
            );
        }
        self.bind(target, property, &*animation);
    }

    /// Sets or animates the colour of a brush over the frames from `first`.
    fn color(&self, target: &dyn ICompositionObjectAnimations, first: usize, values: &[Color], set: impl FnOnce(Color)) {
        let rows: Vec<Vec<f64>> = values.iter().map(|c| vec![c.a as f64, c.r as f64, c.g as f64, c.b as f64]).collect();
        if Self::constant(&rows) {
            set(values[0]);
            return;
        }
        let animation = self.c.create_color_key_frame_animation();
        animation.set_duration(self.duration);
        let easing = linear_easing();
        for i in self.needed(first, &rows) {
            animation.insert_key_frame_with_easing(self.keys[first + i], values[i], easing.clone());
        }
        self.bind(target, "Color", &*animation);
    }

    /// Shows `visual` only during the runs of frames `runs` (each `start..end`, in the frames of
    /// the document).
    fn visible_during(&self, visual: &CompositionVisual, runs: &[(usize, usize)]) {
        let animation = self.c.create_boolean_key_frame_animation();
        animation.set_duration(self.duration);
        if runs.first().is_none_or(|(start, _)| *start > 0) {
            animation.insert_key_frame(0.0, false);
        }
        for (start, end) in runs {
            animation.insert_key_frame(self.keys[*start], true);
            if *end < self.keys.len() - 1 {
                animation.insert_key_frame(self.keys[*end], false);
            }
        }
        visual.set_visible(runs.first().is_some_and(|(start, _)| *start == 0));
        self.bind(visual, "Visible", &*animation);
    }

    /// Adds the visuals of `per_frame` (the same nodes at each frame from `first`) to `parent`.
    fn nodes(&self, parent: &Rc<CompositionVisual>, per_frame: &[&[Node]], first: usize) {
        let count = per_frame[0].len();
        for index in 0..count {
            let nodes: Vec<&Node> = per_frame.iter().map(|frame| &frame[index]).collect();
            match nodes[0] {
                Node::Group { .. } => self.group(parent, &nodes, first),
                Node::Fill { .. } | Node::Stroke { .. } => self.paint(parent, &nodes, first),
                Node::Image { asset, width, height } => self.image(parent, asset, *width, *height),
            }
        }
    }

    fn group(&self, parent: &Rc<CompositionVisual>, nodes: &[&Node], first: usize) {
        let mut transforms = Vec::with_capacity(nodes.len());
        let mut opacities = Vec::with_capacity(nodes.len());
        let mut children: Vec<&[Node]> = Vec::with_capacity(nodes.len());
        let mut clips: &[Clip] = &[];
        for node in nodes {
            if let Node::Group { transform, opacity, clips: c, children: kids } = node {
                transforms.push(decompose(transform));
                opacities.push(*opacity);
                children.push(kids.as_slice());
                clips = c;
            }
        }
        // A continuous angle: no turn back by a full circle between two frames.
        let mut rotations: Vec<f64> = transforms.iter().map(|t| t.rotation).collect();
        for i in 1..rotations.len() {
            let tau = std::f64::consts::TAU;
            while rotations[i] - rotations[i - 1] > std::f64::consts::PI {
                rotations[i] -= tau;
            }
            while rotations[i] - rotations[i - 1] < -std::f64::consts::PI {
                rotations[i] += tau;
            }
        }
        let visual = self.c.create_container_visual();
        let shear = transforms[0].shear;
        if shear.abs() > 1e-9 {
            visual.set_transform_matrix(Matrix::new(1.0, 0.0, shear, 1.0, 0.0, 0.0));
        }
        let offsets: Vec<[f64; 2]> = transforms.iter().map(|t| [t.offset_x, t.offset_y]).collect();
        let scales: Vec<[f64; 2]> = transforms.iter().map(|t| [t.scale_x, t.scale_y]).collect();
        self.vector3d(&*visual, "Offset", first, &offsets, 0.0, |v| visual.set_offset(v));
        self.vector3d(&*visual, "Scale", first, &scales, 1.0, |v| visual.set_scale(v));
        self.scalar(&*visual, "RotationAngle", first, &rotations, |v| visual.set_rotation_angle(v));
        self.scalar(&*visual, "Opacity", first, &opacities, |v| visual.set_opacity(v));

        // The clips, in the space of the group; the first on the group, the others nested.
        let mut content = visual.clone();
        for (i, clip) in clips.iter().enumerate() {
            let data = clip_data(clip);
            let holder = if i == 0 {
                visual.clone()
            } else {
                let nested = self.c.create_container_visual();
                content.children().insert_at_top(nested.clone());
                nested
            };
            if has_figures(&data) {
                let geometry = self.c.create_path_geometry_with_path(Some(path(&data)));
                let clip = self.c.create_geometric_clip_with_geometry(Some((*geometry).clone()));
                holder.set_composition_clip(Some((*clip).clone()));
            } else {
                // A clip to nothing hides the content.
                holder.set_visible(false);
            }
            content = holder;
        }
        self.nodes(&content, &children, first);
        parent.children().insert_at_top(visual);
    }

    fn paint(&self, parent: &Rc<CompositionVisual>, nodes: &[&Node], first: usize) {
        // The variants of the shape, the variant of each frame, and the animated values.
        let mut variants: Vec<(String, &Node)> = Vec::new();
        let mut variant_of = Vec::with_capacity(nodes.len());
        let mut colors = Vec::with_capacity(nodes.len());
        let mut widths = Vec::with_capacity(nodes.len());
        for node in nodes {
            let (key, paint, width) = match node {
                Node::Fill { paths, paint, even_odd } => (variant_key(paths, *even_odd, paint, None), paint, 0.0),
                Node::Stroke { paths, paint, pen } => (variant_key(paths, false, paint, Some(pen)), paint, pen.width),
                _ => return,
            };
            let index = match variants.iter().position(|(k, _)| *k == key) {
                Some(index) => index,
                None => {
                    variants.push((key, node));
                    variants.len() - 1
                }
            };
            variant_of.push(index);
            colors.push(match paint {
                Paint::Solid { color: c, opacity } => color(*c, *opacity),
                _ => Color::from_argb(255, 0, 0, 0),
            });
            widths.push(width);
        }
        // One solid brush for every variant, its colour animated.
        let solid = matches!(nodes[0], Node::Fill { paint: Paint::Solid { .. }, .. } | Node::Stroke { paint: Paint::Solid { .. }, .. })
            .then(|| {
                let brush = self.c.create_color_brush();
                self.color(&**brush, first, &colors, |c| brush.set_color(c));
                brush
            });
        let holder = if variants.len() > 1 {
            let container = self.c.create_container_visual();
            parent.children().insert_at_top(container.clone());
            container
        } else {
            parent.clone()
        };
        for (index, (_, node)) in variants.iter().enumerate() {
            let shape_visual = self.c.create_shape_visual();
            shape_visual.set_offset(Vector3D::new(-AREA, -AREA, 0.0));
            shape_visual.set_size(Vector::new(2.0 * AREA, 2.0 * AREA));
            let (paths, even_odd, paint, pen) = match node {
                Node::Fill { paths, paint, even_odd } => (paths, *even_odd, paint, None),
                Node::Stroke { paths, paint, pen } => (paths, false, paint, Some(pen)),
                _ => continue,
            };
            let data = path_data(paths, even_odd);
            if has_figures(&data) {
                let geometry = self.c.create_path_geometry_with_path(Some(path(&data)));
                let shape = self.c.create_sprite_shape_with_geometry(Some((*geometry).clone()));
                shape.set_offset(Vector::new(AREA, AREA));
                let brush = match &solid {
                    Some(brush) => (**brush).clone(),
                    None => self.gradient(paint),
                };
                match pen {
                    None => shape.set_fill_brush(Some(brush)),
                    Some(pen) => {
                        shape.set_stroke_brush(Some(brush));
                        self.scalar(&**shape, "StrokeThickness", first, &widths, |w| shape.set_stroke_thickness(w));
                        shape.set_stroke_start_cap(cap(pen.cap));
                        shape.set_stroke_end_cap(cap(pen.cap));
                        shape.set_stroke_dash_cap(cap(pen.cap));
                        shape.set_stroke_line_join(match pen.join {
                            1 => CompositionStrokeLineJoin::Miter,
                            3 => CompositionStrokeLineJoin::Bevel,
                            _ => CompositionStrokeLineJoin::Round,
                        });
                        shape.set_stroke_miter_limit(pen.miter_limit.max(1.0) as f32);
                        let width = pen.width.max(f64::MIN_POSITIVE);
                        if !pen.dashes.is_empty() {
                            shape.set_stroke_dash_array(pen.dashes.iter().map(|d| (d / width) as f32).collect());
                            shape.set_stroke_dash_offset((pen.dash_offset / width) as f32);
                        }
                    }
                }
                shape_visual.shapes().append((*shape).clone());
            }
            if variants.len() > 1 {
                let mut runs = Vec::new();
                let mut i = 0;
                while i < variant_of.len() {
                    if variant_of[i] == index {
                        let start = i;
                        while i < variant_of.len() && variant_of[i] == index {
                            i += 1;
                        }
                        runs.push((first + start, first + i));
                    } else {
                        i += 1;
                    }
                }
                self.visible_during(&shape_visual, &runs);
            }
            holder.children().insert_at_top((*shape_visual).clone());
        }
    }

    /// The gradient brush of a paint, in the coordinates of the shape.
    fn gradient(&self, paint: &Paint) -> Rc<ferroui_base::rendering::composition::CompositionBrush> {
        match paint {
            Paint::Linear { start, end, stops, opacity } => {
                let brush = self.c.create_linear_gradient_brush();
                brush.set_mapping_mode(CompositionMappingMode::Absolute);
                brush.set_start_point_vector(Vector::new(start[0], start[1]));
                brush.set_end_point_vector(Vector::new(end[0], end[1]));
                for (offset, rgba) in stops {
                    brush.color_stops().add(self.c.create_color_gradient_stop(*offset as f32, color(*rgba, *opacity)));
                }
                (**brush).clone()
            }
            Paint::Radial { center, focus, radius, stops, opacity } => {
                let brush = self.c.create_radial_gradient_brush();
                brush.set_mapping_mode(CompositionMappingMode::Absolute);
                brush.set_ellipse_center(Vector::new(center[0], center[1]));
                brush.set_ellipse_radius(Vector::new(*radius, *radius));
                brush.set_gradient_origin_offset(Vector::new(focus[0] - center[0], focus[1] - center[1]));
                for (offset, rgba) in stops {
                    brush.color_stops().add(self.c.create_color_gradient_stop(*offset as f32, color(*rgba, *opacity)));
                }
                (**brush).clone()
            }
            Paint::Solid { color: c, opacity } => (*self.c.create_color_brush_with_color(color(*c, *opacity))).clone(),
        }
    }

    /// An image layer: a rectangle filled with the decoded image (embedded images only).
    fn image(&self, parent: &Rc<CompositionVisual>, asset: &str, width: f64, height: f64) {
        let Some(data) = self.composition.images.get(asset).and_then(|image| image.data.as_ref()) else {
            return;
        };
        let surface = LoadedImageSurface::start_load_from_stream(self.c, &mut std::io::Cursor::new(data.as_slice()));
        let brush = self.c.create_surface_brush_with_surface(surface);
        let geometry = self.c.create_rectangle_geometry();
        geometry.set_size(Vector::new(width, height));
        let shape = self.c.create_sprite_shape_with_geometry(Some((*geometry).clone()));
        shape.set_fill_brush(Some((*brush).clone()));
        let visual = self.c.create_shape_visual();
        visual.set_size(Vector::new(width, height));
        visual.shapes().append((*shape).clone());
        parent.children().insert_at_top((*visual).clone());
    }
}

fn cap(cap: u8) -> CompositionStrokeCap {
    match cap {
        1 => CompositionStrokeCap::Flat,
        3 => CompositionStrokeCap::Square,
        _ => CompositionStrokeCap::Round,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transform_decomposes_into_scale_rotation_offset_and_shear() {
        let shear = 0.25;
        let m = Matrix::new(1.0, 0.0, shear, 1.0, 0.0, 0.0)
            * Matrix::create_scale(2.0, 3.0)
            * Matrix::create_rotation(0.5)
            * Matrix::create_translation(7.0, -4.0);
        let d = decompose(&m);
        let rebuilt = Matrix::new(1.0, 0.0, d.shear, 1.0, 0.0, 0.0)
            * Matrix::create_scale(d.scale_x, d.scale_y)
            * Matrix::create_rotation(d.rotation)
            * Matrix::create_translation(d.offset_x, d.offset_y);
        for (a, b) in [
            (m.m11, rebuilt.m11),
            (m.m12, rebuilt.m12),
            (m.m21, rebuilt.m21),
            (m.m22, rebuilt.m22),
            (m.m31, rebuilt.m31),
            (m.m32, rebuilt.m32),
        ] {
            assert!((a - b).abs() < 1e-9, "{m:?} {rebuilt:?}");
        }
    }

    #[test]
    fn path_data_keeps_the_fill_rule_and_the_figures() {
        let p = Path {
            segments: vec![
                Segment::Move([0.0, 0.0]),
                Segment::Line([10.0, 0.0]),
                Segment::Cubic([10.0, 5.0], [5.0, 10.0], [0.0, 10.0]),
                Segment::Close,
            ],
        };
        assert_eq!(path_data(std::slice::from_ref(&p), false), "F1 M 0,0 L 10,0 C 10,5 5,10 0,10 Z");
        assert!(path_data(std::slice::from_ref(&p), true).starts_with("F0 "));
        assert!(!has_figures(&path_data(&[], false)));
    }

    #[test]
    fn a_colour_is_not_part_of_the_variant_of_a_shape_but_its_geometry_is() {
        let p = Path { segments: vec![Segment::Move([0.0, 0.0]), Segment::Line([1.0, 1.0])] };
        let red = Paint::Solid { color: [1.0, 0.0, 0.0, 1.0], opacity: 1.0 };
        let blue = Paint::Solid { color: [0.0, 0.0, 1.0, 1.0], opacity: 0.5 };
        assert_eq!(
            variant_key(std::slice::from_ref(&p), false, &red, None),
            variant_key(std::slice::from_ref(&p), false, &blue, None)
        );
        let q = Path { segments: vec![Segment::Move([0.0, 0.0]), Segment::Line([2.0, 1.0])] };
        assert_ne!(variant_key(&[p], false, &red, None), variant_key(&[q], false, &red, None));
        assert_eq!(color([1.0, 0.0, 0.0, 1.0], 0.5), Color::from_argb(128, 255, 0, 0));
    }

    #[test]
    fn the_structure_of_a_frame_ignores_values_but_not_clips() {
        let group = |opacity: f64, clip: bool| Node::Group {
            transform: Matrix::IDENTITY,
            opacity,
            clips: if clip {
                vec![Clip { paths: vec![Path { segments: vec![Segment::Move([0.0, 0.0])] }], even_odd: false }]
            } else {
                Vec::new()
            },
            children: Vec::new(),
        };
        assert_eq!(signature(&[group(1.0, false)]), signature(&[group(0.5, false)]));
        assert_ne!(signature(&[group(1.0, false)]), signature(&[group(1.0, true)]));
    }
}
