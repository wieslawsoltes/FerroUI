//! Animations: what happens to the shapes of a slide after a click, with another effect or after it
//! (`p:timing`).
//!
//! [`Timing`] is the list of effects as an editor shows it. A [`Timeline`] says when each one runs,
//! and [`Timeline::at`] what everything looks like at a moment.

mod animate;
mod behavior;
mod formula;
mod presets;
#[cfg(test)]
mod tests;

pub use animate::{Base, Change, Moment, Scheduled, ShapeTexts, State, Step, Timeline};
pub(crate) use behavior::ease;
pub use behavior::{Behavior, BehaviorKind, ColorChange, ColorTarget, KeyFrame, Value};
pub use presets::{AfterAnimation, ChartBuild, EffectOption, MediaCommand, Preset};

use crate::transition::TransitionSound;

use ferroui_drawingml::named_enum;
use ferroui_drawingml::xml::{set_child, ElementExt};
use ferroui_openxml::{Element, Ns, SmallStr};
use std::sync::Arc;

named_enum! {
    /// What an effect is for.
    pub enum EffectClass {
        Entrance = "entr", Exit = "exit", Emphasis = "emph", Path = "path", Verb = "verb", Media = "mediacall",
    }
}

named_enum! {
    /// What starts an effect.
    pub enum Trigger {
        /// A click, or the next key.
        Click = "clickEffect",
        /// The effect before it starts.
        With = "withEffect",
        /// The effects before it have ended.
        After = "afterEffect",
    }
}

/// What of a chart comes at once when an animation builds it up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartStep {
    /// The axes, the grid, the legend and the titles.
    Background,
    Series(u32),
    Category(u32),
    /// One point. `by_category` says whether all points of a category come before the next one.
    Point {
        series: u32,
        category: u32,
        by_category: bool,
    },
    /// All points of all series.
    Points,
}

impl ChartStep {
    fn read(element: &Element) -> Option<Self> {
        let number = |name| element.attr(name).and_then(|text| text.trim().parse::<u32>().ok());
        let (series, category) = (number("seriesIdx"), number("categoryIdx"));
        Some(match element.attr("bldStep")? {
            "gridLegend" => ChartStep::Background,
            "series" => ChartStep::Series(series?),
            "category" => ChartStep::Category(category?),
            step @ ("ptInSeries" | "ptInCategory") => {
                ChartStep::Point { series: series?, category: category?, by_category: step == "ptInCategory" }
            }
            "allPts" => ChartStep::Points,
            _ => return None,
        })
    }

    fn write(self) -> Element {
        // What a step is not about has a number below zero.
        let (series, category, step) = match self {
            ChartStep::Background => (-3, -3, "gridLegend"),
            ChartStep::Series(series) => (i64::from(series), -4, "series"),
            ChartStep::Category(category) => (-4, i64::from(category), "category"),
            ChartStep::Point { series, category, by_category } => {
                (series.into(), category.into(), if by_category { "ptInCategory" } else { "ptInSeries" })
            }
            ChartStep::Points => (-4, -4, "allPts"),
        };
        Element::new(Ns::A, "chart")
            .with_attr("seriesIdx", series.to_string())
            .with_attr("categoryIdx", category.to_string())
            .with_attr("bldStep", step)
    }

    /// The name of the way to build a chart that the step belongs to (`ST_AnimationChartBuildType`).
    fn build(self) -> Option<&'static str> {
        match self {
            ChartStep::Series(_) => Some("series"),
            ChartStep::Category(_) => Some("category"),
            ChartStep::Point { by_category: false, .. } => Some("seriesEl"),
            ChartStep::Point { by_category: true, .. } => Some("categoryEl"),
            ChartStep::Background | ChartStep::Points => None,
        }
    }

    /// The way to build a chart that the step belongs to.
    pub fn build_kind(self) -> Option<ChartBuild> {
        Some(match self {
            ChartStep::Series(_) => ChartBuild::BySeries,
            ChartStep::Category(_) => ChartBuild::ByCategory,
            ChartStep::Point { by_category: false, .. } => ChartBuild::ByPointInSeries,
            ChartStep::Point { by_category: true, .. } => ChartBuild::ByPointInCategory,
            ChartStep::Background | ChartStep::Points => return None,
        })
    }
}

/// What an effect or one of its parts is for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Shape(u32),
    /// The shape without its text.
    Body(u32),
    /// Paragraphs of its text, from the first to the last one.
    Paragraphs(u32, u32, u32),
    /// Characters of its text.
    Characters(u32, u32, u32),
    /// A part of a chart.
    Chart(u32, ChartStep),
    /// A shape of SmartArt, by the identifier of its point.
    Diagram(u32, SmallStr),
    /// A part that is not known here, as the file has it.
    Part(u32, SmallStr),
    Slide,
}

