//! Slide transitions: how one slide gives way to the next one (`p:transition`).

mod draw;
mod stage;
#[cfg(test)]
mod tests;
mod zoom;

pub use draw::Frame;
pub(crate) use zoom::ZoomWay;

use crate::reveal::{Axis, Reveal, Side};
use ferroui_drawingml::xml::ElementExt;
use ferroui_openxml::compatibility::alternate;
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

/// A side or a corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Side(Side),
    Corner { is_left: bool, is_top: bool },
}

impl Direction {
    fn read(text: &str) -> Option<Self> {
        Some(match text {
            "l" => Direction::Side(Side::Left),
            "u" => Direction::Side(Side::Top),
            "r" => Direction::Side(Side::Right),
            "d" => Direction::Side(Side::Bottom),
            "lu" => Direction::Corner { is_left: true, is_top: true },
            "ru" => Direction::Corner { is_left: false, is_top: true },
            "ld" => Direction::Corner { is_left: true, is_top: false },
            "rd" => Direction::Corner { is_left: false, is_top: false },
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Direction::Side(Side::Left) => "l",
            Direction::Side(Side::Top) => "u",
            Direction::Side(Side::Right) => "r",
            Direction::Side(Side::Bottom) => "d",
            Direction::Corner { is_left: true, is_top: true } => "lu",
            Direction::Corner { is_left: false, is_top: true } => "ru",
            Direction::Corner { is_left: true, is_top: false } => "ld",
            Direction::Corner { is_left: false, is_top: false } => "rd",
        }
    }
}

/// What the shapes of a morph are matched by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MorphBy {
    Object,
    Word,
    Character,
}

/// The kind of a transition. Sides are those something moves toward.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionKind {
    /// The next slide is there at once.
    None,
    Cut {
        through_black: bool,
    },
    Fade {
        through_black: bool,
    },
    /// The next slide comes into view part by part.
    Reveal(Reveal),
    Push(Side),
    Cover(Direction),
    Uncover(Direction),
    /// Strips from both sides.
    Comb(Axis),
    Newsflash,
    /// Another one each time.
    Random,
    Morph(MorphBy),
    Vortex(Side),
    Switch {
        to_right: bool,
    },
    Flip {
        to_right: bool,
    },
    /// Waves from the middle, or from a corner.
    Ripple(Option<Direction>),
    Honeycomb,
    /// A cube that turns. `is_content` turns only what is on the slides, `is_inverted` looks at the
    /// cube from the inside.
    Prism {
        to: Side,
        is_content: bool,
        is_inverted: bool,
    },
    Doors(Axis),
    Window(Axis),
    Ferris {
        to_right: bool,
    },
    Gallery {
        to_right: bool,
    },
    Conveyor {
        to_right: bool,
    },
    Pan(Side),
    Glitter {
        to: Side,
        is_hexagon: bool,
    },
    Warp {
        is_out: bool,
    },
    FlyThrough {
        is_out: bool,
        has_bounce: bool,
    },
    Flash,
    Shred {
        is_rectangle: bool,
        is_out: bool,
    },
    /// Fades while it moves a little.
    SlowReveal {
        to_right: bool,
        through_black: bool,
    },
    FallOver {
        to_right: bool,
    },
    Drape {
        to_right: bool,
    },
    Curtains,
    Wind {
        to_right: bool,
    },
    Prestige,
    Fracture,
    Crush,
    PeelOff {
        to_right: bool,
    },
    /// A page of a book turns; a double one around the middle of the slide.
    PageCurl {
        is_double: bool,
        to_right: bool,
    },
    Airplane {
        to_right: bool,
    },
    Origami {
        to_right: bool,
    },
}

/// The namespace of the morph transition.
const MORPH: &str = "http://schemas.microsoft.com/office/powerpoint/2015/09/main";

