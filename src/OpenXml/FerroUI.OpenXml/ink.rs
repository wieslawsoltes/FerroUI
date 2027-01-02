//! Ink: the strokes of a pen as they are in the parts of documents (InkML).
//!
//! [`Ink::read`] takes what Office writes: traces with the place and the force of the pen, each with
//! the look of its brush. [`Ink::to_element`] writes the same. What draws ink asks each stroke for
//! its [`InkShape`].

use crate::{Element, Ns};
use std::sync::Arc;

/// The EMU in a unit of ink: a thousandth of a centimeter.
pub const EMU_PER_INK_UNIT: i64 = 360;
/// The force of a mouse, which draws lines of the width that the brush has.
pub const USUAL_FORCE: u16 = 24_575;
/// The largest force.
const MOST_FORCE: u16 = 32_767;

/// The namespace that a choice with ink in a text document requires.
pub fn requirement() -> Ns {
    Ns::intern(
        "http://schemas.microsoft.com/office/word/2010/wordprocessingInk",
        "wpi",
    )
}

/// A place of the pen in thousandths of a centimeter, and how hard it was pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InkPoint {
    pub x: i32,
    pub y: i32,
    pub force: u16,
}

impl InkPoint {
    pub fn new(x: i32, y: i32) -> Self {
        Self {
            x,
            y,
            force: USUAL_FORCE,
        }
    }

    /// The point with a force from 0 to 1.
    pub fn with_force(self, force: f64) -> Self {
        let force = (force.clamp(0.0, 1.0) * f64::from(MOST_FORCE)).round() as u16;
        Self { force, ..self }
    }

