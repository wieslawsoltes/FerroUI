//! When each effect runs, and what everything looks like at a moment.

use super::behavior::{ease, Behavior, BehaviorKind, ColorChange, ColorTarget, KeyFrame, Value};
use super::formula::{evaluate, Variables};
use super::{Effect, EffectClass, Repeat, Target, Trigger};
use crate::model::Sheet;
use crate::reveal::Reveal;
use ferroui_drawingml::color::{ColorContext, DrawingColor, Rgba};
use ferroui_geometry::{Point, Vector};
use rustc_hash::FxHashMap;

/// An effect and when it runs, in milliseconds after the start of its step.
#[derive(Clone, Debug)]
pub struct Scheduled {
    pub effect: Effect,
    /// The index of the effect in the list the timeline was made from.
    pub index: usize,
    /// The start of everything that starts with it.
    pub group_start: f64,
    pub start: f64,
    /// `None` when it goes on until the end of the slide.
    pub end: Option<f64>,
}

/// What one click starts.
#[derive(Clone, Debug, Default)]
pub struct Step {
    /// The first effects of a slide can start by themselves.
    pub starts_with_click: bool,
    pub effects: Vec<Scheduled>,
    pub duration: f64,
}

/// What an effect has to know of the texts of a slide: how they are written word by word.
pub trait ShapeTexts {
    fn has_text(&self, shape: u32) -> bool;
    /// The words or the letters of a text; nothing for a shape without one.
    fn split(&self, target: &Target, by_letter: bool) -> Vec<Target>;
}

impl ShapeTexts for Sheet {
    fn has_text(&self, shape: u32) -> bool {
        self.shape(shape).is_some_and(|shape| shape.text.as_ref().is_some_and(|text| !text.is_empty()))
    }

    fn split(&self, target: &Target, by_letter: bool) -> Vec<Target> {
        let Some(shape) = target.shape() else { return Vec::new() };
        let Some(text) = self.shape(shape).and_then(|shape| shape.text.as_ref()) else { return Vec::new() };
        // The places of characters count all of the text in UTF-16 units, with one for each end of
        // a paragraph.
        let (mut start, mut paragraph, mut at) = (None, 0, 0);
        let mut parts = Vec::new();
        let is_wanted = |paragraph: u32, at: u32| match target {
            Target::Paragraphs(_, first, last) => (*first..=*last).contains(&paragraph),
            Target::Characters(_, first, last) => (*first..*last).contains(&at),
            _ => true,
        };
        for character in text.text().chars().chain(std::iter::once('\n')) {
            let next = at + character.len_utf16() as u32;
            if character.is_whitespace() {
                if let Some(start) = start.take() {
                    parts.push(Target::Characters(shape, start, at));
                }
                paragraph += u32::from(character == '\n');
            } else if is_wanted(paragraph, at) {
                if by_letter {
                    parts.push(Target::Characters(shape, at, next));
                } else {
                    start.get_or_insert(at);
                }
            }
            at = next;
        }
        parts
    }
}

/// The steps of a slide, one for each click.
#[derive(Clone, Debug, Default)]
pub struct Timeline {
    pub steps: Vec<Step>,
}