impl TransitionKind {
    fn read(element: &Element) -> Option<Self> {
        let dir = element.attr("dir");
        let direction = dir.and_then(Direction::read);
        let side = |default: Side| match direction {
            Some(Direction::Side(side)) => side,
            _ => default,
        };
        let axis = |default: Axis| match dir {
            Some("vert") => Axis::Vertical,
            Some("horz") => Axis::Horizontal,
            _ => default,
        };
        let is_out = dir != Some("in");
        let to_right = dir == Some("r");
        let flag = |name| element.flag(name).unwrap_or(false);
        let to_right_preset = flag("invX");
        Some(match &*element.local {
            "cut" => TransitionKind::Cut { through_black: flag("thruBlk") },
            "fade" => TransitionKind::Fade { through_black: flag("thruBlk") },
            "push" => TransitionKind::Push(side(Side::Left)),
            "wipe" => TransitionKind::Reveal(Reveal::Wipe(side(Side::Left).opposite())),
            "cover" => TransitionKind::Cover(direction.unwrap_or(Direction::Side(Side::Left))),
            "pull" => TransitionKind::Uncover(direction.unwrap_or(Direction::Side(Side::Left))),
            "comb" => TransitionKind::Comb(axis(Axis::Horizontal)),
            "blinds" => TransitionKind::Reveal(Reveal::Blinds(axis(Axis::Horizontal))),
            "checker" => TransitionKind::Reveal(Reveal::Checkerboard(axis(Axis::Horizontal))),
            "randomBar" => TransitionKind::Reveal(Reveal::RandomBars(axis(Axis::Horizontal))),
            "circle" => TransitionKind::Reveal(Reveal::Circle { is_out: true }),
            "diamond" => TransitionKind::Reveal(Reveal::Diamond { is_out: true }),
            "plus" => TransitionKind::Reveal(Reveal::Plus { is_out: true }),
            "dissolve" => TransitionKind::Reveal(Reveal::Dissolve),
            "wedge" => TransitionKind::Reveal(Reveal::Wedge),
            "wheel" | "wheelReverse" => TransitionKind::Reveal(Reveal::Wheel {
                spokes: element.int("spokes").unwrap_or(4).clamp(1, 32) as u8,
                is_backward: element.local == "wheelReverse",
            }),
            "split" => TransitionKind::Reveal(Reveal::Barn {
                line: if element.attr("orient") == Some("vert") { Axis::Vertical } else { Axis::Horizontal },
                is_out,
            }),
            "strips" => {
                let corner = direction.unwrap_or(Direction::Corner { is_left: true, is_top: true });
                let Direction::Corner { is_left, is_top } = corner else { return None };
                TransitionKind::Reveal(Reveal::Strips { to_left: is_left, to_bottom: !is_top })
            }
            "zoom" => TransitionKind::Reveal(Reveal::Box { is_out }),
            "newsflash" => TransitionKind::Newsflash,
            "random" => TransitionKind::Random,
            "morph" => TransitionKind::Morph(match element.attr("option") {
                Some("byWord") => MorphBy::Word,
                Some("byChar") => MorphBy::Character,
                _ => MorphBy::Object,
            }),
            "vortex" => TransitionKind::Vortex(side(Side::Left)),
            "switch" => TransitionKind::Switch { to_right },
            "flip" => TransitionKind::Flip { to_right },
            "ripple" => TransitionKind::Ripple(direction),
            "honeycomb" => TransitionKind::Honeycomb,
            "prism" => TransitionKind::Prism {
                to: side(Side::Left),
                is_content: flag("isContent"),
                is_inverted: flag("isInverted"),
            },
            "doors" => TransitionKind::Doors(axis(Axis::Horizontal)),
            "window" => TransitionKind::Window(axis(Axis::Horizontal)),
            "ferris" => TransitionKind::Ferris { to_right },
            "gallery" => TransitionKind::Gallery { to_right },
            "conveyor" => TransitionKind::Conveyor { to_right },
            "pan" => TransitionKind::Pan(side(Side::Left)),
            "glitter" => {
                TransitionKind::Glitter { to: side(Side::Left), is_hexagon: element.attr("pattern") == Some("hexagon") }
            }
            "warp" => TransitionKind::Warp { is_out },
            "flythrough" => TransitionKind::FlyThrough { is_out, has_bounce: flag("hasBounce") },
            "flash" => TransitionKind::Flash,
            "shred" => TransitionKind::Shred { is_rectangle: element.attr("pattern") == Some("rectangle"), is_out },
            "reveal" => TransitionKind::SlowReveal { to_right, through_black: flag("thruBlk") },
            "prstTrans" => match element.attr("prst")? {
                "fallOver" => TransitionKind::FallOver { to_right: to_right_preset },
                "drape" => TransitionKind::Drape { to_right: to_right_preset },
                "curtains" => TransitionKind::Curtains,
                "wind" => TransitionKind::Wind { to_right: to_right_preset },
                "prestige" => TransitionKind::Prestige,
                "fracture" => TransitionKind::Fracture,
                "crush" => TransitionKind::Crush,
                "peelOff" => TransitionKind::PeelOff { to_right: to_right_preset },
                "pageCurlDouble" => TransitionKind::PageCurl { is_double: true, to_right: to_right_preset },
                "pageCurlSingle" => TransitionKind::PageCurl { is_double: false, to_right: to_right_preset },
                "airplane" => TransitionKind::Airplane { to_right: to_right_preset },
                "origami" => TransitionKind::Origami { to_right: to_right_preset },
                _ => return None,
            },
            _ => return None,
        })
    }

