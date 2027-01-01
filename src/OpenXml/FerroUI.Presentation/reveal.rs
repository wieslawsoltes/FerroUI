//! Coming into view part by part: what the filters of animations and many transitions do.

use ferroui_drawingml::geometry::{PathCommand, PathFill, ShapePath};
use ferroui_geometry::{Point, Rect, Vector};
use std::f64::consts::TAU;

/// Whether something goes across or down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// The side something comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

impl Side {
    /// The direction from the middle to the side.
    pub(crate) fn vector(self) -> Vector {
        match self {
            Side::Left => Vector::new(-1.0, 0.0),
            Side::Top => Vector::new(0.0, -1.0),
            Side::Right => Vector::new(1.0, 0.0),
            Side::Bottom => Vector::new(0.0, 1.0),
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Side::Left => Side::Right,
            Side::Top => Side::Bottom,
            Side::Right => Side::Left,
            Side::Bottom => Side::Top,
        }
    }
}

/// How something comes into view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reveal {
    Fade,
    /// Bands that open all at once. Horizontal ones are across the slide.
    Blinds(Axis),
    Box {
        is_out: bool,
    },
    Checkerboard(Axis),
    Circle {
        is_out: bool,
    },
    Diamond {
        is_out: bool,
    },
    Plus {
        is_out: bool,
    },
    Dissolve,
    /// Two halves. The axis is the one of the line between them.
    Barn {
        line: Axis,
        is_out: bool,
    },
    RandomBars(Axis),
    /// Steps along a diagonal, toward a corner.
    Strips {
        to_left: bool,
        to_bottom: bool,
    },
    Wedge,
    Wheel {
        spokes: u8,
        is_backward: bool,
    },
    /// From a side to the other one.
    Wipe(Side),
    /// Slides in from a side, seen only where it belongs.
    Slide(Side),
}

/// What is seen of something at a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Visible {
    pub opacity: f64,
    /// The part that is seen; all of it when there is none.
    pub clip: Option<ShapePath>,
    /// How far it is from its place.
    pub offset: Vector,
}

impl Visible {
    pub const ALL: Self = Self { opacity: 1.0, clip: None, offset: Vector::new(0.0, 0.0) };
}

/// A value between 0 and 1 that is always the same for a number.
pub(crate) fn scatter(number: u32) -> f64 {
    let mut value = number.wrapping_mul(0x9E37_79B9) ^ 0x5BD1_E995;
    value = (value ^ (value >> 15)).wrapping_mul(0x85EB_CA6B);
    value = (value ^ (value >> 13)).wrapping_mul(0xC2B2_AE35);
    f64::from(value ^ (value >> 16)) / (f64::from(u32::MAX) + 1.0)
}

fn polygon(commands: &mut Vec<PathCommand>, points: &[Point]) {
    for (index, point) in points.iter().enumerate() {
        commands.push(if index == 0 { PathCommand::MoveTo(*point) } else { PathCommand::LineTo(*point) });
    }
    commands.push(PathCommand::Close);
}

fn rectangle(commands: &mut Vec<PathCommand>, area: Rect) {
    if area.width > 0.0 && area.height > 0.0 {
        let (right, bottom) = (area.right(), area.bottom());
        let corner = Point::new;
        polygon(
            commands,
            &[corner(area.x, area.y), corner(right, area.y), corner(right, bottom), corner(area.x, bottom)],
        );
    }
}

/// A polygon inside of another one, which cuts a hole. It goes around the other way, so that it does
/// with every rule for filling.
fn hole(commands: &mut Vec<PathCommand>, points: &[Point]) {
    polygon(commands, &points.iter().rev().copied().collect::<Vec<_>>());
}

fn ellipse(center: Point, radii: (f64, f64)) -> Vec<Point> {
    const STEPS: u32 = 96;
    (0..STEPS)
        .map(|step| {
            let (sin, cos) = (TAU * f64::from(step) / f64::from(STEPS)).sin_cos();
            Point::new(center.x + radii.0 * cos, center.y + radii.1 * sin)
        })
        .collect()
}

