//! Animations of PowerPoint 2002 and 2003: a tree of time nodes that is almost the one of a slide of
//! today, with a record for each element and numbers for the names of its attributes.

use super::look::{rgb, SCHEME};
use super::record::{kind, u32_at, u8_at, wide_string, Record, Records};
use super::source::SheetWriter;
use crate::model::Sheet;
use crate::timing::{p, Target};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::xml::ElementExt;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{rel, Element, Ns};
use rustc_hash::FxHashMap;

/// No file has nodes that are in each other more often than this.
const DEEPEST: usize = 24;
/// The number for what has no end, and for what waits for a click.
const INDEFINITE: u32 = u32::MAX;

/// The records of time nodes ([MS-PPT] 2.8).
mod record {
    pub const BUILD_ATOM: u16 = 0x2B03;
    pub const CHART_BUILD: u16 = 0x2B04;
    pub const CHART_BUILD_ATOM: u16 = 0x2B05;
    pub const TEXT_BUILD: u16 = 0x2B08;
    pub const TEXT_BUILD_ATOM: u16 = 0x2B09;
    pub const LEVEL: u16 = 0x2B0A;
    pub const TARGET_ATOM: u16 = 0x2AFB;
    pub const SLIDE_ATOM: u16 = 0x2B01;
    pub const CONDITIONS: u16 = 0xF125;
    pub const NODE: u16 = 0xF127;
    pub const CONDITION: u16 = 0xF128;
    pub const MODIFIER: u16 = 0xF129;
    pub const COMMON: u16 = 0xF12A;
    pub const ANIMATE: u16 = 0xF12B;
    pub const COLOR: u16 = 0xF12C;
    pub const EFFECT: u16 = 0xF12D;
    pub const MOTION: u16 = 0xF12E;
    pub const ROTATION: u16 = 0xF12F;
    pub const SCALE: u16 = 0xF130;
    pub const SET: u16 = 0xF131;
    pub const COMMAND: u16 = 0xF132;
    pub const COMMON_ATOM: u16 = 0xF133;
    /// The atom of a behavior has the number of its container and this.
    pub const TO_ATOM: u16 = 9;
    pub const TARGET: u16 = 0xF13C;
    pub const PROPERTIES: u16 = 0xF13D;
    pub const NAMES: u16 = 0xF13E;
    pub const VALUES: u16 = 0xF13F;
    pub const ITERATE: u16 = 0xF140;
    pub const SEQUENCE: u16 = 0xF141;
    pub const VARIANT: u16 = 0xF142;
    pub const VALUE: u16 = 0xF143;
    pub const SUB_NODES: u16 = 0xF145;
}

/// The numbers of the properties of a node.
mod property {
    pub const IS_HIDDEN: u16 = 2;
    pub const MASTER_RELATION: u16 = 5;
    pub const PRESET: u16 = 9;
    pub const SUBTYPE: u16 = 10;
    pub const CLASS: u16 = 11;
    pub const IS_AFTER_EFFECT: u16 = 13;
    pub const SLIDES: u16 = 15;
    pub const TIME_FILTER: u16 = 16;
    pub const EVENT_FILTER: u16 = 17;
    pub const HIDES_WHEN_STOPPED: u16 = 18;
    pub const GROUP: u16 = 19;
    pub const ROLE: u16 = 20;
    pub const IS_PLACEHOLDER: u16 = 21;
    pub const VOLUME: u16 = 22;
    pub const IS_MUTE: u16 = 23;
    pub const IS_FULL_SCREEN: u16 = 26;
}

/// The numbers of the properties of a behavior.
mod behavior {
    pub const VERSIONS: u16 = 2;
    pub const IS_RELATIVE: u16 = 3;
    pub const COLOR_MODEL: u16 = 4;
    pub const COLOR_DIRECTION: u16 = 5;
    pub const OVERRIDE: u16 = 6;
    pub const PATH_ROTATION: u16 = 7;
    pub const CENTER_X: u16 = 8;
    pub const CENTER_Y: u16 = 9;
    pub const POINT_TYPES: u16 = 10;
}

