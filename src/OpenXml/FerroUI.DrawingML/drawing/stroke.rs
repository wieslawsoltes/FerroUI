//! Lines: pens, compound lines and arrowheads.

use super::scene::{Group, Layer, Scene};
use super::solid_brush;
use crate::color::Rgba;
use crate::geometry::{PathCommand, PathFill, ShapePath};
use crate::line::{ArrowKind, CompoundLine, Line, LineCap, LineEnd, LineJoin, PenAlignment};
use ferroui_geometry::Point;
use ferroui_openxml::units::emu_to_pixels;
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use ferroui_rendering_contracts::media::immutable::{ImmutableDashStyle, ImmutablePen};
use ferroui_rendering_contracts::media::{IBrush, IImmutableBrush, IPen, PenLineCap, PenLineJoin};
use ferroui_rendering_contracts::platform::{IGeometryImpl, IPlatformRenderInterface};
use std::rc::Rc;
use std::sync::Arc;

/// The width of a line in device-independent pixels. A line that is thinner than half of one, or has
/// the width 0, is as thin as it can be seen.
pub(super) fn line_width(line: &Line) -> f64 {
    emu_to_pixels(line.width.unwrap_or(Line::DEFAULT_WIDTH)).max(0.5)
}

fn pen(line: &Line, brush: &Rc<dyn IImmutableBrush>, width: f64) -> Rc<dyn IPen> {
    let cap = match line.cap {
        Some(LineCap::Round) => PenLineCap::Round,
        Some(LineCap::Square) => PenLineCap::Square,
        _ => PenLineCap::Flat,
    };
    let (join, limit) = match line.join {
        Some(LineJoin::Miter(limit)) => (PenLineJoin::Miter, limit.map_or(8.0, |limit| f64::from(limit) / 100_000.0)),
        Some(LineJoin::Bevel) => (PenLineJoin::Bevel, 10.0),
        Some(LineJoin::Round) | None => (PenLineJoin::Round, 10.0),
    };
    let dashes =
        line.dash.as_ref().map(|dash| dash.pattern()).filter(|pattern| !pattern.is_empty()).map(|mut pattern| {
            // The length of a dash includes its caps.
            let caps: f64 = if cap == PenLineCap::Flat { 0.0 } else { 1.0 };
            for pair in pattern.as_chunks_mut::<2>().0 {
                let cut = caps.min(pair[0] - 0.001).max(0.0);
                pair[0] -= cut;
                pair[1] += cut;
            }
            Rc::new(ImmutableDashStyle::new(Some(&pattern), 0.0))
        });
    Rc::new(ImmutablePen::new(Some(Rc::clone(brush)), width, dashes, cap, join, limit))
}

/// The pen of a line, for a geometry that is stroked as a whole. Arrowheads and compound lines need
/// [`stroke_path`].
pub fn line_pen(line: &Line, brush: &Rc<dyn IImmutableBrush>) -> Rc<dyn IPen> {
    pen(line, brush, line_width(line))
}

/// Draws a line along an outline: its strokes, its dashes and its ends.
pub fn stroke_path(
    scene: &mut Scene,
    render: &dyn IPlatformRenderInterface,
    path: &ShapePath,
    line: &Line,
    brush: &Rc<dyn IImmutableBrush>,
) {
    let width = line_width(line);
    let is_closed = path.is_closed();
    let geometry = path.to_geometry(render);
    let end = |end: Option<LineEnd>| end.filter(|end| !is_closed && end.kind != ArrowKind::None);
    let (head, tail) = (end(line.head), end(line.tail));
    let geometry = if head.is_some() || tail.is_some() {
        with_ends(scene, render, geometry, width, (head, tail), brush)
    } else {
        geometry
    };
    let compound = line.compound.unwrap_or(CompoundLine::Single);
    if compound != CompoundLine::Single && width >= 2.0 {
        compound_line(scene, &geometry, line, compound, brush, width, is_closed);
    } else if line.alignment == Some(PenAlignment::Inside) && is_closed {
        let mut inside = Scene::new();
        inside.geometry(&geometry, None, Some(pen(line, brush, width * 2.0)));
        scene.group(Group { clip: Some(Arc::clone(&geometry)), content: Rc::new(inside), ..Group::default() });
    } else {
        scene.geometry(&geometry, None, Some(pen(line, brush, width)));
    }
}

