//! The outlines of shapes that have no name: lines and curves between points.

use ferroui_openxml::{Element, Ns};
use std::f64::consts::{FRAC_PI_2, TAU};

/// An outline with more steps than this is cut off.
const MAX_STEPS: usize = 50_000;

/// How far the handles of a curve are out that is a quarter of an ellipse.
const QUARTER: f64 = 0.552_284_75;

type Spot = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Move(Spot),
    Line(Spot),
    Curve([Spot; 3]),
    Close,
}

/// Whether a shape with this name is a line, which has no area.
pub(crate) fn is_line(geometry: &str) -> bool {
    geometry == "line" || geometry.contains("Connector") && !geometry.starts_with("flowChart")
}

/// An outline in a box of its own units.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Outline {
    pub size: [i64; 2],
    steps: Vec<Step>,
}

impl Outline {
    fn end(&self) -> Spot {
        let start = || {
            self.steps.iter().rev().find_map(|step| match step {
                Step::Move(at) => Some(*at),
                _ => None,
            })
        };
        match self.steps.last() {
            Some(Step::Move(at) | Step::Line(at) | Step::Curve([_, _, at])) => *at,
            _ => start().unwrap_or_default(),
        }
    }

    /// Goes on with a quarter of an ellipse, which leaves the last point level or upright.
    fn quarter(&mut self, to: Spot, is_level: bool) {
        let from = self.end();
        let out = |side: usize| from[side] + (to[side] - from[side]) * QUARTER;
        let back = |side: usize| to[side] - (to[side] - from[side]) * QUARTER;
        let handles = if is_level {
            [[out(0), from[1]], [to[0], back(1)]]
        } else {
            [[from[0], out(1)], [back(0), to[1]]]
        };
        self.steps.push(Step::Curve([handles[0], handles[1], to]));
    }

    /// Goes on with a part of an ellipse. The angles are in radians.
    fn arc(&mut self, radii: Spot, start: f64, sweep: f64) {
        // The angles are those of the points that are seen, not of a stretched circle.
        let stretched = |angle: f64| {
            let (sin, cos) = angle.sin_cos();
            let own = (radii[0] * sin).atan2(radii[1] * cos);
            own + ((angle - own) / TAU).round() * TAU
        };
        let (from, to) = (stretched(start), stretched(start + sweep));
        let corner = self.end();
        let center = [
            corner[0] - radii[0] * from.cos(),
            corner[1] - radii[1] * from.sin(),
        ];
        let parts = ((to - from).abs() / FRAC_PI_2).ceil().clamp(1.0, 8.0);
        let step = (to - from) / parts;
        let handle = 4.0 / 3.0 * (step / 4.0).tan();
        for part in 0..parts as usize {
            let begin = from + step * part as f64;
            let end = begin + step;
            let at = |angle: f64, out: f64| {
                let (sin, cos) = angle.sin_cos();
                [
                    center[0] + radii[0] * (cos - out * sin),
                    center[1] + radii[1] * (sin + out * cos),
                ]
            };
            let curve = [at(begin, handle), at(end, -handle), at(end, 0.0)];
            self.steps.push(Step::Curve(curve));
        }
    }