/// A value that says what it is.
#[derive(Clone, Debug, PartialEq)]
enum Variant {
    Flag(bool),
    Whole(i32),
    Number(f32),
    Text(String),
}

impl Variant {
    fn read(record: Record<'_>) -> Option<Self> {
        let (of, data) = record.data.split_first()?;
        Some(match of {
            0 => Self::Flag(u8_at(data, 0) != 0),
            1 => Self::Whole(u32_at(data, 0) as i32),
            2 => Self::Number(number(data, 0)),
            3 => Self::Text(wide_string(data)),
            _ => return None,
        })
    }

    fn of(list: Option<Record<'_>>) -> FxHashMap<u16, Self> {
        let all = list.into_iter().flat_map(|list| list.all(record::VARIANT));
        all.filter_map(|record| Some((record.instance, Self::read(record)?))).collect()
    }

    fn text(&self) -> String {
        match self {
            Self::Flag(flag) => flag.to_string(),
            Self::Whole(number) => number.to_string(),
            Self::Number(number) => number.to_string(),
            Self::Text(text) => text.clone(),
        }
    }

    fn whole(&self) -> Option<i32> {
        match self {
            Self::Flag(flag) => Some(i32::from(*flag)),
            Self::Whole(number) => Some(*number),
            _ => None,
        }
    }

    fn write(&self) -> Element {
        match self {
            Self::Flag(flag) => p("boolVal").with_attr("val", if *flag { "1" } else { "0" }),
            Self::Whole(number) => p("intVal").with_attr("val", number.to_string()),
            Self::Number(number) => p("fltVal").with_attr("val", number.to_string()),
            Self::Text(text) => p("strVal").with_attr("val", text.as_str()),
        }
    }
}

type Variants = FxHashMap<u16, Variant>;

/// A floating-point number, and zero for what is none.
fn number(data: &[u8], at: usize) -> f32 {
    Some(f32::from_bits(u32_at(data, at))).filter(|number| number.is_finite()).unwrap_or(0.0)
}

/// A name from a list, by its number.
fn name<'n>(names: &[&'n str], index: i64) -> Option<&'n str> {
    usize::try_from(index).ok().and_then(|index| names.get(index)).copied()
}

/// A time in milliseconds.
fn milliseconds(time: u32) -> String {
    if time == INDEFINITE {
        "indefinite".to_owned()
    } else {
        (time.min(i32::MAX as u32)).to_string()
    }
}

/// A part of 1 in the unit of the file.
fn thousandths(part: f32) -> String {
    (f64::from(part) * 100_000.0).round().to_string()
}

struct Reader<'w, 's, 'a> {
    writer: &'w mut SheetWriter<'s, 'a>,
    /// Nodes are counted from 1 in the order they are in the file.
    nodes: u32,
}

/// Whether a slide was last saved by a version that has these animations, which then count.
pub(super) fn has_timing(slide: Record<'_>) -> bool {
    slide
        .extension("___PPT10")
        .is_some_and(|mut records| records.any(|record| record.kind == kind::TIME_NODE_CONTAINER))
}

/// Reads the animations of a slide or a master whose shapes are written.
pub(super) fn timing(record: Record<'_>, writer: &mut SheetWriter<'_, '_>) -> Option<Element> {
    let extension: Records<'_> = record.extension("___PPT10")?;
    let root = extension.clone().find(|record| record.kind == kind::TIME_NODE_CONTAINER)?;
    let builds = extension.clone().find(|record| record.kind == kind::BUILD_LIST);
    let mut reader = Reader { writer, nodes: 0 };
    let root = reader.node(root, 0, false)?;
    let mut list = p("tnLst").with_child(root);
    renumber(&mut list);
    let mut timing = p("timing").with_child(list);
    let builds: Vec<Element> =
        builds.into_iter().flat_map(Record::children).filter_map(|build| reader.build(build)).collect();
    if !builds.is_empty() {
        timing.push(p("bldLst").with_children(builds));
    }
    Some(timing)
}