/// Draws a line of several strokes: the whole width, with the gaps taken out of it.
fn compound_line(
    scene: &mut Scene,
    geometry: &Arc<dyn IGeometryImpl>,
    line: &Line,
    compound: CompoundLine,
    brush: &Rc<dyn IImmutableBrush>,
    width: f64,
    is_closed: bool,
) {
    let opaque = solid_brush(Rgba::BLACK);
    // The distances from the middle of the line where a side changes between stroke and gap, from
    // the outermost one. `side` is -1 for the outside (the first strokes) and 1 for the inside.
    let edges = |side: f64| {
        let mut edges: Vec<f64> = compound
            .strokes()
            .iter()
            .flat_map(|(from, to)| [*from, *to])
            .map(|edge| (edge - 0.5) * side)
            .filter(|edge| *edge > 1e-6)
            .collect();
        edges.sort_by(|a, b| b.total_cmp(a));
        edges
    };
    let erase = |content: Scene| Group {
        layer: Some(Layer { blend: BitmapBlendingMode::DestinationOut, opacity: 1.0 }),
        content: Rc::new(content),
        ..Group::default()
    };
    let strokes = |content: &mut Scene, edges: &[f64]| {
        for (index, edge) in edges.iter().enumerate() {
            let (is_gap, width) = (index % 2 == 1, width * edge * 2.0);
            let mut stroke = Scene::new();
            stroke.geometry(geometry, None, Some(pen(line, if is_gap { &opaque } else { brush }, width)));
            if is_gap {
                content.group(erase(stroke));
            } else {
                content.append(&stroke);
            }
        }
    };
    let (outside, inside) = (edges(-1.0), edges(1.0));
    let mut content = Scene::new();
    strokes(&mut content, &outside);
    let is_even = outside.len() == inside.len() && outside.iter().zip(&inside).all(|(a, b)| (a - b).abs() < 1e-6);
    if is_closed && !is_even {
        // The inside differs: it is drawn in the place of that half of the line.
        let mut all = Scene::new();
        all.geometry(geometry, None, Some(pen(line, &opaque, width + 1.0)));
        let mut half = Scene::new();
        half.group(erase(all));
        strokes(&mut half, &inside);
        content.group(Group { clip: Some(Arc::clone(geometry)), content: Rc::new(half), ..Group::default() });
    }
    // The gaps are taken out of the line alone and not out of what is beneath it.
    scene.group(Group {
        layer: Some(Layer { blend: BitmapBlendingMode::SourceOver, opacity: 1.0 }),
        content: Rc::new(content),
        ..Group::default()
    });
}