    /// The element of the kind, and the namespace that is required when it is a newer one.
    fn write(self) -> Option<(Element, Option<Ns>)> {
        let p = |local: &str| Element::new(Ns::P, local);
        let axis = |axis: Axis| if axis == Axis::Vertical { "vert" } else { "horz" };
        let way = |is_out: bool| if is_out { "out" } else { "in" };
        let side = |side: Side| Direction::Side(side).name();
        let hand = |to_right: bool| if to_right { "r" } else { "l" };
        let classic = |element: Element| Some((element, None));
        let newer = |local: &str| Element::new(Ns::P14, local);
        let office_2010 = |element: Element| Some((element, Some(Ns::P14)));
        let office_2013 = |name: &str, to_right: bool| {
            let mut element = Element::new(Ns::P15, "prstTrans").with_attr("prst", name);
            element.put_flag("invX", to_right.then_some(true));
            Some((element, Some(Ns::P15)))
        };
        let flagged = |mut element: Element, name: &str, flag: bool| {
            element.put_flag(name, flag.then_some(true));
            element
        };
        match self {
            TransitionKind::None => None,
            TransitionKind::Cut { through_black } => classic(flagged(p("cut"), "thruBlk", through_black)),
            TransitionKind::Fade { through_black } => classic(flagged(p("fade"), "thruBlk", through_black)),
            TransitionKind::Push(to) => classic(p("push").with_attr("dir", side(to))),
            TransitionKind::Cover(to) => classic(p("cover").with_attr("dir", to.name())),
            TransitionKind::Uncover(to) => classic(p("pull").with_attr("dir", to.name())),
            TransitionKind::Comb(way) => classic(p("comb").with_attr("dir", axis(way))),
            TransitionKind::Newsflash => classic(p("newsflash")),
            TransitionKind::Random => classic(p("random")),
            TransitionKind::Reveal(reveal) => match reveal {
                Reveal::Fade => classic(p("fade")),
                Reveal::Blinds(way) => classic(p("blinds").with_attr("dir", axis(way))),
                Reveal::Checkerboard(way) => classic(p("checker").with_attr("dir", axis(way))),
                Reveal::RandomBars(way) => classic(p("randomBar").with_attr("dir", axis(way))),
                Reveal::Circle { .. } => classic(p("circle")),
                Reveal::Diamond { .. } => classic(p("diamond")),
                Reveal::Plus { .. } => classic(p("plus")),
                Reveal::Dissolve => classic(p("dissolve")),
                Reveal::Wedge => classic(p("wedge")),
                Reveal::Box { is_out } => classic(p("zoom").with_attr("dir", way(is_out))),
                Reveal::Barn { line, is_out } => {
                    classic(p("split").with_attr("orient", axis(line)).with_attr("dir", way(is_out)))
                }
                Reveal::Strips { to_left, to_bottom } => {
                    let to = Direction::Corner { is_left: to_left, is_top: !to_bottom };
                    classic(p("strips").with_attr("dir", to.name()))
                }
                Reveal::Wheel { spokes, is_backward: false } => {
                    classic(p("wheel").with_attr("spokes", spokes.to_string()))
                }
                Reveal::Wheel { spokes, is_backward: true } => {
                    office_2010(newer("wheelReverse").with_attr("spokes", spokes.to_string()))
                }
                Reveal::Wipe(from) => classic(p("wipe").with_attr("dir", side(from.opposite()))),
                Reveal::Slide(from) => classic(p("cover").with_attr("dir", side(from.opposite()))),
            },
            TransitionKind::Morph(by) => {
                let ns = Ns::intern(MORPH, "p159");
                let option = match by {
                    MorphBy::Object => "byObject",
                    MorphBy::Word => "byWord",
                    MorphBy::Character => "byChar",
                };
                Some((Element::new(ns, "morph").with_attr("option", option), Some(ns)))
            }
            TransitionKind::Vortex(to) => office_2010(newer("vortex").with_attr("dir", side(to))),
            TransitionKind::Switch { to_right } => office_2010(newer("switch").with_attr("dir", hand(to_right))),
            TransitionKind::Flip { to_right } => office_2010(newer("flip").with_attr("dir", hand(to_right))),
            TransitionKind::Ripple(from) => {
                let mut element = newer("ripple");
                element.put("dir", from.map(Direction::name));
                office_2010(element)
            }
            TransitionKind::Honeycomb => office_2010(newer("honeycomb")),
            TransitionKind::Prism { to, is_content, is_inverted } => {
                let element = flagged(newer("prism").with_attr("dir", side(to)), "isContent", is_content);
                office_2010(flagged(element, "isInverted", is_inverted))
            }
            TransitionKind::Doors(way) => office_2010(newer("doors").with_attr("dir", axis(way))),
            TransitionKind::Window(way) => office_2010(newer("window").with_attr("dir", axis(way))),
            TransitionKind::Ferris { to_right } => office_2010(newer("ferris").with_attr("dir", hand(to_right))),
            TransitionKind::Gallery { to_right } => office_2010(newer("gallery").with_attr("dir", hand(to_right))),
            TransitionKind::Conveyor { to_right } => office_2010(newer("conveyor").with_attr("dir", hand(to_right))),
            TransitionKind::Pan(to) => office_2010(newer("pan").with_attr("dir", side(to))),
            TransitionKind::Glitter { to, is_hexagon } => {
                let pattern = if is_hexagon { "hexagon" } else { "diamond" };
                office_2010(newer("glitter").with_attr("dir", side(to)).with_attr("pattern", pattern))
            }
            TransitionKind::Warp { is_out } => office_2010(newer("warp").with_attr("dir", way(is_out))),
            TransitionKind::FlyThrough { is_out, has_bounce } => {
                office_2010(flagged(newer("flythrough").with_attr("dir", way(is_out)), "hasBounce", has_bounce))
            }
            TransitionKind::Flash => office_2010(newer("flash")),
            TransitionKind::Shred { is_rectangle, is_out } => {
                let pattern = if is_rectangle { "rectangle" } else { "strip" };
                office_2010(newer("shred").with_attr("pattern", pattern).with_attr("dir", way(is_out)))
            }
            TransitionKind::SlowReveal { to_right, through_black } => {
                let element = flagged(newer("reveal"), "thruBlk", through_black);
                office_2010(element.with_attr("dir", hand(to_right)))
            }
            TransitionKind::FallOver { to_right } => office_2013("fallOver", to_right),
            TransitionKind::Drape { to_right } => office_2013("drape", to_right),
            TransitionKind::Curtains => office_2013("curtains", false),
            TransitionKind::Wind { to_right } => office_2013("wind", to_right),
            TransitionKind::Prestige => office_2013("prestige", false),
            TransitionKind::Fracture => office_2013("fracture", false),
            TransitionKind::Crush => office_2013("crush", false),
            TransitionKind::PeelOff { to_right } => office_2013("peelOff", to_right),
            TransitionKind::PageCurl { is_double: true, to_right } => office_2013("pageCurlDouble", to_right),
            TransitionKind::PageCurl { is_double: false, to_right } => office_2013("pageCurlSingle", to_right),
            TransitionKind::Airplane { to_right } => office_2013("airplane", to_right),
            TransitionKind::Origami { to_right } => office_2013("origami", to_right),
        }
    }