/// Gives the nodes that are there numbers without gaps, also where one waits for another.
fn renumber(list: &mut Element) {
    let mut numbers: FxHashMap<String, usize> = FxHashMap::default();
    list.visit_mut(&mut |element| {
        if element.local == "cTn" {
            let number = numbers.len() + 1;
            if let Some(known) = element.attr("id").map(str::to_owned) {
                numbers.insert(known, number);
            }
            element.set_attr(Ns::NONE, "id", number.to_string());
        }
    });
    list.visit_mut(&mut |element| {
        if matches!(&*element.local, "cond" | "endSync") {
            let gone = element
                .child_local("tn")
                .is_some_and(|node| node.attr("val").is_none_or(|number| !numbers.contains_key(number)));
            if gone {
                element.children.retain(|child| !matches!(child, Node::Element(child) if child.local == "tn"));
                element.put("evt", None::<&str>);
            }
        }
    });
    list.visit_mut(&mut |element| {
        if element.local == "tn" {
            let number = element.attr("val").and_then(|number| numbers.get(number)).copied();
            element.put("val", number);
        }
    });
}

impl Reader<'_, '_, '_> {
    /// A node with everything in it. One whose shapes are not there is left out.
    fn node(&mut self, record: Record<'_>, depth: usize, is_sub_node: bool) -> Option<Element> {
        if depth > DEEPEST {
            return None;
        }
        let atom = record.child(record::NODE)?.data;
        let properties = Variant::of(record.child(record::PROPERTIES));
        self.nodes += 1;
        let mut node = p("cTn").with_attr("id", self.nodes.to_string());
        let flags = u32_at(atom, 28);
        let given = |bit: u32, at: usize| (flags & 1 << bit != 0).then(|| u32_at(atom, at));
        let class = properties.get(&property::CLASS).and_then(Variant::whole);
        let class =
            class.and_then(|class| name(&["", "entr", "exit", "emph", "path", "verb", "mediacall"], class.into()));
        let whole = |of: u16| properties.get(&of).and_then(Variant::whole);
        let is_set = |of: u16| whole(of).is_some_and(|value| value != 0);
        let text = |of: u16| properties.get(&of).map(Variant::text).filter(|text| !text.is_empty());
        node.put("presetID", class.and_then(|_| whole(property::PRESET)));
        node.put("presetClass", class);
        node.put("presetSubtype", class.map(|_| whole(property::SUBTYPE).unwrap_or(0)));
        node.put("dur", given(4, 24).map(milliseconds));
        for modifier in record.all(record::MODIFIER) {
            let (of, value) = (u32_at(modifier.data, 0), number(modifier.data, 4));
            let is_endless = !(0.0..1e6).contains(&value);
            match of {
                _ if value == 0.0 => {}
                0 if value == 1.0 => {}
                0 if is_endless => node.put("repeatCount", Some("indefinite")),
                0 => node.put("repeatCount", Some((value * 1_000.0).round())),
                1 if value < 0.0 => node.put("repeatDur", Some("indefinite")),
                1 => node.put("repeatDur", Some(value.round())),
                2 => node.put("spd", Some(thousandths(value))),
                3 => node.put("accel", Some(thousandths(value.clamp(0.0, 1.0)))),
                4 => node.put("decel", Some(thousandths(value.clamp(0.0, 1.0)))),
                5 => node.put("autoRev", Some("1")),
                _ => {}
            }
        }
        node.put(
            "restart",
            given(1, 4).and_then(|restart| name(&["never", "always", "whenNotActive", "never"], restart.into())),
        );
        node.put(
            "fill",
            given(0, 12).and_then(|fill| name(&["hold", "remove", "transition", "hold", "remove"], fill.into())),
        );
        node.put("tmFilter", text(property::TIME_FILTER));
        node.put("evtFilter", text(property::EVENT_FILTER));
        node.put_flag("display", is_set(property::IS_HIDDEN).then_some(false));
        if is_sub_node {
            let relation = whole(property::MASTER_RELATION).unwrap_or(0);
            node.put("masterRel", name(&["sameClick", "lastClick", "nextClick"], relation.into()));
        }
        node.put("grpId", whole(property::GROUP).filter(|group| *group >= 0));
        node.put_flag("afterEffect", is_set(property::IS_AFTER_EFFECT).then_some(true));
        const ROLES: [&str; 10] = [
            "",
            "clickEffect",
            "withEffect",
            "afterEffect",
            "mainSeq",
            "interactiveSeq",
            "clickPar",
            "withGroup",
            "afterGroup",
            "tmRoot",
        ];
        node.put("nodeType", whole(property::ROLE).filter(|role| *role > 0).and_then(|role| name(&ROLES, role.into())));
        node.put_flag("nodePh", is_set(property::IS_PLACEHOLDER).then_some(true));

        for (instance, local) in [(1, "stCondLst"), (2, "endCondLst")] {
            node.push_some(self.conditions(record, instance, local));
        }
        if let Some(mut sync) = self.conditions(record, 5, "endSync").and_then(|list| list.elements().next().cloned()) {
            sync.local = "endSync".into();
            node.push(sync);
        }
        if let Some(iterate) = record.child(record::ITERATE) {
            node.push_some(iteration(iterate.data));
        }
        let of = if flags & 1 << 3 != 0 || u32_at(atom, 8) != 0 { u32_at(atom, 8) } else { 0 };
        let children = match of {
            3 | 4 => Vec::new(),
            _ => self.nodes(record, kind::TIME_NODE_CONTAINER, depth),
        };
        if !children.is_empty() {
            node.push(p("childTnLst").with_children(children));
        } else if !matches!(of, 3 | 4) {
            return None;
        }
        let others = self.nodes(record, record::SUB_NODES, depth);
        if !others.is_empty() {
            node.push(p("subTnLst").with_children(others));
        }
        match of {
            1 => {
                let sequence = record.child(record::SEQUENCE).map_or(&[][..], |sequence| sequence.data);
                let flags = u32_at(sequence, 16);
                let value = |bit: u32, at: usize| (flags & 1 << bit != 0).then(|| u32_at(sequence, at));
                let mut element = p("seq");
                element.put("concurrent", value(0, 0).map(|is| u32::from(is != 0)));
                element.put("prevAc", value(2, 8).and_then(|action| name(&["none", "skipTimed"], action.into())));
                element.put("nextAc", value(1, 4).and_then(|action| name(&["none", "seek"], action.into())));
                element.push(node);
                element.push_some(self.conditions(record, 4, "prevCondLst"));
                element.push_some(self.conditions(record, 3, "nextCondLst"));
                Some(element)
            }
            3 => self.behavior(record, node),
            4 => {
                let (target, is_video) = self.target(record)?;
                let mut media = p("cMediaNode");
                let volume = properties.get(&property::VOLUME).and_then(|volume| match volume {
                    Variant::Number(volume) => Some(if *volume <= 1.0 { *volume } else { *volume / 100_000.0 }),
                    _ => None,
                });
                media.put("vol", volume.map(|volume| thousandths(volume.clamp(0.0, 1.0))));
                media.put_flag("mute", is_set(property::IS_MUTE).then_some(true));
                media.put("numSld", whole(property::SLIDES).filter(|slides| *slides > 1));
                media.put_flag("showWhenStopped", is_set(property::HIDES_WHEN_STOPPED).then_some(false));
                let mut element = p(if is_video { "video" } else { "audio" });
                if is_video {
                    element.put_flag("fullScrn", is_set(property::IS_FULL_SCREEN).then_some(true));
                }
                Some(element.with_child(media.with_child(node).with_child(target)))
            }
            _ => Some(p("par").with_child(node)),
        }
    }

    fn nodes(&mut self, record: Record<'_>, of: u16, depth: usize) -> Vec<Element> {
        record.all(of).filter_map(|node| self.node(node, depth + 1, of == record::SUB_NODES)).collect()
    }

    /// The events that start or end a node.
    fn conditions(&mut self, record: Record<'_>, instance: u16, local: &str) -> Option<Element> {
        const EVENTS: [&str; 12] = [
            "",
            "onBegin",
            "onEnd",
            "begin",
            "end",
            "onClick",
            "onDblClick",
            "onMouseOver",
            "onMouseOut",
            "onNext",
            "onPrev",
            "onStopAudio",
        ];
        let lists = record.all(record::CONDITIONS).filter(|list| list.instance == instance);
        let mut conditions = Vec::new();
        for list in lists {
            let Some(atom) = list.child(record::CONDITION) else { continue };
            let atom = atom.data;
            let (object, event) = (u32_at(atom, 0), u32_at(atom, 4));
            let mut condition = p("cond");
            condition.put("evt", name(&EVENTS, event.into()).filter(|event| !event.is_empty()));
            condition.put("delay", Some(milliseconds(u32_at(atom, 12))));
            condition.push_some(match object {
                1 => match self.target(list) {
                    Some((target, _)) => Some(target),
                    None => continue,
                },
                2 => Some(p("tn").with_attr("val", u32_at(atom, 8).to_string())),
                3 => Some(p("rtn").with_attr("val", "all")),
                _ => None,
            });
            conditions.push(condition);
        }
        (!conditions.is_empty()).then(|| p(local).with_children(conditions))
    }

    /// What something happens to, and whether that is a video. `None` when it is not there.
    fn target(&mut self, record: Record<'_>) -> Option<(Element, bool)> {
        let target = record.child(record::TARGET)?;
        if target.child(record::SLIDE_ATOM).is_some() {
            return Some((Target::Slide.write(), false));
        }
        let atom = target.child(record::TARGET_ATOM)?.data;
        let [of, reference, id, first, second] = [0, 4, 8, 12, 16].map(|at| u32_at(atom, at));
        if reference == 2 {
            let (link, name) = self.writer.sound(id, rel::AUDIO)?;
            let sound = p("sndTgt").with_attr_ns(Ns::R, "embed", link).with_attr("name", name);
            return Some((p("tgtEl").with_child(sound), false));
        }
        let target = match of {
            5 => {
                return chart_part(id, first, second)
                    .filter(|_| self.writer.sheet.shape(id).is_some())
                    .map(|part| (part, false))
            }
            2 => text_part(&self.writer.sheet, id, first, second),
            8 => text_part(&self.writer.sheet, id, 0, u32::MAX),
            6 => Target::Body(id),
            _ => Target::Shape(id),
        };
        self.writer.sheet.shape(id)?;
        Some((target.write(), of == 4))
    }

    /// One thing that changes, with the node that says when.
    fn behavior(&mut self, record: Record<'_>, node: Element) -> Option<Element> {
        let change = record.children().find(|child| (record::ANIMATE..=record::COMMAND).contains(&child.kind))?;
        let atom = change.child(change.kind + record::TO_ATOM).map_or(&[][..], |atom| atom.data);
        let shared = change.child(record::COMMON)?;
        let properties = Variant::of(shared.child(record::PROPERTIES));
        let (target, _) = self.target(shared)?;
        let mut common = p("cBhvr");
        let base = shared.child(record::COMMON_ATOM).map_or(&[][..], |atom| atom.data);
        let flags = u32_at(base, 0);
        if flags & 1 != 0 {
            common.put("additive", name(&["base", "sum", "repl", "mult", "none"], u32_at(base, 4).into()));
        }
        common.put(
            "rctx",
            properties.get(&behavior::VERSIONS).map(Variant::text).filter(|versions| !versions.is_empty()),
        );
        let overrides = properties.get(&behavior::OVERRIDE).and_then(Variant::whole) == Some(1);
        common.put("override", overrides.then_some("childStyle"));
        common.push(node);
        common.push(target);
        let names = shared.child(record::NAMES).into_iter().flat_map(|names| names.all(record::VARIANT));
        let names = names.filter_map(Variant::read).map(|name| p("attrName").with_text(name.text()));
        let names: Vec<Element> = names.collect();
        let has_names = !matches!(change.kind, record::EFFECT | record::COMMAND);
        if has_names && !names.is_empty() {
            common.push(p("attrNameLst").with_children(names));
        }
        let variants = Variant::of(Some(change));
        let text = |of: u16| variants.get(&of).map(Variant::text);
        Some(match change.kind {
            record::ANIMATE => {
                let flags = u32_at(atom, 4);
                let mut element = p("anim");
                element.put("by", text(1).filter(|_| flags & 1 != 0));
                element.put("from", text(2).filter(|_| flags & 2 != 0));
                element.put("to", text(3).filter(|_| flags & 4 != 0));
                element.put(
                    "calcmode",
                    name(&["discrete", "lin", "fmla"], u32_at(atom, 0).into()).filter(|_| flags & 8 != 0),
                );
                let of = name(&["str", "num", "clr"], u32_at(atom, 8).into());
                element.put("valueType", of.filter(|_| flags & 32 != 0));
                element.push(common);
                element.push_some(change.child(record::VALUES).and_then(key_frames));
                element
            }
            record::COLOR => color(atom, &properties, common),
            record::EFFECT => {
                let flags = u32_at(atom, 0);
                let mut element = p("animEffect");
                element.put("transition", (flags & 1 != 0).then(|| if u32_at(atom, 4) == 1 { "out" } else { "in" }));
                element.put("filter", text(1).filter(|_| flags & 2 != 0));
                element.push(common);
                if let Some(progress) = variants.get(&2).filter(|_| flags & 4 != 0) {
                    element.push(p("progress").with_child(progress.write()));
                }
                element
            }
            record::MOTION => motion(atom, text(1), &properties, common),
            record::ROTATION => {
                let flags = u32_at(atom, 0);
                // To the left is a turn to the other side.
                let sign = if flags & 8 != 0 && u32_at(atom, 16) == 1 { -1.0 } else { 1.0 };
                let angle = |bit: u32, at: usize| {
                    (flags & bit != 0)
                        .then(|| (f64::from(number(atom, at)).clamp(-30_000.0, 30_000.0) * 60_000.0 * sign).round())
                };
                let mut element = p("animRot");
                element.put("by", angle(1, 4));
                element.put("from", angle(2, 8));
                element.put("to", angle(4, 12));
                element.with_child(common)
            }
            record::SCALE => {
                let flags = u32_at(atom, 0);
                let mut element = p("animScale");
                element.put("zoomContents", (flags & 8 != 0).then(|| u32::from(u8_at(atom, 28) != 0)));
                element.push(common);
                points(atom, flags, &mut element);
                element
            }
            record::SET => {
                let mut element = p("set").with_child(common);
                element.push_some(variants.get(&1).map(|value| p("to").with_child(value.write())));
                element
            }
            _ => {
                let flags = u32_at(atom, 0);
                let mut element = p("cmd");
                element.put("type", name(&["evt", "call", "verb"], u32_at(atom, 4).into()).filter(|_| flags & 1 != 0));
                element.put("cmd", text(1));
                element.with_child(common)
            }
        })
    }

    /// How a text or a chart comes part by part.
    fn build(&mut self, record: Record<'_>) -> Option<Element> {
        let atom = record.child(record::BUILD_ATOM)?.data;
        let (group, id) = (u32_at(atom, 4), u32_at(atom, 8));
        let shape = self.writer.sheet.shape(id)?;
        let has_text = shape.text.is_some();
        let mut build = match record.kind {
            record::TEXT_BUILD if has_text => p("bldP"),
            record::CHART_BUILD => p("bldOleChart"),
            _ => return None,
        };
        build.put("spid", Some(id));
        build.put("grpId", Some(group));
        build.put_flag("uiExpand", (u8_at(atom, 13) != 0).then_some(true));
        if record.kind == record::CHART_BUILD {
            let chart = record.child(record::CHART_BUILD_ATOM)?.data;
            let of = name(&["allAtOnce", "series", "category", "seriesEl", "categoryEl"], u32_at(chart, 0).into());
            build.put("bld", of.filter(|of| *of != "allAtOnce"));
            build.put_flag("animBg", (u8_at(chart, 4) == 0).then_some(false));
            return Some(build);
        }
        let text = record.child(record::TEXT_BUILD_ATOM)?.data;
        build.put("build", name(&["allAtOnce", "p", "cust"], u32_at(text, 0).into()));
        build.put("bldLvl", Some(u32_at(text, 4)).filter(|level| (2..=5).contains(level)));
        build.put_flag("animBg", (u8_at(text, 8) != 0).then_some(true));
        build.put_flag("rev", (u8_at(text, 9) != 0).then_some(true));
        build.put("advAuto", (u8_at(text, 11) != 0).then(|| milliseconds(u32_at(text, 12))));
        let (mut level, mut templates) = (None, Vec::new());
        for child in record.children() {
            match (child.kind, level) {
                (record::LEVEL, _) => level = Some(u32_at(child.data, 0)),
                (kind::TIME_NODE_CONTAINER, Some(number)) => {
                    if let Some(node) = self.node(child, 1, false) {
                        let list = p("tnLst").with_child(node);
                        templates.push(p("tmpl").with_attr("lvl", number.to_string()).with_child(list));
                    }
                }
                _ => {}
            }
        }
        if !templates.is_empty() {
            let mut list = p("tmplLst").with_children(templates);
            renumber(&mut list);
            build.push(list);
        }
        Some(build)
    }
}