    /// From `a:custGeom`. Nothing where the points come from formulas.
    pub fn of_geometry(element: &Element) -> Option<Self> {
        let paths = element.child(Ns::A, "pathLst")?;
        let mut outline = Self::default();
        for path in paths.children_named(Ns::A, "path") {
            let side = |name: &str| {
                path.attr(name)?
                    .parse::<i64>()
                    .ok()
                    .filter(|side| *side > 0)
            };
            let size = [side("w")?, side("h")?];
            if outline.steps.is_empty() {
                outline.size = size;
            }
            let scale = [0, 1].map(|side| outline.size[side] as f64 / size[side] as f64);
            for step in path.elements() {
                let mut spots = Vec::with_capacity(3);
                for point in step.children_named(Ns::A, "pt").take(3) {
                    let number = |name: &str| point.attr(name)?.parse::<f64>().ok();
                    spots.push([number("x")? * scale[0], number("y")? * scale[1]]);
                }
                match (&*step.local, &spots[..]) {
                    ("moveTo", [at]) => outline.steps.push(Step::Move(*at)),
                    ("lnTo", [at]) => outline.steps.push(Step::Line(*at)),
                    ("cubicBezTo", [a, b, c]) => outline.steps.push(Step::Curve([*a, *b, *c])),
                    ("quadBezTo", [a, to]) => {
                        let from = outline.end();
                        let handle = |from: Spot| {
                            [0, 1].map(|side| from[side] + (a[side] - from[side]) * 2.0 / 3.0)
                        };
                        let curve = [handle(from), handle(*to), *to];
                        outline.steps.push(Step::Curve(curve));
                    }
                    ("arcTo", []) => {
                        let number = |name: &str| step.attr(name)?.parse::<f64>().ok();
                        let angle = |name| Some((number(name)? / 60_000.0).to_radians());
                        let radii = [number("wR")? * scale[0], number("hR")? * scale[1]];
                        outline.arc(radii, angle("stAng")?, angle("swAng")?);
                    }
                    ("close", _) => outline.steps.push(Step::Close),
                    _ => return None,
                }
                if outline.steps.len() > MAX_STEPS {
                    return None;
                }
            }
        }
        (outline.steps.len() > 1).then_some(outline)
    }

    /// From the path of a shape in the form of older programs.
    pub fn of_path(path: &str, origin: [f64; 2], size: [f64; 2]) -> Option<Self> {
        let mut outline = Self {
            size: size.map(|side| side.clamp(1.0, 1e9) as i64),
            steps: Vec::new(),
        };
        let mut rest = path.trim_start();
        while !rest.is_empty() {
            let letters = rest.bytes().take_while(u8::is_ascii_lowercase).count();
            // Only these words have two letters; `x` and `e` often stand without a space.
            let length = match rest.as_bytes() {
                [b'n', ..] | [b'q', ..] | [b'a', ..] | [b'w', ..] | [b'h', ..] => 2,
                _ => 1,
            };
            if letters < length {
                return None;
            }
            let (word, after) = rest.split_at(length);
            let end = after
                .find(|unit: char| unit.is_ascii_lowercase())
                .unwrap_or(after.len());
            let (numbers, after) = after.split_at(end);
            rest = after;
            outline.path_step(word, &path_numbers(numbers)?, origin)?;
            if outline.steps.len() > MAX_STEPS {
                return None;
            }
        }
        (outline.steps.len() > 1).then_some(outline)
    }

    fn path_step(&mut self, word: &str, numbers: &[f64], origin: [f64; 2]) -> Option<()> {
        // A number that is left out is 0.
        let pairs = numbers.chunks(2).map(|pair| {
            let at = |index: usize| pair.get(index).copied().unwrap_or(0.0);
            [at(0), at(1)]
        });
        let is_relative = matches!(word, "t" | "r" | "v");
        let place = |pair: Spot, end: Spot| {
            let from = if is_relative {
                end
            } else {
                origin.map(|side| -side)
            };
            [pair[0] + from[0], pair[1] + from[1]]
        };
        match word {
            "m" | "t" => {
                let at = place(pairs.clone().next().unwrap_or_default(), self.end());
                self.steps.push(Step::Move(at));
            }
            "l" | "r" => {
                // A comma at the end belongs to no further point.
                let count = (numbers.len() / 2).max(1);
                for pair in pairs.take(count) {
                    let at = place(pair, self.end());
                    self.steps.push(Step::Line(at));
                }
            }
            "c" | "v" => {
                let pairs: Vec<Spot> = pairs.collect();
                for curve in pairs.chunks(3) {
                    let end = self.end();
                    let [a, b, c] = [0, 1, 2].map(|index| curve.get(index).copied());
                    if let (Some(a), Some(b)) = (a, b) {
                        let c = c.unwrap_or_default();
                        let curve = [a, b, c].map(|spot| place(spot, end));
                        self.steps.push(Step::Curve(curve));
                    }
                }
            }
            "qx" | "qy" => {
                let count = (numbers.len() / 2).max(1);
                for (index, pair) in pairs.take(count).enumerate() {
                    let at = place(pair, self.end());
                    self.quarter(at, (word == "qx") == (index % 2 == 0));
                }
            }
            "x" => self.steps.push(Step::Close),
            "e" | "nf" | "ns" => {}
            _ => return None,
        }
        Some(())
    }