    /// How long it usually takes, in milliseconds.
    pub fn usual_duration(self) -> f64 {
        match self {
            TransitionKind::None => 500.0,
            TransitionKind::Cut { .. } => 100.0,
            TransitionKind::Fade { .. } => 700.0,
            TransitionKind::Reveal(reveal) => match reveal {
                Reveal::Dissolve | Reveal::Blinds(_) => 1_600.0,
                Reveal::Checkerboard(_) => 2_500.0,
                Reveal::Wipe(_) | Reveal::RandomBars(_) => 1_000.0,
                Reveal::Barn { .. } => 1_500.0,
                _ => 2_000.0,
            },
            TransitionKind::Push(_) | TransitionKind::Cover(_) | TransitionKind::Uncover(_) => 1_000.0,
            TransitionKind::Vortex(_) => 4_000.0,
            TransitionKind::Honeycomb => 4_400.0,
            TransitionKind::Glitter { .. } => 3_900.0,
            TransitionKind::SlowReveal { .. } => 3_400.0,
            TransitionKind::Curtains => 6_000.0,
            TransitionKind::Doors(_) | TransitionKind::Ripple(_) => 1_400.0,
            TransitionKind::Switch { .. }
            | TransitionKind::Flip { .. }
            | TransitionKind::Prism { .. }
            | TransitionKind::Drape { .. }
            | TransitionKind::PageCurl { .. }
            | TransitionKind::PeelOff { .. }
            | TransitionKind::Airplane { .. } => 1_250.0,
            TransitionKind::Flash => 500.0,
            TransitionKind::FlyThrough { .. } => 800.0,
            TransitionKind::Origami { .. } => 3_250.0,
            _ => 2_000.0,
        }
    }