    /// How much wider than its brush the line is here.
    fn widening(self) -> f64 {
        0.25 + f64::from(self.force) / f64::from(MOST_FORCE)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InkTip {
    #[default]
    Ellipse,
    Rectangle,
}

/// The look of strokes.
#[derive(Clone, Debug, PartialEq)]
pub struct InkBrush {
    pub color: [u8; 3],
    /// The size of the tip in thousandths of a centimeter.
    pub width: f64,
    pub height: f64,
    pub tip: InkTip,
    /// From 0 to 1.
    pub opacity: f64,
    /// The text below stays readable, as below a text marker.
    pub is_highlighter: bool,
    /// The line has the same width however hard the pen is pressed.
    pub ignores_force: bool,
    /// What else the file says about it, such as the effect of a pencil: names, values and units.
    pub others: Vec<(String, String, Option<String>)>,
}

impl InkBrush {
    /// A round pen of a width in thousandths of a centimeter.
    pub fn pen(color: [u8; 3], width: f64) -> Self {
        Self {
            color,
            width,
            height: width,
            tip: InkTip::Ellipse,
            opacity: 1.0,
            is_highlighter: false,
            ignores_force: false,
            others: Vec::new(),
        }
    }

    /// A text marker of a height in thousandths of a centimeter.
    pub fn highlighter(color: [u8; 3], height: f64) -> Self {
        Self {
            width: height / 2.0,
            height,
            tip: InkTip::Rectangle,
            is_highlighter: true,
            ignores_force: true,
            ..Self::pen(color, height)
        }
    }

    fn read(element: &Element) -> Self {
        let mut brush = Self::pen([0; 3], 50.0);
        let mut height = None;
        for property in element.children_named(Ns::INKML, "brushProperty") {
            let value = property.attr("value").unwrap_or_default();
            let units = property.attr("units");
            let length = || {
                let value = value.trim().parse::<f64>().ok()?;
                Some((value * units_per(units.unwrap_or("cm"))).clamp(1.0, 50_000.0))
            };
            match property.attr("name").unwrap_or_default() {
                "width" => brush.width = length().unwrap_or(brush.width),
                "height" => height = length(),
                "color" => brush.color = color(value).unwrap_or(brush.color),
                "transparency" => {
                    let parts = value.trim().parse::<f64>().unwrap_or(0.0);
                    brush.opacity = 1.0 - parts.clamp(0.0, 255.0) / 255.0;
                }
                "tip" if value.eq_ignore_ascii_case("rectangle") => brush.tip = InkTip::Rectangle,
                "tip" => {}
                "rasterOp" if value.eq_ignore_ascii_case("maskPen") => brush.is_highlighter = true,
                "rasterOp" if value.eq_ignore_ascii_case("copyPen") => {}
                "ignorePressure" => brush.ignores_force = matches!(value, "1" | "true"),
                "" => {}
                name => {
                    brush
                        .others
                        .push((name.to_owned(), value.to_owned(), units.map(str::to_owned)))
                }
            }
        }
        brush.height = height.unwrap_or(brush.width);
        brush
    }

    fn to_element(&self, id: &str) -> Element {
        let centimeters = |units: f64| format!("{}", (units.round() / 1_000.0));
        let property = |name: &str, value: String, units: Option<&str>| {
            let property = Element::new(Ns::INKML, "brushProperty")
                .with_attr("name", name)
                .with_attr("value", value);
            match units {
                Some(units) => property.with_attr("units", units),
                None => property,
            }
        };
        let [red, green, blue] = self.color;
        let mut element = Element::new(Ns::INKML, "brush")
            .with_attr_ns(Ns::XML, "id", id)
            .with_children([
                property("width", centimeters(self.width), Some("cm")),
                property("height", centimeters(self.height), Some("cm")),
                property("color", format!("#{red:02X}{green:02X}{blue:02X}"), None),
            ]);
        if self.opacity < 1.0 {
            let parts = ((1.0 - self.opacity) * 255.0).round();
            element.push(property("transparency", parts.to_string(), None));
        }
        if self.tip == InkTip::Rectangle {
            element.push(property("tip", "rectangle".to_owned(), None));
        }
        if self.is_highlighter {
            element.push(property("rasterOp", "maskPen".to_owned(), None));
        }
        if self.ignores_force {
            element.push(property("ignorePressure", "1".to_owned(), None));
        }
        for (name, value, units) in &self.others {
            element.push(property(name, value.clone(), units.as_deref()));
        }
        element
    }

    /// The corners of the tip, clockwise around its middle.
    fn corners(&self, by: f64) -> Vec<(f64, f64)> {
        let (x, y) = (self.width / 2.0 * by, self.height / 2.0 * by);
        match self.tip {
            InkTip::Rectangle => vec![(-x, -y), (x, -y), (x, y), (-x, y)],
            InkTip::Ellipse => {
                let count = if self.width.max(self.height) > 200.0 {
                    24
                } else {
                    12
                };
                let corner = |index: u32| {
                    let angle = f64::from(index) * std::f64::consts::TAU / f64::from(count);
                    (x * angle.cos(), y * angle.sin())
                };
                (0..count).map(corner).collect()
            }
        }
    }
}

/// What a stroke covers, in thousandths of a centimeter.
#[derive(Clone, Debug, PartialEq)]
pub enum InkShape {
    /// A line with round ends and joins: a start, and then pairs of the control point and the end
    /// of a quadratic curve.
    Line { points: Vec<(f64, f64)>, width: f64 },
    /// Areas with the same direction that overlap, which are filled together as one.
    Areas(Vec<Vec<(f64, f64)>>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct InkStroke {
    pub brush: Arc<InkBrush>,
    /// At least one.
    pub points: Vec<InkPoint>,
}

impl InkStroke {
    /// What the stroke covers.
    pub fn shape(&self) -> InkShape {
        let brush = &*self.brush;
        let first = self.points.first().map_or(USUAL_FORCE, |point| point.force);
        let is_even = brush.ignores_force || self.points.iter().all(|point| point.force == first);
        let is_round = brush.tip == InkTip::Ellipse && brush.width == brush.height;
        let places = self.places(brush.width.min(brush.height) / 6.0);
        if is_even && is_round {
            return InkShape::Line {
                points: smooth(&places),
                width: brush.width,
            };
        }
        let tip = |(x, y, by): (f64, f64, f64)| {
            let corners = brush.corners(if is_even { 1.0 } else { by });
            corners
                .into_iter()
                .map(move |corner| (corner.0 + x, corner.1 + y))
        };
        InkShape::Areas(match &places[..] {
            [place] => vec![tip(*place).collect()],
            places => places
                .windows(2)
                .map(|pair| hull(tip(pair[0]).chain(tip(pair[1])).collect()))
                .collect(),
        })
    }

    /// The places of the pen with how much wider the line is there, without those that are nearer
    /// to the one before than a distance.
    fn places(&self, distance: f64) -> Vec<(f64, f64, f64)> {
        let place = |at: &InkPoint| (f64::from(at.x), f64::from(at.y), at.widening());
        let mut places: Vec<(f64, f64, f64)> = Vec::new();
        for (index, point) in self.points.iter().enumerate() {
            let new = place(point);
            let is_near = places
                .last()
                .is_some_and(|last| (last.0 - new.0).hypot(last.1 - new.1) < distance);
            let is_last = index > 0 && index + 1 == self.points.len();
            match is_near {
                // The line ends where the pen was lifted.
                true if is_last && places.len() > 1 => *places.last_mut().expect("one") = new,
                true if !is_last => {}
                _ => places.push(new),
            }
        }
        places
    }

    /// Whether a place is not farther from the line than a distance, without the width of the tip.
    pub fn is_near(&self, (x, y): (f64, f64), distance: f64) -> bool {
        let reach = distance + self.brush.width.max(self.brush.height) / 2.0;
        let place = |at: &InkPoint| (f64::from(at.x), f64::from(at.y));
        let is_near = |from: (f64, f64), to: (f64, f64)| {
            let (right, down) = (to.0 - from.0, to.1 - from.1);
            let length = right * right + down * down;
            let part = match length > 0.0 {
                true => ((x - from.0) * right + (y - from.1) * down) / length,
                false => 0.0,
            };
            let part = part.clamp(0.0, 1.0);
            (from.0 + part * right - x).hypot(from.1 + part * down - y) <= reach
        };
        match &self.points[..] {
            [point] => is_near(place(point), place(point)),
            points => points
                .windows(2)
                .any(|pair| is_near(place(&pair[0]), place(&pair[1]))),
        }
    }

    /// What is left without the parts in a circle.
    fn without(&self, (x, y): (f64, f64), radius: f64) -> Vec<Self> {
        let mut parts = vec![Vec::new()];
        for point in self.finer(radius / 2.0) {
            match (f64::from(point.x) - x).hypot(f64::from(point.y) - y) <= radius {
                true => parts.push(Vec::new()),
                false => parts.last_mut().expect("at least one part").push(point),
            }
        }
        let parts = parts.into_iter().filter(|points| !points.is_empty());
        parts
            .map(|points| Self {
                brush: self.brush.clone(),
                points,
            })
            .collect()
    }

    /// The points of the stroke, with more on a long way between two.
    fn finer(&self, step: f64) -> Vec<InkPoint> {
        let mut points: Vec<InkPoint> = Vec::with_capacity(self.points.len());
        for point in &self.points {
            if let Some(&last) = points.last() {
                let (right, down) = (f64::from(point.x - last.x), f64::from(point.y - last.y));
                let count = (right.hypot(down) / step.max(1.0))
                    .ceil()
                    .clamp(1.0, 10_000.0) as i32;
                for index in 1..count {
                    let part = f64::from(index) / f64::from(count);
                    points.push(InkPoint {
                        x: last.x + (right * part).round() as i32,
                        y: last.y + (down * part).round() as i32,
                        force: last.force,
                    });
                }
            }
            points.push(*point);
        }
        points
    }
}

/// A line through places that has no corners: a start, and then pairs of a control point and an end.
fn smooth(places: &[(f64, f64, f64)]) -> Vec<(f64, f64)> {
    let point = |at: &(f64, f64, f64)| (at.0, at.1);
    let [first, .., last] = places else {
        // A line without a length is a dot.
        return places
            .iter()
            .take(1)
            .flat_map(|at| [point(at); 3])
            .collect();
    };
    let middle = |one: &(f64, f64, f64), other: &(f64, f64, f64)| {
        ((one.0 + other.0) / 2.0, (one.1 + other.1) / 2.0)
    };
    let mut points = vec![point(first)];
    for pair in places[1..].windows(2) {
        points.extend([point(&pair[0]), middle(&pair[0], &pair[1])]);
    }
    points.extend([point(last), point(last)]);
    points
}

/// The corners of the smallest area without dents around points.
fn hull(mut points: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    points.sort_by(|one, other| one.partial_cmp(other).unwrap_or(std::cmp::Ordering::Equal));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let turn = |from: (f64, f64), by: (f64, f64), to: (f64, f64)| {
        (by.0 - from.0) * (to.1 - from.1) - (by.1 - from.1) * (to.0 - from.0)
    };
    let half = |points: &mut dyn Iterator<Item = (f64, f64)>| {
        let mut corners: Vec<(f64, f64)> = Vec::new();
        for point in points {
            while let [.., from, by] = corners[..] {
                if turn(from, by, point) > 0.0 {
                    break;
                }
                corners.pop();
            }
            corners.push(point);
        }
        corners.pop();
        corners
    };
    let mut corners = half(&mut points.iter().copied());
    corners.extend(half(&mut points.iter().rev().copied()));
    corners
}

/// The strokes of a part with ink, the last one on top.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ink {
    pub strokes: Vec<InkStroke>,
}

impl Ink {
    /// Reads the root element of a part with ink; nothing when it has no strokes.
    pub fn read(root: &Element) -> Option<Self> {
        if !root.is(Ns::INKML, "ink") {
            return None;
        }
        let (mut contexts, mut brushes) = (Vec::new(), Vec::new());
        root.visit(&mut |element| {
            let id = || {
                element
                    .attr_ns(Ns::XML, "id")
                    .or_else(|| element.attr("id"))
            };
            if element.is(Ns::INKML, "context") {
                contexts.push((id(), Channels::read(element)));
            } else if element.is(Ns::INKML, "brush") {
                brushes.push((id(), Arc::new(InkBrush::read(element))));
            }
        });
        let usual = Arc::new(InkBrush::pen([0; 3], 50.0));
        let name = |element: &'_ Element, attribute: &str| {
            let name = element.attr(attribute)?;
            Some(name.rsplit('#').next().unwrap_or(name).to_owned())
        };
        let mut strokes = Vec::new();
        let mut take = |trace: &Element, group: Option<&Element>| {
            let named =
                |attribute: &str| name(trace, attribute).or_else(|| name(group?, attribute));
            if trace.attr("type").is_some_and(|kind| kind == "penUp") {
                return;
            }
            let context = named("contextRef");
            let channels = contexts
                .iter()
                .find(|(id, _)| *id == context.as_deref())
                .or(contexts.first())
                .map(|(_, channels)| channels.clone())
                .unwrap_or_default();
            let brush = named("brushRef");
            let brush = brushes.iter().find(|(id, _)| *id == brush.as_deref());
            let brush = brush.map_or(&usual, |(_, brush)| brush);
            let points = channels.points(&trace.text());
            if !points.is_empty() {
                strokes.push(InkStroke {
                    brush: brush.clone(),
                    points,
                });
            }
        };
        visit_traces(root, None, &mut take);
        (!strokes.is_empty()).then_some(Self { strokes })
    }

    /// The root element of a part with the strokes.
    pub fn to_element(&self) -> Element {
        let ink = |local: &str| Element::new(Ns::INKML, local);
        let channel = |name: &str| {
            let channel = ink("channel").with_attr("name", name);
            let channel = channel.with_attr("type", "integer");
            match name {
                "F" => channel
                    .with_attr("max", MOST_FORCE.to_string())
                    .with_attr("units", "dev"),
                _ => channel
                    .with_attr("min", "-2.14748E9")
                    .with_attr("max", "2.14748E9")
                    .with_attr("units", "cm"),
            }
        };
        let resolution = |name: &str, value: &str, units: &str| {
            ink("channelProperty")
                .with_attr("channel", name)
                .with_attr("name", "resolution")
                .with_attr("value", value)
                .with_attr("units", units)
        };
        let source = ink("inkSource")
            .with_attr_ns(Ns::XML, "id", "inkSrc0")
            .with_children([
                ink("traceFormat").with_children(["X", "Y", "F"].map(channel)),
                ink("channelProperties").with_children([
                    resolution("X", "1000", "1/cm"),
                    resolution("Y", "1000", "1/cm"),
                    resolution("F", "0", "1/dev"),
                ]),
            ]);
        let context = ink("context")
            .with_attr_ns(Ns::XML, "id", "ctx0")
            .with_child(source);
        let mut definitions = ink("definitions").with_child(context);
        let mut brushes: Vec<&InkBrush> = Vec::new();
        let mut traces = Vec::new();
        for stroke in &self.strokes {
            let known = brushes.iter().position(|known| **known == *stroke.brush);
            let index = known.unwrap_or_else(|| {
                let id = format!("br{}", brushes.len());
                definitions.push(stroke.brush.to_element(&id));
                brushes.push(&stroke.brush);
                brushes.len() - 1
            });
            let trace = ink("trace")
                .with_attr("contextRef", "#ctx0")
                .with_attr("brushRef", format!("#br{index}"))
                .with_text(write_trace(&stroke.points));
            traces.push(trace);
        }
        ink("ink").with_child(definitions).with_children(traces)
    }

    /// The smallest and the largest place of the pen, without the width of the tips: left, top,
    /// right and bottom.
    pub fn bounds(&self) -> Option<[i32; 4]> {
        let mut points = self.strokes.iter().flat_map(|stroke| &stroke.points);
        let first = points.next()?;
        let start = [first.x, first.y, first.x, first.y];
        Some(points.fold(start, |bounds, point| {
            [
                bounds[0].min(point.x),
                bounds[1].min(point.y),
                bounds[2].max(point.x),
                bounds[3].max(point.y),
            ]
        }))
    }

    /// The size of the ink in EMU, as the frame of a drawing with it has it.
    pub fn size(&self) -> Option<(i64, i64)> {
        let [left, top, right, bottom] = self.bounds()?;
        let length = |from: i32, to: i32| i64::from(to - from).max(1) * EMU_PER_INK_UNIT;
        Some((length(left, right), length(top, bottom)))
    }

    /// Erases at a place: whole strokes that a circle touches, or only the parts in it. Returns
    /// whether something was there.
    pub fn erase(&mut self, at: (f64, f64), radius: f64, is_whole: bool) -> bool {
        let is_touched = |stroke: &InkStroke| stroke.is_near(at, radius);
        if !self.strokes.iter().any(is_touched) {
            return false;
        }
        let strokes = std::mem::take(&mut self.strokes);
        for stroke in strokes {
            match is_touched(&stroke) {
                true if is_whole => {}
                true => {
                    let reach = radius + stroke.brush.width.max(stroke.brush.height) / 2.0;
                    self.strokes.extend(stroke.without(at, reach));
                }
                false => self.strokes.push(stroke),
            }
        }
        true
    }
}

/// Visits the traces, each with the group it is in.
fn visit_traces<'e>(
    element: &'e Element,
    group: Option<&'e Element>,
    take: &mut dyn FnMut(&'e Element, Option<&'e Element>),
) {
    for child in element.elements().filter(|child| child.ns == Ns::INKML) {
        match &*child.local {
            "trace" => take(child, group),
            "traceGroup" => visit_traces(child, Some(child), take),
            _ => {}
        }
    }
}

/// The thousandths of a centimeter in a unit of length.
fn units_per(units: &str) -> f64 {
    match units.trim() {
        "m" => 100_000.0,
        "mm" => 100.0,
        "in" => 2_540.0,
        "pt" => 2_540.0 / 72.0,
        "pc" => 2_540.0 / 6.0,
        "em" | "ex" => 2_540.0 / 6.0,
        _ => 1_000.0,
    }
}

/// `#E71224`, also with an opacity before it.
fn color(value: &str) -> Option<[u8; 3]> {
    let digits = value.trim().strip_prefix('#')?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    let [_, red, green, blue] = number.to_be_bytes();
    Some([red, green, blue])
}

/// What the numbers of a trace are, in their order.
#[derive(Clone, Debug, PartialEq)]
struct Channels {
    count: usize,
    /// The index of the channel, and what makes a thousandth of a centimeter of its numbers.
    x: (usize, f64),
    y: (usize, f64),
    /// The index of the channel, and its largest number.
    force: Option<(usize, f64)>,
}

impl Default for Channels {
    fn default() -> Self {
        Self {
            count: 2,
            x: (0, 1.0),
            y: (1, 1.0),
            force: None,
        }
    }
}

impl Channels {
    fn read(context: &Element) -> Self {
        let mut channels = Vec::new();
        let mut resolutions = Vec::new();
        context.visit(&mut |element| {
            if element.is(Ns::INKML, "channel") {
                channels.push(element);
            } else if element.is(Ns::INKML, "channelProperty")
                && element.attr("name") == Some("resolution")
            {
                resolutions.push(element);
            }
        });
        let named = |name: &str| {
            let index = channels
                .iter()
                .position(|channel| channel.attr("name") == Some(name))?;
            Some((index, channels[index]))
        };
        let scale = |name: &str| {
            let property = resolutions
                .iter()
                .find(|known| known.attr("channel") == Some(name));
            let per = property.and_then(|known| known.attr("value")?.trim().parse::<f64>().ok());
            let units = property.and_then(|known| known.attr("units")?.strip_prefix("1/"));
            match per.filter(|per| *per > 0.0) {
                Some(per) => units_per(units.unwrap_or("cm")) / per,
                None => 1.0,
            }
        };
        let Some((x, y)) = named("X").zip(named("Y")) else {
            return Self::default();
        };
        let most = |channel: &Element| channel.attr("max")?.trim().parse::<f64>().ok();
        Self {
            count: channels.len(),
            x: (x.0, scale("X")),
            y: (y.0, scale("Y")),
            force: named("F").and_then(|(index, channel)| {
                Some((index, most(channel).filter(|most| *most > 0.0)?))
            }),
        }
    }