impl Timeline {
    pub fn new(effects: &[Effect], texts: Option<&dyn ShapeTexts>) -> Self {
        let mut steps: Vec<Step> = Vec::new();
        let (mut group_start, mut group_end) = (0.0_f64, 0.0_f64);
        for (index, effect) in effects.iter().enumerate() {
            if effect.trigger == Trigger::Click || steps.is_empty() {
                let starts_with_click = effect.trigger == Trigger::Click;
                steps.push(Step { starts_with_click, ..Step::default() });
                (group_start, group_end) = (0.0, 0.0);
            } else if effect.trigger == Trigger::After {
                group_start = group_end;
            }
            let Some(step) = steps.last_mut() else { continue };
            let mut parts = match (effect.iterate, texts) {
                (Some(iterate), Some(texts)) => texts.split(&effect.target, iterate.by_letter),
                _ => Vec::new(),
            };
            let count = parts.len().max(1);
            if effect.iterate.is_some_and(|iterate| iterate.is_backward) {
                parts.reverse();
            }
            let interval = effect
                .iterate
                .map_or(0.0, |iterate| iterate.interval * if iterate.is_relative { effect.duration() } else { 1.0 });
            let start = group_start + effect.delay;
            let end = |start: f64| {
                let whole = Effect { iterate: None, ..effect.clone() }.whole_duration(1)?;
                Some(start + whole)
            };
            for number in 0..count {
                let start = start + interval * number as f64;
                let effect = match parts.get(number) {
                    Some(part) => effect.with_target(part.clone()),
                    None => effect.clone(),
                };
                let end = end(start);
                // What has no end is over after one round for what comes after it.
                let over = end.unwrap_or(start + effect.duration());
                group_end = group_end.max(over);
                step.duration = step.duration.max(over);
                step.effects.push(Scheduled { effect, index, group_start, start, end });
            }
        }
        Self { steps }
    }

    /// Whether something still moves `time` milliseconds after the start of a step.
    pub fn is_running(&self, step: usize, time: f64) -> bool {
        self.steps
            .get(step)
            .is_some_and(|step| step.effects.iter().any(|scheduled| scheduled.end.is_none_or(|end| time < end)))
    }

    /// What everything looks like. `elapsed` has an entry for each step that was started: the time
    /// since then in milliseconds, which is infinite for a step that is over.
    pub fn at(&self, moment: Moment<'_>, base: &dyn Fn(&Target) -> Base) -> FxHashMap<Target, State> {
        let mut states: FxHashMap<Target, State> = FxHashMap::default();
        // What an effect brings in is not there before the first effect that does.
        for scheduled in self.steps.iter().flat_map(|step| &step.effects) {
            for behavior in scheduled.effect.behaviors.iter() {
                let BehaviorKind::Set { property, value } = &behavior.kind else { continue };
                if property == "style.visibility" {
                    let is_shown = is_visible(value);
                    states
                        .entry(known(&behavior.target))
                        .or_insert_with(|| State { is_visible: !is_shown, ..State::default() });
                }
            }
        }
        for (number, step) in self.steps.iter().enumerate() {
            let Some(elapsed) = moment.elapsed.get(number).copied() else { break };
            for scheduled in &step.effects {
                let effect = &scheduled.effect;
                if let Some(time) = local_time(effect, elapsed - scheduled.start) {
                    for behavior in effect.behaviors.iter() {
                        apply(&mut states, behavior, time - behavior.delay, effect.class, base);
                    }
                }
                let next = moment.elapsed.get(number + 1).copied();
                for behavior in effect.afterwards.iter() {
                    let since = match behavior.is_next_click {
                        true => next,
                        false => scheduled.end.map(|end| elapsed - end),
                    };
                    if let Some(since) = since {
                        apply(&mut states, behavior, since - behavior.delay, effect.class, base);
                    }
                }
            }
        }
        states
    }
}

/// How long each step that was started has been running.
#[derive(Clone, Copy, Debug)]
pub struct Moment<'a> {
    pub elapsed: &'a [f64],
}

/// The target whose state is kept: a part of a chart is not drawn by itself.
fn known(target: &Target) -> Target {
    match target {
        Target::Part(id, _) => Target::Shape(*id),
        target => target.clone(),
    }
}

/// The time in one round of an effect, for a time since its start. `None` before it starts, and
/// when it is over and leaves nothing.
fn local_time(effect: &Effect, time: f64) -> Option<f64> {
    if time < 0.0 {
        return None;
    }
    let duration = effect.duration();
    let round = duration * if effect.auto_reverse { 2.0 } else { 1.0 };
    let is_over = match effect.repeat {
        Repeat::Times(count) => time >= round * count,
        Repeat::Forever => time.is_infinite(),
    };
    if is_over {
        // Everything that holds its result is at its end.
        return (!effect.rewinds).then_some(if effect.auto_reverse { 0.0 } else { f64::INFINITY });
    }
    if round <= 0.0 {
        return Some(time);
    }
    let mut at = time % round;
    if at > duration {
        at = round - at;
    }
    Some(ease(at / duration, effect.acceleration, effect.deceleration) * duration)
}