impl Target {
    pub fn shape(&self) -> Option<u32> {
        match self {
            Target::Shape(id)
            | Target::Body(id)
            | Target::Paragraphs(id, ..)
            | Target::Characters(id, ..)
            | Target::Chart(id, _)
            | Target::Diagram(id, _)
            | Target::Part(id, _) => Some(*id),
            Target::Slide => None,
        }
    }

    /// Reads `p:tgtEl`.
    pub(crate) fn read(element: &Element) -> Option<Self> {
        let Some(shape) = element.child_local("spTgt") else {
            return element.child_local("sldTgt").map(|_| Target::Slide);
        };
        let id = shape.attr("spid")?.trim().parse().ok()?;
        let Some(part) = shape.elements().next() else { return Some(Target::Shape(id)) };
        let range = |element: &Element| {
            let number = |name| element.attr(name)?.trim().parse().ok();
            Some((number("st")?, number("end")?))
        };
        Some(match &*part.local {
            "bg" => Target::Body(id),
            "txEl" => match part.elements().next().and_then(|text| Some((&*text.local == "pRg", range(text)?))) {
                Some((true, (start, end))) => Target::Paragraphs(id, start, end),
                Some((false, (start, end))) => Target::Characters(id, start, end),
                None => Target::Shape(id),
            },
            "graphicEl" => {
                let graphic = part.elements().next();
                let chart = graphic.filter(|graphic| graphic.local == "chart").and_then(ChartStep::read);
                let point = graphic
                    .filter(|graphic| graphic.local == "dgm" && graphic.attr("bldStep") != Some("bg"))
                    .and_then(|graphic| graphic.attr("id"));
                match (chart, point) {
                    (Some(step), _) => Target::Chart(id, step),
                    (None, Some(point)) => Target::Diagram(id, point.into()),
                    _ => Target::Part(id, part.to_xml().into()),
                }
            }
            _ => Target::Part(id, part.to_xml().into()),
        })
    }

    pub(crate) fn write(&self) -> Element {
        let shape = |id: u32| p("spTgt").with_attr("spid", id.to_string());
        let range = |name: &str, start: u32, end: u32| {
            p("txEl").with_child(p(name).with_attr("st", start.to_string()).with_attr("end", end.to_string()))
        };
        p("tgtEl").with_child(match self {
            Target::Shape(id) => shape(*id),
            Target::Body(id) => shape(*id).with_child(p("bg")),
            Target::Paragraphs(id, start, end) => shape(*id).with_child(range("pRg", *start, *end)),
            Target::Characters(id, start, end) => shape(*id).with_child(range("charRg", *start, *end)),
            Target::Chart(id, step) => shape(*id).with_child(p("graphicEl").with_child(step.write())),
            Target::Diagram(id, point) => {
                let part = Element::new(Ns::A, "dgm").with_attr("id", point.clone()).with_attr("bldStep", "sp");
                shape(*id).with_child(p("graphicEl").with_child(part))
            }
            Target::Part(id, part) => {
                let mut element = shape(*id);
                element.push_some(Element::parse(part).ok());
                element
            }
            Target::Slide => p("sldTgt"),
        })
    }
}

pub(crate) fn p(local: &str) -> Element {
    Element::new(Ns::P, local)
}

/// A time in milliseconds; `None` for `indefinite`.
pub(crate) fn time(element: &Element, name: &str) -> Option<f64> {
    element.attr(name)?.trim().parse().ok().filter(|time: &f64| time.is_finite() && *time >= 0.0)
}

/// The time of the first condition of a list, when it has no other event.
pub(crate) fn delay(node: &Element) -> f64 {
    let condition = node.child_local("stCondLst").and_then(|list| list.child_local("cond"));
    condition.and_then(|condition| time(condition, "delay")).unwrap_or(0.0)
}

pub(crate) fn conditions(delay: impl ToString) -> Element {
    p("stCondLst").with_child(p("cond").with_attr("delay", delay.to_string()))
}

const NODE_ORDER: [&str; 6] = ["stCondLst", "endCondLst", "endSync", "iterate", "childTnLst", "subTnLst"];

/// How often something is done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Repeat {
    Times(f64),
    /// Until the next click or the end of the slide.
    Forever,
}

/// Text that appears word by word or letter by letter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Iterate {
    pub by_letter: bool,
    /// The time between two parts, in milliseconds or in parts of the duration.
    pub interval: f64,
    pub is_relative: bool,
    pub is_backward: bool,
}

