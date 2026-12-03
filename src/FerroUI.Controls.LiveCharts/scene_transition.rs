//! Deterministic scene transitions driven by the host animation clock.
//!
//! Point identities are supplied by the chart engine. A point can own several
//! primitives (a financial body and wick, for example); geometry kind and stable
//! occurrence order disambiguate those primitives. No platform timer is owned
//! here and no graphics-backend objects cross the calculation boundary.

use ferroui_base::{
    media::{Color, IBrush},
    Point, Rect, Size,
};
use ferroui_livecharts::{
    easing_functions::{EasingFunction, EasingFunctions},
    paint::{brush_or_color, fade_brush, interpolate_brush},
    Geometry, HitRegion, HitShape, PaintStyle, PathCommand, PointId, Primitive, Scene,
};
use std::{
    collections::{HashMap, VecDeque},
    rc::Rc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum GeometryKind {
    Line,
    Polyline,
    Polygon,
    Rectangle,
    Ellipse,
    Path,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum EntityKey {
    Host(u64, u64),
    Index(PointId),
    Anonymous,
}

fn point_key(scene: &Scene, id: PointId) -> EntityKey {
    scene
        .entity_keys
        .get(&id)
        .map_or(EntityKey::Index(id), |&(series, point)| {
            EntityKey::Host(series, point)
        })
}

fn primitive_entity_key(scene: &Scene, primitive: &Primitive) -> Option<(u64, u64)> {
    primitive.entity_key.or_else(|| {
        primitive
            .id
            .and_then(|id| scene.entity_keys.get(&id).copied())
    })
}

fn primitive_key(scene: &Scene, primitive: &Primitive) -> EntityKey {
    if let Some((series, point)) = primitive_entity_key(scene, primitive) {
        EntityKey::Host(series, point)
    } else {
        primitive.id.map_or(EntityKey::Anonymous, EntityKey::Index)
    }
}

fn geometry_kind(geometry: &Geometry) -> GeometryKind {
    match geometry {
        Geometry::Line { .. } => GeometryKind::Line,
        Geometry::Polyline(_) => GeometryKind::Polyline,
        Geometry::Polygon(_) => GeometryKind::Polygon,
        Geometry::Rectangle { .. } => GeometryKind::Rectangle,
        Geometry::Ellipse(_) => GeometryKind::Ellipse,
        Geometry::Path(_) => GeometryKind::Path,
        Geometry::Text { .. } => GeometryKind::Text,
    }
}

/// A transition between two complete, immutable measured scenes.
///
/// Retarget by passing `Rc::new(previous.sample(now_ms))` as the next `from`
/// scene. The first sample of the new transition is exactly that scene, including
/// partially faded primitives; no geometry jumps back to its previous target.
pub struct SceneTransition {
    from: Rc<Scene>,
    to: Rc<Scene>,
    started_ms: f64,
    duration_ms: f64,
    easing: EasingFunction,
    pairs: Vec<(Option<usize>, usize)>,
    exits: Vec<usize>,
    hit_pairs: Vec<Option<usize>>,
    node_motion: bool,
    /// Where each primitive of `to` starts when it enters ([`with_entries`](Self::with_entries)).
    entries: Option<Rc<Scene>>,
}

impl SceneTransition {
    pub fn new(from: Rc<Scene>, to: Rc<Scene>, started_ms: f64, duration_ms: f64) -> Self {
        let mut old: HashMap<(EntityKey, GeometryKind), VecDeque<usize>> = HashMap::new();
        for (index, primitive) in from.primitives.iter().enumerate() {
            old.entry((
                primitive_key(&from, primitive),
                geometry_kind(&primitive.geometry),
            ))
            .or_default()
            .push_back(index);
        }
        let mut used = vec![false; from.primitives.len()];
        let pairs = to
            .primitives
            .iter()
            .enumerate()
            .map(|(to_index, primitive)| {
                let from_index = old
                    .get_mut(&(
                        primitive_key(&to, primitive),
                        geometry_kind(&primitive.geometry),
                    ))
                    .and_then(VecDeque::pop_front);
                if let Some(index) = from_index {
                    used[index] = true;
                }
                (from_index, to_index)
            })
            .collect();
        let exits = used
            .into_iter()
            .enumerate()
            .filter_map(|(index, used)| (!used).then_some(index))
            .collect();
        let mut old_hits: HashMap<EntityKey, VecDeque<usize>> = HashMap::new();
        for (index, hit) in from.hits.iter().enumerate() {
            old_hits
                .entry(point_key(&from, hit.id))
                .or_default()
                .push_back(index);
        }
        let hit_pairs = to
            .hits
            .iter()
            .map(|hit| {
                old_hits
                    .get_mut(&point_key(&to, hit.id))
                    .and_then(VecDeque::pop_front)
            })
            .collect();
        Self {
            from,
            to,
            started_ms,
            duration_ms,
            easing: Rc::new(EasingFunctions::cubic_out),
            pairs,
            exits,
            hit_pairs,
            node_motion: false,
            entries: None,
        }
    }

    /// The entry state of the primitives of `to`: `entries` has the primitives of `to` in their
    /// order, each where it starts when it enters (the first draw seed of the chart engines,
    /// `EnsureVisualForPoint` of the source). A primitive of a point that has no counterpart in
    /// `from` moves from its entry to its place, where it would fade in, and one whose entry is
    /// the primitive itself is in place from the start: the source creates every visual of a
    /// point where it starts, none fades in. Entries of another length than `to` are ignored.
    pub fn with_entries(mut self, entries: Rc<Scene>) -> Self {
        if entries.primitives.len() == self.to.primitives.len() {
            self.entries = Some(entries);
        }
        self
    }

    pub fn with_easing(mut self, easing: EasingFunction) -> Self {
        self.easing = easing;
        self
    }

    /// The same transition, with its start, duration, easing and node motion, to another end
    /// scene (a frame of the needles of a gauge while the scene moves).
    pub(crate) fn retarget(&self, to: Rc<Scene>) -> Self {
        let mut transition = Self::new(self.from.clone(), to, self.started_ms, self.duration_ms)
            .with_easing(self.easing.clone());
        transition.node_motion = self.node_motion;
        if let Some(entries) = &self.entries {
            transition = transition.with_entries(entries.clone());
        }
        transition
    }

    /// The entrance and exit of the nodes, ribbons and tiles of a Sankey or treemap scene, as
    /// the source's `EnsureVisualForNode`, `EnsureVisualForLink`, `EnsureArcVisualForNode`,
    /// `EnsureChordVisualForLink` and `CollapseRemoved*`: a new rectangle grows from the zero
    /// size at its centre and a removed one collapses to it; a new ribbon opens from the middle
    /// of its source and a removed one narrows to the middles of its ends; an arc node opens
    /// from its middle angle and a removed one closes on its start angle; a chord grows from and
    /// collapses into the centre of the arcs. Labels fade in and out as other primitives do; a
    /// new primitive without a point (a title, a legend) appears at once.
    pub fn with_node_motion(mut self) -> Self {
        self.node_motion = true;
        self
    }

    pub fn is_completed(&self, now_ms: f64) -> bool {
        !self.duration_ms.is_finite()
            || self.duration_ms <= 0.0
            || !self.started_ms.is_finite()
            || !now_ms.is_finite()
            || now_ms - self.started_ms >= self.duration_ms
    }

    pub fn sample(&self, now_ms: f64) -> Scene {
        if self.is_completed(now_ms) {
            return (*self.to).clone();
        }
        let progress = ((now_ms - self.started_ms) / self.duration_ms).clamp(0.0, 1.0);
        // Entering primitives with an entry state are drawn at it from the start.
        if progress <= 0.0 && self.entries.is_none() {
            return (*self.from).clone();
        }
        let eased = (self.easing)(progress);
        // Custom easing cannot poison rendering with NaN. Finite overshoot is
        // allowed for geometry, while alpha and nonnegative dimensions clamp.
        let geometry_progress = if eased.is_finite() { eased } else { progress };
        let alpha_progress = geometry_progress.clamp(0.0, 1.0);
        let mut scene = Scene::new(
            interpolate_size(self.from.size, self.to.size, geometry_progress),
            interpolate_rect(
                self.from.plot_bounds,
                self.to.plot_bounds,
                geometry_progress,
            ),
        );
        scene
            .primitives
            .reserve(self.pairs.len() * 2 + self.exits.len());
        for &index in &self.exits {
            let mut old = self.from.primitives[index].clone();
            old.entity_key = primitive_entity_key(&self.from, &old);
            if let Some(geometry) = self
                .node_motion
                .then(|| collapsed(&self.from, &old, false))
                .flatten()
                .and_then(|end| interpolate_geometry(&old.geometry, &end, geometry_progress))
            {
                old.geometry = geometry;
                scene.primitives.push(old);
                continue;
            }
            old.style.opacity *= 1.0 - alpha_progress;
            if old.style.opacity > 0.0 {
                scene.primitives.push(old);
            }
        }
        for &(old_index, new_index) in &self.pairs {
            let target = &self.to.primitives[new_index];
            if let Some(old) = old_index.map(|i| &self.from.primitives[i]) {
                if let Some(geometry) =
                    interpolate_geometry(&old.geometry, &target.geometry, geometry_progress)
                {
                    if old.style.dashes.len() == target.style.dashes.len() {
                        if let Some(style) =
                            interpolate_style(&old.style, &target.style, geometry_progress)
                        {
                            scene.primitives.push(Primitive {
                                geometry,
                                style,
                                clip: interpolate_clip(
                                    old.clip,
                                    target.clip,
                                    self.from.size,
                                    self.to.size,
                                    geometry_progress,
                                ),
                                id: target.id,
                                entity_key: primitive_entity_key(&self.to, target),
                            });
                            continue;
                        }
                    }
                }
                let mut fading = old.clone();
                fading.entity_key = primitive_entity_key(&self.from, old);
                fading.style.opacity *= 1.0 - alpha_progress;
                if fading.style.opacity > 0.0 {
                    scene.primitives.push(fading);
                }
            }
            let mut entering = target.clone();
            entering.entity_key = primitive_entity_key(&self.to, target);
            if let (None, Some(entry)) = (
                old_index,
                self.entries.as_ref().map(|entries| &entries.primitives[new_index]),
            ) {
                if target.id.is_some() {
                    // A part of a point that starts where it ends (the median of a box, the
                    // open of a financial bar, a data label) is there from the start.
                    if entry == target {
                        scene.primitives.push(entering);
                        continue;
                    }
                    if let (Some(geometry), Some(style)) = (
                        interpolate_geometry(&entry.geometry, &target.geometry, geometry_progress),
                        interpolate_style(&entry.style, &target.style, geometry_progress),
                    ) {
                        entering.geometry = geometry;
                        entering.style = style;
                        scene.primitives.push(entering);
                        continue;
                    }
                }
            }
            if self.node_motion && old_index.is_none() {
                if let Some(geometry) = collapsed(&self.to, target, true).and_then(|start| {
                    interpolate_geometry(&start, &target.geometry, geometry_progress)
                }) {
                    entering.geometry = geometry;
                    scene.primitives.push(entering);
                    continue;
                }
                if target.id.is_none() {
                    scene.primitives.push(entering);
                    continue;
                }
            }
            entering.style.opacity *= alpha_progress;
            if entering.style.opacity > 0.0 {
                scene.primitives.push(entering);
            }
        }
        scene.hits.reserve(self.to.hits.len());
        for (target, old_index) in self.to.hits.iter().zip(&self.hit_pairs) {
            let hit = if let Some(old) = old_index.map(|i| &self.from.hits[i]) {
                HitRegion {
                    id: target.id,
                    shape: interpolate_hit_shape(&old.shape, &target.shape, geometry_progress)
                        .unwrap_or_else(|| target.shape.clone()),
                    center: interpolate_point(old.center, target.center, geometry_progress),
                    value: target.value,
                    label: target.label.clone(),
                    label_parts: target.label_parts,
                }
            } else {
                target.clone()
            };
            scene.hits.push(hit);
        }
        scene.legend = self.to.legend.clone();
        scene.automatic_finding_strategy = self.to.automatic_finding_strategy;
        scene.entity_keys = self.to.entity_keys.clone();
        scene
    }
}

/// The seed (`entering`) or the end of an exit of a node primitive (`with_node_motion`); `None`
/// for a primitive that fades.
fn collapsed(scene: &Scene, primitive: &Primitive, entering: bool) -> Option<Geometry> {
    let id = primitive.id?;
    match &primitive.geometry {
        Geometry::Rectangle { rect, radius } => Some(Geometry::Rectangle {
            rect: Rect::new(
                rect.x + rect.width * 0.5,
                rect.y + rect.height * 0.5,
                0.0,
                0.0,
            ),
            radius: *radius,
        }),
        Geometry::Path(commands) => {
            let sector = |hit: &HitRegion| match hit.shape {
                HitShape::AnnularSector {
                    center,
                    start_angle,
                    sweep_angle,
                    ..
                } => Some((center, start_angle, sweep_angle)),
                _ => None,
            };
            if let Some((center, start, sweep)) =
                scene.hits.iter().filter(|h| h.id == id).find_map(sector)
            {
                // An arc node: every point at its radius on the middle angle (an entrance) or
                // the start angle (an exit).
                let angle = (if entering { start + sweep * 0.5 } else { start }).to_radians();
                return Some(Geometry::Path(map_points(commands, |p| {
                    let radius = (p.x - center.x).hypot(p.y - center.y);
                    Point::new(
                        center.x + radius * angle.cos(),
                        center.y + radius * angle.sin(),
                    )
                })));
            }
            if let Some((center, _, _)) = scene.hits.iter().find_map(sector) {
                // A chord of the arcs: the centre of the arcs.
                return Some(Geometry::Path(map_points(commands, |_| center)));
            }
            // A ribbon of the vertical layout, from the source edge (the first and the last
            // point) to the target edge: an entrance starts at the middle of the source, an exit
            // narrows each end to its middle.
            let points = path_points(commands);
            let (first, last) = (*points.first()?, *points.last()?);
            let source_middle = (first.y + last.y) * 0.5;
            let target: Vec<_> = points
                .iter()
                .map(|p| p.y)
                .filter(|&y| y != first.y && y != last.y)
                .collect();
            let target_middle = if target.is_empty() {
                source_middle
            } else {
                let (low, high) = target
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &y| {
                        (lo.min(y), hi.max(y))
                    });
                (low + high) * 0.5
            };
            Some(Geometry::Path(map_points(commands, |p| {
                let y = if entering || p.y == first.y || p.y == last.y {
                    source_middle
                } else {
                    target_middle
                };
                Point::new(p.x, y)
            })))
        }
        _ => None,
    }
}

fn path_points(commands: &[PathCommand]) -> Vec<Point> {
    commands
        .iter()
        .flat_map(|command| match *command {
            PathCommand::MoveTo(p) | PathCommand::LineTo(p) => vec![p],
            PathCommand::CubicTo {
                control1,
                control2,
                end,
            } => vec![control1, control2, end],
            PathCommand::Close => Vec::new(),
        })
        .collect()
}

fn map_points(commands: &[PathCommand], map: impl Fn(Point) -> Point) -> Vec<PathCommand> {
    commands
        .iter()
        .map(|command| match *command {
            PathCommand::MoveTo(p) => PathCommand::MoveTo(map(p)),
            PathCommand::LineTo(p) => PathCommand::LineTo(map(p)),
            PathCommand::CubicTo {
                control1,
                control2,
                end,
            } => PathCommand::CubicTo {
                control1: map(control1),
                control2: map(control2),
                end: map(end),
            },
            PathCommand::Close => PathCommand::Close,
        })
        .collect()
}

fn interpolate(a: f64, b: f64, p: f64) -> f64 {
    let delta = b - a;
    if delta.is_finite() {
        a + delta * p
    } else {
        a * (1.0 - p) + b * p
    }
}
fn interpolate_angle(a: f64, b: f64, p: f64) -> f64 {
    a + ((b - a + 180.0).rem_euclid(360.0) - 180.0) * p
}
fn interpolate_point(a: Point, b: Point, p: f64) -> Point {
    Point::new(interpolate(a.x, b.x, p), interpolate(a.y, b.y, p))
}
fn interpolate_size(a: Size, b: Size, p: f64) -> Size {
    Size::new(
        interpolate(a.width, b.width, p).max(0.0),
        interpolate(a.height, b.height, p).max(0.0),
    )
}
fn interpolate_rect(a: Rect, b: Rect, p: f64) -> Rect {
    Rect::new(
        interpolate(a.x, b.x, p),
        interpolate(a.y, b.y, p),
        interpolate(a.width, b.width, p).max(0.0),
        interpolate(a.height, b.height, p).max(0.0),
    )
}
fn interpolate_points(a: &[Point], b: &[Point], p: f64) -> Option<Vec<Point>> {
    (a.len() == b.len()).then(|| {
        a.iter()
            .zip(b)
            .map(|(&a, &b)| interpolate_point(a, b, p))
            .collect()
    })
}
fn interpolate_clip(
    a: Option<Rect>,
    b: Option<Rect>,
    from_size: Size,
    to_size: Size,
    p: f64,
) -> Option<Rect> {
    match (a, b) {
        (None, None) => None,
        (a, b) => Some(interpolate_rect(
            a.unwrap_or(Rect::new(0.0, 0.0, from_size.width, from_size.height)),
            b.unwrap_or(Rect::new(0.0, 0.0, to_size.width, to_size.height)),
            p,
        )),
    }
}
fn interpolate_color(a: Option<Color>, b: Option<Color>, p: f64) -> Option<Color> {
    if a.is_none() && b.is_none() {
        return None;
    }
    let (a, b) = match (a, b) {
        (Some(a), Some(b)) => (a, b),
        (Some(a), None) => (a, Color { a: 0, ..a }),
        (None, Some(b)) => (Color { a: 0, ..b }, b),
        (None, None) => return None,
    };
    let channel = |a: u8, b: u8| interpolate(f64::from(a), f64::from(b), p) as u8;
    Some(Color::from_argb(
        channel(a.a, b.a),
        channel(a.r, b.r),
        channel(a.g, b.g),
        channel(a.b, b.b),
    ))
}
fn interpolate_brush_override(
    a: &Option<Rc<dyn IBrush>>,
    a_color: Option<Color>,
    b: &Option<Rc<dyn IBrush>>,
    b_color: Option<Color>,
    p: f64,
) -> Option<Option<Rc<dyn IBrush>>> {
    if a.is_none() && b.is_none() {
        return Some(None);
    }
    match (brush_or_color(a, a_color), brush_or_color(b, b_color)) {
        (Some(a), Some(b)) => Some(Some(interpolate_brush(&a, &b, p)?)),
        (Some(a), None) => Some(Some(fade_brush(&a, 1.0 - p)?)),
        (None, Some(b)) => Some(Some(fade_brush(&b, p)?)),
        (None, None) => Some(None),
    }
}

fn interpolate_style(a: &PaintStyle, b: &PaintStyle, p: f64) -> Option<PaintStyle> {
    if a.brush_space != b.brush_space {
        return None;
    }
    Some(PaintStyle {
        fill: interpolate_color(a.fill, b.fill, p),
        stroke: interpolate_color(a.stroke, b.stroke, p),
        fill_brush: interpolate_brush_override(&a.fill_brush, a.fill, &b.fill_brush, b.fill, p)?,
        stroke_brush: interpolate_brush_override(
            &a.stroke_brush,
            a.stroke,
            &b.stroke_brush,
            b.stroke,
            p,
        )?,
        brush_space: b.brush_space,
        stroke_width: interpolate(a.stroke_width, b.stroke_width, p).max(0.0),
        stroke_cap: b.stroke_cap,
        stroke_join: b.stroke_join,
        stroke_miter: interpolate(a.stroke_miter, b.stroke_miter, p).max(0.0),
        opacity: interpolate(a.opacity, b.opacity, p).clamp(0.0, 1.0),
        dashes: a
            .dashes
            .iter()
            .zip(&b.dashes)
            .map(|(&a, &b)| interpolate(a, b, p).max(0.0))
            .collect(),
        dash_offset: interpolate(a.dash_offset, b.dash_offset, p),
        shadow: b.shadow,
    })
}
fn interpolate_geometry(a: &Geometry, b: &Geometry, p: f64) -> Option<Geometry> {
    Some(match (a, b) {
        (Geometry::Line { start: a0, end: a1 }, Geometry::Line { start: b0, end: b1 }) => {
            Geometry::Line {
                start: interpolate_point(*a0, *b0, p),
                end: interpolate_point(*a1, *b1, p),
            }
        }
        (Geometry::Polyline(a), Geometry::Polyline(b)) => {
            Geometry::Polyline(interpolate_points(a, b, p)?)
        }
        (Geometry::Polygon(a), Geometry::Polygon(b)) => {
            Geometry::Polygon(interpolate_points(a, b, p)?)
        }
        (
            Geometry::Rectangle {
                rect: a,
                radius: ar,
            },
            Geometry::Rectangle {
                rect: b,
                radius: br,
            },
        ) => Geometry::Rectangle {
            rect: interpolate_rect(*a, *b, p),
            radius: interpolate(*ar, *br, p).max(0.0),
        },
        (Geometry::Ellipse(a), Geometry::Ellipse(b)) => {
            Geometry::Ellipse(interpolate_rect(*a, *b, p))
        }
        (Geometry::Path(a), Geometry::Path(b)) => {
            if a.len() != b.len() {
                return None;
            }
            let commands = a
                .iter()
                .zip(b)
                .map(|(a, b)| {
                    Some(match (a, b) {
                        (PathCommand::MoveTo(a), PathCommand::MoveTo(b)) => {
                            PathCommand::MoveTo(interpolate_point(*a, *b, p))
                        }
                        (PathCommand::LineTo(a), PathCommand::LineTo(b)) => {
                            PathCommand::LineTo(interpolate_point(*a, *b, p))
                        }
                        (
                            PathCommand::CubicTo {
                                control1: a0,
                                control2: a1,
                                end: a2,
                            },
                            PathCommand::CubicTo {
                                control1: b0,
                                control2: b1,
                                end: b2,
                            },
                        ) => PathCommand::CubicTo {
                            control1: interpolate_point(*a0, *b0, p),
                            control2: interpolate_point(*a1, *b1, p),
                            end: interpolate_point(*a2, *b2, p),
                        },
                        (PathCommand::Close, PathCommand::Close) => PathCommand::Close,
                        _ => return None,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            Geometry::Path(commands)
        }
        (
            Geometry::Text {
                origin: a,
                text: at,
                size: asz,
                rotation: ar,
                anchor: aa,
            },
            Geometry::Text {
                origin: b,
                text: bt,
                size: bsz,
                rotation: br,
                anchor: ba,
            },
        ) if at == bt && aa == ba => Geometry::Text {
            origin: interpolate_point(*a, *b, p),
            text: bt.clone(),
            size: interpolate(*asz, *bsz, p).max(0.0),
            rotation: interpolate_angle(*ar, *br, p),
            anchor: *ba,
        },
        _ => return None,
    })
}
fn interpolate_hit_shape(a: &HitShape, b: &HitShape, p: f64) -> Option<HitShape> {
    Some(match (a, b) {
        (HitShape::Rectangle(a), HitShape::Rectangle(b)) => {
            HitShape::Rectangle(interpolate_rect(*a, *b, p))
        }
        (
            HitShape::Circle {
                center: a,
                radius: ar,
            },
            HitShape::Circle {
                center: b,
                radius: br,
            },
        ) => HitShape::Circle {
            center: interpolate_point(*a, *b, p),
            radius: interpolate(*ar, *br, p).max(0.0),
        },
        (
            HitShape::AnnularSector {
                center: a,
                inner_radius: ai,
                outer_radius: ao,
                start_angle: aa,
                sweep_angle: aw,
            },
            HitShape::AnnularSector {
                center: b,
                inner_radius: bi,
                outer_radius: bo,
                start_angle: ba,
                sweep_angle: bw,
            },
        ) => HitShape::AnnularSector {
            center: interpolate_point(*a, *b, p),
            inner_radius: interpolate(*ai, *bi, p).max(0.0),
            outer_radius: interpolate(*ao, *bo, p).max(0.0),
            start_angle: interpolate_angle(*aa, *ba, p),
            sweep_angle: interpolate(*aw, *bw, p),
        },
        (HitShape::Polygon(a), HitShape::Polygon(b)) => {
            HitShape::Polygon(interpolate_points(a, b, p)?)
        }
        (HitShape::CompoundPolygon(a), HitShape::CompoundPolygon(b)) => {
            if a.len() != b.len() {
                return None;
            }
            HitShape::CompoundPolygon(
                a.iter()
                    .zip(b)
                    .map(|(a, b)| interpolate_points(a, b, p))
                    .collect::<Option<Vec<_>>>()?,
            )
        }
        (
            HitShape::WithHoverArea {
                shape: a,
                bounds: ar,
            },
            HitShape::WithHoverArea {
                shape: b,
                bounds: br,
            },
        ) => HitShape::WithHoverArea {
            shape: Box::new(interpolate_hit_shape(a, b, p)?),
            bounds: interpolate_rect(*ar, *br, p),
        },
        (HitShape::Compound(a), HitShape::Compound(b)) => {
            if a.len() != b.len() {
                return None;
            }
            HitShape::Compound(
                a.iter()
                    .zip(b)
                    .map(|(a, b)| interpolate_hit_shape(a, b, p))
                    .collect::<Option<Vec<_>>>()?,
            )
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scene(x: f64) -> Scene {
        let mut s = Scene::new(Size::new(200.0, 100.0), Rect::new(0.0, 0.0, 200.0, 100.0));
        let id = PointId {
            series: 0,
            point: 0,
        };
        let rect = Rect::new(x, 10.0, 20.0, 40.0);
        s.primitives.push(
            Primitive::new(
                Geometry::Rectangle { rect, radius: 2.0 },
                PaintStyle::fill(Color::from_rgb(255, 0, 0)),
            )
            .identified(id),
        );
        s.hits.push(HitRegion {
            id,
            shape: HitShape::Rectangle(rect),
            center: Point::new(x + 10.0, 30.0),
            value: 1.0,
            label: "A".into(),
            label_parts: Default::default(),
        });
        s
    }
    fn linear(from: Scene, to: Scene) -> SceneTransition {
        SceneTransition::new(Rc::new(from), Rc::new(to), 0.0, 100.0)
            .with_easing(Rc::new(EasingFunctions::lineal))
    }
    #[test]
    fn endpoints_are_exact_and_hits_track_morphed_geometry() {
        let a = scene(0.0);
        let b = scene(100.0);
        let t = linear(a.clone(), b.clone());
        assert_eq!(t.sample(0.0), a);
        assert_eq!(t.sample(100.0), b);
        let mid = t.sample(50.0);
        assert_eq!(mid.hits[0].center.x, 60.0);
        assert!(mid.hits[0].contains(Point::new(55.0, 20.0)));
        assert!(!mid.hits[0].contains(Point::new(5.0, 20.0)));
    }
    #[test]
    fn compound_markers_and_category_hover_follow_transition() {
        let mut a = scene(0.0);
        let mut b = scene(100.0);
        for (scene, x) in [(&mut a, 0.0), (&mut b, 100.0)] {
            scene.hits[0].shape = HitShape::WithHoverArea {
                shape: Box::new(HitShape::Compound(vec![
                    HitShape::Circle {
                        center: Point::new(x + 5.0, 10.0),
                        radius: 2.0,
                    },
                    HitShape::Circle {
                        center: Point::new(x + 15.0, 30.0),
                        radius: 2.0,
                    },
                ])),
                bounds: Rect::new(x, 0.0, 20.0, 100.0),
            };
        }
        b.automatic_finding_strategy = ferroui_livecharts::FindingStrategy::CompareOnlyYTakeClosest;
        let mid = linear(a, b).sample(50.0);
        assert_eq!(
            mid.automatic_finding_strategy,
            ferroui_livecharts::FindingStrategy::CompareOnlyYTakeClosest
        );
        assert!(mid.hits[0].contains(Point::new(55.0, 10.0)));
        assert!(mid.hits[0].contains(Point::new(65.0, 30.0)));
        assert!(!mid.hits[0].contains(Point::new(55.0, 50.0)));
        let HitShape::WithHoverArea { bounds, .. } = mid.hits[0].shape else {
            panic!("hover region lost")
        };
        assert_eq!(bounds, Rect::new(50.0, 0.0, 20.0, 100.0));
    }
    #[test]
    fn identity_matches_reordered_points() {
        let mut a = scene(0.0);
        let mut second = a.primitives[0].clone();
        second.id = Some(PointId {
            series: 0,
            point: 1,
        });
        second.geometry = Geometry::Ellipse(Rect::new(50.0, 0.0, 10.0, 10.0));
        a.primitives.push(second);
        let mut b = a.clone();
        b.primitives.reverse();
        let mid = linear(a, b.clone()).sample(50.0);
        assert_eq!(mid.primitives, b.primitives);
    }
    fn two_points(first_x: f64, second_x: f64, keys: [(u64, u64); 2]) -> Scene {
        let mut result = scene(first_x);
        let second = scene(second_x);
        let first_id = PointId {
            series: 0,
            point: 0,
        };
        let second_id = PointId {
            series: 0,
            point: 1,
        };
        let mut primitive = second.primitives[0].clone();
        primitive.id = Some(second_id);
        result.primitives.push(primitive);
        let mut hit = second.hits[0].clone();
        hit.id = second_id;
        result.hits.push(hit);
        result.entity_keys.insert(first_id, keys[0]);
        result.entity_keys.insert(second_id, keys[1]);
        result
    }
    #[test]
    fn host_entity_identity_survives_reordered_event_indices() {
        let a = two_points(0.0, 100.0, [(1, 7), (1, 8)]);
        let b = two_points(200.0, 300.0, [(1, 8), (1, 7)]);
        let mid = linear(a, b).sample(50.0);
        for primitive in &mid.primitives {
            let Geometry::Rectangle { rect, .. } = primitive.geometry else {
                panic!("rectangle lost")
            };
            assert_eq!(rect.x, 150.0);
        }
        assert_eq!(mid.primitives[0].entity_key, Some((1, 8)));
        assert_eq!(mid.primitives[1].entity_key, Some((1, 7)));
        assert_eq!(
            mid.hits[0].id,
            PointId {
                series: 0,
                point: 0
            }
        );
        assert_eq!(
            mid.hits[1].id,
            PointId {
                series: 0,
                point: 1
            }
        );
        assert_eq!((mid.hits[0].center.x, mid.hits[1].center.x), (160.0, 160.0));
    }
    #[test]
    fn replacement_keeps_exiting_identity_when_retargeted_mid_fade() {
        let with_key = |x, key| {
            let mut result = scene(x);
            result.entity_keys.insert(
                PointId {
                    series: 0,
                    point: 0,
                },
                key,
            );
            result
        };
        let mid = linear(with_key(0.0, (1, 7)), with_key(100.0, (1, 8))).sample(50.0);
        assert_eq!(mid.primitives.len(), 2);
        assert_eq!(mid.primitives[0].entity_key, Some((1, 7)));
        assert_eq!(mid.primitives[1].entity_key, Some((1, 8)));
        let retargeted = linear(mid, with_key(200.0, (1, 8))).sample(50.0);
        let replacement = retargeted
            .primitives
            .iter()
            .find(|p| p.entity_key == Some((1, 8)))
            .unwrap();
        let Geometry::Rectangle { rect, .. } = replacement.geometry else {
            panic!("rectangle lost")
        };
        assert_eq!(rect.x, 150.0);
        assert_eq!(replacement.style.opacity, 0.75);
        assert_eq!(retargeted.hits.len(), 1);
        assert_eq!(retargeted.hits[0].center.x, 160.0);
    }
    #[test]
    fn duplicate_host_references_match_by_occurrence() {
        let a = two_points(0.0, 100.0, [(1, 7), (1, 7)]);
        let b = two_points(10.0, 110.0, [(1, 7), (1, 7)]);
        let mid = linear(a, b).sample(50.0);
        assert_eq!(mid.primitives.len(), 2);
        for (primitive, expected_x) in mid.primitives.iter().zip([5.0, 105.0]) {
            let Geometry::Rectangle { rect, .. } = primitive.geometry else {
                panic!("rectangle lost")
            };
            assert_eq!(rect.x, expected_x);
        }
        assert_eq!((mid.hits[0].center.x, mid.hits[1].center.x), (15.0, 115.0));
    }
    #[test]
    fn native_gradient_and_pen_retarget_from_sampled_paint_values() {
        use ferroui_base::media::immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush};
        let painted = |x, channel| {
            let mut scene = scene(x);
            scene.primitives[0].style.fill_brush =
                Some(Rc::new(ImmutableLinearGradientBrush::from_stops(&[
                    ImmutableGradientStop::new(0.0, Color::from_rgb(channel, channel, channel)),
                    ImmutableGradientStop::new(1.0, Color::from_rgb(channel, channel, channel)),
                ])));
            scene
        };
        let a = painted(0.0, 0);
        let mut b = painted(100.0, 255);
        b.primitives[0].style.stroke_width = 5.0;
        b.primitives[0].style.stroke_miter = 8.0;
        b.primitives[0].style.dash_offset = 10.0;
        let mid = linear(a, b).sample(50.0);
        let style = &mid.primitives[0].style;
        assert_eq!(
            (style.stroke_width, style.stroke_miter, style.dash_offset),
            (3.0, 4.0, 5.0)
        );
        let color = |scene: &Scene| {
            scene.primitives[0]
                .style
                .fill_brush
                .as_ref()
                .unwrap()
                .as_gradient_brush()
                .unwrap()
                .gradient_stops()[0]
                .color()
        };
        assert_eq!(color(&mid), Color::from_rgb(127, 127, 127));
        let next = SceneTransition::new(
            Rc::new(mid.clone()),
            Rc::new(painted(200.0, 200)),
            50.0,
            100.0,
        )
        .with_easing(Rc::new(EasingFunctions::lineal));
        assert_eq!(next.sample(50.0), mid);
        assert_eq!(color(&next.sample(100.0)), Color::from_rgb(163, 163, 163));
    }
    #[test]
    fn incompatible_topology_and_changed_text_crossfade() {
        let mut a = scene(0.0);
        a.primitives[0].geometry =
            Geometry::Polyline(vec![Point::new(0.0, 0.0), Point::new(1.0, 1.0)]);
        let mut b = a.clone();
        b.primitives[0].geometry = Geometry::Polyline(vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 1.0),
            Point::new(2.0, 0.0),
        ]);
        let mid = linear(a, b).sample(50.0);
        assert_eq!(mid.primitives.len(), 2);
        assert!(mid.primitives.iter().all(|p| p.style.opacity == 0.5));
        let text = |value: &str| Geometry::Text {
            origin: Point::new(0.0, 0.0),
            text: value.into(),
            size: 12.0,
            rotation: 0.0,
            anchor: ferroui_livecharts::TextAnchor::Start,
        };
        assert!(interpolate_geometry(&text("1"), &text("2"), 0.5).is_none());
    }
    #[test]
    fn retarget_starts_from_visible_state() {
        let first = linear(scene(0.0), scene(100.0));
        let visible = first.sample(40.0);
        let next =
            SceneTransition::new(Rc::new(visible.clone()), Rc::new(scene(150.0)), 40.0, 100.0);
        assert_eq!(next.sample(40.0), visible);
    }
    #[test]
    fn additions_and_removals_fade_and_removed_hits_are_not_active() {
        let a = scene(0.0);
        let mut b = a.clone();
        b.primitives[0].id = Some(PointId {
            series: 1,
            point: 0,
        });
        b.hits[0].id = PointId {
            series: 1,
            point: 0,
        };
        let mid = linear(a, b).sample(50.0);
        assert_eq!(mid.primitives.len(), 2);
        assert_eq!(mid.hits.len(), 1);
        assert_eq!(mid.hits[0].id.series, 1);
        assert!(mid.primitives.iter().all(|p| p.style.opacity == 0.5));
    }
    #[test]
    fn invalid_timing_completes_without_nan() {
        let end = scene(10.0);
        for duration in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let t = SceneTransition::new(Rc::new(scene(0.0)), Rc::new(end.clone()), 0.0, duration);
            assert!(t.is_completed(0.0));
            assert_eq!(t.sample(0.0), end);
        }
    }

    fn node_scene(primitives: Vec<Primitive>, hits: Vec<HitRegion>) -> Scene {
        let mut s = Scene::new(Size::new(200.0, 200.0), Rect::new(0.0, 0.0, 200.0, 200.0));
        s.primitives = primitives;
        s.hits = hits;
        s
    }
    fn node(point: usize, geometry: Geometry) -> Primitive {
        Primitive::new(geometry, PaintStyle::fill(Color::from_rgb(0, 0, 255)))
            .identified(PointId { series: 0, point })
    }
    fn rectangle(scene: &Scene, index: usize) -> Rect {
        match scene.primitives[index].geometry {
            Geometry::Rectangle { rect, .. } => rect,
            _ => panic!("a rectangle"),
        }
    }
    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
    }

    /// CoreSankeySeries and CoreTreemapSeries: a new node or tile grows from the zero size at its
    /// centre and a removed one collapses to it, at full opacity; a label fades and a primitive
    /// without a point (a title) appears at once. Without node motion the new node fades in.
    #[test]
    fn nodes_grow_from_and_collapse_to_their_centre() {
        let tile = |point| {
            node(
                point,
                Geometry::Rectangle {
                    rect: Rect::new(20.0, 40.0, 80.0, 40.0),
                    radius: 0.0,
                },
            )
        };
        let label = Primitive::new(
            Geometry::Text {
                origin: Point::new(60.0, 50.0),
                text: "A".into(),
                size: 12.0,
                rotation: 0.0,
                anchor: ferroui_livecharts::TextAnchor::Center,
            },
            PaintStyle::fill(Color::from_rgb(0, 0, 0)),
        )
        .identified(PointId {
            series: 0,
            point: 0,
        });
        let title = Primitive::new(
            Geometry::Text {
                origin: Point::new(16.0, 10.0),
                text: "Title".into(),
                size: 20.0,
                rotation: 0.0,
                anchor: ferroui_livecharts::TextAnchor::Start,
            },
            PaintStyle::fill(Color::from_rgb(0, 0, 0)),
        );
        let empty = node_scene(Vec::new(), Vec::new());
        let full = node_scene(vec![tile(0), label, title], Vec::new());
        let mid = linear(empty.clone(), full.clone())
            .with_node_motion()
            .sample(50.0);
        assert_eq!(rectangle(&mid, 0), Rect::new(40.0, 50.0, 40.0, 20.0));
        assert_eq!(mid.primitives[0].style.opacity, 1.0);
        assert_eq!(mid.primitives[1].style.opacity, 0.5, "the label fades in");
        assert_eq!(
            mid.primitives[2].style.opacity, 1.0,
            "the title appears at once"
        );
        let faded = linear(empty, full.clone()).sample(50.0);
        assert_eq!(rectangle(&faded, 0), Rect::new(20.0, 40.0, 80.0, 40.0));
        assert_eq!(faded.primitives[0].style.opacity, 0.5);
        let gone = node_scene(Vec::new(), Vec::new());
        let leaving = linear(full, gone).with_node_motion().sample(50.0);
        assert_eq!(rectangle(&leaving, 0), Rect::new(40.0, 50.0, 40.0, 20.0));
        assert_eq!(leaving.primitives[0].style.opacity, 1.0);
    }

    /// A ribbon of the vertical layout opens from the middle of its source edge and narrows to
    /// the middles of its ends when it leaves (`EnsureVisualForLink`, `CollapseRemovedRibbon`).
    #[test]
    fn ribbons_open_from_their_source_and_narrow_to_the_middles_of_their_ends() {
        let ribbon = node(
            5,
            Geometry::Path(vec![
                PathCommand::MoveTo(Point::new(10.0, 0.0)),
                PathCommand::CubicTo {
                    control1: Point::new(50.0, 0.0),
                    control2: Point::new(50.0, 100.0),
                    end: Point::new(90.0, 100.0),
                },
                PathCommand::LineTo(Point::new(90.0, 140.0)),
                PathCommand::CubicTo {
                    control1: Point::new(50.0, 140.0),
                    control2: Point::new(50.0, 20.0),
                    end: Point::new(10.0, 20.0),
                },
                PathCommand::Close,
            ]),
        );
        let points = |scene: &Scene| match &scene.primitives[0].geometry {
            Geometry::Path(commands) => path_points(commands),
            _ => panic!("a path"),
        };
        let empty = node_scene(Vec::new(), Vec::new());
        let full = node_scene(vec![ribbon], Vec::new());
        let target = points(&full);
        let entering = points(
            &linear(empty.clone(), full.clone())
                .with_node_motion()
                .sample(50.0),
        );
        for (p, t) in entering.iter().zip(&target) {
            assert!(close(*p, Point::new(t.x, (10.0 + t.y) * 0.5)), "{p:?}");
        }
        let leaving = points(&linear(full, empty).with_node_motion().sample(50.0));
        // The source edge (0 to 20) narrows to 10 and the target edge (100 to 140) to 120.
        assert!(close(leaving[0], Point::new(10.0, 5.0)));
        assert!(close(leaving[3], Point::new(90.0, 110.0)));
        assert!(close(leaving[4], Point::new(90.0, 130.0)));
    }

    /// An arc node opens from its middle angle (`EnsureArcVisualForNode`) and a chord grows from
    /// the centre of the arcs (`EnsureChordVisualForLink`).
    #[test]
    fn arc_nodes_open_from_their_middle_angle_and_chords_from_the_centre() {
        let center = Point::new(100.0, 100.0);
        let at = |radius: f64, degrees: f64| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            Point::new(center.x + radius * cos, center.y + radius * sin)
        };
        let arc = node(
            0,
            Geometry::Path(vec![
                PathCommand::MoveTo(at(80.0, 0.0)),
                PathCommand::LineTo(at(80.0, 90.0)),
                PathCommand::LineTo(at(60.0, 90.0)),
                PathCommand::Close,
            ]),
        );
        let chord = node(
            3,
            Geometry::Path(vec![
                PathCommand::MoveTo(at(60.0, 10.0)),
                PathCommand::LineTo(at(60.0, 200.0)),
                PathCommand::Close,
            ]),
        );
        let hit = HitRegion {
            id: PointId {
                series: 0,
                point: 0,
            },
            shape: HitShape::AnnularSector {
                center,
                inner_radius: 60.0,
                outer_radius: 80.0,
                start_angle: 0.0,
                sweep_angle: 90.0,
            },
            center: at(80.0, 45.0),
            value: 1.0,
            label: String::new(),
            label_parts: Default::default(),
        };
        let empty = node_scene(Vec::new(), Vec::new());
        let full = node_scene(vec![arc, chord], vec![hit]);
        let start = linear(empty, full.clone()).with_node_motion().sample(0.001);
        let Geometry::Path(arc) = &start.primitives[0].geometry else {
            panic!("the arc")
        };
        let seed = path_points(arc);
        assert!(
            seed[0].x > center.x && seed[0].y > center.y,
            "on the middle angle"
        );
        assert!(((seed[0].y - center.y) - (seed[0].x - center.x)).abs() < 0.5);
        let Geometry::Path(chord) = &start.primitives[1].geometry else {
            panic!("the chord")
        };
        assert!(path_points(chord)
            .iter()
            .all(|p| (p.x - center.x).abs() < 0.5 && (p.y - center.y).abs() < 0.5));
    }
}