    /// The points of a trace.
    fn points(&self, text: &str) -> Vec<InkPoint> {
        let length = |value: f64, scale: f64| (value * scale).round().clamp(-1e9, 1e9) as i32;
        let point = |values: &[f64]| {
            let point = InkPoint::new(
                length(values[self.x.0], self.x.1),
                length(values[self.y.0], self.y.1),
            );
            match self.force {
                Some((index, most)) => point.with_force(values[index] / most),
                None => point,
            }
        };
        let mut points = Vec::new();
        read_trace(text, self.count, &mut |values| points.push(point(values)));
        // The force of a mouse is the same everywhere, and has no meaning.
        let first = points.first().map(|point| point.force);
        if points.iter().all(|point| Some(point.force) == first) {
            points
                .iter_mut()
                .for_each(|point| point.force = USUAL_FORCE);
        }
        points
    }
}

/// How the numbers of a channel are written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// As they are.
    Value,
    /// As the difference to the last one.
    Difference,
    /// As the difference to the last difference.
    Second,
}

/// Reads a trace: points between commas, each with a number for every channel. A sign before a
/// number says how it and the later ones of its channel are to be read.
fn read_trace(text: &str, count: usize, take: &mut dyn FnMut(&[f64])) {
    let bytes = text.as_bytes();
    let mut steps = vec![Step::Value; count];
    let (mut values, mut differences) = (vec![0.0; count], vec![0.0; count]);
    let (mut channel, mut at) = (0, 0);
    let mut end = |channel: &mut usize, values: &[f64]| {
        if std::mem::take(channel) >= count.min(2) {
            take(values);
        }
    };
    while let Some(&byte) = bytes.get(at) {
        at += 1;
        if channel >= count && byte != b',' {
            continue;
        }
        match byte {
            b',' => end(&mut channel, &values),
            b'!' => steps[channel] = Step::Value,
            b'\'' => steps[channel] = Step::Difference,
            b'"' => steps[channel] = Step::Second,
            // The same number again, and one that is not known.
            b'*' | b'?' => channel += 1,
            b'-' | b'+' | b'.' | b'#' | b'0'..=b'9' => {
                let start = at - 1;
                let is_hexadecimal = byte == b'#';
                while bytes.get(at).is_some_and(|next| match is_hexadecimal {
                    true => next.is_ascii_hexdigit() || (at == start + 1 && *next == b'-'),
                    false => next.is_ascii_digit() || *next == b'.',
                }) {
                    at += 1;
                }
                let number = match is_hexadecimal {
                    true => i64::from_str_radix(&text[start + 1..at], 16)
                        .ok()
                        .map(|it| it as f64),
                    false => text[start..at].parse::<f64>().ok(),
                };
                let number = number.unwrap_or(0.0);
                match steps[channel] {
                    Step::Value => {
                        differences[channel] = number - values[channel];
                        values[channel] = number;
                    }
                    Step::Difference => {
                        differences[channel] = number;
                        values[channel] += number;
                    }
                    Step::Second => {
                        differences[channel] += number;
                        values[channel] += differences[channel];
                    }
                }
                channel += 1;
            }
            _ => {}
        }
    }
    end(&mut channel, &values);
}