/// A part of a circle around the middle of an area, from one angle to another, clockwise from the
/// top. It reaches beyond the area.
fn sector(commands: &mut Vec<PathCommand>, area: Rect, from: f64, to: f64) {
    let (center, radius) = (area.center(), area.width.hypot(area.height));
    let steps = ((to - from).abs() / (TAU / 24.0)).ceil().max(1.0) as u32;
    let mut points = vec![center];
    for step in 0..=steps {
        let (sin, cos) = (from + (to - from) * f64::from(step) / f64::from(steps)).sin_cos();
        points.push(Point::new(center.x + radius * sin, center.y - radius * cos));
    }
    polygon(commands, &points);
}

impl Reveal {
    /// Reads a filter such as `wipe(left)`. A list of filters is read up to the first one that is
    /// known.
    pub fn from_filter(filters: &str) -> Option<Self> {
        filters.split(';').find_map(|filter| {
            let filter = filter.trim();
            let (name, subtype) = filter.split_once('(').unwrap_or((filter, ""));
            let subtype = subtype.trim_end_matches(')').trim();
            let axis = || if subtype.eq_ignore_ascii_case("vertical") { Axis::Vertical } else { Axis::Horizontal };
            let is_out = subtype.to_ascii_lowercase().starts_with("out");
            Some(match name.trim().to_ascii_lowercase().as_str() {
                "fade" => Reveal::Fade,
                "blinds" => Reveal::Blinds(axis()),
                "box" => Reveal::Box { is_out },
                "checkerboard" => {
                    Reveal::Checkerboard(if subtype == "down" { Axis::Vertical } else { Axis::Horizontal })
                }
                "circle" => Reveal::Circle { is_out },
                "diamond" => Reveal::Diamond { is_out },
                "plus" => Reveal::Plus { is_out },
                "dissolve" => Reveal::Dissolve,
                "barn" => {
                    let line = if subtype.ends_with("Horizontal") { Axis::Horizontal } else { Axis::Vertical };
                    Reveal::Barn { line, is_out }
                }
                "randombar" | "randombars" => Reveal::RandomBars(axis()),
                "strips" => {
                    Reveal::Strips { to_left: subtype.ends_with("Left"), to_bottom: subtype.starts_with("down") }
                }
                "wedge" => Reveal::Wedge,
                "wheel" | "wheelreverse" => Reveal::Wheel {
                    spokes: subtype.parse().unwrap_or(4).clamp(1, 32),
                    is_backward: name.trim().eq_ignore_ascii_case("wheelReverse"),
                },
                "wipe" => Reveal::Wipe(match subtype {
                    "up" => Side::Top,
                    "right" => Side::Right,
                    "down" => Side::Bottom,
                    _ => Side::Left,
                }),
                "slide" => Reveal::Slide(match subtype {
                    "fromTop" => Side::Top,
                    "fromLeft" => Side::Left,
                    "fromRight" => Side::Right,
                    _ => Side::Bottom,
                }),
                _ => return None,
            })
        })
    }