    /// The name in the gallery.
    pub fn name(self) -> &'static str {
        match self {
            TransitionKind::None => "None",
            TransitionKind::Cut { .. } => "Cut",
            TransitionKind::Fade { .. } | TransitionKind::Reveal(Reveal::Fade) => "Fade",
            TransitionKind::Reveal(reveal) => match reveal {
                Reveal::Blinds(_) => "Blinds",
                Reveal::Checkerboard(_) => "Checkerboard",
                Reveal::RandomBars(_) => "Random Bars",
                Reveal::Circle { .. } | Reveal::Diamond { .. } | Reveal::Plus { .. } | Reveal::Box { .. } => "Shape",
                Reveal::Dissolve => "Dissolve",
                Reveal::Wedge | Reveal::Wheel { .. } => "Clock",
                Reveal::Barn { .. } => "Split",
                Reveal::Strips { .. } => "Strips",
                _ => "Wipe",
            },
            TransitionKind::Push(_) => "Push",
            TransitionKind::Cover(_) => "Cover",
            TransitionKind::Uncover(_) => "Uncover",
            TransitionKind::Comb(_) => "Comb",
            TransitionKind::Newsflash => "Newsflash",
            TransitionKind::Random => "Random",
            TransitionKind::Morph(_) => "Morph",
            TransitionKind::Vortex(_) => "Vortex",
            TransitionKind::Switch { .. } => "Switch",
            TransitionKind::Flip { .. } => "Flip",
            TransitionKind::Ripple(_) => "Ripple",
            TransitionKind::Honeycomb => "Honeycomb",
            TransitionKind::Prism { is_content: false, is_inverted: false, .. } => "Cube",
            TransitionKind::Prism { is_content: false, is_inverted: true, .. } => "Box",
            TransitionKind::Prism { is_content: true, is_inverted: false, .. } => "Rotate",
            TransitionKind::Prism { is_content: true, is_inverted: true, .. } => "Orbit",
            TransitionKind::Doors(_) => "Doors",
            TransitionKind::Window(_) => "Window",
            TransitionKind::Ferris { .. } => "Ferris Wheel",
            TransitionKind::Gallery { .. } => "Gallery",
            TransitionKind::Conveyor { .. } => "Conveyor",
            TransitionKind::Pan(_) => "Pan",
            TransitionKind::Glitter { .. } => "Glitter",
            TransitionKind::Warp { .. } => "Zoom",
            TransitionKind::FlyThrough { .. } => "Fly Through",
            TransitionKind::Flash => "Flash",
            TransitionKind::Shred { .. } => "Shred",
            TransitionKind::SlowReveal { .. } => "Reveal",
            TransitionKind::FallOver { .. } => "Fall Over",
            TransitionKind::Drape { .. } => "Drape",
            TransitionKind::Curtains => "Curtains",
            TransitionKind::Wind { .. } => "Wind",
            TransitionKind::Prestige => "Prestige",
            TransitionKind::Fracture => "Fracture",
            TransitionKind::Crush => "Crush",
            TransitionKind::PeelOff { .. } => "Peel Off",
            TransitionKind::PageCurl { .. } => "Page Curl",
            TransitionKind::Airplane { .. } => "Airplane",
            TransitionKind::Origami { .. } => "Origami",
        }
    }

    /// The name of the variant, such as “From Right”.
    pub fn option_name(self) -> &'static str {
        let to_side = |side: Side| match side {
            Side::Left => "From Right",
            Side::Top => "From Bottom",
            Side::Right => "From Left",
            Side::Bottom => "From Top",
        };
        let from_side = |side: Side| to_side(side.opposite());
        let toward = |direction: Direction| match direction {
            Direction::Side(side) => to_side(side),
            Direction::Corner { is_left: true, is_top: true } => "From Bottom-Right",
            Direction::Corner { is_left: true, is_top: false } => "From Top-Right",
            Direction::Corner { is_left: false, is_top: true } => "From Bottom-Left",
            Direction::Corner { is_left: false, is_top: false } => "From Top-Left",
        };
        let axis = |axis: Axis| if axis == Axis::Vertical { "Vertical" } else { "Horizontal" };
        let hand = |to_right: bool| if to_right { "Right" } else { "Left" };
        let in_out = |is_out: bool| if is_out { "Out" } else { "In" };
        match self {
            TransitionKind::Cut { through_black } | TransitionKind::Fade { through_black } => match through_black {
                true => "Through Black",
                false => "Smoothly",
            },
            TransitionKind::Reveal(reveal) => match reveal {
                Reveal::Blinds(line) | Reveal::Checkerboard(line) | Reveal::RandomBars(line) => axis(line),
                Reveal::Circle { .. } => "Circle",
                Reveal::Diamond { .. } => "Diamond",
                Reveal::Plus { .. } => "Plus",
                Reveal::Box { is_out } => in_out(is_out),
                Reveal::Barn { line: Axis::Vertical, is_out } => {
                    if is_out {
                        "Vertical Out"
                    } else {
                        "Vertical In"
                    }
                }
                Reveal::Barn { is_out, .. } => {
                    if is_out {
                        "Horizontal Out"
                    } else {
                        "Horizontal In"
                    }
                }
                Reveal::Strips { to_left, to_bottom } => {
                    toward(Direction::Corner { is_left: to_left, is_top: !to_bottom })
                }
                Reveal::Wedge => "Wedge",
                Reveal::Wheel { is_backward, .. } => {
                    if is_backward {
                        "Counterclockwise"
                    } else {
                        "Clockwise"
                    }
                }
                Reveal::Wipe(from) | Reveal::Slide(from) => from_side(from),
                Reveal::Fade | Reveal::Dissolve => "",
            },
            TransitionKind::Push(to)
            | TransitionKind::Vortex(to)
            | TransitionKind::Pan(to)
            | TransitionKind::Prism { to, .. } => to_side(to),
            TransitionKind::Cover(to) | TransitionKind::Uncover(to) | TransitionKind::Ripple(Some(to)) => toward(to),
            TransitionKind::Ripple(None) => "Center",
            TransitionKind::Comb(line) | TransitionKind::Doors(line) | TransitionKind::Window(line) => axis(line),
            TransitionKind::Morph(MorphBy::Object) => "Objects",
            TransitionKind::Morph(MorphBy::Word) => "Words",
            TransitionKind::Morph(MorphBy::Character) => "Characters",
            TransitionKind::Switch { to_right }
            | TransitionKind::Flip { to_right }
            | TransitionKind::FallOver { to_right }
            | TransitionKind::Drape { to_right }
            | TransitionKind::Wind { to_right }
            | TransitionKind::PeelOff { to_right }
            | TransitionKind::Airplane { to_right }
            | TransitionKind::Origami { to_right } => hand(to_right),
            TransitionKind::Ferris { to_right }
            | TransitionKind::Gallery { to_right }
            | TransitionKind::Conveyor { to_right } => to_side(if to_right { Side::Right } else { Side::Left }),
            TransitionKind::Glitter { to, is_hexagon } => match (to, is_hexagon) {
                (Side::Left, true) => "Hexagons from Right",
                (Side::Top, true) => "Hexagons from Bottom",
                (Side::Right, true) => "Hexagons from Left",
                (Side::Bottom, true) => "Hexagons from Top",
                (Side::Left, false) => "Diamonds from Right",
                (Side::Top, false) => "Diamonds from Bottom",
                (Side::Right, false) => "Diamonds from Left",
                (Side::Bottom, false) => "Diamonds from Top",
            },
            TransitionKind::Warp { is_out } => in_out(is_out),
            TransitionKind::FlyThrough { is_out, has_bounce } => match (is_out, has_bounce) {
                (false, false) => "In",
                (true, false) => "Out",
                (false, true) => "In with Bounce",
                (true, true) => "Out with Bounce",
            },
            TransitionKind::Shred { is_rectangle, is_out } => match (is_rectangle, is_out) {
                (false, false) => "Strips In",
                (false, true) => "Strips Out",
                (true, false) => "Particles In",
                (true, true) => "Particles Out",
            },
            TransitionKind::SlowReveal { to_right, through_black } => match (to_right, through_black) {
                (true, false) => "Smoothly from Left",
                (false, false) => "Smoothly from Right",
                (true, true) => "Through Black from Left",
                (false, true) => "Through Black from Right",
            },
            TransitionKind::PageCurl { is_double, to_right } => match (is_double, to_right) {
                (true, false) => "Double Left",
                (true, true) => "Double Right",
                (false, false) => "Single Left",
                (false, true) => "Single Right",
            },
            TransitionKind::None
            | TransitionKind::Newsflash
            | TransitionKind::Random
            | TransitionKind::Honeycomb
            | TransitionKind::Flash
            | TransitionKind::Curtains
            | TransitionKind::Prestige
            | TransitionKind::Fracture
            | TransitionKind::Crush => "",
        }
    }

    /// The transitions of the gallery, each in all of its variants; the usual one comes first.
    pub fn all() -> &'static [Vec<TransitionKind>] {
        static ALL: std::sync::OnceLock<Vec<Vec<TransitionKind>>> = std::sync::OnceLock::new();
        ALL.get_or_init(|| {
            use TransitionKind as Kind;
            const SIDES: [Side; 4] = [Side::Left, Side::Top, Side::Right, Side::Bottom];
            const AXES: [Axis; 2] = [Axis::Vertical, Axis::Horizontal];
            const HANDS: [bool; 2] = [false, true];
            let sides = |kind: fn(Side) -> Kind| SIDES.map(kind).to_vec();
            let axes = |kind: fn(Axis) -> Kind| AXES.map(kind).to_vec();
            let hands = |kind: fn(bool) -> Kind| HANDS.map(kind).to_vec();
            let corner = |is_left, is_top| Direction::Corner { is_left, is_top };
            let corners = [corner(true, true), corner(true, false), corner(false, true), corner(false, false)];
            let directions = |kind: fn(Direction) -> Kind| {
                SIDES.map(Direction::Side).into_iter().chain(corners).map(kind).collect::<Vec<_>>()
            };
            let prism = |is_content, is_inverted| SIDES.map(|to| Kind::Prism { to, is_content, is_inverted }).to_vec();
            vec![
                vec![Kind::None],
                [MorphBy::Object, MorphBy::Word, MorphBy::Character].map(Kind::Morph).to_vec(),
                hands(|through_black| Kind::Fade { through_black }),
                vec![Kind::Push(Side::Top), Kind::Push(Side::Right), Kind::Push(Side::Left), Kind::Push(Side::Bottom)],
                [Side::Right, Side::Top, Side::Left, Side::Bottom]
                    .map(|from| Kind::Reveal(Reveal::Wipe(from)))
                    .into_iter()
                    .chain(corners.map(|to| {
                        let Direction::Corner { is_left, is_top } = to else { return Kind::None };
                        Kind::Reveal(Reveal::Strips { to_left: is_left, to_bottom: !is_top })
                    }))
                    .collect(),
                AXES.into_iter()
                    .flat_map(|line| [true, false].map(|is_out| Kind::Reveal(Reveal::Barn { line, is_out })))
                    .collect(),
                HANDS
                    .into_iter()
                    .flat_map(|through_black| HANDS.map(|to_right| Kind::SlowReveal { to_right, through_black }))
                    .collect(),
                hands(|through_black| Kind::Cut { through_black }),
                axes(|axis| Kind::Reveal(Reveal::RandomBars(axis))),
                vec![
                    Kind::Reveal(Reveal::Circle { is_out: true }),
                    Kind::Reveal(Reveal::Diamond { is_out: true }),
                    Kind::Reveal(Reveal::Plus { is_out: true }),
                    Kind::Reveal(Reveal::Box { is_out: false }),
                    Kind::Reveal(Reveal::Box { is_out: true }),
                ],
                directions(Kind::Uncover),
                directions(Kind::Cover),
                vec![Kind::Flash],
                hands(|to_right| Kind::FallOver { to_right }),
                hands(|to_right| Kind::Drape { to_right }),
                vec![Kind::Curtains],
                hands(|to_right| Kind::Wind { to_right }),
                vec![Kind::Prestige],
                vec![Kind::Fracture],
                vec![Kind::Crush],
                hands(|to_right| Kind::PeelOff { to_right }),
                [true, false]
                    .into_iter()
                    .flat_map(|is_double| HANDS.map(|to_right| Kind::PageCurl { is_double, to_right }))
                    .collect(),
                hands(|to_right| Kind::Airplane { to_right }),
                hands(|to_right| Kind::Origami { to_right }),
                vec![Kind::Reveal(Reveal::Dissolve)],
                axes(|axis| Kind::Reveal(Reveal::Checkerboard(axis))),
                axes(|axis| Kind::Reveal(Reveal::Blinds(axis))),
                vec![
                    Kind::Reveal(Reveal::Wheel { spokes: 1, is_backward: false }),
                    Kind::Reveal(Reveal::Wheel { spokes: 1, is_backward: true }),
                    Kind::Reveal(Reveal::Wedge),
                ],
                std::iter::once(Kind::Ripple(None)).chain(corners.map(|corner| Kind::Ripple(Some(corner)))).collect(),
                vec![Kind::Honeycomb],
                SIDES
                    .into_iter()
                    .flat_map(|to| [true, false].map(|is_hexagon| Kind::Glitter { to, is_hexagon }))
                    .collect(),
                sides(Kind::Vortex),
                HANDS
                    .into_iter()
                    .flat_map(|is_rectangle| HANDS.map(|is_out| Kind::Shred { is_rectangle, is_out }))
                    .collect(),
                hands(|to_right| Kind::Switch { to_right }),
                hands(|to_right| Kind::Flip { to_right }),
                hands(|to_right| Kind::Gallery { to_right }),
                prism(false, false),
                axes(Kind::Doors),
                prism(false, true),
                axes(Kind::Comb),
                vec![Kind::Warp { is_out: false }, Kind::Warp { is_out: true }],
                vec![Kind::Random],
                vec![Kind::Pan(Side::Top), Kind::Pan(Side::Right), Kind::Pan(Side::Left), Kind::Pan(Side::Bottom)],
                hands(|to_right| Kind::Ferris { to_right }),
                hands(|to_right| Kind::Conveyor { to_right }),
                prism(true, false),
                axes(Kind::Window),
                prism(true, true),
                HANDS
                    .into_iter()
                    .flat_map(|has_bounce| HANDS.map(|is_out| Kind::FlyThrough { is_out, has_bounce }))
                    .collect(),
            ]
        })
    }
}