/// How a text comes word by word or letter by letter.
fn iteration(atom: &[u8]) -> Option<Element> {
    let [interval, of, direction, unit, flags] = [0, 4, 8, 12, 16].map(|at| u32_at(atom, at));
    if flags & 2 == 0 || of == 0 {
        return None;
    }
    let mut iterate = p("iterate").with_attr("type", if of == 2 { "lt" } else { "wd" });
    iterate.put_flag("backwards", (flags & 1 != 0 && direction == 0).then_some(true));
    Some(iterate.with_child(match flags & 8 != 0 && unit == 1 {
        true => p("tmPct").with_attr("val", (u64::from(interval) * 100).min(1_000_000_000).to_string()),
        false => p("tmAbs").with_attr("val", interval.min(i32::MAX as u32).to_string()),
    }))
}

/// The values that a property goes through.
fn key_frames(list: Record<'_>) -> Option<Element> {
    let mut frames: Vec<Element> = Vec::new();
    for child in list.children() {
        match (child.kind, child.instance) {
            (record::VALUE, _) => {
                let time = u32_at(child.data, 0) as i32;
                let time = (0..=1_000).contains(&time).then(|| (time * 100).to_string());
                let time = time.unwrap_or_else(|| "indefinite".to_owned());
                frames.push(p("tav").with_attr("tm", time));
            }
            (record::VARIANT, instance) => {
                let (Some(frame), Some(value)) = (frames.last_mut(), Variant::read(child)) else { continue };
                match instance {
                    0 => frame.push(p("val").with_child(value.write())),
                    _ => frame.put("fmla", Some(value.text()).filter(|formula| !formula.is_empty())),
                }
            }
            _ => {}
        }
    }
    (!frames.is_empty()).then(|| p("tavLst").with_children(frames))
}