/// One effect on a shape or on a part of its text.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub target: Target,
    pub trigger: Trigger,
    /// In milliseconds, after what starts it.
    pub delay: f64,
    pub class: EffectClass,
    /// The number of the effect among those of its class, and the one of its variant.
    pub preset: i32,
    pub subtype: i32,
    /// Effects of one shape that were made together, such as one for each paragraph.
    pub group: u32,
    pub repeat: Repeat,
    /// Whether it runs back again.
    pub auto_reverse: bool,
    /// Whether the shape looks as before when it is over.
    pub rewinds: bool,
    /// The parts of the duration it takes to get going and to stop, from 0 to 1.
    pub acceleration: f64,
    pub deceleration: f64,
    /// The part of the duration at the end in which it bounces. See [`set_bounce`](Self::set_bounce).
    bounce: f64,
    pub iterate: Option<Iterate>,
    pub behaviors: Arc<[Behavior]>,
    /// What happens after it or at the next click: the shape is hidden or gets another color.
    pub afterwards: Arc<[Behavior]>,
    /// What is heard when it starts.
    pub sound: Option<TransitionSound>,
    /// The time node (`p:cTn`) as it was read, for what has no field here.
    node: Arc<Element>,
}

impl Effect {
    /// Reads a `p:par` or another node with an effect.
    fn read(element: &Element) -> Option<Self> {
        let node = element.child_local("cTn")?;
        let trigger = node.named("nodeType")?;
        let list = |name: &str| -> Arc<[Behavior]> {
            node.child_local(name).into_iter().flat_map(Element::elements).filter_map(Behavior::read).collect()
        };
        let behaviors = list("childTnLst");
        let part = |name| f64::from(node.percent(name).unwrap_or(0).clamp(0, 100_000)) / 100_000.0;
        let iterate = node.child_local("iterate").and_then(|iterate| {
            let interval = iterate.elements().next()?;
            let by_letter = match iterate.attr("type")? {
                "lt" => true,
                "wd" => false,
                _ => return None,
            };
            let is_relative = interval.local == "tmPct";
            let interval = match is_relative {
                true => f64::from(interval.percent("val")?) / 100_000.0,
                false => time(interval, "val")?,
            };
            Some(Iterate { by_letter, interval, is_relative, is_backward: iterate.flag("backwards").unwrap_or(false) })
        });
        Some(Self {
            target: behaviors.first()?.target.clone(),
            trigger,
            delay: delay(node),
            class: node.named("presetClass").unwrap_or(EffectClass::Emphasis),
            preset: node.int("presetID").unwrap_or(0),
            subtype: node.int("presetSubtype").unwrap_or(0),
            group: node.attr("grpId").and_then(|group| group.trim().parse().ok()).unwrap_or(0),
            repeat: match node.attr("repeatCount") {
                Some("indefinite") => Repeat::Forever,
                _ => Repeat::Times(time(node, "repeatCount").map_or(1.0, |count| count / 1_000.0)),
            },
            auto_reverse: node.flag("autoRev").unwrap_or(false),
            rewinds: node.attr("fill") == Some("remove"),
            acceleration: part("accel"),
            deceleration: part("decel"),
            bounce: behavior::read_bounce(node, "presetBounceEnd"),
            iterate,
            behaviors,
            afterwards: list("subTnLst"),
            sound: node.child_local("subTnLst").and_then(read_sound),
            node: Arc::new(node.clone()),
        })
    }

    fn write(&self) -> Element {
        let mut node = Element::clone(&self.node);
        node.put("presetID", (self.preset != 0).then_some(self.preset));
        node.put_named("presetClass", Some(self.class));
        node.put("presetSubtype", Some(self.subtype));
        node.put(
            "repeatCount",
            match self.repeat {
                Repeat::Forever => Some("indefinite".to_owned()),
                Repeat::Times(1.0) => None,
                Repeat::Times(count) => Some((count * 1_000.0).round().to_string()),
            },
        );
        let part = |part: f64| (part > 0.0).then(|| (part * 100_000.0).round());
        node.put("accel", part(self.acceleration));
        node.put("decel", part(self.deceleration));
        behavior::write_bounce(&mut node, "presetBounceEnd", self.bounce);
        node.put_flag("autoRev", self.auto_reverse.then_some(true));
        node.put("fill", Some(if self.rewinds { "remove" } else { "hold" }));
        node.put("grpId", Some(self.group));
        node.put_named("nodeType", Some(self.trigger));
        set_child(&mut node, &NODE_ORDER, &["stCondLst"], Some(conditions(self.delay.round())));
        let iterate = self.iterate.map(|iterate| {
            let mut element = p("iterate").with_attr("type", if iterate.by_letter { "lt" } else { "wd" });
            element.put_flag("backwards", iterate.is_backward.then_some(true));
            element.with_child(match iterate.is_relative {
                true => p("tmPct").with_attr("val", (iterate.interval * 100_000.0).round().to_string()),
                false => p("tmAbs").with_attr("val", iterate.interval.round().to_string()),
            })
        });
        set_child(&mut node, &NODE_ORDER, &["iterate"], iterate);
        let list = |name: &str, behaviors: &[Behavior]| {
            (!behaviors.is_empty()).then(|| p(name).with_children(behaviors.iter().map(Behavior::write)))
        };
        set_child(&mut node, &NODE_ORDER, &["childTnLst"], list("childTnLst", &self.behaviors));
        let mut others = list("subTnLst", &self.afterwards);
        if let Some(sound) = &self.sound {
            others.get_or_insert_with(|| p("subTnLst")).push(write_sound(sound));
        }
        set_child(&mut node, &NODE_ORDER, &["subTnLst"], others);
        p("par").with_child(node)
    }