/// The sound of a transition or of an effect.
#[derive(Clone, Debug, PartialEq)]
pub enum TransitionSound {
    /// Stops the sound before it.
    Stop,
    Play {
        /// The relationship of the slide that leads to the file.
        relationship: String,
        name: String,
        is_looped: bool,
    },
}

/// How a slide comes after the one before it, and when the next one does.
#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    pub kind: TransitionKind,
    /// In milliseconds.
    pub duration: f64,
    /// Whether a click leads to the next slide.
    pub on_click: bool,
    /// The time after which the next slide comes by itself, in milliseconds.
    pub after: Option<f64>,
    pub sound: Option<TransitionSound>,
}

impl Default for Transition {
    fn default() -> Self {
        Self { kind: TransitionKind::None, duration: 500.0, on_click: true, after: None, sound: None }
    }
}

impl Transition {
    pub fn new(kind: TransitionKind) -> Self {
        Self { kind, duration: kind.usual_duration(), ..Self::default() }
    }

    /// Reads `p:transition`, or the choice between several of them.
    pub fn read(element: &Element) -> Self {
        if !element.is(Ns::MC, "AlternateContent") {
            return Self::of(element).0;
        }
        // The first one whose kind is known; the newest one comes first.
        let mut first = None;
        for choice in element.elements() {
            let Some(transition) = choice.child(Ns::P, "transition") else { continue };
            match Self::of(transition) {
                (transition, true) => return transition,
                (transition, false) => first = first.or(Some(transition)),
            }
        }
        first.unwrap_or_default()
    }