/// The points of a movement or the sizes of a shape, which are in hundredths.
fn points(atom: &[u8], flags: u32, element: &mut Element) {
    for (bit, at, local) in [(1, 4, "by"), (2, 12, "from"), (4, 20, "to")] {
        if flags & bit != 0 {
            let value = |at: usize| (f64::from(number(atom, at)).clamp(-1e6, 1e6) * 1_000.0).round().to_string();
            element.push(p(local).with_attr("x", value(at)).with_attr("y", value(at + 4)));
        }
    }
}

fn motion(atom: &[u8], path: Option<String>, properties: &Variants, common: Element) -> Element {
    let flags = u32_at(atom, 0);
    let value = |of: u16| match properties.get(&of) {
        Some(Variant::Number(number)) => Some(f64::from(*number)),
        _ => None,
    };
    let mut element = p("animMotion");
    element.put("origin", (flags & 8 != 0).then(|| if u32_at(atom, 28) == 2 { "layout" } else { "parent" }));
    element.put("path", path.filter(|_| flags & 16 != 0));
    let is_relative = properties.get(&behavior::IS_RELATIVE).and_then(Variant::whole);
    element.put("pathEditMode", is_relative.map(|is| if is != 0 { "relative" } else { "fixed" }));
    element
        .put("rAng", value(behavior::PATH_ROTATION).map(|angle| (angle.clamp(-30_000.0, 30_000.0) * 60_000.0).round()));
    element.put("ptsTypes", properties.get(&behavior::POINT_TYPES).map(Variant::text));
    element.push(common);
    points(atom, flags, &mut element);
    if let (Some(x), Some(y)) = (value(behavior::CENTER_X), value(behavior::CENTER_Y)) {
        let place = |part: f64| (part.clamp(-1e4, 1e4) * 100_000.0).round().to_string();
        element.push(p("rCtr").with_attr("x", place(x)).with_attr("y", place(y)));
    }
    element
}