    /// Whether something moves, turns or gets another size, which can bounce at the end.
    pub fn can_bounce(&self) -> bool {
        self.behaviors.iter().any(Behavior::can_bounce)
    }

    /// The part of the duration at the end in which it bounces, from 0 to 1.
    pub fn bounce(&self) -> f64 {
        self.bounce
    }

    /// Lets what moves, turns or gets another size bounce in the last part of the duration. It comes
    /// to its end at full speed then, and not slowly.
    pub fn set_bounce(&mut self, part: f64) {
        self.bounce = if self.can_bounce() { part.clamp(0.0, 1.0) } else { 0.0 };
        if self.bounce > 0.0 {
            self.deceleration = 0.0;
        }
        self.behaviors = self.behaviors.iter().map(|behavior| behavior.with_bounce(self.bounce)).collect();
    }

    /// How long the effect takes once, in milliseconds.
    pub fn duration(&self) -> f64 {
        let ends = self.behaviors.iter().map(|behavior| behavior.delay + behavior.length().unwrap_or(0.0));
        ends.fold(0.0, f64::max)
    }

    /// Makes the effect take another time. All of its parts keep their share.
    pub fn set_duration(&mut self, duration: f64) {
        let old = self.duration();
        if old <= 1.0 || duration <= 0.0 {
            return;
        }
        let scale = duration / old;
        self.behaviors = self.behaviors.iter().map(|behavior| behavior.scaled(scale)).collect();
    }

    /// The time from the start to the end with everything repeated; `None` when it has no end.
    /// `parts` is how many words or letters the text has that come one after the other.
    pub fn whole_duration(&self, parts: usize) -> Option<f64> {
        let once = self.duration() * if self.auto_reverse { 2.0 } else { 1.0 };
        let Repeat::Times(count) = self.repeat else { return None };
        let steps = parts.saturating_sub(1) as f64;
        let wait = self
            .iterate
            .map_or(0.0, |iterate| steps * iterate.interval * if iterate.is_relative { self.duration() } else { 1.0 });
        Some(once * count + wait)
    }

    /// The effect for another shape or another part of the text.
    pub fn with_target(&self, target: Target) -> Self {
        let for_it = |behaviors: &[Behavior]| -> Arc<[Behavior]> {
            behaviors.iter().map(|behavior| behavior.with_target(target.clone())).collect()
        };
        Self {
            behaviors: for_it(&self.behaviors),
            afterwards: for_it(&self.afterwards),
            target: target.clone(),
            ..self.clone()
        }
    }
}

/// Effects that a click on a shape starts, or a bookmark of its sound or video.
#[derive(Clone, Debug, PartialEq)]
pub struct Interaction {
    /// The shape that is clicked or plays.
    pub shape: u32,
    /// The name of the bookmark; `None` for a click.
    pub bookmark: Option<String>,
    pub effects: Vec<Effect>,
}

impl Interaction {
    /// Effects that a click on a shape starts.
    pub fn click(shape: u32, effects: Vec<Effect>) -> Self {
        Self { shape, bookmark: None, effects }
    }

    /// The shape and the bookmark that start a sequence; `None` for the sequence of the slide.
    fn read_trigger(sequence: &Element) -> Option<(u32, Option<String>)> {
        let condition = sequence.child_local("cTn")?.child_local("stCondLst")?.child_local("cond")?;
        let target = condition.child_local("tgtEl")?;
        if let Some(bookmark) = target.child(Ns::P14, "bmkTgt") {
            let shape = bookmark.attr("spid")?.trim().parse().ok()?;
            return Some((shape, Some(bookmark.attr("bmkName").unwrap_or_default().to_owned())));
        }
        Some((Target::read(target)?.shape()?, None))
    }