    /// The name of the filter in a file.
    pub fn filter(self) -> String {
        let axis = |axis: Axis| if axis == Axis::Horizontal { "horizontal" } else { "vertical" };
        let side = |is_out: bool| if is_out { "out" } else { "in" };
        match self {
            Reveal::Fade => "fade".into(),
            Reveal::Blinds(way) => format!("blinds({})", axis(way)),
            Reveal::Box { is_out } => format!("box({})", side(is_out)),
            Reveal::Checkerboard(Axis::Horizontal) => "checkerboard(across)".into(),
            Reveal::Checkerboard(Axis::Vertical) => "checkerboard(down)".into(),
            Reveal::Circle { is_out } => format!("circle({})", side(is_out)),
            Reveal::Diamond { is_out } => format!("diamond({})", side(is_out)),
            Reveal::Plus { is_out } => format!("plus({})", side(is_out)),
            Reveal::Dissolve => "dissolve".into(),
            Reveal::Barn { line, is_out } => {
                format!("barn({}{})", side(is_out), if line == Axis::Horizontal { "Horizontal" } else { "Vertical" })
            }
            Reveal::RandomBars(way) => format!("randombar({})", axis(way)),
            Reveal::Strips { to_left, to_bottom } => {
                format!("strips({}{})", if to_bottom { "down" } else { "up" }, if to_left { "Left" } else { "Right" })
            }
            Reveal::Wedge => "wedge".into(),
            Reveal::Wheel { spokes, is_backward: false } => format!("wheel({spokes})"),
            Reveal::Wheel { spokes, is_backward: true } => format!("wheelReverse({spokes})"),
            Reveal::Wipe(from) => format!(
                "wipe({})",
                match from {
                    Side::Left => "left",
                    Side::Top => "up",
                    Side::Right => "right",
                    Side::Bottom => "down",
                }
            ),
            Reveal::Slide(from) => format!(
                "slide({})",
                match from {
                    Side::Left => "fromLeft",
                    Side::Top => "fromTop",
                    Side::Right => "fromRight",
                    Side::Bottom => "fromBottom",
                }
            ),
        }
    }

