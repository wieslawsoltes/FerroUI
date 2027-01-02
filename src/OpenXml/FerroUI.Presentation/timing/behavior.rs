//! The parts of an effect: what changes, and how it changes over time.

use super::{delay, p, time, Target};
use crate::reveal::Reveal;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::xml::ElementExt;
use ferroui_openxml::{units, Element, Ns, SmallStr};
use std::sync::Arc;

/// A value of a property at a moment.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    /// A formula or a word.
    Text(SmallStr),
    Flag(bool),
    Color(DrawingColor),
}

impl Value {
    fn read(element: &Element) -> Option<Self> {
        let value = element.elements().next()?;
        let text = value.attr("val");
        Some(match &*value.local {
            "boolVal" => Value::Flag(value.flag("val")?),
            "intVal" | "fltVal" => Value::Number(text?.trim().parse().ok().filter(|number: &f64| number.is_finite())?),
            "strVal" => Value::Text(text?.into()),
            "clrVal" => Value::Color(DrawingColor::find(value)?),
            _ => return None,
        })
    }
}

/// A value and the part of the time at which it is reached.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyFrame {
    /// From 0 to 1.
    pub time: f64,
    pub value: Value,
    /// What the value between this frame and the next one goes through.
    pub formula: Option<SmallStr>,
}

/// Which color of a shape changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorTarget {
    Fill,
    Line,
    Text,
    /// The color that the shape has as a whole: the one of its fill, or of its text when it has none.
    Shape,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BehaviorKind {
    /// A property has another value from a moment on.
    Set {
        property: SmallStr,
        value: Value,
    },
    /// A property goes through values.
    Animate {
        property: SmallStr,
        frames: Arc<[KeyFrame]>,
        is_discrete: bool,
    },
    Color {
        target: ColorTarget,
        from: Option<DrawingColor>,
        change: ColorChange,
        is_hsl: bool,
        is_backward: bool,
    },
    /// A filter shows or hides the shape part by part.
    Filter {
        reveal: Option<Reveal>,
        hides: bool,
    },
    /// Along a path, in parts of the slide.
    Motion {
        path: SmallStr,
    },
    /// In degrees.
    Rotate {
        by: f64,
    },
    /// As factors.
    Scale {
        from: (f64, f64),
        to: (f64, f64),
    },
    /// Plays, pauses or stops a sound or a video.
    Command {
        command: SmallStr,
    },
    /// Anything else.
    Other,
}

/// What a color becomes.
#[derive(Clone, Debug, PartialEq)]
pub enum ColorChange {
    To(DrawingColor),
    /// Is added in RGB, as parts of 1.
    ByRgb([f64; 3]),
    /// Is added in HSL: degrees, and parts of 1.
    ByHsl([f64; 3]),
}

/// One thing that happens in an effect.
#[derive(Clone, Debug, PartialEq)]
pub struct Behavior {
    pub target: Target,
    pub kind: BehaviorKind,
    /// In milliseconds, from the start of the effect.
    pub delay: f64,
    /// In milliseconds; `None` when it has no end.
    pub duration: Option<f64>,
    pub repeat: f64,
    pub auto_reverse: bool,
    pub acceleration: f64,
    pub deceleration: f64,
    /// The part of its time at the end in which it swings around where it comes to, from 0 to 1.
    pub bounce: f64,
    /// Whether its result stays when it is over.
    pub holds: bool,
    /// How the time goes: pairs of a part of the time and the part of the progress at it.
    pub filter: Arc<[(f64, f64)]>,
    /// Whether it starts at the next click, which only what follows an effect does.
    pub is_next_click: bool,
    element: Arc<Element>,
}

/// The common part of a behavior (`p:cBhvr`).
fn common(element: &Element) -> Option<&Element> {
    element.child_local("cBhvr")
}