    /// The condition that the effects start with.
    fn write_trigger(&self) -> Element {
        let (event, target) = match &self.bookmark {
            Some(name) => {
                let bookmark = Element::new(Ns::P14, "bmkTgt")
                    .with_attr("spid", self.shape.to_string())
                    .with_attr("bmkName", name.as_str());
                ("onMediaBookmark", p("tgtEl").with_child(bookmark))
            }
            None => ("onClick", Target::Shape(self.shape).write()),
        };
        p("cond").with_attr("evt", event).with_attr("delay", "0").with_child(target)
    }
}

/// A sound or a video that plays while the slide is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaNode {
    pub shape: u32,
    pub is_video: bool,
    /// From 0 to 1.
    pub volume: f64,
    pub is_mute: bool,
    /// For how many slides it plays.
    pub slides: u32,
    pub repeat: Repeat,
    /// Whether its picture is seen when it does not play.
    pub shows_when_stopped: bool,
    /// Whether it goes back to its start when it is over.
    pub rewinds: bool,
    /// Whether a video covers the whole screen while it plays.
    pub is_full_screen: bool,
    node: Arc<Element>,
}

impl MediaNode {
    fn read(element: &Element) -> Option<Self> {
        let media = element.child_local("cMediaNode")?;
        let node = media.child_local("cTn")?;
        Some(Self {
            shape: Target::read(media.child_local("tgtEl")?)?.shape()?,
            is_video: element.local == "video",
            volume: f64::from(media.percent("vol").unwrap_or(50_000)) / 100_000.0,
            is_mute: media.flag("mute").unwrap_or(false),
            slides: media.attr("numSld").and_then(|count| count.trim().parse().ok()).unwrap_or(1),
            repeat: match node.attr("repeatCount") {
                Some("indefinite") => Repeat::Forever,
                _ => Repeat::Times(time(node, "repeatCount").map_or(1.0, |count| count / 1_000.0)),
            },
            shows_when_stopped: media.flag("showWhenStopped").unwrap_or(true),
            rewinds: node.attr("fill") == Some("remove"),
            is_full_screen: element.flag("fullScrn").unwrap_or(false),
            node: Arc::new(element.clone()),
        })
    }

    /// A sound or a video that plays when an effect or a click starts it.
    pub fn new(shape: u32, is_video: bool) -> Self {
        let node = p("cTn").with_attr("fill", "hold").with_attr("display", "0").with_child(conditions("indefinite"));
        let media = p("cMediaNode").with_child(node).with_child(Target::Shape(shape).write());
        let element = p(if is_video { "video" } else { "audio" }).with_child(media);
        Self {
            shape,
            is_video,
            volume: 0.8,
            is_mute: false,
            slides: 1,
            repeat: Repeat::Times(1.0),
            shows_when_stopped: true,
            rewinds: false,
            is_full_screen: false,
            node: Arc::new(element),
        }
    }

    fn write(&self) -> Element {
        let mut element = Element::clone(&self.node);
        if self.is_video {
            element.put_flag("fullScrn", self.is_full_screen.then_some(true));
        }
        if let Some(media) = element.child_mut(Ns::P, "cMediaNode") {
            media.put("vol", Some((self.volume.clamp(0.0, 1.0) * 100_000.0).round()));
            media.put_flag("mute", self.is_mute.then_some(true));
            media.put("numSld", (self.slides != 1).then_some(self.slides));
            media.put_flag("showWhenStopped", (!self.shows_when_stopped).then_some(false));
            if let Some(node) = media.child_mut(Ns::P, "cTn") {
                if self.rewinds != (node.attr("fill") == Some("remove")) {
                    node.put("fill", Some(if self.rewinds { "remove" } else { "hold" }));
                }
                node.put(
                    "repeatCount",
                    match self.repeat {
                        Repeat::Forever => Some("indefinite".to_owned()),
                        Repeat::Times(1.0) => None,
                        Repeat::Times(count) => Some((count * 1_000.0).round().to_string()),
                    },
                );
            }
        }
        element
    }
}

/// The animations of a slide.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timing {
    /// The effects in the order they come.
    pub effects: Vec<Effect>,
    pub interactions: Vec<Interaction>,
    pub media: Vec<MediaNode>,
    /// How texts, charts and diagrams are built part by part (`p:bldLst`).
    builds: Vec<Arc<Element>>,
    extensions: Option<Arc<Element>>,
}

/// The effects in a sequence, however deep the groups around them are.
fn effects_in(element: &Element, effects: &mut Vec<Effect>) {
    match Effect::read(element) {
        Some(effect) => effects.push(effect),
        None => {
            let children = element.child_local("cTn").and_then(|node| node.child_local("childTnLst"));
            children.into_iter().flat_map(Element::elements).for_each(|child| effects_in(child, effects));
        }
    }
}

