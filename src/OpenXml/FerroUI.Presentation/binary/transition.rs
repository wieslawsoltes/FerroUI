//! Transitions between slides: a number for each kind and one for its variant.

use super::record::{u16_at, u32_at, u8_at};
use super::source::SheetWriter;
use crate::transition::{Transition, TransitionSound};
use ferroui_openxml::{rel, Element, Ns};

mod flag {
    pub const ON_CLICK: u16 = 1;
    pub const IS_HIDDEN: u16 = 1 << 2;
    pub const HAS_SOUND: u16 = 1 << 4;
    pub const LOOPS: u16 = 1 << 6;
    pub const STOPS: u16 = 1 << 8;
    pub const BY_ITSELF: u16 = 1 << 10;
}

fn flags(data: &[u8]) -> u16 {
    u16_at(data, 10)
}

/// Whether a slide is left out of the show.
pub(super) fn is_hidden(data: &[u8]) -> bool {
    flags(data) & flag::IS_HIDDEN != 0
}

/// The element for the kind of a transition.
fn kind_of(effect: u8, direction: u8) -> Option<Element> {
    let p = |local: &str| Element::new(Ns::P, local);
    let either = |one: &'static str, other: &'static str| if direction == 0 { one } else { other };
    let side = |index: u8| ["l", "u", "r", "d", "lu", "ru", "ld", "rd"].get(usize::from(index)).copied().unwrap_or("l");
    Some(match effect {
        0 if direction == 1 => p("cut").with_attr("thruBlk", "1"),
        1 => p("random"),
        2 => p("blinds").with_attr("dir", either("vert", "horz")),
        3 => p("checker").with_attr("dir", either("horz", "vert")),
        4 => p("cover").with_attr("dir", side(direction)),
        5 => p("dissolve"),
        6 => p("fade").with_attr("thruBlk", "1"),
        7 => p("pull").with_attr("dir", side(direction)),
        8 => p("randomBar").with_attr("dir", either("horz", "vert")),
        9 => p("strips").with_attr("dir", side(direction.max(4))),
        10 => p("wipe").with_attr("dir", side(direction % 4)),
        11 => p("zoom").with_attr("dir", either("out", "in")),
        13 => p("split")
            .with_attr("orient", if direction < 2 { "horz" } else { "vert" })
            .with_attr("dir", if direction.is_multiple_of(2) { "out" } else { "in" }),
        17 => p("diamond"),
        18 => p("plus"),
        19 => p("wedge"),
        20 => p("push").with_attr("dir", side(direction % 4)),
        21 => p("comb").with_attr("dir", either("horz", "vert")),
        22 => p("newsflash"),
        23 => p("fade"),
        26 => p("wheel").with_attr("spokes", direction.clamp(1, 8).to_string()),
        27 => p("circle"),
        _ => return None,
    })
}

/// The transition of a slide, when it has one.
pub(super) fn transition(data: &[u8], writer: &mut SheetWriter<'_, '_>) -> Option<Transition> {
    let flags = flags(data);
    let speed = ["slow", "med", "fast"][usize::from(u8_at(data, 12).min(2))];
    let mut element = Element::new(Ns::P, "transition").with_attr("spd", speed);
    if let Some(kind) = kind_of(u8_at(data, 9), u8_at(data, 8)) {
        element.push(kind);
    }
    let mut transition = Transition::read(&element);
    transition.on_click = flags & flag::ON_CLICK != 0;
    transition.after = (flags & flag::BY_ITSELF != 0).then(|| f64::from(u32_at(data, 0).min(86_399_000)));
    if flags & flag::STOPS != 0 {
        transition.sound = Some(TransitionSound::Stop);
    } else if flags & flag::HAS_SOUND != 0 {
        transition.sound = writer.sound(u32_at(data, 4), rel::AUDIO).map(|(relationship, name)| {
            TransitionSound::Play { relationship: relationship.to_string(), name, is_looped: flags & flag::LOOPS != 0 }
        });
    }
    (transition != Transition::default()).then_some(transition)
}