/// Where a target is before it is animated: the middle and the size as parts of the slide, and the
/// rotation in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Base {
    pub center: Point,
    pub width: f64,
    pub height: f64,
    pub rotation: f64,
}

/// A change of a color, in the middle of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    from: Option<DrawingColor>,
    change: ColorChange,
    is_hsl: bool,
    is_backward: bool,
    progress: f64,
}

impl Change {
    /// What a color is at the moment.
    pub fn apply(&self, own: Rgba, context: &ColorContext<'_>) -> Rgba {
        let from = self.from.as_ref().map_or(own, |from| from.resolve(context));
        let part = self.progress;
        let mix = |from: f64, to: f64| from + (to - from) * part;
        let hsl = |to: [f64; 3]| {
            let [hue, saturation, luminance] = to_hsl(from);
            let result = from_hsl([mix(hue, to[0]), mix(saturation, to[1]), mix(luminance, to[2])]);
            Rgba { alpha: own.alpha, ..result }
        };
        match &self.change {
            ColorChange::To(to) => {
                let to = to.resolve(context);
                if !self.is_hsl {
                    return Rgba {
                        red: mix(from.red, to.red),
                        green: mix(from.green, to.green),
                        blue: mix(from.blue, to.blue),
                        alpha: own.alpha,
                    };
                }
                let (start, mut end) = (to_hsl(from)[0], to_hsl(to));
                // Around the wheel in the direction that is asked for.
                if self.is_backward && end[0] > start {
                    end[0] -= 360.0;
                } else if !self.is_backward && end[0] < start {
                    end[0] += 360.0;
                }
                hsl(end)
            }
            ColorChange::ByRgb([red, green, blue]) => {
                let add = |from: f64, by: f64| (from + by * part).clamp(0.0, 1.0);
                Rgba {
                    red: add(from.red, *red),
                    green: add(from.green, *green),
                    blue: add(from.blue, *blue),
                    alpha: own.alpha,
                }
            }
            ColorChange::ByHsl(by) => {
                let start = to_hsl(from);
                hsl([start[0] + by[0], start[1] + by[1], start[2] + by[2]])
            }
        }
    }
}

/// The hue in degrees, the saturation and the luminance.
fn to_hsl(color: Rgba) -> [f64; 3] {
    let (high, low) = (color.red.max(color.green).max(color.blue), color.red.min(color.green).min(color.blue));
    let (luminance, range) = ((high + low) / 2.0, high - low);
    if range <= f64::EPSILON {
        return [0.0, 0.0, luminance];
    }
    let saturation = range / (1.0 - (2.0 * luminance - 1.0).abs()).max(f64::EPSILON);
    let hue = if high == color.red {
        (color.green - color.blue) / range
    } else if high == color.green {
        (color.blue - color.red) / range + 2.0
    } else {
        (color.red - color.green) / range + 4.0
    };
    [(hue * 60.0).rem_euclid(360.0), saturation, luminance]
}

fn from_hsl([hue, saturation, luminance]: [f64; 3]) -> Rgba {
    let (saturation, luminance) = (saturation.clamp(0.0, 1.0), luminance.clamp(0.0, 1.0));
    let range = saturation * luminance.min(1.0 - luminance);
    let channel = |shift: f64| {
        let at = (shift + hue / 30.0).rem_euclid(12.0);
        luminance - range * (at - 3.0).min(9.0 - at).clamp(-1.0, 1.0)
    };
    Rgba { red: channel(0.0), green: channel(8.0), blue: channel(4.0), alpha: 1.0 }
}