    /// The transition of an element, and whether its kind is known.
    fn of(element: &Element) -> (Self, bool) {
        let kind = element.elements().find(|child| !matches!(&*child.local, "sndAc" | "extLst"));
        let known = kind.and_then(TransitionKind::read);
        let is_known = kind.is_none() || known.is_some();
        let speed = match element.attr("spd") {
            Some("slow") => 2_000.0,
            Some("med") => 750.0,
            _ => 500.0,
        };
        let number =
            |text: Option<&str>| text?.trim().parse().ok().filter(|time: &f64| time.is_finite() && *time >= 0.0);
        let sound = element.child(Ns::P, "sndAc").and_then(|sound| {
            let Some(start) = sound.child(Ns::P, "stSnd") else { return Some(TransitionSound::Stop) };
            let file = start.child(Ns::P, "snd")?;
            Some(TransitionSound::Play {
                relationship: file.attr_ns(Ns::R, "embed")?.to_owned(),
                name: file.attr("name").unwrap_or_default().to_owned(),
                is_looped: start.flag("loop").unwrap_or(false),
            })
        });
        let transition = Self {
            kind: known.unwrap_or(if is_known {
                TransitionKind::None
            } else {
                TransitionKind::Fade { through_black: false }
            }),
            duration: number(element.attr_ns(Ns::P14, "dur")).unwrap_or(speed),
            on_click: element.flag("advClick").unwrap_or(true),
            after: number(element.attr("advTm")),
            sound,
        };
        (transition, is_known)
    }