impl Timing {
    pub fn read(element: &Element) -> Self {
        let mut timing = Self { extensions: element.extensions(), ..Self::default() };
        let root = element.child_local("tnLst").and_then(|list| list.elements().next());
        let children = root.and_then(|root| root.child_local("cTn")?.child_local("childTnLst"));
        for child in children.into_iter().flat_map(Element::elements) {
            match &*child.local {
                "seq" => {
                    let mut effects = Vec::new();
                    effects_in(child, &mut effects);
                    match Interaction::read_trigger(child) {
                        Some((shape, bookmark)) => {
                            timing.interactions.push(Interaction { shape, bookmark, effects });
                        }
                        None => timing.effects.extend(effects),
                    }
                }
                "audio" | "video" => timing.media.extend(MediaNode::read(child)),
                _ => effects_in(child, &mut timing.effects),
            }
        }
        timing.builds = element
            .child_local("bldLst")
            .into_iter()
            .flat_map(Element::elements)
            .map(|build| Arc::new(build.clone()))
            .collect();
        timing
    }

    pub fn is_empty(&self) -> bool {
        self.effects.is_empty() && self.interactions.is_empty() && self.media.is_empty()
    }

    /// All effects, those that a click on a shape or a bookmark starts included.
    pub fn all(&self) -> impl Iterator<Item = &Effect> {
        self.effects.iter().chain(self.interactions.iter().flat_map(|interaction| &interaction.effects))
    }

    /// Writes `p:timing`. The file has to note which shapes have a text that is animated with them.
    pub fn write(&self, texts: &dyn ShapeTexts) -> Option<Element> {
        if self.is_empty() {
            return None;
        }
        let mut children = p("childTnLst");
        if !self.effects.is_empty() {
            children.push(sequence(&self.effects, None, texts));
        }
        for interaction in self.interactions.iter().filter(|interaction| !interaction.effects.is_empty()) {
            children.push(sequence(&interaction.effects, Some(interaction), texts));
        }
        self.media.iter().for_each(|media| children.push(media.write()));
        let root = p("cTn")
            .with_attr("dur", "indefinite")
            .with_attr("restart", "never")
            .with_attr("nodeType", "tmRoot")
            .with_child(children);
        let mut list = p("tnLst").with_child(p("par").with_child(root));
        let mut number = 0;
        list.visit_mut(&mut |element| {
            if element.local == "cTn" {
                number += 1;
                element.set_attr(Ns::NONE, "id", number.to_string());
            }
        });
        // What comes with an effect or after it waits for the node of that effect.
        list.visit_mut(&mut |element| {
            let Some(id) = element.attr("id").map(str::to_owned) else { return };
            for others in element.elements_mut().filter(|child| child.local == "subTnLst") {
                others.visit_mut(&mut |element| {
                    if element.is(Ns::P, "tn") {
                        element.set_attr(Ns::NONE, "val", id.as_str());
                    }
                });
            }
        });
        let mut timing = p("timing").with_child(list);
        let builds = self.write_builds(texts);
        if !builds.is_empty() {
            timing.push(p("bldLst").with_children(builds));
        }
        timing.push_some(self.extensions.as_deref().cloned());
        Some(timing)
    }

    fn write_builds(&self, texts: &dyn ShapeTexts) -> Vec<Element> {
        let mut builds: Vec<Element> = Vec::new();
        let key = |build: &Element| {
            let number = |name| build.attr(name).and_then(|text| text.trim().parse::<u32>().ok());
            Some((number("spid")?, number("grpId").unwrap_or(0)))
        };
        for effect in self.all() {
            let Some(shape) = effect.target.shape() else { continue };
            if builds.iter().any(|build| key(build) == Some((shape, effect.group))) {
                continue;
            }
            let known = self.builds.iter().find(|build| key(build) == Some((shape, effect.group)));
            let is_by_paragraph = |effect: &Effect| matches!(effect.target, Target::Paragraphs(..));
            let of_group = |other: &&Effect| other.target.shape() == Some(shape) && other.group == effect.group;
            let by_paragraph = self.all().filter(of_group).any(is_by_paragraph);
            let graphic = self.all().filter(of_group).find_map(|effect| match &effect.target {
                Target::Chart(_, step) => Some(Element::new(Ns::A, "bldChart").with_attr("bld", step.build()?)),
                Target::Diagram(..) => Some(Element::new(Ns::A, "bldDgm").with_attr("bld", "one")),
                _ => None,
            });
            let is_same = |known: &Arc<Element>| match &*known.local {
                "bldP" => (known.attr("build") == Some("p")) == by_paragraph,
                "bldGraphic" => known.child_local("bldSub").is_some() == graphic.is_some(),
                _ => true,
            };
            match known.filter(|known| is_same(known)) {
                Some(known) => builds.push(Element::clone(known)),
                None if graphic.is_some() => {
                    // The background of a chart comes by itself when a step of it is for that.
                    let has_background = self
                        .all()
                        .filter(of_group)
                        .any(|effect| matches!(effect.target, Target::Chart(_, ChartStep::Background)));
                    let graphic = graphic.map(|mut graphic| {
                        graphic.put("animBg", (graphic.local == "bldChart" && !has_background).then_some("0"));
                        graphic
                    });
                    builds.push(
                        p("bldGraphic")
                            .with_attr("spid", shape.to_string())
                            .with_attr("grpId", effect.group.to_string())
                            .with_child(p("bldSub").with_children(graphic)),
                    );
                }
                None if texts.has_text(shape) => {
                    let mut build =
                        p("bldP").with_attr("spid", shape.to_string()).with_attr("grpId", effect.group.to_string());
                    build.put("build", by_paragraph.then_some("p"));
                    let has_body = self.all().filter(of_group).any(|effect| matches!(effect.target, Target::Body(_)));
                    build.put_flag("animBg", (!by_paragraph || has_body).then_some(true));
                    builds.push(build);
                }
                None => {}
            }
        }
        builds
    }