impl Behavior {
    /// Reads one of the behaviors of a file, such as `p:animMotion`.
    pub fn read(element: &Element) -> Option<Self> {
        let common = common(element)?;
        let (node, target) = (common.child_local("cTn")?, Target::read(common.child_local("tgtEl")?)?);
        let names: Vec<String> = common
            .child_local("attrNameLst")
            .into_iter()
            .flat_map(Element::elements)
            .map(|name| name.text().trim().to_owned())
            .collect();
        let property = || names.first().map(|name| SmallStr::new(name)).unwrap_or_default();
        let point = |name: &str| {
            let point = element.child_local(name)?;
            Some((f64::from(point.percent("x")?) / 100_000.0, f64::from(point.percent("y")?) / 100_000.0))
        };
        let kind = match &*element.local {
            "set" => match element.child_local("to").and_then(Value::read) {
                Some(value) => BehaviorKind::Set { property: property(), value },
                None => BehaviorKind::Other,
            },
            "anim" => read_animation(element, property()),
            "animClr" => read_color(element, &names),
            "animEffect" => BehaviorKind::Filter {
                reveal: element.attr("filter").and_then(Reveal::from_filter),
                hides: element.attr("transition") == Some("out"),
            },
            "animMotion" => match element.attr("path") {
                Some(path) => BehaviorKind::Motion { path: path.into() },
                None => {
                    let (x, y) = point("by").or_else(|| point("to")).unwrap_or_default();
                    BehaviorKind::Motion { path: format!("M 0 0 L {x} {y}").into() }
                }
            },
            "animRot" => {
                let angle = |name| element.int(name).map(|angle| f64::from(angle) / 60_000.0);
                let by = angle("by").or_else(|| Some(angle("to")? - angle("from").unwrap_or(0.0)));
                BehaviorKind::Rotate { by: by.unwrap_or(0.0) }
            }
            "animScale" => {
                let from = point("from").unwrap_or((1.0, 1.0));
                let to = point("to").or_else(|| point("by").map(|by| (from.0 * by.0, from.1 * by.1)));
                BehaviorKind::Scale { from, to: to.unwrap_or(from) }
            }
            "cmd" => BehaviorKind::Command { command: element.attr("cmd").unwrap_or_default().into() },
            _ => BehaviorKind::Other,
        };
        let part = |name| f64::from(node.percent(name).unwrap_or(0).clamp(0, 100_000)) / 100_000.0;
        let filter = node.attr("tmFilter").unwrap_or_default().split(';').filter_map(|pair| {
            let (time, progress) = pair.split_once(',')?;
            Some((time.trim().parse().ok()?, progress.trim().parse().ok()?))
        });
        Some(Self {
            target,
            kind,
            delay: delay(node),
            duration: time(node, "dur"),
            repeat: match node.attr("repeatCount") {
                Some("indefinite") => f64::INFINITY,
                _ => time(node, "repeatCount").map_or(1.0, |count| count / 1_000.0),
            },
            auto_reverse: node.flag("autoRev").unwrap_or(false),
            acceleration: part("accel"),
            deceleration: part("decel"),
            bounce: read_bounce(element, "bounceEnd"),
            holds: !matches!(node.attr("fill"), None | Some("remove")),
            filter: filter.collect(),
            is_next_click: node.attr("masterRel") == Some("nextClick"),
            element: Arc::new(element.clone()),
        })
    }