fn color(atom: &[u8], properties: &Variants, common: Element) -> Element {
    let flags = u32_at(atom, 0);
    let whole = |of: u16| properties.get(&of).and_then(Variant::whole);
    let mut element = p("animClr");
    let space = if whole(behavior::COLOR_MODEL) == Some(1) { "hsl" } else { "rgb" };
    element.put("clrSpc", (flags & 8 != 0).then_some(space));
    let side = if whole(behavior::COLOR_DIRECTION) == Some(1) { "ccw" } else { "cw" };
    element.put("dir", (flags & 16 != 0).then_some(side));
    element.push(common);
    for (bit, at, local) in [(1, 4, "by"), (2, 20, "from"), (4, 36, "to")] {
        if flags & bit == 0 {
            continue;
        }
        let parts = [4, 8, 12].map(|offset| u32_at(atom, at + offset) as i32);
        // Parts of 255, which are parts of a turn for a hue.
        let part = |part: i32, whole: i64| (i64::from(part.clamp(-255, 255)) * whole / 255).to_string();
        let value = match u32_at(atom, at) {
            0 if local == "by" => p("rgb")
                .with_attr("r", part(parts[0], 100_000))
                .with_attr("g", part(parts[1], 100_000))
                .with_attr("b", part(parts[2], 100_000)),
            1 if local == "by" => p("hsl")
                .with_attr("h", part(parts[0], 21_600_000))
                .with_attr("s", part(parts[1], 100_000))
                .with_attr("l", part(parts[2], 100_000)),
            0 => {
                let [red, green, blue] = parts.map(|part| part.clamp(0, 255) as u32);
                DrawingColor::rgb(rgb(red | green << 8 | blue << 16)).write()
            }
            2 if local != "by" => match SCHEME.get(parts[0] as usize) {
                Some(color) => DrawingColor::scheme(*color).write(),
                None => continue,
            },
            _ => continue,
        };
        element.push(p(local).with_child(value));
    }
    element
}