    /// A group number that no effect of a shape has.
    pub fn free_group(&self, shape: u32) -> u32 {
        let used = self.all().filter(|effect| effect.target.shape() == Some(shape)).map(|effect| effect.group + 1);
        used.max().unwrap_or(0)
    }

    /// Removes what is for shapes that are not there any more.
    pub fn retain_shapes(&mut self, keep: &dyn Fn(u32) -> bool) {
        let is_kept = |effect: &Effect| effect.target.shape().is_none_or(keep);
        self.effects.retain(is_kept);
        self.interactions.retain_mut(|interaction| {
            interaction.effects.retain(is_kept);
            keep(interaction.shape) && !interaction.effects.is_empty()
        });
        self.media.retain(|media| keep(media.shape));
    }

    /// Adds the animations of other shapes behind these.
    pub fn append(&mut self, mut other: Self) {
        self.effects.append(&mut other.effects);
        self.interactions.append(&mut other.interactions);
        self.media.append(&mut other.media);
        self.builds.append(&mut other.builds);
    }

    /// Changes the relationships of the sounds of effects: for a slide that gets them from another
    /// one. A sound for which there is none is left out.
    pub fn map_sounds(&mut self, map: &mut dyn FnMut(&str) -> Option<String>) {
        let clicked = self.interactions.iter_mut().flat_map(|interaction| &mut interaction.effects);
        for effect in self.effects.iter_mut().chain(clicked) {
            if let Some(TransitionSound::Play { relationship, .. }) = &mut effect.sound {
                match map(relationship) {
                    Some(mapped) => *relationship = mapped,
                    None => effect.sound = None,
                }
            }
        }
    }

    /// Gives everything to other shapes: for a slide whose shapes got new identifiers.
    pub fn map_shapes(&mut self, map: &dyn Fn(u32) -> u32) {
        let target = |target: &Target| match target {
            Target::Shape(id) => Target::Shape(map(*id)),
            Target::Body(id) => Target::Body(map(*id)),
            Target::Paragraphs(id, start, end) => Target::Paragraphs(map(*id), *start, *end),
            Target::Characters(id, start, end) => Target::Characters(map(*id), *start, *end),
            Target::Chart(id, step) => Target::Chart(map(*id), *step),
            Target::Diagram(id, point) => Target::Diagram(map(*id), point.clone()),
            Target::Part(id, part) => Target::Part(map(*id), part.clone()),
            Target::Slide => Target::Slide,
        };
        let change = |effect: &mut Effect| {
            for list in [&mut effect.behaviors, &mut effect.afterwards] {
                *list = list.iter().map(|behavior| behavior.with_target(target(&behavior.target))).collect();
            }
            effect.target = target(&effect.target);
        };
        self.effects.iter_mut().for_each(change);
        for interaction in &mut self.interactions {
            interaction.shape = map(interaction.shape);
            interaction.effects.iter_mut().for_each(change);
        }
        self.media.retain_mut(|media| {
            let old = media.write().to_xml();
            let (from, to) = (format!("spid=\"{}\"", media.shape), format!("spid=\"{}\"", map(media.shape)));
            match Element::parse(&old.replace(&from, &to)).ok().as_ref().and_then(MediaNode::read) {
                Some(moved) => {
                    *media = moved;
                    true
                }
                None => false,
            }
        });
    }
}