/// What a target looks like at a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub is_visible: bool,
    pub opacity: f64,
    /// A filter and how much of the target it shows.
    pub reveal: Option<(Reveal, f64)>,
    /// How far the target is from its place, as parts of the slide.
    pub offset: Vector,
    /// How large it is beside its own size.
    pub scale: (f64, f64),
    /// In degrees, beside its own rotation.
    pub rotation: f64,
    pub fill: Vec<Change>,
    pub line: Vec<Change>,
    pub text: Vec<Change>,
    /// Those of the fill and the line, or of the text when there is no fill.
    pub shape: Vec<Change>,
    pub is_bold: Option<bool>,
    pub is_italic: Option<bool>,
    pub is_underlined: Option<bool>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            is_visible: true,
            opacity: 1.0,
            reveal: None,
            offset: Vector::new(0.0, 0.0),
            scale: (1.0, 1.0),
            rotation: 0.0,
            fill: Vec::new(),
            line: Vec::new(),
            text: Vec::new(),
            shape: Vec::new(),
            is_bold: None,
            is_italic: None,
            is_underlined: None,
        }
    }
}

impl State {
    /// Whether the target looks as it does without an animation.
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// Whether nothing of it is seen.
    pub fn is_gone(&self) -> bool {
        !self.is_visible || self.opacity <= 0.0 || self.reveal.is_some_and(|(_, progress)| progress <= 0.0)
    }

    /// Whether the target has other colors or another form of its text than in the document.
    pub fn is_recolored(&self) -> bool {
        !(self.fill.is_empty() && self.line.is_empty() && self.text.is_empty() && self.shape.is_empty())
            || self.is_bold.is_some()
            || self.is_italic.is_some()
            || self.is_underlined.is_some()
    }

    fn set(&mut self, property: &str, value: f64, base: &Base) {
        let ratio = |value: f64, own: f64| if own.abs() > 1e-9 { value / own } else { 1.0 };
        match property {
            "ppt_x" => self.offset.x = value - base.center.x,
            "ppt_y" => self.offset.y = value - base.center.y,
            "ppt_w" => self.scale.0 = ratio(value, base.width),
            "ppt_h" => self.scale.1 = ratio(value, base.height),
            "ppt_r" | "r" | "style.rotation" => self.rotation = value - base.rotation,
            "style.opacity" | "fill.opacity" => self.opacity = value.clamp(0.0, 1.0),
            "ScaleX" => self.scale.0 = value,
            "ScaleY" => self.scale.1 = value,
            _ => {}
        }
    }
}

fn is_visible(value: &Value) -> bool {
    match value {
        Value::Text(text) => text != "hidden",
        Value::Flag(flag) => *flag,
        _ => true,
    }
}

fn number(value: &Value, variables: &Variables) -> Option<f64> {
    match value {
        Value::Number(number) => Some(*number),
        Value::Text(text) => evaluate(text, variables),
        Value::Flag(flag) => Some(f64::from(u8::from(*flag))),
        Value::Color(_) => None,
    }
}

/// The value of a property between its key frames.
fn between(frames: &[KeyFrame], time: f64, is_discrete: bool, variables: &Variables) -> Option<f64> {
    let index = frames.partition_point(|frame| frame.time <= time).saturating_sub(1);
    let (frame, next) = (frames.get(index)?, frames.get(index + 1));
    let start = number(&frame.value, variables)?;
    let value = match next.filter(|_| !is_discrete) {
        Some(next) if next.time > frame.time => {
            let end = number(&next.value, variables)?;
            start + (end - start) * ((time - frame.time) / (next.time - frame.time)).clamp(0.0, 1.0)
        }
        // What bounces goes on beyond its last value.
        None if time > 1.0 && !is_discrete && frames.len() > 1 => {
            let first = number(&frames[0].value, variables)?;
            start + (start - first) * (time - 1.0)
        }
        _ => start,
    };
    // At the end, the formula of the frame before is still the one that counts.
    let formula = frame.formula.as_ref().or_else(|| {
        let is_last = next.is_none() && index > 0;
        frames[index.saturating_sub(1)].formula.as_ref().filter(|_| is_last)
    });
    match formula {
        Some(formula) => evaluate(formula, &Variables { input: value, ..*variables }),
        None => Some(value),
    }
}