/// A part of a chart that is an embedded object.
fn chart_part(id: u32, build: u32, element: u32) -> Option<Element> {
    let of = match (build, element) {
        (_, u32::MAX) => return None,
        (0 | 5.., _) => return Some(Target::Shape(id).write()),
        (_, 0) => "gridLegend",
        (1, _) => "series",
        (2, _) => "category",
        (3, _) => "ptInSeries",
        (4, _) => "ptInCategory",
    };
    let part = p("oleChartEl").with_attr("type", of).with_attr("lvl", element.to_string());
    Some(p("tgtEl").with_child(p("spTgt").with_attr("spid", id.to_string()).with_child(part)))
}

/// A range of characters, or the paragraphs that it is made of.
fn text_part(sheet: &Sheet, id: u32, start: u32, end: u32) -> Target {
    let text = sheet.shape(id).and_then(|shape| shape.text.as_ref());
    let Some(text) = text else { return Target::Shape(id) };
    let mut at = 0;
    let (mut first, mut last, mut number) = (None, None, 0);
    for paragraph in text.text().split('\n') {
        let over = at + paragraph.encode_utf16().count() as u32;
        if at == start {
            first = Some(number);
        }
        if over == end || over + 1 == end {
            last = Some(number);
        }
        (at, number) = (over + 1, number + 1);
    }
    if end >= at {
        last = Some(number.max(1) - 1);
    }
    match (first, last) {
        (Some(first), Some(last)) if first <= last => Target::Paragraphs(id, first, last),
        _ => Target::Characters(id, start, end.min(at)),
    }
}