/// The first point as it is, and the others as differences.
fn write_trace(points: &[InkPoint]) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    let mut last: Option<InkPoint> = None;
    for point in points {
        let InkPoint { x, y, force } = *point;
        let written = match last {
            None => write!(text, "{x} {y} {force}"),
            Some(last) => {
                let (x, y) = (x - last.x, y - last.y);
                write!(
                    text,
                    ",'{x}'{y}'{}",
                    i32::from(force) - i32::from(last.force)
                )
            }
        };
        debug_assert!(written.is_ok(), "a text takes everything");
        last = Some(*point);
    }
    if points.len() == 1 {
        // Office writes a dot as two points at the same place.
        text.push_str(",'0'0'0");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = concat!(
        r##"<inkml:ink xmlns:inkml="http://www.w3.org/2003/InkML"><inkml:definitions>"##,
        r##"<inkml:context xml:id="ctx0"><inkml:inkSource xml:id="inkSrc0"><inkml:traceFormat>"##,
        r##"<inkml:channel name="X" type="integer" max="1000" units="cm"/>"##,
        r##"<inkml:channel name="Y" type="integer" max="1000" units="cm"/>"##,
        r##"<inkml:channel name="F" type="integer" max="32767" units="dev"/>"##,
        r##"</inkml:traceFormat><inkml:channelProperties>"##,
        r##"<inkml:channelProperty channel="X" name="resolution" value="100" units="1/cm"/>"##,
        r##"<inkml:channelProperty channel="Y" name="resolution" value="1000" units="1/cm"/>"##,
        r##"</inkml:channelProperties></inkml:inkSource></inkml:context>"##,
        r##"<inkml:brush xml:id="br0"><inkml:brushProperty name="width" value="0.1" units="cm"/>"##,
        r##"<inkml:brushProperty name="height" value="2" units="mm"/>"##,
        r##"<inkml:brushProperty name="color" value="#E71224"/>"##,
        r##"<inkml:brushProperty name="tip" value="rectangle"/>"##,
        r##"<inkml:brushProperty name="rasterOp" value="maskPen"/>"##,
        r##"<inkml:brushProperty name="inkEffects" value="pencil"/></inkml:brush>"##,
        r##"</inkml:definitions>"##,
    );

    fn read(traces: &str) -> Ink {
        let text = format!("{HEAD}{traces}</inkml:ink>");
        Ink::read(&Element::parse(&text).unwrap()).unwrap()
    }

    fn places(stroke: &InkStroke) -> Vec<(i32, i32)> {
        stroke
            .points
            .iter()
            .map(|point| (point.x, point.y))
            .collect()
    }

    #[test]
    fn traces_are_read_with_their_brushes() {
        let ink = read(concat!(
            r##"<inkml:trace contextRef="#ctx0" brushRef="#br0">10 5 100,'1'2'3,4-5 6,"1"1"0</inkml:trace>"##,
            r##"<inkml:traceGroup brushRef="#br0"><inkml:trace>1 1 9,* !7 ?,'-1 '2 0</inkml:trace></inkml:traceGroup>"##,
            r##"<inkml:trace type="penUp">1 1 1,2 2 2</inkml:trace>"##,
        ));
        let [first, second] = &ink.strokes[..] else {
            panic!("two strokes")
        };
        // X has a tenth of the numbers that Y has in a centimeter.
        assert_eq!(places(first), [(100, 5), (110, 7), (150, 2), (200, -2)]);
        let forces: Vec<u16> = first.points.iter().map(|point| point.force).collect();
        assert_eq!(forces, [100, 103, 109, 115]);
        assert_eq!(places(second), [(10, 1), (10, 7), (0, 9)]);
        let brush = &*first.brush;
        assert_eq!((brush.width, brush.height), (100.0, 200.0));
        assert_eq!(brush.color, [0xE7, 0x12, 0x24]);
        assert!(brush.is_highlighter && brush.tip == InkTip::Rectangle);
        assert!(Arc::ptr_eq(&first.brush, &second.brush));
        assert_eq!(ink.bounds(), Some([0, -2, 200, 9]));
        assert_eq!(ink.size(), Some((72_000, 3_960)));
    }

    #[test]
    fn ink_is_written_and_read_again() {
        let mut ink = read(
            r##"<inkml:trace brushRef="#br0">10 5 100,'1'2'3,4-5 6</inkml:trace><inkml:trace>3 4 5</inkml:trace>"##,
        );
        // A dot is written with two points.
        let dot = ink.strokes[1].points[0];
        ink.strokes[1].points.push(dot);
        let text = ink.to_element().to_xml();
        let again = Ink::read(&Element::parse(&text).unwrap()).unwrap();
        assert_eq!(again, ink);
        assert!(text.contains("inkEffects"), "{text}");
    }

    #[test]
    fn a_stroke_has_the_shape_of_its_pen() {
        let stroke = |brush: InkBrush, points: &[(i32, i32, f64)]| InkStroke {
            brush: Arc::new(brush),
            points: points
                .iter()
                .map(|&(x, y, force)| InkPoint::new(x, y).with_force(force))
                .collect(),
        };
        let pen = InkBrush::pen([0; 3], 50.0);
        let InkShape::Line { points, width } =
            stroke(pen.clone(), &[(0, 0, 0.5), (100, 0, 0.5), (100, 100, 0.5)]).shape()
        else {
            panic!("a line")
        };
        assert_eq!(width, 50.0);
        let expected = [
            (0.0, 0.0),
            (100.0, 0.0),
            (100.0, 50.0),
            (100.0, 100.0),
            (100.0, 100.0),
        ];
        assert_eq!(points, expected);
        // Harder is wider.
        let InkShape::Areas(areas) = stroke(pen, &[(0, 0, 0.25), (100, 0, 0.75)]).shape() else {
            panic!("areas")
        };
        let [area] = &areas[..] else {
            panic!("one area")
        };
        let high = |right: bool| {
            let corners = area.iter().filter(|corner| (corner.0 > 50.0) == right);
            corners.fold(0.0_f64, |high, corner| high.max(corner.1))
        };
        assert!(
            (high(false) - 12.5).abs() < 0.1 && (high(true) - 25.0).abs() < 0.1,
            "{area:?}"
        );
        // A marker leaves the same area in both directions.
        let marker = || InkBrush::highlighter([255, 255, 0], 100.0);
        let InkShape::Areas(areas) = stroke(marker(), &[(0, 0, 0.1), (200, 0, 0.9)]).shape() else {
            panic!("areas")
        };
        let mut corners = areas[0].clone();
        corners.sort_by(|one, other| one.partial_cmp(other).unwrap());
        assert_eq!(
            corners,
            [(-25.0, -50.0), (-25.0, 50.0), (225.0, -50.0), (225.0, 50.0)]
        );
    }

    #[test]
    fn strokes_are_erased_whole_or_in_part() {
        let ink = read(concat!(
            r##"<inkml:trace>0 0 9,100 0 9</inkml:trace>"##,
            r##"<inkml:trace>0 900 9,100 900 9</inkml:trace>"##,
        ));
        let mut whole = ink.clone();
        assert!(!whole.erase((500.0, 300.0), 10.0, true));
        assert!(whole.erase((500.0, 20.0), 10.0, true));
        assert_eq!(whole.strokes, ink.strokes[1..]);
        let mut part = ink.clone();
        assert!(part.erase((500.0, 0.0), 10.0, false));
        assert_eq!(part.strokes.len(), 3);
        let ends = |stroke: &InkStroke| {
            let places = places(stroke);
            (places[0].0, places[places.len() - 1].0)
        };
        let (left, right) = (ends(&part.strokes[0]), ends(&part.strokes[1]));
        // The tip is 50 units wide, so the gap is as wide as the circle after all.
        assert!(left.0 == 0 && (440..=465).contains(&left.1), "{left:?}");
        assert!(
            right.1 == 1_000 && (535..=560).contains(&right.0),
            "{right:?}"
        );
    }
}