fn apply(
    states: &mut FxHashMap<Target, State>,
    behavior: &Behavior,
    time: f64,
    class: EffectClass,
    base: &dyn Fn(&Target) -> Base,
) {
    let Some(progress) = behavior.progress(time) else {
        // A filter that is over has shown or hidden everything.
        if let (BehaviorKind::Filter { hides, .. }, true) = (&behavior.kind, time >= 0.0) {
            if *hides && class == EffectClass::Exit {
                states.entry(known(&behavior.target)).or_default().is_visible = false;
            }
        }
        return;
    };
    let target = known(&behavior.target);
    let base = base(&target);
    let variables = Variables {
        input: 0.0,
        x: base.center.x,
        y: base.center.y,
        width: base.width,
        height: base.height,
        rotation: base.rotation,
    };
    let state = states.entry(target).or_default();
    match &behavior.kind {
        BehaviorKind::Set { property, value } => match &**property {
            "style.visibility" => state.is_visible = is_visible(value),
            "style.fontWeight" => state.is_bold = Some(matches!(value, Value::Text(text) if text == "bold")),
            "style.fontStyle" => state.is_italic = Some(matches!(value, Value::Text(text) if text == "italic")),
            "style.textDecorationUnderline" => state.is_underlined = Some(is_on(value)),
            "fill.on" | "fill.type" | "stroke.on" => {}
            property => {
                if let Some(value) = number(value, &variables) {
                    state.set(property, value, &base);
                }
            }
        },
        BehaviorKind::Animate { property, frames, is_discrete } => match &**property {
            "style.visibility" => {
                let index = frames.partition_point(|frame| frame.time <= progress).saturating_sub(1);
                if let Some(frame) = frames.get(index) {
                    state.is_visible = is_visible(&frame.value);
                }
            }
            property => {
                if let Some(value) = between(frames, progress, *is_discrete, &variables) {
                    state.set(property, value, &base);
                }
            }
        },
        BehaviorKind::Color { target, from, change, is_hsl, is_backward } => {
            let change = Change {
                from: from.clone(),
                change: change.clone(),
                is_hsl: *is_hsl,
                is_backward: *is_backward,
                progress,
            };
            match target {
                ColorTarget::Fill => state.fill.push(change),
                ColorTarget::Line => state.line.push(change),
                ColorTarget::Text => state.text.push(change),
                ColorTarget::Shape => state.shape.push(change),
            }
        }
        BehaviorKind::Filter { reveal, hides } => {
            let shown = if *hides { 1.0 - progress } else { progress };
            match reveal {
                Some(Reveal::Fade) => state.opacity = shown,
                Some(reveal) => state.reveal = (shown < 1.0).then_some((*reveal, shown)),
                None => {}
            }
            // An emphasis with a filter, such as a pulse, leaves the shape as it was.
            if class == EffectClass::Emphasis && shown <= 0.0 && behavior.holds {
                state.opacity = 1.0;
            }
        }
        BehaviorKind::Motion { path } => {
            if let Some(at) = along(path, progress) {
                state.offset.x += at.x;
                state.offset.y += at.y;
            }
        }
        BehaviorKind::Rotate { by } => state.rotation += by * progress,
        BehaviorKind::Scale { from, to } => {
            state.scale.0 *= from.0 + (to.0 - from.0) * progress;
            state.scale.1 *= from.1 + (to.1 - from.1) * progress;
        }
        BehaviorKind::Command { .. } | BehaviorKind::Other => {}
    }
}

fn is_on(value: &Value) -> bool {
    match value {
        Value::Flag(flag) => *flag,
        Value::Text(text) => text == "true",
        Value::Number(number) => *number != 0.0,
        Value::Color(_) => false,
    }
}

