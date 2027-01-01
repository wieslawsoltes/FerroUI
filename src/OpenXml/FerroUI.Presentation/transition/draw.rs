//! What is seen in the middle of a transition.

use super::stage::{solid, Place, Stage, OVERLAP};
use super::{Direction, TransitionKind};
use crate::reveal::{scatter, Axis, Reveal, Side, Visible};
use crate::timing::ease;
use ferroui_drawingml::drawing::{Group, Layer, Scene};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::rc::Rc;

/// A slide as a transition shows it. Some transitions move only what is on the background.
#[derive(Clone, Default)]
pub struct Frame {
    pub background: Rc<Scene>,
    pub content: Rc<Scene>,
    /// Both together.
    pub whole: Rc<Scene>,
}

impl Frame {
    pub fn new(background: Rc<Scene>, content: Rc<Scene>) -> Self {
        let mut whole = Scene::new();
        whole.append(&background);
        whole.append(&content);
        Self { background, content, whole: Rc::new(whole) }
    }
}

/// A part of the progress, from 0 to 1.
fn span(progress: f64, from: f64, to: f64) -> f64 {
    ((progress - from) / (to - from)).clamp(0.0, 1.0)
}

fn smooth(progress: f64) -> f64 {
    ease(progress.clamp(0.0, 1.0), 0.4, 0.4)
}

fn sign(to_right: bool) -> f64 {
    if to_right {
        1.0
    } else {
        -1.0
    }
}

/// A cell of a slide that is cut in pieces.
struct Cell {
    area: Rect,
    /// From 0 to 1, different for each cell.
    chance: f64,
    /// The middle as parts of the slide.
    middle: (f64, f64),
}

fn cells(size: Size, columns: u32, rows: u32) -> Vec<Cell> {
    let (width, height) = (size.width / f64::from(columns), size.height / f64::from(rows));
    let cell = |index: u32| {
        let (column, row) = (f64::from(index % columns), f64::from(index / columns));
        Cell {
            area: Rect::new(column * width, row * height, width, height),
            chance: scatter(index + 31),
            middle: ((column + 0.5) / f64::from(columns), (row + 0.5) / f64::from(rows)),
        }
    };
    (0..columns * rows).map(cell).collect()
}

/// A cell with six or four corners around a point.
fn rosette(center: Point, radius: f64, corners: u32) -> Vec<Point> {
    let corner = |index: u32| {
        let (sin, cos) = (TAU * f64::from(index) / f64::from(corners) + FRAC_PI_2).sin_cos();
        Point::new(center.x + radius * cos, center.y + radius * sin)
    };
    (0..corners).map(corner).collect()
}

/// The middles of cells that fill a slide like the ones of a honeycomb, and their radius.
fn honeycomb(size: Size, columns: u32) -> (Vec<Point>, f64) {
    let radius = size.width / f64::from(columns) / 3.0_f64.sqrt();
    let (across, down) = (radius * 3.0_f64.sqrt(), radius * 1.5);
    let rows = (size.height / down).ceil() as u32 + 1;
    let centers = (0..rows).flat_map(|row| {
        let shift = if row % 2 == 1 { across / 2.0 } else { 0.0 };
        (0..=columns).map(move |column| Point::new(f64::from(column) * across + shift, f64::from(row) * down))
    });
    (centers.collect(), radius)
}

impl TransitionKind {
    /// Whether the slides are drawn many times in one frame. They are better bitmaps then.
    pub fn is_in_pieces(self) -> bool {
        matches!(
            self,
            TransitionKind::Vortex(_)
                | TransitionKind::Ripple(_)
                | TransitionKind::Prism { .. }
                | TransitionKind::Doors(_)
                | TransitionKind::Window(_)
                | TransitionKind::Switch { .. }
                | TransitionKind::Flip { .. }
                | TransitionKind::Gallery { .. }
                | TransitionKind::Conveyor { .. }
                | TransitionKind::Comb(_)
                | TransitionKind::Shred { .. }
                | TransitionKind::FallOver { .. }
                | TransitionKind::Drape { .. }
                | TransitionKind::Curtains
                | TransitionKind::Wind { .. }
                | TransitionKind::Prestige
                | TransitionKind::Fracture
                | TransitionKind::Crush
                | TransitionKind::PeelOff { .. }
                | TransitionKind::PageCurl { .. }
                | TransitionKind::Airplane { .. }
                | TransitionKind::Origami { .. }
        )
    }

    /// The transition that is shown when it is another one each time.
    pub fn chosen(self, number: u32) -> Self {
        let TransitionKind::Random = self else { return self };
        let all: Vec<Self> = Self::all().iter().flatten().copied().collect();
        let is_known = |kind: &Self| !matches!(kind, Self::None | Self::Random | Self::Morph(_) | Self::Cut { .. });
        let known: Vec<Self> = all.into_iter().filter(is_known).collect();
        known[((scatter(number) * known.len() as f64) as usize).min(known.len() - 1)]
    }

    /// The scene between two slides of a size. At 0 it is the one before, at 1 the next one.
    pub fn draw(
        self,
        render: &dyn IPlatformRenderInterface,
        size: Size,
        from: &Frame,
        to: &Frame,
        progress: f64,
    ) -> Scene {
        if progress >= 1.0 || size.width <= 0.0 || size.height <= 0.0 {
            return Scene::clone(&to.whole);
        }
        if progress <= 0.0 {
            return Scene::clone(&from.whole);
        }
        let mut stage = Stage::new(render, size);
        let drawing = Drawing { from, to, progress, width: size.width, height: size.height };
        drawing.draw(self, &mut stage);
        // What moves is not seen beside the slide.
        let mut scene = Scene::new();
        let clip = Some(stage.rectangle(stage.area()));
        scene.group(Group { clip, content: Rc::new(stage.scene), ..Group::default() });
        scene
    }
}