/// Draws the ends of a line and returns the part of it between them.
fn with_ends(
    scene: &mut Scene,
    render: &dyn IPlatformRenderInterface,
    geometry: Arc<dyn IGeometryImpl>,
    width: f64,
    (head, tail): (Option<LineEnd>, Option<LineEnd>),
    brush: &Rc<dyn IImmutableBrush>,
) -> Arc<dyn IGeometryImpl> {
    let length = geometry.contour_length();
    if length <= 0.0 {
        return geometry;
    }
    // The ends of a thin line are as large as those of a line of 2 points.
    let unit = width.max(8.0 / 3.0);
    let mut cut = [0.0; 2];
    for (index, end) in [head, tail].into_iter().enumerate() {
        let Some(end) = end else { continue };
        let (long, across) = (end.length.factor() * unit, end.width.factor() * unit);
        let at = |from_end: f64| {
            let distance = from_end.min(length);
            geometry.try_get_point_at_distance(if index == 0 { distance } else { length - distance })
        };
        let (Some(tip), Some(behind)) = (at(0.0), at(long)) else { continue };
        let reach = f64::hypot(tip.x - behind.x, tip.y - behind.y);
        if reach < 1e-9 {
            continue;
        }
        let (dx, dy) = ((tip.x - behind.x) / reach, (tip.y - behind.y) / reach);
        // A point `back` behind the tip and `side` to its right.
        let place = |back: f64, side: f64| {
            let (back, side) = (back * long, side * across / 2.0);
            Point::new(tip.x - dx * back - dy * side, tip.y - dy * back + dx * side)
        };
        let polygon = |points: &[Point]| {
            let mut commands: Vec<_> = points.iter().copied().map(PathCommand::LineTo).collect();
            commands[0] = PathCommand::MoveTo(points[0]);
            commands.push(PathCommand::Close);
            outline(commands)
        };
        let (path, trimmed) = match end.kind {
            ArrowKind::None => continue,
            ArrowKind::Triangle => (polygon(&[place(0.0, 0.0), place(1.0, 1.0), place(1.0, -1.0)]), long * 0.98),
            ArrowKind::Stealth => {
                (polygon(&[place(0.0, 0.0), place(1.0, 1.0), place(0.6, 0.0), place(1.0, -1.0)]), long * 0.58)
            }
            ArrowKind::Diamond => {
                (polygon(&[place(-0.5, 0.0), place(0.0, 1.0), place(0.5, 0.0), place(0.0, -1.0)]), 0.0)
            }
            ArrowKind::Oval => {
                const K: f64 = 0.552_284_749_830_793_6;
                let arc = |a: (f64, f64), b: (f64, f64), to: (f64, f64)| {
                    PathCommand::CubicTo(place(a.0 / 2.0, a.1), place(b.0 / 2.0, b.1), place(to.0 / 2.0, to.1))
                };
                let commands = vec![
                    PathCommand::MoveTo(place(0.5, 0.0)),
                    arc((1.0, K), (K, 1.0), (0.0, 1.0)),
                    arc((-K, 1.0), (-1.0, K), (-1.0, 0.0)),
                    arc((-1.0, -K), (-K, -1.0), (0.0, -1.0)),
                    arc((K, -1.0), (1.0, -K), (1.0, 0.0)),
                    PathCommand::Close,
                ];
                (outline(commands), 0.0)
            }
            ArrowKind::Arrow => {
                // Two strokes as thick as the line, whose outer corner is the tip.
                let back = width / 2.0 * f64::hypot(long, across / 2.0) / (across / 2.0) / long;
                let commands = vec![
                    PathCommand::MoveTo(place(1.0, 1.0)),
                    PathCommand::LineTo(place(back, 0.0)),
                    PathCommand::LineTo(place(1.0, -1.0)),
                ];
                let strokes = Line { join: Some(LineJoin::Miter(None)), cap: Some(LineCap::Round), ..Line::default() };
                let geometry = outline(commands).to_geometry(render);
                scene.geometry(&geometry, None, Some(pen(&strokes, brush, width)));
                cut[index] = back * long;
                continue;
            }
        };
        let fill: Rc<dyn IBrush> = Rc::clone(brush) as Rc<dyn IBrush>;
        scene.geometry(&path.to_geometry(render), Some(fill), None);
        cut[index] = trimmed;
    }
    let (start, stop) = (cut[0], length - cut[1]);
    if start <= 0.0 && stop >= length {
        return geometry;
    }
    if start >= stop {
        // The ends cover the whole line.
        return outline(Vec::new()).to_geometry(render);
    }
    geometry.try_get_segment(start, stop, true).unwrap_or(geometry)
}

fn outline(commands: Vec<PathCommand>) -> ShapePath {
    ShapePath { commands, fill: PathFill::Normal, is_stroked: true, is_extrusion_allowed: false }
}