/// The sound in what comes with an effect.
fn read_sound(list: &Element) -> Option<TransitionSound> {
    list.elements().find_map(|child| match &*child.local {
        "audio" => {
            let sound = child.child_local("cMediaNode")?.child_local("tgtEl")?.child_local("sndTgt")?;
            Some(TransitionSound::Play {
                relationship: sound.attr_ns(Ns::R, "embed")?.to_owned(),
                name: sound.attr("name").unwrap_or_default().to_owned(),
                is_looped: false,
            })
        }
        "cmd" => (child.attr("cmd")?.eq_ignore_ascii_case("onstopaudio")).then_some(TransitionSound::Stop),
        _ => None,
    })
}

fn write_sound(sound: &TransitionSound) -> Element {
    // The number of the effect is not known before everything is written.
    let of_effect = p("tn").with_attr("val", "0");
    let begin = p("cond").with_attr("evt", "begin").with_attr("delay", "0").with_child(of_effect);
    let node = p("cTn")
        .with_attr("display", "0")
        .with_attr("masterRel", "sameClick")
        .with_child(p("stCondLst").with_child(begin));
    match sound {
        TransitionSound::Stop => p("cmd")
            .with_attr("type", "evt")
            .with_attr("cmd", "onstopaudio")
            .with_child(p("cBhvr").with_child(node).with_child(Target::Slide.write())),
        TransitionSound::Play { relationship, name, .. } => {
            let stop = p("cond").with_attr("evt", "onStopAudio").with_attr("delay", "0");
            let end = p("endCondLst").with_child(stop.with_child(Target::Slide.write()));
            let sound =
                p("sndTgt").with_attr_ns(Ns::R, "embed", relationship.as_str()).with_attr("name", name.as_str());
            let media = p("cMediaNode").with_child(node.with_child(end)).with_child(p("tgtEl").with_child(sound));
            p("audio").with_child(media)
        }
    }
}

/// A sequence of effects with its groups: one for each click, and in it one for everything that
/// starts at the same time.
fn sequence(effects: &[Effect], trigger: Option<&Interaction>, texts: &dyn ShapeTexts) -> Element {
    let timeline = Timeline::new(effects, Some(texts));
    let mut children = p("childTnLst");
    for step in &timeline.steps {
        let mut inner = p("childTnLst");
        let mut groups: Vec<(f64, Element)> = Vec::new();
        let mut last = None;
        for scheduled in &step.effects {
            // An effect that comes word by word is there once for each of them.
            if last.replace(scheduled.index) == Some(scheduled.index) {
                continue;
            }
            let Some(effect) = effects.get(scheduled.index) else { continue };
            if effect.trigger != Trigger::With || groups.is_empty() {
                groups.push((scheduled.group_start, p("childTnLst")));
            }
            if let Some((_, group)) = groups.last_mut() {
                group.push(effect.write());
            }
        }
        for (start, group) in groups {
            let node = p("cTn").with_attr("fill", "hold").with_child(conditions(start.round())).with_child(group);
            inner.push(p("par").with_child(node));
        }
        let mut start = conditions("indefinite");
        if !step.starts_with_click {
            // What starts by itself waits for the sequence, not for a click.
            start.push(
                p("cond").with_attr("evt", "onBegin").with_attr("delay", "0").with_child(p("tn").with_attr("val", "2")),
            );
        }
        let node = p("cTn").with_attr("fill", "hold").with_child(start).with_child(inner);
        children.push(p("par").with_child(node));
    }
    let on_slide =
        |event: &str| p("cond").with_attr("evt", event).with_attr("delay", "0").with_child(Target::Slide.write());
    match trigger {
        None => {
            let node = p("cTn").with_attr("dur", "indefinite").with_attr("nodeType", "mainSeq").with_child(children);
            p("seq")
                .with_attr("concurrent", "1")
                .with_attr("nextAc", "seek")
                .with_child(node)
                .with_child(p("prevCondLst").with_child(on_slide("onPrev")))
                .with_child(p("nextCondLst").with_child(on_slide("onNext")))
        }
        Some(trigger) => {
            let end = p("endSync")
                .with_attr("evt", "end")
                .with_attr("delay", "0")
                .with_child(p("rtn").with_attr("val", "all"));
            let node = p("cTn")
                .with_attr("restart", "whenNotActive")
                .with_attr("fill", "hold")
                .with_attr("evtFilter", "cancelBubble")
                .with_attr("nodeType", "interactiveSeq")
                .with_child(p("stCondLst").with_child(trigger.write_trigger()))
                .with_child(end)
                .with_child(children);
            p("seq")
                .with_attr("concurrent", "1")
                .with_attr("nextAc", "seek")
                .with_child(node)
                .with_child(p("nextCondLst").with_child(trigger.write_trigger()))
        }
    }
}