    /// What is seen of an area when `progress` of it, from 0 to 1, is in view.
    pub fn at(self, area: Rect, progress: f64) -> Visible {
        let progress = progress.clamp(0.0, 1.0);
        if progress >= 1.0 {
            return Visible::ALL;
        }
        match self {
            Reveal::Fade => return Visible { opacity: progress, ..Visible::ALL },
            Reveal::Slide(from) => {
                let away = from.vector() * (1.0 - progress);
                let offset = Vector::new(away.x * area.width, away.y * area.height);
                let mut commands = Vec::new();
                rectangle(&mut commands, area);
                return Visible { clip: Some(path(commands)), offset, ..Visible::ALL };
            }
            _ => {}
        }
        let mut commands = Vec::new();
        let list = &mut commands;
        let (center, rest) = (area.center(), 1.0 - progress);
        let (half_width, half_height) = (area.width / 2.0, area.height / 2.0);
        let inner = |part: f64| {
            Rect::new(
                center.x - half_width * part,
                center.y - half_height * part,
                area.width * part,
                area.height * part,
            )
        };
        // A band of an area along an axis, from one part of it to another one.
        let band = |axis: Axis, from: f64, to: f64| match axis {
            Axis::Horizontal => Rect::new(area.x, area.y + area.height * from, area.width, area.height * (to - from)),
            Axis::Vertical => Rect::new(area.x + area.width * from, area.y, area.width * (to - from), area.height),
        };
        match self {
            Reveal::Blinds(axis) => {
                const BANDS: u32 = 6;
                for index in 0..BANDS {
                    let from = f64::from(index) / f64::from(BANDS);
                    rectangle(list, band(axis, from, from + progress / f64::from(BANDS)));
                }
            }
            Reveal::Box { is_out: true } => rectangle(list, inner(progress)),
            Reveal::Box { is_out: false } => {
                rectangle(list, area);
                let inner = inner(rest);
                hole(list, &[inner.top_left(), inner.top_right(), inner.bottom_right(), inner.bottom_left()]);
            }
            Reveal::Circle { is_out } => {
                let reach = std::f64::consts::SQRT_2 * if is_out { progress } else { rest };
                let circle = ellipse(center, (half_width * reach, half_height * reach));
                if is_out {
                    polygon(list, &circle);
                } else {
                    rectangle(list, area.inflate(half_width.max(half_height)));
                    hole(list, &circle);
                }
            }
            Reveal::Diamond { is_out } => {
                let reach = 2.0 * if is_out { progress } else { rest };
                let (width, height) = (half_width * reach, half_height * reach);
                let corners = [
                    Point::new(center.x, center.y - height),
                    Point::new(center.x + width, center.y),
                    Point::new(center.x, center.y + height),
                    Point::new(center.x - width, center.y),
                ];
                if is_out {
                    polygon(list, &corners);
                } else {
                    rectangle(list, area.inflate(2.0 * half_width.max(half_height)));
                    hole(list, &corners);
                }
            }
            Reveal::Plus { is_out: true } => {
                // One outline: parts that lie on each other would cut a hole.
                let (x, y) = (half_width * progress, half_height * progress);
                let points = [
                    (-x, -half_height),
                    (x, -half_height),
                    (x, -y),
                    (half_width, -y),
                    (half_width, y),
                    (x, y),
                    (x, half_height),
                    (-x, half_height),
                    (-x, y),
                    (-half_width, y),
                    (-half_width, -y),
                    (-x, -y),
                ];
                polygon(list, &points.map(|(x, y)| Point::new(center.x + x, center.y + y)));
            }
            Reveal::Plus { is_out: false } => {
                // The four corners grow until they meet.
                let (width, height) = (half_width * progress, half_height * progress);
                for (x, y) in [
                    (area.x, area.y),
                    (area.right() - width, area.y),
                    (area.x, area.bottom() - height),
                    (area.right() - width, area.bottom() - height),
                ] {
                    rectangle(list, Rect::new(x, y, width, height));
                }
            }
            Reveal::Barn { line, is_out } => {
                let axis = line;
                if is_out {
                    rectangle(list, band(axis, 0.5 - progress / 2.0, 0.5 + progress / 2.0));
                } else {
                    rectangle(list, band(axis, 0.0, progress / 2.0));
                    rectangle(list, band(axis, 1.0 - progress / 2.0, 1.0));
                }
            }
            Reveal::Checkerboard(axis) => {
                // Bands of squares that grow, every other one from half a square later. What grows
                // out at the end of a band comes in at its start.
                let (squares, bands) = (4, 8);
                let part = 1.0 / f64::from(squares);
                for band_index in 0..bands {
                    let shift = 0.5 * part * f64::from(band_index % 2);
                    for square in -1..squares {
                        let from = part * f64::from(square) + shift;
                        let (from, to) = (from.max(0.0), (from + part * progress).min(1.0));
                        let across = (f64::from(band_index) / f64::from(bands), 1.0 / f64::from(bands));
                        if to > from {
                            rectangle(
                                list,
                                match axis {
                                    Axis::Horizontal => Rect::new(
                                        area.x + area.width * from,
                                        area.y + area.height * across.0,
                                        area.width * (to - from),
                                        area.height * across.1,
                                    ),
                                    Axis::Vertical => Rect::new(
                                        area.x + area.width * across.0,
                                        area.y + area.height * from,
                                        area.width * across.1,
                                        area.height * (to - from),
                                    ),
                                },
                            );
                        }
                    }
                }
            }
            Reveal::Dissolve => {
                let (columns, rows) = (32, (32.0 * area.height / area.width.max(1.0)).round().clamp(4.0, 64.0) as u32);
                let (width, height) = (area.width / f64::from(columns), area.height / f64::from(rows));
                for row in 0..rows {
                    for column in 0..columns {
                        if scatter(row * columns + column) < progress {
                            let (x, y) = (area.x + width * f64::from(column), area.y + height * f64::from(row));
                            rectangle(list, Rect::new(x, y, width, height));
                        }
                    }
                }
            }
            Reveal::RandomBars(axis) => {
                const BARS: u32 = 64;
                for index in (0..BARS).filter(|index| scatter(*index + 7_919) < progress) {
                    let from = f64::from(index) / f64::from(BARS);
                    rectangle(list, band(axis, from, from + 1.0 / f64::from(BARS)));
                }
            }
            Reveal::Strips { to_left, to_bottom } => {
                const STEPS: i32 = 16;
                let (width, height) = (area.width / f64::from(STEPS), area.height / f64::from(STEPS));
                let filled = (progress * f64::from(2 * STEPS)).ceil() as i32;
                for row in 0..STEPS {
                    // From the corner that is opposite of the one it goes to.
                    let along = if to_bottom { row } else { STEPS - 1 - row };
                    let count = (filled - along).clamp(0, STEPS);
                    let x = if to_left { area.right() - width * f64::from(count) } else { area.x };
                    let y = area.y + height * f64::from(row);
                    rectangle(list, Rect::new(x, y, width * f64::from(count), height));
                }
            }
            Reveal::Wedge => sector(list, area, -TAU / 2.0 * progress, TAU / 2.0 * progress),
            Reveal::Wheel { spokes, is_backward } => {
                let part = TAU / f64::from(spokes);
                for index in 0..spokes {
                    let from = part * f64::from(index);
                    let (from, to) = match is_backward {
                        false => (from, from + part * progress),
                        true => (from - part * progress, from),
                    };
                    sector(list, area, from, to);
                }
            }
            Reveal::Wipe(from) => rectangle(
                list,
                match from {
                    Side::Left => band(Axis::Vertical, 0.0, progress),
                    Side::Right => band(Axis::Vertical, rest, 1.0),
                    Side::Top => band(Axis::Horizontal, 0.0, progress),
                    Side::Bottom => band(Axis::Horizontal, rest, 1.0),
                },
            ),
            Reveal::Fade | Reveal::Slide(_) => {}
        }
        Visible { clip: Some(path(commands)), ..Visible::ALL }
    }
}