    pub(super) fn write(&self) -> Element {
        let mut element = Element::clone(&self.element);
        write_bounce(&mut element, "bounceEnd", self.bounce);
        for child in element.elements_mut().filter(|child| child.local == "cBhvr") {
            for part in child.elements_mut() {
                match &*part.local {
                    "tgtEl" => *part = self.target.write(),
                    "cTn" => {
                        part.put(
                            "dur",
                            Some(match self.duration {
                                Some(duration) => duration.round().to_string(),
                                None => "indefinite".to_owned(),
                            }),
                        );
                        for condition in part.elements_mut().filter(|child| child.local == "stCondLst") {
                            for condition in condition.elements_mut().filter(|child| child.attr("evt").is_none()) {
                                condition.put("delay", Some(self.delay.round()));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        element
    }

    /// The same for another target.
    pub fn with_target(&self, target: Target) -> Self {
        Self { target, ..self.clone() }
    }

    /// The same with a bounce in the last part of the time, when it can have one.
    pub(super) fn with_bounce(&self, part: f64) -> Self {
        Self { bounce: if self.can_bounce() { part } else { 0.0 }, ..self.clone() }
    }

    /// The time it takes with everything repeated; `None` when it has no end.
    pub fn length(&self) -> Option<f64> {
        let once = self.duration? * if self.auto_reverse { 2.0 } else { 1.0 };
        Some(once * self.repeat).filter(|length| length.is_finite())
    }

    /// The same with all times multiplied.
    pub(super) fn scaled(&self, scale: f64) -> Self {
        // What takes no time at all, such as becoming visible, still does not.
        let is_instant = self.duration.is_some_and(|duration| duration <= 1.0);
        Self {
            delay: self.delay * scale,
            duration: if is_instant { self.duration } else { self.duration.map(|duration| duration * scale) },
            ..self.clone()
        }
    }

    /// Whether it moves, turns or resizes something, which can bounce at the end.
    pub(super) fn can_bounce(&self) -> bool {
        match &self.kind {
            BehaviorKind::Animate { property, is_discrete, .. } => {
                !is_discrete && matches!(&**property, "ppt_x" | "ppt_y" | "ppt_w" | "ppt_h" | "ppt_r" | "r")
            }
            BehaviorKind::Motion { .. } | BehaviorKind::Rotate { .. } | BehaviorKind::Scale { .. } => true,
            _ => false,
        }
    }

    /// How far it is `time` milliseconds after its start, from 0 to 1, and a little more while it
    /// bounces. `None` before the start, and when it is over and leaves nothing behind.
    pub fn progress(&self, time: f64) -> Option<f64> {
        if time < 0.0 {
            return None;
        }
        let Some(duration) = self.duration else { return Some(0.0) };
        if let Some(length) = self.length().filter(|length| time >= *length) {
            if !self.holds {
                return None;
            }
            // At the end of the last round.
            let rounds = if self.auto_reverse { 0.0 } else { self.repeat.fract() };
            return Some(if self.auto_reverse || length <= 0.0 {
                if self.auto_reverse {
                    0.0
                } else {
                    1.0
                }
            } else if rounds > 0.0 {
                self.eased(rounds)
            } else {
                self.eased(1.0)
            });
        }
        let round = duration * if self.auto_reverse { 2.0 } else { 1.0 };
        let mut at = (time % round) / duration.max(f64::EPSILON);
        if at > 1.0 {
            at = 2.0 - at;
        }
        Some(self.eased(at))
    }

    fn eased(&self, time: f64) -> f64 {
        let time = bounce(ease(time, self.acceleration, self.deceleration), self.bounce);
        if self.filter.len() < 2 {
            return time;
        }
        let index = self.filter.partition_point(|(known, _)| *known <= time).clamp(1, self.filter.len() - 1);
        let ((from, start), (to, end)) = (self.filter[index - 1], self.filter[index]);
        let part = if to > from { ((time - from) / (to - from)).clamp(0.0, 1.0) } else { 1.0 };
        start + (end - start) * part
    }

    /// The element of the file, for what has no field here.
    pub fn element(&self) -> &Element {
        &self.element
    }

    /// Changes the element of the behavior, for what has no field here.
    pub fn changed(&self, change: impl FnOnce(&mut Element)) -> Option<Self> {
        let mut element = self.write();
        change(&mut element);
        Self::read(&element)
    }
}

/// Reads the part of the time in which something bounces, which came with PowerPoint 2010.
pub(super) fn read_bounce(element: &Element, name: &str) -> f64 {
    let part = element.attr_ns(Ns::P14, name).and_then(units::percent);
    f64::from(part.unwrap_or(0).clamp(0, 100_000)) / 100_000.0
}

pub(super) fn write_bounce(element: &mut Element, name: &str, part: f64) {
    if part > 0.0 {
        element.set_attr(Ns::P14, name, (part * 100_000.0).round().to_string());
    } else {
        element.remove_attr(Ns::P14, name);
    }
}

/// Progress that comes to its end before the last `part` of the time, and then swings around it like
/// a weight on a spring, a little less each time.
fn bounce(time: f64, part: f64) -> f64 {
    let arrival = 1.0 - part;
    if part <= 0.0 || time >= 1.0 {
        return time;
    }
    if time < arrival {
        return time / arrival;
    }
    /// Two swings to each side, which fade out.
    const SWING: f64 = 4.0 * std::f64::consts::PI;
    const DAMPING: f64 = 4.0;
    let since = (time - arrival) / part;
    // It goes on as fast as it came.
    let speed = part / arrival.max(0.05);
    1.0 + speed / SWING * (-DAMPING * since).exp() * (SWING * since).sin() * (1.0 - since)
}

/// Time that gets going and comes to a stop: both are parts of it, from 0 to 1.
pub(crate) fn ease(time: f64, acceleration: f64, deceleration: f64) -> f64 {
    let sum = acceleration + deceleration;
    if sum <= 0.0 {
        return time;
    }
    let (acceleration, deceleration) =
        if sum > 1.0 { (acceleration / sum, deceleration / sum) } else { (acceleration, deceleration) };
    let speed = 1.0 / (1.0 - acceleration / 2.0 - deceleration / 2.0);
    if time < acceleration {
        speed * time * time / (2.0 * acceleration)
    } else if time <= 1.0 - deceleration {
        speed * (time - acceleration / 2.0)
    } else {
        let rest = 1.0 - time;
        1.0 - speed * rest * rest / (2.0 * deceleration)
    }
}

fn read_animation(element: &Element, property: SmallStr) -> BehaviorKind {
    let mut frames: Vec<KeyFrame> = Vec::new();
    for frame in element.child_local("tavLst").into_iter().flat_map(Element::elements) {
        let time = f64::from(frame.percent("tm").unwrap_or(0)) / 100_000.0;
        let Some(value) = frame.child_local("val").and_then(Value::read) else { continue };
        let formula = frame.attr("fmla").filter(|formula| !formula.trim().is_empty()).map(SmallStr::new);
        frames.push(KeyFrame { time, value, formula });
    }
    if frames.is_empty() {
        let value = |name| element.attr(name).map(|text| Value::Text(text.into()));
        let frame = |time, value| KeyFrame { time, value, formula: None };
        let own = Value::Text(format!("#{property}").into());
        if let Some(to) = value("to") {
            frames = vec![frame(0.0, value("from").unwrap_or(own)), frame(1.0, to)];
        } else if let Some(by) = element.attr("by") {
            let to = Value::Text(format!("#{property}+({by})").into());
            frames = vec![frame(0.0, own), frame(1.0, to)];
        }
    }
    frames.sort_by(|one, two| one.time.total_cmp(&two.time));
    BehaviorKind::Animate { property, frames: frames.into(), is_discrete: element.attr("calcmode") == Some("discrete") }
}

fn read_color(element: &Element, names: &[String]) -> BehaviorKind {
    let target = match names.first().map(String::as_str) {
        Some("fillcolor" | "fill.color") => ColorTarget::Fill,
        Some("stroke.color") => ColorTarget::Line,
        Some("style.color") => ColorTarget::Text,
        Some("ppt_c") => ColorTarget::Shape,
        _ => return BehaviorKind::Other,
    };
    let part = |element: &Element, name| f64::from(element.percent(name).unwrap_or(0)) / 100_000.0;
    let change = element.child_local("to").and_then(DrawingColor::find).map(ColorChange::To).or_else(|| {
        let by = element.child_local("by")?.elements().next()?;
        Some(match &*by.local {
            "hsl" => ColorChange::ByHsl([f64::from(by.int("h").unwrap_or(0)) / 60_000.0, part(by, "s"), part(by, "l")]),
            _ => ColorChange::ByRgb([part(by, "r"), part(by, "g"), part(by, "b")]),
        })
    });
    match change {
        Some(change) => BehaviorKind::Color {
            target,
            from: element.child_local("from").and_then(DrawingColor::find),
            change,
            is_hsl: element.attr("clrSpc") == Some("hsl"),
            is_backward: element.attr("dir") == Some("ccw"),
        },
        None => BehaviorKind::Other,
    }
}

/// A behavior made from scratch: the element and its common part.
pub(super) struct Build {
    element: Element,
    node: Element,
    target: Target,
    names: Vec<&'static str>,
    additive: Option<&'static str>,
    overrides: bool,
}

impl Build {
    pub fn new(local: &str, target: &Target, duration: f64) -> Self {
        Self {
            element: p(local),
            node: p("cTn").with_attr("dur", duration.round().to_string()),
            target: target.clone(),
            names: Vec::new(),
            additive: None,
            overrides: false,
        }
    }

    pub fn attr(mut self, name: &str, value: impl Into<String>) -> Self {
        self.element = self.element.with_attr(name, value.into());
        self
    }

    /// An attribute of the time node.
    pub fn time(mut self, name: &str, value: impl Into<String>) -> Self {
        self.node = self.node.with_attr(name, value.into());
        self
    }

    pub fn hold(self) -> Self {
        self.time("fill", "hold")
    }

    pub fn after(mut self, delay: f64) -> Self {
        self.node = self.node.with_child(super::conditions(delay.round()));
        self
    }

    pub fn names(mut self, names: &[&'static str]) -> Self {
        self.names = names.to_vec();
        self
    }

    pub fn additive(mut self, kind: &'static str) -> Self {
        self.additive = Some(kind);
        self
    }

    /// Lets what is in the shape follow it.
    pub fn overrides(mut self) -> Self {
        self.overrides = true;
        self
    }

    /// A condition or something else in the time node.
    pub fn condition(mut self, child: Element) -> Self {
        self.node = self.node.with_child(child);
        self
    }

    pub fn child(mut self, child: Element) -> Self {
        self.element = self.element.with_child(child);
        self
    }

    /// Key frames: the time in parts of 1, the value, and the formula.
    pub fn frames(self, frames: &[(f64, &str, Option<&str>)]) -> Self {
        let frame = |(time, value, formula): &(f64, &str, Option<&str>)| {
            let mut frame = p("tav").with_attr("tm", (time * 100_000.0).round().to_string());
            frame.put("fmla", *formula);
            let value = match value.parse::<f64>() {
                Ok(_) => p("fltVal").with_attr("val", *value),
                Err(_) => p("strVal").with_attr("val", *value),
            };
            frame.with_child(p("val").with_child(value))
        };
        let list = p("tavLst").with_children(frames.iter().map(frame));
        self.attr("calcmode", "lin").attr("valueType", "num").child(list)
    }

    pub fn finish(self) -> Option<Behavior> {
        let mut common = p("cBhvr").with_child(self.node).with_child(self.target.write());
        common.put("additive", self.additive);
        common.put("override", self.overrides.then_some("childStyle"));
        if !self.names.is_empty() {
            let names = self.names.iter().map(|name| p("attrName").with_text(*name));
            common.push(p("attrNameLst").with_children(names));
        }
        let mut element = self.element;
        element.children.insert(0, ferroui_openxml::xml::Node::Element(common));
        Behavior::read(&element)
    }
}