    /// From the numbers of a shape in RTF: its points and what is between them.
    pub fn of_numbers(size: [i64; 2], origin: [i64; 2], points: &str, parts: &str) -> Option<Self> {
        let number = |text: &str| text.trim().parse::<i64>().ok();
        let mut spots = points.split('(').skip(1).map(|pair| {
            let mut sides = pair.split([',', ')']).map(|side| number(side).unwrap_or(0));
            [0, 1].map(|side| {
                let at = sides.next().unwrap_or(0).saturating_sub(origin[side]);
                at.clamp(-1_000_000_000, 1_000_000_000) as f64
            })
        });
        let mut outline = Self {
            size: size.map(|side| side.clamp(1, 1_000_000_000)),
            steps: Vec::new(),
        };
        // The size of a number and how many there are come first.
        let mut codes = parts.split(';').skip(2).filter_map(number).peekable();
        if codes.peek().is_none() {
            outline.steps.push(Step::Move(spots.next()?));
            outline.steps.extend(spots.take(MAX_STEPS).map(Step::Line));
            return (outline.steps.len() > 1).then_some(outline);
        }
        for code in codes {
            let count = (code & 0x1FFF).max(1);
            match code >> 13 & 7 {
                0 => {
                    for spot in spots.by_ref().take(count as usize) {
                        outline.steps.push(Step::Line(spot));
                    }
                }
                1 => {
                    for _ in 0..count {
                        let curve = [spots.next(), spots.next(), spots.next()];
                        let [Some(a), Some(b), Some(c)] = curve else {
                            break;
                        };
                        outline.steps.push(Step::Curve([a, b, c]));
                    }
                }
                2 => outline.steps.extend(spots.next().map(Step::Move)),
                3 => outline.steps.push(Step::Close),
                4 => break,
                _ => {
                    // The quarters of an ellipse; of the others the points count.
                    let count = (code & 0xFF) as usize;
                    let kind = code >> 8 & 0x1F;
                    for (index, spot) in spots.by_ref().take(count).enumerate() {
                        if matches!(kind, 7 | 8) {
                            outline.quarter(spot, (kind == 7) == (index % 2 == 0));
                        } else {
                            outline.steps.push(Step::Line(spot));
                        }
                    }
                }
            }
            if outline.steps.len() > MAX_STEPS {
                return None;
            }
        }
        (outline.steps.len() > 1).then_some(outline)
    }

    /// The points and what is between them as RTF has them.
    pub fn numbers(&self) -> (String, String) {
        let (mut points, mut parts) = (String::new(), String::new());
        let (mut point_count, mut part_count) = (0, 1);
        let mut add = |spot: &Spot| {
            let [x, y] = spot.map(|side| side.round() as i64);
            points.push_str(&format!(";({x},{y})"));
            point_count += 1;
        };
        for step in &self.steps {
            part_count += 1;
            parts.push_str(match step {
                Step::Move(at) => {
                    add(at);
                    ";16384"
                }
                Step::Line(at) => {
                    add(at);
                    ";1"
                }
                Step::Curve(curve) => {
                    curve.iter().for_each(&mut add);
                    ";8193"
                }
                Step::Close => ";24577",
            });
        }
        let points = format!("8;{point_count}{points}");
        (points, format!("2;{part_count}{parts};32768"))
    }

    /// As `a:custGeom`.
    pub fn to_geometry(&self) -> Element {
        let a = |local: &str| Element::new(Ns::A, local);
        let point = |spot: &Spot| {
            let [x, y] = spot.map(|side| (side.round() as i64).to_string());
            a("pt").with_attr("x", x).with_attr("y", y)
        };
        let mut path = a("path")
            .with_attr("w", self.size[0].to_string())
            .with_attr("h", self.size[1].to_string());
        for step in &self.steps {
            path.push(match step {
                Step::Move(at) => a("moveTo").with_child(point(at)),
                Step::Line(at) => a("lnTo").with_child(point(at)),
                Step::Curve(curve) => a("cubicBezTo").with_children(curve.iter().map(point)),
                Step::Close => a("close"),
            });
        }
        a("custGeom")
            .with_child(a("avLst"))
            .with_child(a("gdLst"))
            .with_child(a("ahLst"))
            .with_child(a("cxnLst"))
            .with_child(
                a("rect")
                    .with_attr("l", "0")
                    .with_attr("t", "0")
                    .with_attr("r", "r")
                    .with_attr("b", "b"),
            )
            .with_child(a("pathLst").with_child(path))
    }
}