/// How a slide is cut in strips. They go along the axis, from one part of the slide to another.
#[derive(Clone, Copy)]
struct Strips {
    axis: Axis,
    count: u32,
    from: f64,
    to: f64,
}

impl Strips {
    fn all(axis: Axis, count: u32) -> Self {
        Self { axis, count, from: 0.0, to: 1.0 }
    }
}

/// How a piece is moved: in parts of the slide, and around its own middle.
#[derive(Clone, Copy)]
struct Pose {
    by: (f64, f64),
    turn: f64,
    scale: f64,
    opacity: f64,
}

struct Drawing<'a> {
    from: &'a Frame,
    to: &'a Frame,
    progress: f64,
    width: f64,
    height: f64,
}

impl Drawing<'_> {
    /// A distance toward a side, as parts of the slide.
    fn toward(&self, side: Side, part: f64) -> (f64, f64) {
        let vector = side.vector();
        (vector.x * self.width * part, vector.y * self.height * part)
    }

    fn away(&self, direction: Direction, part: f64) -> (f64, f64) {
        match direction {
            Direction::Side(side) => self.toward(side, part),
            Direction::Corner { is_left, is_top } => {
                (sign(!is_left) * self.width * part, sign(!is_top) * self.height * part)
            }
        }
    }

    /// The backgrounds of both slides while their contents move.
    fn backgrounds(&self, stage: &mut Stage<'_>) {
        stage.whole(&self.from.background);
        stage.add(&self.to.background, None, None, smooth(self.progress));
    }

    fn draw(&self, kind: TransitionKind, stage: &mut Stage<'_>) {
        let (progress, from, to, area) = (self.progress, &self.from.whole, &self.to.whole, stage.area());
        let moved = smooth(progress);
        match kind {
            TransitionKind::None | TransitionKind::Cut { through_black: false } => stage.whole(to),
            TransitionKind::Cut { through_black: true } => {
                if progress < 0.5 {
                    stage.black(1.0)
                } else {
                    stage.whole(to)
                }
            }
            TransitionKind::Fade { through_black: false } | TransitionKind::Random | TransitionKind::Morph(_) => {
                stage.whole(from);
                stage.add(to, None, None, progress);
            }
            TransitionKind::Fade { through_black: true } => {
                stage.black(1.0);
                stage.add(from, None, None, 1.0 - span(progress, 0.0, 0.5));
                stage.add(to, None, None, span(progress, 0.5, 1.0));
            }
            TransitionKind::Reveal(reveal) => self.reveal(stage, reveal),
            TransitionKind::Push(side) => {
                let (x, y) = self.toward(side, moved);
                stage.moved(from, x, y);
                let (back_x, back_y) = self.toward(side, moved - 1.0);
                stage.moved(to, back_x, back_y);
            }
            TransitionKind::Cover(direction) => {
                stage.whole(from);
                stage.black(0.3 * moved);
                let (x, y) = self.away(direction, moved - 1.0);
                stage.moved(to, x, y);
            }
            TransitionKind::Uncover(direction) => {
                stage.whole(to);
                stage.black(0.3 * (1.0 - moved));
                let (x, y) = self.away(direction, moved);
                stage.moved(from, x, y);
            }
            TransitionKind::Comb(axis) => self.comb(stage, axis, moved),
            TransitionKind::Newsflash => {
                stage.whole(from);
                let (scale, turns) = (moved.max(0.01), TAU * 2.0 * (1.0 - moved));
                let center = area.center();
                let matrix = Matrix::create_translation(-center.x, -center.y)
                    * Matrix::create_scale(scale, scale)
                    * Matrix::create_rotation(-turns)
                    * Matrix::create_translation(center.x, center.y);
                stage.add(to, Some(matrix), Some(stage.rectangle(area)), 1.0);
            }
            TransitionKind::Flash => {
                stage.whole(if progress < 0.15 { from } else { to });
                let light = span(progress, 0.0, 0.15) * (1.0 - span(progress, 0.15, 1.0));
                stage.fill(area, solid(255, 255, 255), light);
            }
            TransitionKind::SlowReveal { to_right, through_black } => {
                let drift = sign(to_right) * 0.06 * self.width;
                let gone = span(progress, 0.0, if through_black { 0.5 } else { 0.6 });
                let come = span(progress, if through_black { 0.5 } else { 0.3 }, 1.0);
                stage.black(1.0);
                let clip = Some(stage.rectangle(area));
                let shift = |by: f64| Some(Matrix::create_translation(by, 0.0));
                stage.add(from, shift(drift * smooth(gone)), clip.clone(), 1.0 - gone);
                stage.add(to, shift(drift * (smooth(come) - 1.0)), clip, come);
            }
            TransitionKind::Warp { is_out } => {
                let center = area.center();
                let zoom = |scale: f64| {
                    Matrix::create_translation(-center.x, -center.y)
                        * Matrix::create_scale(scale, scale)
                        * Matrix::create_translation(center.x, center.y)
                };
                let (gone, come) = if is_out {
                    (1.0 - 0.6 * moved, 1.6 - 0.6 * moved)
                } else {
                    (1.0 + 2.0 * moved, 0.4 + 0.6 * moved)
                };
                stage.black(1.0);
                if is_out {
                    stage.add(from, Some(zoom(gone)), None, 1.0 - span(progress, 0.3, 0.8));
                    stage.add(to, Some(zoom(come)), None, span(progress, 0.2, 0.8));
                } else {
                    stage.add(to, Some(zoom(come)), None, span(progress, 0.2, 0.7));
                    stage.add(from, Some(zoom(gone)), None, 1.0 - span(progress, 0.2, 0.7));
                }
            }
            TransitionKind::FlyThrough { is_out, has_bounce } => {
                self.backgrounds(stage);
                let center = area.center();
                let zoom = |scale: f64| {
                    Matrix::create_translation(-center.x, -center.y)
                        * Matrix::create_scale(scale, scale)
                        * Matrix::create_translation(center.x, center.y)
                };
                let (gone, come) = (span(progress, 0.0, 0.6), span(progress, 0.3, 1.0));
                let bounce = if has_bounce { 0.12 * (come * PI).sin() * come } else { 0.0 };
                let (small, large) = (0.2, 3.0);
                let (gone_to, come_from) = if is_out { (small, large) } else { (large, small) };
                let gone_scale = 1.0 + (gone_to - 1.0) * smooth(gone);
                let come_scale = come_from + (1.0 - come_from) * smooth(come) + bounce * sign(!is_out);
                stage.add(&self.from.content, Some(zoom(gone_scale)), None, 1.0 - gone);
                stage.add(&self.to.content, Some(zoom(come_scale)), None, come);
            }
            TransitionKind::Pan(side) => {
                self.backgrounds(stage);
                let (x, y) = self.toward(side, moved);
                stage.add(&self.from.content, Some(Matrix::create_translation(x, y)), None, 1.0);
                let (x, y) = self.toward(side, moved - 1.0);
                stage.add(&self.to.content, Some(Matrix::create_translation(x, y)), None, 1.0);
            }
            TransitionKind::Ferris { to_right } => {
                self.backgrounds(stage);
                let axle = Point::new(self.width / 2.0, self.height * 2.2);
                let turn = |angle: f64| Some(Matrix::create_rotation_at(angle * sign(to_right), axle));
                stage.add(&self.from.content, turn(FRAC_PI_2 * moved), None, 1.0);
                stage.add(&self.to.content, turn(FRAC_PI_2 * (moved - 1.0)), None, 1.0);
            }
            TransitionKind::Conveyor { to_right } => {
                self.backgrounds(stage);
                let depth = -0.35 * (PI * moved).sin();
                let lean = sign(to_right) * 0.35 * (PI * moved).sin();
                for (frame, at) in [(self.from, moved), (self.to, moved - 1.0)] {
                    let x = sign(to_right) * 1.15 * at;
                    stage.plane(
                        &frame.content,
                        area,
                        &|place| place.turn_y(-lean, (0.0, 0.0)).moved(x, 0.0, depth),
                        0.0,
                        1.0,
                    );
                }
            }
            TransitionKind::Gallery { to_right } => {
                stage.black(1.0);
                let depth = -0.3 * (PI * moved).sin();
                let lean = sign(to_right) * 0.5 * (PI * moved).sin();
                for (slide, at) in [(from, moved), (to, moved - 1.0)] {
                    let x = sign(to_right) * 1.12 * at;
                    stage.plane(
                        slide,
                        area,
                        &|place| place.turn_y(lean, (0.0, 0.0)).moved(x, 0.0, depth),
                        0.4 * at.abs(),
                        1.0,
                    );
                }
            }
            TransitionKind::Prism { to: side, is_content, is_inverted } => {
                self.prism(stage, side, is_content, is_inverted, moved);
            }
            TransitionKind::Switch { to_right } => {
                stage.black(1.0);
                let (away, hand) = ((PI * moved).sin(), sign(to_right));
                let old = |place: Place| {
                    place.turn_y(0.5 * hand * away, (0.0, 0.0)).moved(hand * 0.56 * away, 0.0, -0.9 * moved)
                };
                let new = |place: Place| {
                    place.turn_y(-0.5 * hand * away, (0.0, 0.0)).moved(-hand * 0.56 * away, 0.0, -0.9 * (1.0 - moved))
                };
                let old_shade = 0.6 * moved;
                if moved < 0.5 {
                    stage.plane(to, area, &new, 0.6 * (1.0 - moved), 1.0);
                    stage.plane(from, area, &old, old_shade, 1.0);
                } else {
                    stage.plane(from, area, &old, old_shade, 1.0);
                    stage.plane(to, area, &new, 0.6 * (1.0 - moved), 1.0);
                }
            }
            TransitionKind::Flip { to_right } => {
                stage.black(1.0);
                let (angle, hand) = (PI * moved, sign(to_right));
                let depth = -0.25 * angle.sin();
                let shade = 0.5 * angle.sin();
                let (slide, angle) = if moved < 0.5 { (from, angle) } else { (to, angle - PI) };
                let turn = |place: Place| place.turn_y(-hand * angle, (0.0, 0.0)).moved(0.0, 0.0, depth);
                stage.plane(slide, area, &turn, shade, 1.0);
            }
            TransitionKind::Doors(axis) => self.doors(stage, axis, from, to, 1.0),
            TransitionKind::Window(axis) => {
                self.backgrounds(stage);
                self.doors(stage, axis, &self.from.content, &self.to.content, -1.0);
            }
            TransitionKind::FallOver { to_right } => {
                stage.whole(to);
                let angle = FRAC_PI_2 * ease(progress, 1.0, 0.0);
                let edge = sign(to_right) * 0.5;
                let bottom = stage.height() / 2.0;
                let fall = |place: Place| {
                    place
                        .turn(sign(to_right) * angle * 0.06, (edge, bottom))
                        .turn_y(-sign(to_right) * angle, (edge, 0.0))
                };
                stage.black(0.4 * (1.0 - progress));
                stage.plane(from, area, &fall, 0.5 * progress, 1.0);
            }
            TransitionKind::Ripple(at) => self.ripple(stage, at),
            TransitionKind::Honeycomb => self.honeycomb(stage),
            TransitionKind::Glitter { to: side, is_hexagon } => self.glitter(stage, side, is_hexagon),
            TransitionKind::Vortex(side) => self.vortex(stage, side),
            TransitionKind::Shred { is_rectangle, is_out } => self.shred(stage, is_rectangle, is_out),
            TransitionKind::Fracture => self.fracture(stage),
            TransitionKind::Crush => self.crush(stage),
            TransitionKind::Curtains => self.curtains(stage),
            TransitionKind::Drape { to_right } => self.cloth(stage, to_right, true),
            TransitionKind::Wind { to_right } => self.cloth(stage, to_right, false),
            TransitionKind::Prestige => {
                // The old slide is pulled away like a cloth from a table.
                stage.whole(to);
                let drop = ease(progress, 0.8, 0.0);
                let bottom = stage.height() / 2.0;
                let pull = |place: Place| {
                    let thin = 1.0 - 0.9 * drop * (0.4 + 0.6 * (0.5 - place.y / (2.0 * bottom)));
                    Place { x: place.x * thin, y: place.y + drop * 1.4 * bottom * 2.0, z: place.z }
                };
                self.strips(stage, from, Strips::all(Axis::Horizontal, 24), &pull, &|part| 0.35 * drop * (1.0 - part));
            }
            TransitionKind::PeelOff { to_right } => self.peel(stage, to_right, true),
            TransitionKind::PageCurl { is_double: false, to_right } => self.peel(stage, to_right, false),
            TransitionKind::PageCurl { is_double: true, to_right } => self.page(stage, to_right, moved),
            TransitionKind::Airplane { to_right } => self.paper(stage, to_right, true),
            TransitionKind::Origami { to_right } => self.paper(stage, to_right, false),
        }
    }

    fn reveal(&self, stage: &mut Stage<'_>, reveal: Reveal) {
        // A box that closes takes the old slide away; everything else brings the new one.
        stage.whole(&self.from.whole);
        let seen: Visible = reveal.at(stage.area(), self.progress);
        stage.visible(&self.to.whole, &seen);
    }

    fn comb(&self, stage: &mut Stage<'_>, axis: Axis, moved: f64) {
        const TEETH: u32 = 8;
        stage.black(1.0);
        for tooth in 0..TEETH {
            let way = if tooth % 2 == 0 { 1.0 } else { -1.0 };
            let (at, size) = (f64::from(tooth) / f64::from(TEETH), 1.0 / f64::from(TEETH));
            let (part, vector) = match axis {
                Axis::Horizontal => {
                    let part = Rect::new(0.0, self.height * at, self.width, self.height * size);
                    (part, (self.width * way, 0.0))
                }
                Axis::Vertical => {
                    let part = Rect::new(self.width * at, 0.0, self.width * size, self.height);
                    (part, (0.0, self.height * way))
                }
            };
            let clip = stage.rectangle(part);
            for (slide, by) in [(&self.from.whole, moved), (&self.to.whole, moved - 1.0)] {
                let matrix = Matrix::create_translation(vector.0 * by, vector.1 * by);
                stage.add(slide, Some(matrix), Some(clip.clone()), 1.0);
            }
        }
    }

    fn prism(&self, stage: &mut Stage<'_>, side: Side, is_content: bool, is_inverted: bool, moved: f64) {
        let (from, to) = match is_content {
            true => {
                self.backgrounds(stage);
                (&self.from.content, &self.to.content)
            }
            false => {
                stage.black(1.0);
                (&self.from.whole, &self.to.whole)
            }
        };
        let is_across = matches!(side, Side::Left | Side::Right);
        let way = if matches!(side, Side::Left | Side::Top) { 1.0 } else { -1.0 };
        let half = if is_across { 0.5 } else { stage.height() / 2.0 };
        let angle = FRAC_PI_2 * moved;
        // The cube is pushed back a little while it turns, so that its edge does not come too near.
        let depth = if is_inverted { 0.0 } else { -0.25 * (PI * moved).sin() };
        let (middle, inside) = if is_inverted { (half, -1.0) } else { (-half, 1.0) };
        let face = |turn: f64| {
            move |place: Place| {
                let turned = match is_across {
                    true => place.turn_y(way * inside * turn, (0.0, middle)),
                    false => place.turn_x(way * inside * turn, (0.0, middle)),
                };
                turned.moved(0.0, 0.0, depth)
            }
        };
        let area = stage.area();
        let dark = if is_content { 0.0 } else { 0.5 };
        let old = |stage: &mut Stage<'_>| stage.plane(from, area, &face(angle), dark * moved, 1.0);
        let new = |stage: &mut Stage<'_>| stage.plane(to, area, &face(angle - FRAC_PI_2), dark * (1.0 - moved), 1.0);
        if moved < 0.5 {
            new(stage);
            old(stage);
        } else {
            old(stage);
            new(stage);
        }
    }

    /// Two halves that turn at the sides, toward the one who looks or away.
    fn doors(&self, stage: &mut Stage<'_>, axis: Axis, from: &Rc<Scene>, to: &Rc<Scene>, way: f64) {
        let moved = smooth(self.progress);
        if way > 0.0 {
            stage.black(1.0);
        }
        let depth = -0.8 * (1.0 - moved);
        let area = stage.area();
        stage.plane(
            to,
            area,
            &|place| place.moved(0.0, 0.0, depth),
            0.5 * (1.0 - moved),
            if way > 0.0 { 1.0 } else { moved },
        );
        let angle = way * FRAC_PI_2 * moved;
        let halves = match axis {
            Axis::Vertical => [
                (Rect::new(0.0, 0.0, self.width / 2.0, self.height), -0.5, -angle),
                (Rect::new(self.width / 2.0, 0.0, self.width / 2.0, self.height), 0.5, angle),
            ],
            Axis::Horizontal => {
                let edge = stage.height() / 2.0;
                [
                    (Rect::new(0.0, 0.0, self.width, self.height / 2.0), -edge, -angle),
                    (Rect::new(0.0, self.height / 2.0, self.width, self.height / 2.0), edge, angle),
                ]
            }
        };
        for (part, edge, angle) in halves {
            let turn = |place: Place| match axis {
                Axis::Vertical => place.turn_y(angle, (edge, 0.0)),
                Axis::Horizontal => place.turn_x(angle, (edge, 0.0)),
            };
            stage.plane(from, part, &turn, 0.3 * moved, 1.0 - span(moved, 0.7, 1.0));
        }
    }

    fn ripple(&self, stage: &mut Stage<'_>, at: Option<Direction>) {
        let area = stage.area();
        let center = match at {
            Some(Direction::Corner { is_left, is_top }) => {
                Point::new(if is_left { 0.0 } else { self.width }, if is_top { 0.0 } else { self.height })
            }
            _ => area.center(),
        };
        let reach = area.width.hypot(area.height) * if at.is_some() { 1.0 } else { 0.5 };
        stage.whole(&self.from.whole);
        stage.add(&self.to.whole, None, None, span(self.progress, 0.1, 0.8));
        // Rings that are seen through a wave.
        const RINGS: u32 = 18;
        let front = self.progress * 1.5;
        let strength = 0.05 * (1.0 - self.progress);
        for ring in 0..RINGS {
            let (inner, outer) = (f64::from(ring) / f64::from(RINGS), f64::from(ring + 1) / f64::from(RINGS));
            let middle = (inner + outer) / 2.0;
            let behind = front - middle;
            if !(0.0..0.6).contains(&behind) {
                continue;
            }
            let scale = 1.0 + strength * (behind * TAU * 4.0).sin() * (1.0 - behind / 0.6);
            let circle = |radius: f64| {
                (0..64)
                    .map(|step| {
                        let (sin, cos) = (TAU * f64::from(step) / 64.0).sin_cos();
                        Point::new(center.x + radius * reach * cos, center.y + radius * reach * sin)
                    })
                    .collect::<Vec<_>>()
            };
            let (outside, mut hole) = (circle(outer), circle((inner - 0.004).max(0.0)));
            hole.reverse();
            let clip = stage.polygon(&[&outside, &hole]);
            let matrix = Matrix::create_translation(-center.x, -center.y)
                * Matrix::create_scale(scale, scale)
                * Matrix::create_translation(center.x, center.y);
            let mut content = Scene::new();
            content.transformed(&self.from.whole, matrix);
            stage.add(&Rc::new(content), None, Some(clip.clone()), 1.0);
            let mut content = Scene::new();
            content.transformed(&self.to.whole, matrix);
            stage.add(&Rc::new(content), None, Some(clip), span(self.progress, 0.1, 0.8));
        }
    }

    fn honeycomb(&self, stage: &mut Stage<'_>) {
        stage.black(1.0);
        let (centers, radius) = honeycomb(stage.size, 12);
        let middle = stage.area().center();
        let (slide, seen, zoom) = match self.progress < 0.5 {
            true => (&self.from.whole, 1.0 - self.progress * 2.0, 1.0 + 1.5 * self.progress),
            false => (&self.to.whole, self.progress * 2.0 - 1.0, 1.0 + 1.5 * (1.0 - self.progress)),
        };
        let cells: Vec<Vec<Point>> = centers
            .iter()
            .enumerate()
            .filter_map(|(index, center)| {
                let part = (seen * 2.0 - scatter(index as u32)).clamp(0.0, 1.0);
                // A gap is seen between the cells until they are whole.
                let part = if seen < 1.0 { part * (0.9 + 0.1 * seen) } else { part };
                (part > 0.0).then(|| rosette(*center, radius * part, 6))
            })
            .collect();
        if cells.is_empty() {
            return;
        }
        let clip = stage.polygon(&cells.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let turn = 0.4 * (zoom - 1.0) * if self.progress < 0.5 { 1.0 } else { -1.0 };
        let matrix = Matrix::create_translation(-middle.x, -middle.y)
            * Matrix::create_scale(zoom, zoom)
            * Matrix::create_rotation(turn)
            * Matrix::create_translation(middle.x, middle.y);
        stage.add(slide, Some(matrix), Some(clip), 1.0);
    }

    fn glitter(&self, stage: &mut Stage<'_>, side: Side, is_hexagon: bool) {
        stage.whole(&self.from.whole);
        let (centers, radius) = match is_hexagon {
            true => honeycomb(stage.size, 32),
            false => {
                let radius = self.width / 48.0;
                let (columns, rows) = ((self.width / radius) as u32 + 2, (self.height / radius) as u32 + 2);
                let centers = (0..rows)
                    .flat_map(|row| (0..columns).map(move |column| (column, row)))
                    .filter(|(column, row)| (column + row) % 2 == 0)
                    .map(|(column, row)| Point::new(f64::from(column) * radius, f64::from(row) * radius))
                    .collect();
                (centers, radius)
            }
        };
        let cells: Vec<Vec<Point>> = centers
            .iter()
            .enumerate()
            .filter_map(|(index, center)| {
                let along = match side {
                    Side::Right => center.x / self.width,
                    Side::Left => 1.0 - center.x / self.width,
                    Side::Bottom => center.y / self.height,
                    Side::Top => 1.0 - center.y / self.height,
                };
                let start = 0.55 * along.clamp(0.0, 1.0) + 0.25 * scatter(index as u32);
                let part = span(self.progress, start, start + 0.2);
                let corners = if is_hexagon { 6 } else { 4 };
                (part > 0.0).then(|| rosette(*center, radius * part, corners))
            })
            .collect();
        if !cells.is_empty() {
            let clip = stage.polygon(&cells.iter().map(Vec::as_slice).collect::<Vec<_>>());
            stage.add(&self.to.whole, None, Some(clip), 1.0);
        }
    }

    /// Pieces of a slide, each under a transform around its middle.
    fn piece(&self, stage: &mut Stage<'_>, slide: &Rc<Scene>, cell: &Cell, pose: Pose) {
        let Pose { by, turn, scale, opacity } = pose;
        if scale <= 0.0 {
            return;
        }
        let center = cell.area.center();
        let matrix = Matrix::create_translation(-center.x, -center.y)
            * Matrix::create_scale(scale, scale)
            * Matrix::create_rotation(turn)
            * Matrix::create_translation(center.x + by.0 * self.width, center.y + by.1 * self.height);
        let clip = stage.rectangle(cell.area.inflate(OVERLAP / 2.0));
        stage.add(slide, Some(matrix), Some(clip), opacity);
    }

    fn vortex(&self, stage: &mut Stage<'_>, side: Side) {
        stage.black(1.0);
        let vector = side.vector();
        for cell in cells(stage.size, 24, 14) {
            let along = match side {
                Side::Left => cell.middle.0,
                Side::Right => 1.0 - cell.middle.0,
                Side::Top => cell.middle.1,
                Side::Bottom => 1.0 - cell.middle.1,
            };
            let start = 0.3 * along + 0.1 * cell.chance;
            let gone = span(self.progress, start, start + 0.35);
            let come = span(self.progress, start + 0.25, start + 0.6);
            let swirl = |part: f64| {
                let (sin, cos) = (TAU * (part + cell.chance)).sin_cos();
                let away = part * (0.35 + 0.4 * cell.chance);
                (vector.x * part * 0.6 + cos * away * 0.5, vector.y * part * 0.6 + sin * away * 0.5)
            };
            if come < 1.0 && gone < 1.0 {
                let slide = &self.from.whole;
                let pose = Pose {
                    by: swirl(gone),
                    turn: gone * 6.0,
                    scale: 1.0 - 0.8 * gone,
                    opacity: 1.0 - span(gone, 0.6, 1.0),
                };
                self.piece(stage, slide, &cell, pose);
            }
            if come > 0.0 {
                let back = swirl(1.0 - come);
                let pose = Pose {
                    by: (-back.0, -back.1),
                    turn: (come - 1.0) * 6.0,
                    scale: 0.2 + 0.8 * come,
                    opacity: span(come, 0.0, 0.4),
                };
                self.piece(stage, &self.to.whole, &cell, pose);
            }
        }
    }

    fn shred(&self, stage: &mut Stage<'_>, is_rectangle: bool, is_out: bool) {
        stage.black(1.0);
        let (columns, rows) = if is_rectangle { (12, 7) } else { (24, 1) };
        let is_first = self.progress < 0.5;
        let part = if is_first { smooth(self.progress * 2.0) } else { smooth(2.0 - self.progress * 2.0) };
        let slide = if is_first { &self.from.whole } else { &self.to.whole };
        for cell in cells(stage.size, columns, rows) {
            let (x, y) = (cell.middle.0 - 0.5, (cell.middle.1 - 0.5) * stage.height());
            let (spread, depth) = match is_out {
                true => (0.9 * part, 0.9 * part * (0.3 + cell.chance)),
                false => (-0.4 * part, -2.2 * part * (0.3 + cell.chance)),
            };
            let angle = (cell.chance - 0.5) * 5.0 * part;
            let move_it = |place: Place| {
                let place = place.turn_y(angle, (x, 0.0)).turn_x(angle * f64::from(u8::from(is_rectangle)), (y, 0.0));
                place.moved(x * spread * 2.0, y * spread * 2.0, depth)
            };
            stage.plane(slide, cell.area, &move_it, 0.4 * part, 1.0 - span(part, 0.6, 1.0));
        }
    }

    fn fracture(&self, stage: &mut Stage<'_>) {
        stage.whole(&self.to.whole);
        for cell in cells(stage.size, 12, 7) {
            let away = ((cell.middle.0 - 0.5).powi(2) + (cell.middle.1 - 0.5).powi(2)).sqrt();
            let time = span(self.progress, 0.05 + 0.3 * away, 1.0);
            let center = cell.area.center();
            let area = cell.area;
            // Each cell breaks along one of its diagonals.
            let halves = match cell.chance > 0.5 {
                true => [
                    [area.top_left(), area.top_right(), area.bottom_left()],
                    [area.top_right(), area.bottom_right(), area.bottom_left()],
                ],
                false => [
                    [area.top_left(), area.top_right(), area.bottom_right()],
                    [area.top_left(), area.bottom_right(), area.bottom_left()],
                ],
            };
            for (index, half) in halves.iter().enumerate() {
                let chance = scatter((cell.chance * 1_000.0) as u32 * 2 + index as u32);
                let fall = time * time * (1.2 + chance) * self.height;
                let side = (cell.middle.0 - 0.5) * time * self.width * 0.6 + (chance - 0.5) * time * self.width * 0.2;
                let scale = 1.0 - 0.3 * time * chance;
                let matrix = Matrix::create_translation(-center.x, -center.y)
                    * Matrix::create_scale(scale, scale)
                    * Matrix::create_rotation((chance - 0.5) * 7.0 * time)
                    * Matrix::create_translation(center.x + side, center.y + fall);
                let clip = stage.polygon(&[half]);
                stage.add(&self.from.whole, Some(matrix), Some(clip), 1.0);
            }
        }
    }

    fn crush(&self, stage: &mut Stage<'_>) {
        stage.whole(&self.to.whole);
        let crumple = smooth(span(self.progress, 0.0, 0.7));
        let leave = ease(span(self.progress, 0.6, 1.0), 1.0, 0.0);
        let mut cells = cells(stage.size, 16, 9);
        // What is at the edges is folded over the middle.
        let away = |cell: &Cell| (cell.middle.0 - 0.5).abs().max((cell.middle.1 - 0.5).abs());
        cells.sort_by(|one, two| away(one).total_cmp(&away(two)));
        for cell in cells {
            let (x, y) = (cell.middle.0 - 0.5, cell.middle.1 - 0.5);
            let pull = crumple * (0.75 + 0.2 * cell.chance);
            let by = (-x * pull + (cell.chance - 0.5) * 0.04 * crumple, -y * pull + 1.2 * leave);
            let scale = (1.0 - 0.45 * crumple) * (1.0 - 0.5 * leave);
            let pose = Pose { by, turn: (cell.chance - 0.5) * 3.0 * crumple, scale, opacity: 1.0 };
            self.piece(stage, &self.from.whole, &cell, pose);
        }
    }

    /// A slide in strips. `place` moves their corners, and `shade` is how dark a strip at a part of
    /// the way is.
    fn strips(
        &self,
        stage: &mut Stage<'_>,
        slide: &Rc<Scene>,
        strips: Strips,
        place: &dyn Fn(Place) -> Place,
        shade: &dyn Fn(f64) -> f64,
    ) {
        let Strips { axis, count, from, to } = strips;
        let size = (to - from) / f64::from(count);
        for index in 0..count {
            let at = from + size * f64::from(index);
            let over = if index + 1 < count { OVERLAP } else { 0.0 };
            let part = match axis {
                Axis::Vertical => Rect::new(self.width * at, 0.0, self.width * size + over, self.height),
                Axis::Horizontal => Rect::new(0.0, self.height * at, self.width, self.height * size + over),
            };
            stage.plane(slide, part, place, shade(at + size / 2.0).clamp(0.0, 1.0), 1.0);
        }
    }

    fn curtains(&self, stage: &mut Stage<'_>) {
        let open = smooth(span(self.progress, 0.15, 1.0));
        stage.whole(&self.to.whole);
        stage.black(0.5 * (1.0 - open));
        let folds = span(self.progress, 0.0, 0.3);
        let bottom = stage.height() / 2.0;
        let wave = move |x: f64| (x * TAU * 9.0).sin();
        let shade = |at: f64| folds * (0.18 + 0.18 * wave(at - 0.5));
        for (side, from) in [(-0.5, 0.0), (0.5, 0.5)] {
            let place = |place: Place| {
                // The lower end comes later than the upper one.
                let late = (open * 1.25 - 0.25 * (place.y / bottom + 1.0) / 2.0).clamp(0.0, 1.0);
                let x = side + (place.x - side) * (1.0 - 0.85 * late);
                Place { x: x + side * 0.4 * span(open, 0.8, 1.0), y: place.y, z: 0.02 * folds * wave(place.x) }
            };
            let half = Strips { axis: Axis::Vertical, count: 36, from, to: from + 0.5 };
            self.strips(stage, &self.from.whole, half, &place, &shade);
        }
    }

    /// A cloth that falls over the slide, or that the wind takes away.
    fn cloth(&self, stage: &mut Stage<'_>, to_right: bool, is_falling: bool) {
        let (hand, progress) = (sign(to_right), self.progress);
        stage.whole(&self.to.whole);
        if is_falling {
            let lift = ease(progress, 0.6, 0.2);
            let bottom = stage.height();
            let place = |place: Place| {
                let along = 0.5 + hand * place.x;
                let up = (lift * 1.5 - 0.5 * along).clamp(0.0, 1.0);
                let fold = (place.y * 9.0 + along * 3.0).sin() * 0.03 * (PI * up).sin();
                Place { x: place.x, y: place.y - up * 1.15 * bottom, z: fold + 0.25 * up }
            };
            let shade = |at: f64| 0.25 * (PI * lift).sin() * (0.5 + 0.5 * (at * 20.0).sin());
            return self.strips(stage, &self.from.whole, Strips::all(Axis::Vertical, 32), &place, &shade);
        }
        let blown = ease(progress, 0.7, 0.0);
        let place = |place: Place| {
            let along = 0.5 - hand * place.x;
            let strength = blown * (0.3 + 0.7 * (1.0 - along));
            let wave = (place.x * 11.0 * hand - progress * 14.0).sin();
            Place {
                x: place.x + hand * 1.5 * blown * (0.7 + 0.3 * (1.0 - along)),
                y: place.y + 0.05 * strength * wave,
                z: 0.14 * (PI * progress).sin() * wave,
            }
        };
        let shade =
            |at: f64| 0.3 * (PI * progress).sin() * (0.5 + 0.5 * ((at - 0.5) * 11.0 * hand - progress * 14.0).cos());
        self.strips(stage, &self.from.whole, Strips::all(Axis::Vertical, 48), &place, &shade);
    }

    /// A page that is folded over along a line: from a corner, or from a side.
    fn peel(&self, stage: &mut Stage<'_>, to_right: bool, from_corner: bool) {
        stage.whole(&self.to.whole);
        let (hand, moved) = (sign(to_right), smooth(self.progress));
        // The line is where `normal * point` is `limit`; what is beyond it is folded over.
        let lean = if from_corner { 0.55 } else { 0.12 };
        let length = f64::hypot(1.0, lean);
        let normal = (-hand / length, lean / length);
        let corners = [(0.0, 0.0), (self.width, 0.0), (self.width, self.height), (0.0, self.height)];
        let along = |x: f64, y: f64| normal.0 * x + normal.1 * y;
        let (low, high) = corners
            .iter()
            .fold((f64::MAX, f64::MIN), |(low, high), (x, y)| (low.min(along(*x, *y)), high.max(along(*x, *y))));
        // The folded part is as wide as the one it came from, so the line has to go past the end.
        let limit = high - (high - low) * moved;
        let big = (self.width + self.height) * 2.0;
        let tangent = (-normal.1, normal.0);
        let at = |away: f64, side: f64| {
            Point::new(normal.0 * (limit + away) + tangent.0 * side, normal.1 * (limit + away) + tangent.1 * side)
        };
        let flat = stage.polygon(&[&[at(0.0, -big), at(0.0, big), at(-big, big), at(-big, -big)]]);
        let page = stage.rectangle(stage.area());
        let mut kept = Scene::new();
        kept.group(Group { clip: Some(page), content: Rc::clone(&self.from.whole), ..Default::default() });
        stage.add(&Rc::new(kept), None, Some(flat.clone()), 1.0);
        // The back of the page is a mirror image across the line, almost white.
        let (a, b) = normal;
        let mirror = Matrix::new(
            1.0 - 2.0 * a * a,
            -2.0 * a * b,
            -2.0 * a * b,
            1.0 - 2.0 * b * b,
            2.0 * a * limit,
            2.0 * b * limit,
        );
        let mut back = Scene::new();
        back.geometry(&stage.rectangle(stage.area()), Some(solid(244, 244, 244)), None);
        let layer = Layer { blend: BitmapBlendingMode::SourceOver, opacity: 0.12 };
        back.group(Group {
            layer: Some(layer),
            clip: Some(stage.rectangle(stage.area())),
            content: Rc::clone(&self.from.whole),
            ..Default::default()
        });
        let mut folded = Scene::new();
        folded.transformed(&Rc::new(back), mirror);
        // A shadow along the fold, on the page and on what is beneath it.
        let shadow_width = 0.05 * self.width * (PI * moved).sin().max(0.1);
        for (width, strength) in [(1.0, 0.05), (0.7, 0.05), (0.45, 0.06), (0.25, 0.07)] {
            let band = [at(0.0, -big), at(0.0, big), at(shadow_width * width, big), at(shadow_width * width, -big)];
            let mut shade = Scene::new();
            shade.geometry(&stage.polygon(&[&band]), Some(solid(0, 0, 0)), None);
            let clip = stage.rectangle(stage.area());
            stage.add(&Rc::new(shade), None, Some(clip), strength);
        }
        stage.add(&Rc::new(folded), None, Some(flat), 1.0);
    }

    /// One half of the slide turns around the middle like a page of a book.
    fn page(&self, stage: &mut Stage<'_>, to_right: bool, moved: f64) {
        let (left, right) = (
            Rect::new(0.0, 0.0, self.width / 2.0, self.height),
            Rect::new(self.width / 2.0, 0.0, self.width / 2.0, self.height),
        );
        // The page that turns to the left is the right one, and its back is the left half of the
        // next slide.
        let (stays, turns) = if to_right { (right, left) } else { (left, right) };
        let (from, to) = (&self.from.whole, &self.to.whole);
        stage.add(from, None, Some(stage.rectangle(stays)), 1.0);
        stage.add(to, None, Some(stage.rectangle(turns)), 1.0);
        let shade = 0.35 * (1.0 - moved);
        stage.fill(turns, solid(0, 0, 0), shade);
        let (hand, angle) = (sign(to_right), PI * moved);
        let (slide, part, angle) = if moved < 0.5 { (from, turns, angle) } else { (to, stays, angle - PI) };
        let turn = |place: Place| place.turn_y(hand * angle, (0.0, 0.0));
        stage.plane(slide, part, &turn, 0.3 * (PI * moved).sin(), 1.0);
    }

    /// The slide is folded to an airplane or a bird, and flies away.
    fn paper(&self, stage: &mut Stage<'_>, to_right: bool, is_plane: bool) {
        stage.whole(&self.to.whole);
        let (hand, fold) = (sign(to_right), smooth(span(self.progress, 0.0, 0.5)));
        let fly = ease(span(self.progress, 0.45, 1.0), 0.8, 0.0);
        let area = stage.area();
        let center = area.center();
        // The corners move to those of the folded paper.
        let (width, height) = (area.width / 2.0, area.height / 2.0);
        let folded: [(f64, f64); 6] = match is_plane {
            true => [(-0.9, -0.55), (1.0, 0.0), (1.0, 0.0), (1.0, 0.0), (-0.9, 0.55), (-0.5, 0.0)],
            false => [(-1.0, -0.6), (0.0, -0.15), (1.0, -0.6), (0.3, 0.3), (0.0, 0.7), (-0.3, 0.3)],
        };
        let flat: [(f64, f64); 6] = match is_plane {
            true => [(-1.0, -1.0), (1.0, -1.0), (1.0, 0.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, 0.0)],
            false => [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0)],
        };
        let corners: Vec<Point> = flat
            .iter()
            .zip(folded)
            .map(|(flat, folded)| {
                let mix = |from: f64, to: f64| from + (to - from) * fold;
                Point::new(center.x + mix(flat.0, folded.0) * hand * width, center.y + mix(flat.1, folded.1) * height)
            })
            .collect();
        let flap = if is_plane { 1.0 } else { 1.0 - 0.35 * (fly * TAU * 3.0).sin().abs() };
        let scale = (1.0 - 0.55 * fold) * (1.0 - 0.4 * fly);
        let rise = if is_plane { 0.25 * (fly * PI).sin() - 0.5 * fly } else { -0.7 * fly };
        let matrix = Matrix::create_translation(-center.x, -center.y)
            * Matrix::create_scale(scale, scale * flap)
            * Matrix::create_rotation(hand * (if is_plane { -0.35 } else { -0.1 }) * fly)
            * Matrix::create_translation(center.x + hand * 1.1 * fly * self.width, center.y + rise * self.height);
        let mut paper = Scene::new();
        paper.append(&self.from.whole);
        let light = Layer { blend: BitmapBlendingMode::SourceOver, opacity: 0.75 * fold };
        let mut blank = Scene::new();
        blank.geometry(&stage.rectangle(area), Some(solid(235, 235, 240)), None);
        // One wing is darker than the other one.
        let half = Rect::new(area.x, center.y, area.width, height);
        blank.geometry(&stage.rectangle(half), Some(solid(205, 205, 214)), None);
        paper.group(Group { layer: Some(light), content: Rc::new(blank), ..Default::default() });
        stage.add(&Rc::new(paper), Some(matrix), Some(stage.polygon(&[&corners])), 1.0);
    }
}