fn path(commands: Vec<PathCommand>) -> ShapePath {
    ShapePath { commands, fill: PathFill::Normal, is_stroked: false, is_extrusion_allowed: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [&str; 27] = [
        "fade",
        "blinds(horizontal)",
        "blinds(vertical)",
        "box(in)",
        "box(out)",
        "checkerboard(across)",
        "checkerboard(down)",
        "circle(in)",
        "circle(out)",
        "diamond(in)",
        "diamond(out)",
        "plus(in)",
        "plus(out)",
        "dissolve",
        "barn(inVertical)",
        "barn(outHorizontal)",
        "randombar(horizontal)",
        "randombar(vertical)",
        "strips(downLeft)",
        "strips(upRight)",
        "wedge",
        "wheel(4)",
        "wheelReverse(1)",
        "wipe(left)",
        "wipe(down)",
        "slide(fromBottom)",
        "slide(fromLeft)",
    ];

    #[test]
    fn filters_keep_their_names() {
        for name in ALL {
            assert_eq!(Reveal::from_filter(name).unwrap().filter(), name);
        }
        assert_eq!(Reveal::from_filter("unknown(1); wipe(up)"), Some(Reveal::Wipe(Side::Top)));
        assert_eq!(Reveal::from_filter("image"), None);
    }

    /// The area of a path of polygons, where holes go around the other way.
    fn covered(path: &ShapePath) -> f64 {
        let (mut area, mut first, mut last) = (0.0, Point::default(), Point::default());
        let cross = |one: Point, two: Point| (one.x * two.y - two.x * one.y) / 2.0;
        for command in &path.commands {
            match command {
                PathCommand::MoveTo(point) => (first, last) = (*point, *point),
                PathCommand::LineTo(point) => {
                    area += cross(last, *point);
                    last = *point;
                }
                PathCommand::Close => area += cross(last, first),
                _ => unreachable!(),
            }
        }
        area
    }

    #[test]
    fn more_is_seen_as_time_goes_on() {
        let area = Rect::new(100.0, 50.0, 320.0, 180.0);
        for name in ALL {
            let reveal = Reveal::from_filter(name).unwrap();
            assert_eq!(reveal.at(area, 1.0), Visible::ALL);
            let seen: Vec<f64> = (0..10)
                .map(|step| {
                    let seen = reveal.at(area, f64::from(step) / 10.0);
                    seen.clip.as_ref().map_or(seen.opacity, covered) - seen.offset.x.abs() - seen.offset.y.abs()
                })
                .collect();
            assert!(seen.is_sorted(), "{name}: {seen:?}");
            assert!(seen[9] > seen[0], "{name}");
        }
        let half = Reveal::Wipe(Side::Left).at(area, 0.5).clip.unwrap();
        assert_eq!(half.bounds().unwrap(), Rect::new(100.0, 50.0, 160.0, 180.0));
    }
}