/// The commands and the numbers of a path. An `E` right after the digits of a number belongs to it.
fn path_tokens(path: &str) -> Vec<&str> {
    let bytes = path.as_bytes();
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let start = at;
        at += 1;
        if byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.') {
            let is_digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
            while is_digit(at) || bytes.get(at) == Some(&b'.') {
                at += 1;
            }
            if matches!(bytes.get(at), Some(b'e' | b'E')) {
                let sign = usize::from(matches!(bytes.get(at + 1), Some(b'-' | b'+')));
                if is_digit(at + 1 + sign) {
                    at += 1 + sign;
                    while is_digit(at) {
                        at += 1;
                    }
                }
            }
            tokens.push(&path[start..at]);
        } else if byte.is_ascii_alphabetic() {
            tokens.push(&path[start..at]);
        }
    }
    tokens
}

/// The corners of a motion path, with its curves as short lines. The figures of the path follow
/// each other.
fn path_points(path: &str) -> Vec<Point> {
    let tokens = path_tokens(path);
    let mut tokens = tokens.iter().copied().peekable();
    let (mut points, mut last, mut first) = (Vec::new(), Point::new(0.0, 0.0), Point::new(0.0, 0.0));
    let mut command = "M";
    while let Some(token) = tokens.peek() {
        if token.starts_with(|character: char| character.is_ascii_alphabetic()) {
            command = tokens.next().unwrap_or("M");
            if command.eq_ignore_ascii_case("Z") {
                points.push(first);
                last = first;
            }
            if command.eq_ignore_ascii_case("E") {
                break;
            }
            continue;
        }
        let mut point = || {
            let x = tokens.next()?.parse::<f64>().ok()?;
            let y = tokens.next()?.parse::<f64>().ok()?;
            let is_relative = command.chars().all(|character| character.is_ascii_lowercase());
            Some(if is_relative { Point::new(last.x + x, last.y + y) } else { Point::new(x, y) })
        };
        match command {
            "M" | "m" => {
                let Some(to) = point() else { break };
                (first, last) = (to, to);
                points.push(to);
            }
            "L" | "l" => {
                let Some(to) = point() else { break };
                last = to;
                points.push(to);
            }
            "C" | "c" => {
                let (Some(one), Some(two), Some(to)) = (point(), point(), point()) else { break };
                const STEPS: u32 = 24;
                for step in 1..=STEPS {
                    let time = f64::from(step) / f64::from(STEPS);
                    let rest = 1.0 - time;
                    let weights =
                        [rest * rest * rest, 3.0 * rest * rest * time, 3.0 * rest * time * time, time * time * time];
                    let parts = [last, one, two, to];
                    let sum = |part: fn(&Point) -> f64| {
                        parts.iter().zip(weights).map(|(point, weight)| part(point) * weight).sum()
                    };
                    points.push(Point::new(sum(|point| point.x), sum(|point| point.y)));
                }
                last = to;
            }
            _ => {
                tokens.next();
            }
        }
    }
    points
}

/// The point of a path after a part of its length.
fn along(path: &str, part: f64) -> Option<Point> {
    let points = path_points(path);
    let length = |pair: &[Point]| (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
    let whole: f64 = points.windows(2).map(length).sum();
    let mut rest = whole * part.clamp(0.0, 1.0);
    for pair in points.windows(2) {
        let length = length(pair);
        if rest <= length && length > 0.0 {
            let part = rest / length;
            return Some(Point::new(
                pair[0].x + (pair[1].x - pair[0].x) * part,
                pair[0].y + (pair[1].y - pair[0].y) * part,
            ));
        }
        rest -= length;
    }
    let end = points.last().copied()?;
    // What bounces goes on in the direction that it came from.
    let before = points.iter().rev().find(|point| **point != end).filter(|_| part > 1.0);
    Some(before.map_or(end, |before| {
        let (x, y) = (end.x - before.x, end.y - before.y);
        let beyond = whole * (part - 1.0) / x.hypot(y);
        Point::new(end.x + x * beyond, end.y + y * beyond)
    }))
}