    /// Writes the transition; `None` when it is the same as having none.
    pub fn write(&self) -> Option<Element> {
        if self.kind == TransitionKind::None && self.on_click && self.after.is_none() && self.sound.is_none() {
            return None;
        }
        let build = |kind: Option<Element>, has_duration: bool| {
            let speed = match self.duration {
                duration if duration <= 500.0 => None,
                duration if duration <= 750.0 => Some("med"),
                _ => Some("slow"),
            };
            let mut element = Element::new(Ns::P, "transition");
            element.put("spd", speed);
            if has_duration {
                element.set_attr(Ns::P14, "dur", self.duration.round().to_string());
            }
            element.put_flag("advClick", (!self.on_click).then_some(false));
            element.put("advTm", self.after.map(f64::round));
            element.push_some(kind);
            element.push_some(self.sound.as_ref().map(|sound| {
                let p = |local: &str| Element::new(Ns::P, local);
                p("sndAc").with_child(match sound {
                    TransitionSound::Stop => p("endSnd"),
                    TransitionSound::Play { relationship, name, is_looped } => {
                        let file = p("snd").with_attr_ns(Ns::R, "embed", relationship).with_attr("name", name);
                        let mut start = p("stSnd");
                        start.put_flag("loop", is_looped.then_some(true));
                        start.with_child(file)
                    }
                })
            }));
            element
        };
        let speeds = [500.0, 750.0, 2_000.0];
        let has_duration = self.kind != TransitionKind::None && !speeds.contains(&self.duration);
        let (kind, requires) = match self.kind.write() {
            Some((kind, requires)) => (Some(kind), requires),
            None => (None, None),
        };
        if requires.is_none() && !has_duration {
            return Some(build(kind, false));
        }
        let fallback = match requires {
            Some(_) => Some(Element::new(Ns::P, "fade")),
            None => kind.clone(),
        };
        let choice = build(kind, true);
        Some(alternate(requires.unwrap_or(Ns::P14), choice, Some(build(fallback, false))))
    }

    /// The transition of a sheet.
    pub fn of_sheet(sheet: &crate::model::Sheet) -> Self {
        sheet.transition.as_deref().map(Self::read).unwrap_or_default()
    }

    pub fn set_on(&self, sheet: &mut crate::model::Sheet) {
        sheet.transition = self.write().map(Arc::new);
    }
}