/// The numbers after a letter of a path. One that is left out between commas is 0.
fn path_numbers(text: &str) -> Option<Vec<f64>> {
    let mut numbers = Vec::new();
    for part in text.trim().split(',') {
        let part = part.trim();
        if part.is_empty() {
            numbers.push(0.0);
            continue;
        }
        for word in part.split_ascii_whitespace() {
            let mut from = 0;
            for (index, _) in word.match_indices('-').filter(|(index, _)| *index > 0) {
                numbers.push(word[from..index].parse().ok()?);
                from = index;
            }
            numbers.push(word[from..].parse().ok()?);
        }
    }
    Some(numbers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_of_older_programs_are_read() {
        let path = "m9980,l8961,56,7971,185c1,2,3,4,5,r,10v1,1,2,2,3,3xe";
        let outline = Outline::of_path(path, [0.0; 2], [20_000.0; 2]).unwrap();
        assert_eq!(
            outline.steps,
            [
                Step::Move([9980.0, 0.0]),
                Step::Line([8961.0, 56.0]),
                Step::Line([7971.0, 185.0]),
                Step::Curve([[1.0, 2.0], [3.0, 4.0], [5.0, 0.0]]),
                Step::Line([5.0, 10.0]),
                Step::Curve([[6.0, 11.0], [7.0, 12.0], [8.0, 13.0]]),
                Step::Close,
            ]
        );
        let rectangle = Outline::of_path("m,l20000,r,20000l,20000,,xe", [0.0; 2], [20_000.0; 2]);
        assert_eq!(
            rectangle.unwrap().steps,
            [
                Step::Move([0.0, 0.0]),
                Step::Line([20_000.0, 0.0]),
                Step::Line([20_000.0, 20_000.0]),
                Step::Line([0.0, 20_000.0]),
                Step::Line([0.0, 0.0]),
                Step::Close,
            ]
        );
        assert!(Outline::of_path("m@0,l@1,5xe", [0.0; 2], [100.0; 2]).is_none());
        assert!(Outline::of_path("m-5-6l3 4e", [-5.0, -6.0], [100.0; 2]).is_some());
    }

    #[test]
    fn outlines_survive_as_numbers_and_as_elements() {
        let path = "m10,20l30,40c1,2,3,4,5,6xe";
        let outline = Outline::of_path(path, [0.0; 2], [50.0, 60.0]).unwrap();
        let (points, parts) = outline.numbers();
        assert_eq!(points, "8;5;(10,20);(30,40);(1,2);(3,4);(5,6)");
        assert_eq!(parts, "2;5;16384;1;8193;24577;32768");
        let read = Outline::of_numbers([50, 60], [0; 2], &points, &parts).unwrap();
        assert_eq!(read, outline);
        assert_eq!(
            Outline::of_geometry(&outline.to_geometry()).unwrap(),
            outline
        );
        for broken in ["", "8;2", "8;2;(1", "8;2;(1,2);((((", "x;y;(,);(,)"] {
            for parts in ["", "2;9;16384;8191;16383", "2;1;-1;99999999999"] {
                let _ = Outline::of_numbers([0; 2], [0; 2], broken, parts);
            }
        }
    }

    #[test]
    fn arcs_become_curves() {
        let mut outline = Outline {
            size: [200, 100],
            steps: vec![Step::Move([200.0, 50.0])],
        };
        outline.arc([100.0, 50.0], 0.0, TAU);
        assert_eq!(outline.steps.len(), 5);
        let Step::Curve([_, _, bottom]) = outline.steps[1] else {
            panic!("no curve");
        };
        assert!((bottom[0] - 100.0).abs() < 0.01 && (bottom[1] - 100.0).abs() < 0.01);
        let end = outline.end();
        assert!((end[0] - 200.0).abs() < 0.01 && (end[1] - 50.0).abs() < 0.01);
    }
}
