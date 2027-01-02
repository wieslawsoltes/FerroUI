//! The effects a user chooses from, and how each one is made.

use super::behavior::{Behavior, Build};
use super::{p, ChartStep, Effect, EffectClass, Iterate, Repeat, Target, Trigger};
use crate::reveal::{Axis, Reveal, Side};
use ferroui_drawingml::color::DrawingColor;
use ferroui_openxml::{Element, Ns, SmallStr};
use std::sync::Arc;

/// A variant of an effect, such as the side it comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectOption {
    None,
    From(Side),
    /// From a corner of the slide.
    FromCorner {
        from_left: bool,
        from_top: bool,
    },
    Axis(Axis),
    In,
    InSlightly,
    /// From the middle of the slide.
    InFromCenter,
    Out,
    OutSlightly,
    /// From below the slide.
    OutFromBottom,
    Split {
        line: Axis,
        is_out: bool,
    },
    Spokes(u8),
}

impl EffectOption {
    const SIDES: &'static [Self] =
        &[Self::From(Side::Bottom), Self::From(Side::Left), Self::From(Side::Right), Self::From(Side::Top)];
    const PLACES: &'static [Self] = &[
        Self::From(Side::Bottom),
        Self::FromCorner { from_left: true, from_top: false },
        Self::From(Side::Left),
        Self::FromCorner { from_left: true, from_top: true },
        Self::From(Side::Top),
        Self::FromCorner { from_left: false, from_top: true },
        Self::From(Side::Right),
        Self::FromCorner { from_left: false, from_top: false },
    ];
    const CORNERS: &'static [Self] = &[
        Self::FromCorner { from_left: false, from_top: true },
        Self::FromCorner { from_left: false, from_top: false },
        Self::FromCorner { from_left: true, from_top: true },
        Self::FromCorner { from_left: true, from_top: false },
    ];
    const AXES: &'static [Self] = &[Self::Axis(Axis::Horizontal), Self::Axis(Axis::Vertical)];
    const IN_OUT: &'static [Self] = &[Self::In, Self::Out];
    const ZOOMS: &'static [Self] =
        &[Self::In, Self::InFromCenter, Self::InSlightly, Self::Out, Self::OutFromBottom, Self::OutSlightly];
    const STRETCHES: &'static [Self] = &[
        Self::Axis(Axis::Horizontal),
        Self::From(Side::Bottom),
        Self::From(Side::Left),
        Self::From(Side::Right),
        Self::From(Side::Top),
    ];
    const SPLITS: &'static [Self] = &[
        Self::Split { line: Axis::Vertical, is_out: false },
        Self::Split { line: Axis::Vertical, is_out: true },
        Self::Split { line: Axis::Horizontal, is_out: false },
        Self::Split { line: Axis::Horizontal, is_out: true },
    ];
    const SPOKES: &'static [Self] =
        &[Self::Spokes(1), Self::Spokes(2), Self::Spokes(3), Self::Spokes(4), Self::Spokes(8)];
    const NONE: &'static [Self] = &[Self::None];

    /// The number of the variant in a file. Sides and corners are sums of 1 for the top, 2 for the
    /// right, 4 for the bottom and 8 for the left.
    pub fn subtype(self) -> i32 {
        let side = |side: Side| match side {
            Side::Top => 1,
            Side::Right => 2,
            Side::Bottom => 4,
            Side::Left => 8,
        };
        match self {
            EffectOption::None => 0,
            EffectOption::From(from) => side(from),
            EffectOption::FromCorner { from_left, from_top } => {
                side(if from_left { Side::Left } else { Side::Right })
                    + side(if from_top { Side::Top } else { Side::Bottom })
            }
            EffectOption::Axis(Axis::Horizontal) => 10,
            EffectOption::Axis(Axis::Vertical) => 5,
            EffectOption::In => 16,
            EffectOption::InSlightly => 272,
            EffectOption::InFromCenter => 528,
            EffectOption::Out => 32,
            EffectOption::OutSlightly => 288,
            EffectOption::OutFromBottom => 36,
            EffectOption::Split { line, is_out } => {
                (if line == Axis::Vertical { 5 } else { 10 }) + if is_out { 32 } else { 16 }
            }
            EffectOption::Spokes(spokes) => i32::from(spokes),
        }
    }

    pub fn name(self) -> String {
        let side = |side: Side| match side {
            Side::Top => "From Top",
            Side::Right => "From Right",
            Side::Bottom => "From Bottom",
            Side::Left => "From Left",
        };
        match self {
            EffectOption::None => "None".into(),
            EffectOption::From(from) => side(from).into(),
            EffectOption::FromCorner { from_left, from_top } => {
                format!("From {}-{}", if from_top { "Top" } else { "Bottom" }, if from_left { "Left" } else { "Right" })
            }
            EffectOption::Axis(Axis::Horizontal) => "Horizontal".into(),
            EffectOption::Axis(Axis::Vertical) => "Vertical".into(),
            EffectOption::In => "In".into(),
            EffectOption::InSlightly => "In Slightly".into(),
            EffectOption::InFromCenter => "In From Screen Center".into(),
            EffectOption::Out => "Out".into(),
            EffectOption::OutSlightly => "Out Slightly".into(),
            EffectOption::OutFromBottom => "Out From Screen Bottom".into(),
            EffectOption::Split { line, is_out } => format!(
                "{} {}",
                if line == Axis::Vertical { "Vertical" } else { "Horizontal" },
                if is_out { "Out" } else { "In" }
            ),
            EffectOption::Spokes(1) => "1 Spoke".into(),
            EffectOption::Spokes(spokes) => format!("{spokes} Spokes"),
        }
    }
}

/// An effect of the gallery.
#[derive(Debug)]
pub struct Preset {
    pub class: EffectClass,
    pub id: i32,
    pub name: &'static str,
    /// The variants; the first one is the usual one.
    pub options: &'static [EffectOption],
    /// How long it takes, in milliseconds.
    pub duration: f64,
    recipe: Recipe,
}

/// What an effect is made of.
#[derive(Debug)]
enum Recipe {
    /// Steps that bring a shape in, and backwards take it out.
    Come(fn(EffectOption, &mut Vec<Part>)),
    /// The shape is there for a moment.
    Flash,
    Emphasis(fn(&Target, f64) -> Vec<Option<Behavior>>),
    Path(&'static str),
}

/// A part of an effect that brings something in. Times are parts of the duration.
enum Part {
    Filter(Reveal),
    /// A property goes from a value to the one it has without the effect, which is `to`.
    Move {
        property: &'static str,
        from: &'static str,
        to: &'static str,
    },
    /// A property follows a formula while `$` goes from 0 to 1.
    Curve {
        property: &'static str,
        formula: &'static str,
    },
    /// The hops of a ball.
    Bounce,
}

const X: &str = "#ppt_x";
const Y: &str = "#ppt_y";
const W: &str = "#ppt_w";
const H: &str = "#ppt_h";

fn fly(option: EffectOption, parts: &mut Vec<Part>) {
    let (mut x, mut y) = (X, Y);
    let mut add = |side: Side| match side {
        Side::Left => x = "0-#ppt_w/2",
        Side::Right => x = "1+#ppt_w/2",
        Side::Top => y = "0-#ppt_h/2",
        Side::Bottom => y = "1+#ppt_h/2",
    };
    match option {
        EffectOption::From(side) => add(side),
        EffectOption::FromCorner { from_left, from_top } => {
            add(if from_left { Side::Left } else { Side::Right });
            add(if from_top { Side::Top } else { Side::Bottom });
        }
        _ => add(Side::Bottom),
    }
    parts.push(Part::Move { property: "ppt_x", from: x, to: X });
    parts.push(Part::Move { property: "ppt_y", from: y, to: Y });
}

fn grow(parts: &mut Vec<Part>) {
    parts.push(Part::Move { property: "ppt_w", from: "0", to: W });
    parts.push(Part::Move { property: "ppt_h", from: "0", to: H });
}

fn is_out(option: EffectOption) -> bool {
    option == EffectOption::Out
}

fn axis(option: EffectOption) -> Axis {
    if let EffectOption::Axis(axis) = option {
        axis
    } else {
        Axis::Horizontal
    }
}

fn side(option: EffectOption) -> Side {
    if let EffectOption::From(side) = option {
        side
    } else {
        Side::Bottom
    }
}

/// The number, the name, the options and the duration of a preset, and what makes its behaviors.
type Entrance = (i32, &'static str, &'static [EffectOption], f64, fn(EffectOption, &mut Vec<Part>));

const ENTRANCES: &[Entrance] = &[
    (1, "Appear", EffectOption::NONE, 1.0, |_, _| {}),
    (10, "Fade", EffectOption::NONE, 500.0, |_, parts| parts.push(Part::Filter(Reveal::Fade))),
    (2, "Fly In", EffectOption::PLACES, 500.0, fly),
    (42, "Float In", EffectOption::NONE, 1_000.0, |_, parts| {
        parts.push(Part::Filter(Reveal::Fade));
        parts.push(Part::Move { property: "ppt_y", from: "#ppt_y+.1", to: Y });
    }),
    (47, "Float Down", EffectOption::NONE, 1_000.0, |_, parts| {
        parts.push(Part::Filter(Reveal::Fade));
        parts.push(Part::Move { property: "ppt_y", from: "#ppt_y-.1", to: Y });
    }),
    (16, "Split", EffectOption::SPLITS, 500.0, |option, parts| {
        let (line, is_out) = match option {
            EffectOption::Split { line, is_out } => (line, is_out),
            _ => (Axis::Vertical, false),
        };
        parts.push(Part::Filter(Reveal::Barn { line, is_out }));
    }),
    (22, "Wipe", EffectOption::SIDES, 500.0, |option, parts| parts.push(Part::Filter(Reveal::Wipe(side(option))))),
    (6, "Circle", EffectOption::IN_OUT, 2_000.0, |option, parts| {
        parts.push(Part::Filter(Reveal::Circle { is_out: is_out(option) }));
    }),
    (4, "Box", EffectOption::IN_OUT, 500.0, |option, parts| {
        parts.push(Part::Filter(Reveal::Box { is_out: is_out(option) }));
    }),
    (8, "Diamond", EffectOption::IN_OUT, 2_000.0, |option, parts| {
        parts.push(Part::Filter(Reveal::Diamond { is_out: is_out(option) }));
    }),
    (13, "Plus", EffectOption::IN_OUT, 2_000.0, |option, parts| {
        parts.push(Part::Filter(Reveal::Plus { is_out: is_out(option) }));
    }),
    (21, "Wheel", EffectOption::SPOKES, 2_000.0, |option, parts| {
        let spokes = if let EffectOption::Spokes(spokes) = option { spokes } else { 1 };
        parts.push(Part::Filter(Reveal::Wheel { spokes, is_backward: false }));
    }),
    (14, "Random Bars", EffectOption::AXES, 500.0, |option, parts| {
        parts.push(Part::Filter(Reveal::RandomBars(axis(option))));
    }),
    (31, "Grow & Turn", EffectOption::NONE, 1_000.0, |_, parts| {
        grow(parts);
        parts.push(Part::Move { property: "style.rotation", from: "90", to: "0" });
        parts.push(Part::Filter(Reveal::Fade));
    }),
    (53, "Zoom", EffectOption::NONE, 500.0, |_, parts| {
        grow(parts);
        parts.push(Part::Filter(Reveal::Fade));
    }),
    (45, "Swivel", EffectOption::NONE, 2_000.0, |_, parts| {
        parts.push(Part::Filter(Reveal::Fade));
        parts.push(Part::Curve { property: "ppt_w", formula: "#ppt_w*sin(2.5*pi*$)" });
    }),
    (26, "Bounce", EffectOption::NONE, 2_000.0, |_, parts| parts.push(Part::Bounce)),
    (3, "Blinds", EffectOption::AXES, 500.0, |option, parts| parts.push(Part::Filter(Reveal::Blinds(axis(option))))),
    (5, "Checkerboard", EffectOption::AXES, 500.0, |option, parts| {
        parts.push(Part::Filter(Reveal::Checkerboard(axis(option))));
    }),
    (9, "Dissolve In", EffectOption::NONE, 500.0, |_, parts| parts.push(Part::Filter(Reveal::Dissolve))),
    (12, "Peek In", EffectOption::SIDES, 500.0, |option, parts| {
        parts.push(Part::Filter(Reveal::Slide(side(option))));
    }),
    (18, "Strips", EffectOption::CORNERS, 500.0, |option, parts| {
        let (to_left, to_bottom) = match option {
            EffectOption::FromCorner { from_left, from_top } => (!from_left, from_top),
            _ => (true, true),
        };
        parts.push(Part::Filter(Reveal::Strips { to_left, to_bottom }));
    }),
    (20, "Wedge", EffectOption::NONE, 2_000.0, |_, parts| parts.push(Part::Filter(Reveal::Wedge))),
    (17, "Stretch", EffectOption::STRETCHES, 500.0, |option, parts| {
        let side = if let EffectOption::From(side) = option { Some(side) } else { None };
        match side {
            Some(Side::Left) => parts.push(Part::Move { property: "ppt_x", from: "#ppt_x-#ppt_w/2", to: X }),
            Some(Side::Right) => parts.push(Part::Move { property: "ppt_x", from: "#ppt_x+#ppt_w/2", to: X }),
            Some(Side::Top) => parts.push(Part::Move { property: "ppt_y", from: "#ppt_y-#ppt_h/2", to: Y }),
            Some(Side::Bottom) => parts.push(Part::Move { property: "ppt_y", from: "#ppt_y+#ppt_h/2", to: Y }),
            None => {}
        }
        parts.push(match side {
            Some(Side::Top | Side::Bottom) => Part::Move { property: "ppt_h", from: "0", to: H },
            _ => Part::Move { property: "ppt_w", from: "0", to: W },
        });
    }),
    (23, "Basic Zoom", EffectOption::ZOOMS, 500.0, |option, parts| {
        let (width, height) = match option {
            EffectOption::InSlightly => ("2/3*#ppt_w", "2/3*#ppt_h"),
            EffectOption::Out | EffectOption::OutFromBottom => ("4*#ppt_w", "4*#ppt_h"),
            EffectOption::OutSlightly => ("4/3*#ppt_w", "4/3*#ppt_h"),
            _ => ("0", "0"),
        };
        parts.push(Part::Move { property: "ppt_w", from: width, to: W });
        parts.push(Part::Move { property: "ppt_h", from: height, to: H });
        match option {
            EffectOption::InFromCenter => {
                parts.push(Part::Move { property: "ppt_x", from: "0.5", to: X });
                parts.push(Part::Move { property: "ppt_y", from: "0.5", to: Y });
            }
            EffectOption::OutFromBottom => parts.push(Part::Move { property: "ppt_y", from: "1+2*#ppt_h", to: Y }),
            _ => {}
        }
    }),
    (19, "Basic Swivel", EffectOption::AXES, 5_000.0, |option, parts| {
        parts.push(match axis(option) {
            Axis::Horizontal => Part::Curve { property: "ppt_w", formula: "#ppt_w*sin(2.5*pi*$)" },
            Axis::Vertical => Part::Curve { property: "ppt_h", formula: "#ppt_h*sin(2.5*pi*$)" },
        });
    }),
    (55, "Expand", EffectOption::NONE, 1_000.0, |_, parts| {
        parts.push(Part::Move { property: "ppt_w", from: "#ppt_w*0.70", to: W });
        parts.push(Part::Filter(Reveal::Fade));
    }),
    (50, "Compress", EffectOption::NONE, 1_000.0, |_, parts| {
        parts.push(Part::Move { property: "ppt_w", from: "#ppt_w+.3", to: W });
        parts.push(Part::Filter(Reveal::Fade));
    }),
    (37, "Rise Up", EffectOption::NONE, 1_000.0, |_, parts| {
        parts.push(Part::Filter(Reveal::Fade));
        parts.push(Part::Move { property: "ppt_y", from: "#ppt_y+1", to: Y });
    }),
    (29, "Ease In", EffectOption::NONE, 1_000.0, |_, parts| {
        parts.push(Part::Move { property: "ppt_x", from: "#ppt_x-.2", to: X });
        parts.push(Part::Filter(Reveal::Wipe(Side::Right)));
    }),
    (49, "Spinner", EffectOption::NONE, 500.0, |_, parts| {
        grow(parts);
        parts.push(Part::Move { property: "style.rotation", from: "360", to: "0" });
        parts.push(Part::Filter(Reveal::Fade));
    }),
    (7, "Crawl In", EffectOption::SIDES, 5_000.0, fly),
    (15, "Spiral In", EffectOption::NONE, 1_000.0, |_, parts| {
        grow(parts);
        parts.push(Part::Curve {
            property: "ppt_x",
            formula: "#ppt_x+(cos(-2*pi*(1-$))*-#ppt_x-sin(-2*pi*(1-$))*(1-#ppt_y))*(1-$)",
        });
        parts.push(Part::Curve {
            property: "ppt_y",
            formula: "#ppt_y+(sin(-2*pi*(1-$))*-#ppt_x+cos(-2*pi*(1-$))*(1-#ppt_y))*(1-$)",
        });
    }),
];

/// The names of exits that are not those of the entrances.
fn exit_name(name: &'static str) -> &'static str {
    match name {
        "Appear" => "Disappear",
        "Fly In" => "Fly Out",
        "Float In" => "Float Out",
        "Dissolve In" => "Dissolve Out",
        "Peek In" => "Peek Out",
        "Grow & Turn" => "Shrink & Turn",
        "Expand" => "Contract",
        "Compress" => "Collapse",
        "Rise Up" => "Sink Down",
        "Ease In" => "Ease Out",
        "Crawl In" => "Crawl Out",
        "Spiral In" => "Spiral Out",
        name => name,
    }
}

fn color(name: &str, target: &Target, duration: f64, property: &'static str) -> Option<Behavior> {
    Build::new("animClr", target, duration)
        .attr("clrSpc", "rgb")
        .attr("dir", "cw")
        .hold()
        .names(&[property])
        .child(p("to").with_child(Element::new(Ns::A, "schemeClr").with_attr("val", name)))
        .finish()
}

fn color_by(target: &Target, duration: f64, property: &'static str, by: [i32; 3]) -> Option<Behavior> {
    let [hue, saturation, luminance] = by.map(|part| part.to_string());
    let by = p("hsl").with_attr("h", hue).with_attr("s", saturation).with_attr("l", luminance);
    Build::new("animClr", target, duration)
        .attr("clrSpc", "hsl")
        .attr("dir", "cw")
        .hold()
        .names(&[property])
        .child(p("by").with_child(by))
        .finish()
}

fn colors_by(target: &Target, duration: f64, by: [i32; 3]) -> Vec<Option<Behavior>> {
    ["style.color", "fillcolor", "stroke.color"].map(|property| color_by(target, duration, property, by)).into()
}

fn set(target: &Target, property: &'static str, value: &str, duration: f64) -> Option<Behavior> {
    let value = p("to").with_child(p("strVal").with_attr("val", value));
    Build::new("set", target, duration).hold().after(0.0).names(&[property]).child(value).finish()
}

fn turn(target: &Target, degrees: f64, duration: f64, delay: f64) -> Option<Behavior> {
    Build::new("animRot", target, duration)
        .attr("by", (degrees * 60_000.0).round().to_string())
        .hold()
        .after(delay)
        .names(&["r"])
        .finish()
}

fn scale(target: &Target, name: &str, (x, y): (f64, f64), duration: f64) -> Build {
    let percent = |part: f64| (part * 100_000.0).round().to_string();
    Build::new("animScale", target, duration).child(p(name).with_attr("x", percent(x)).with_attr("y", percent(y)))
}

/// The number, the name and the duration of a preset, and what makes its behaviors.
type Emphasis = (i32, &'static str, f64, fn(&Target, f64) -> Vec<Option<Behavior>>);

const EMPHASES: &[Emphasis] = &[
    (26, "Pulse", 500.0, |target, duration| {
        vec![
            Build::new("animEffect", target, duration)
                .attr("transition", "out")
                .attr("filter", "fade")
                .time("tmFilter", "0, 0; .2, .5; .8, .5; 1, 0")
                .finish(),
            scale(target, "by", (1.05, 1.05), duration / 2.0).time("autoRev", "1").hold().finish(),
        ]
    }),
    (27, "Color Pulse", 500.0, |target, duration| {
        let pulse = |property: &'static str| {
            Build::new("animClr", target, duration / 2.0)
                .attr("clrSpc", "rgb")
                .attr("dir", "cw")
                .time("autoRev", "1")
                .names(&[property])
                .child(p("to").with_child(Element::new(Ns::A, "schemeClr").with_attr("val", "bg1")))
                .finish()
        };
        vec![pulse("style.color"), pulse("fillcolor")]
    }),
    (32, "Teeter", 1_000.0, |target, duration| {
        let part = duration / 10.0;
        vec![
            turn(target, 2.0, part, 0.0),
            turn(target, -4.0, 2.0 * part, 2.0 * part),
            turn(target, 4.0, 2.0 * part, 4.0 * part),
            turn(target, -4.0, 2.0 * part, 6.0 * part),
            turn(target, 2.0, 2.0 * part, 8.0 * part),
        ]
    }),
    (8, "Spin", 2_000.0, |target, duration| vec![turn(target, 360.0, duration, 0.0)]),
    (6, "Grow/Shrink", 2_000.0, |target, duration| vec![scale(target, "by", (1.5, 1.5), duration).hold().finish()]),
    (25, "Desaturate", 500.0, |target, duration| colors_by(target, duration, [0, -70_588, 0])),
    (24, "Darken", 500.0, |target, duration| colors_by(target, duration, [0, 12_549, -25_098])),
    (30, "Lighten", 500.0, |target, duration| colors_by(target, duration, [0, -12_549, 25_098])),
    (9, "Transparency", 1.0, |target, duration| {
        vec![
            set(target, "style.opacity", "0.5", duration),
            Build::new("animEffect", target, duration)
                .attr("filter", "image")
                .attr("prLst", "opacity: 0.5")
                .hold()
                .finish(),
        ]
    }),
    (21, "Complementary Color", 500.0, |target, duration| colors_by(target, duration, [7_200_000, 0, 0])),
    (1, "Fill Color", 2_000.0, |target, duration| {
        vec![
            color("accent2", target, duration, "fillcolor"),
            set(target, "fill.type", "solid", duration),
            set(target, "fill.on", "true", duration),
        ]
    }),
    (7, "Line Color", 2_000.0, |target, duration| {
        vec![color("accent2", target, duration, "stroke.color"), set(target, "stroke.on", "true", duration)]
    }),
    (3, "Font Color", 2_000.0, |target, duration| vec![color("accent2", target, duration, "style.color")]),
    (18, "Underline", 500.0, |target, duration| vec![set(target, "style.textDecorationUnderline", "true", duration)]),
    (15, "Bold Reveal", 500.0, |target, duration| vec![set(target, "style.fontWeight", "bold", duration)]),
    (34, "Wave", 500.0, |target, duration| {
        vec![
            Build::new("animMotion", target, duration / 2.0)
                .attr("origin", "layout")
                .attr("path", "M 0.0 0.0 L 0.0 -0.07213")
                .attr("pathEditMode", "relative")
                .time("accel", "50000")
                .time("decel", "50000")
                .time("autoRev", "1")
                .hold()
                .names(&["ppt_x", "ppt_y"])
                .finish(),
            turn(target, 25.0, duration / 4.0, 0.0),
            turn(target, -25.0, duration / 4.0, duration / 4.0),
            turn(target, -25.0, duration / 4.0, duration / 2.0),
            turn(target, 25.0, duration / 4.0, duration * 0.75),
        ]
    }),
];

const PATHS: &[(i32, &str, &str)] = &[
    (42, "Down", "M 0 0 L 0 0.25 E"),
    (64, "Up", "M 0 0 L 0 -0.25 E"),
    (63, "Right", "M 0 0 L 0.25 0 E"),
    (35, "Left", "M 0 0 L -0.25 0 E"),
    (49, "Diagonal Down Right", "M 0 0 L 0.25 0.25 E"),
    (56, "Diagonal Up Right", "M 0 0 L 0.25 -0.25 E"),
    (37, "Arc Down", "M 0 0 C 0.0135 0.0778 0.0662 0.1378 0.125 0.1378 C 0.1838 0.1378 0.2365 0.0778 0.25 0 E"),
    (44, "Arc Up", "M 0 0 C 0.0135 -0.0778 0.0662 -0.1378 0.125 -0.1378 C 0.1838 -0.1378 0.2365 -0.0778 0.25 0 E"),
    (51, "Arc Left", "M 0 0 C -0.0438 0.024 -0.0775 0.1177 -0.0775 0.2222 C -0.0775 0.3267 -0.0438 0.4204 0 0.4444 E"),
    (58, "Arc Right", "M 0 0 C 0.0438 0.024 0.0775 0.1177 0.0775 0.2222 C 0.0775 0.3267 0.0438 0.4204 0 0.4444 E"),
    (50, "Turn Down", "M 0 0 L 0.125 0 C 0.1938 0 0.25 0.1 0.25 0.2222 L 0.25 0.4444 E"),
    (43, "Turn Up", "M 0 0 L 0.125 0 C 0.1938 0 0.25 -0.1 0.25 -0.2222 L 0.25 -0.4444 E"),
    (36, "Turn Right", "M 0 0 L 0 0.2222 C 0 0.3444 0.0562 0.4444 0.125 0.4444 L 0.25 0.4444 E"),
    (57, "Turn Up Right", "M 0 0 L 0 -0.2222 C 0 -0.3444 0.0562 -0.4444 0.125 -0.4444 L 0.25 -0.4444 E"),
    (
        1,
        "Circle",
        "M 0 0 C 0.069 0 0.125 0.0996 0.125 0.2222 C 0.125 0.3449 0.069 0.4444 0 0.4444 C -0.069 0.4444 -0.125 \
         0.3449 -0.125 0.2222 C -0.125 0.0996 -0.069 0 0 0 Z",
    ),
    (7, "Square", "M 0 0 L 0.25 0 L 0.25 0.4444 L 0 0.4444 L 0 0 Z"),
    (3, "Diamond", "M 0 0 L 0.125 0.2222 L 0 0.4444 L -0.125 0.2222 L 0 0 Z"),
    (13, "Equal Triangle", "M 0 0 L 0.125 0.385 L -0.125 0.385 L 0 0 Z"),
    (2, "Right Triangle", "M 0 0 L 0.25 0.4444 L 0 0.4444 L 0 0 Z"),
    (4, "Hexagon", "M 0 0 L 0.0625 -0.1925 L 0.1875 -0.1925 L 0.25 0 L 0.1875 0.1925 L 0.0625 0.1925 L 0 0 Z"),
    (15, "Pentagon", "M 0 0 L 0.1189 0.1535 L 0.0735 0.4021 L -0.0735 0.4021 L -0.1189 0.1535 L 0 0 Z"),
    (14, "Parallelogram", "M 0 0 L 0.1875 0 L 0.25 0.3333 L 0.0625 0.3333 L 0 0 Z"),
    (8, "Trapezoid", "M 0 0 L 0.125 0 L 0.1875 0.3333 L -0.0625 0.3333 L 0 0 Z"),
    (
        5,
        "5-Point Star",
        "M 0 0 L 0.0281 0.1535 L 0.1189 0.1535 L 0.0454 0.2485 L 0.0735 0.4021 L 0 0.3072 L -0.0735 0.4021 L \
         -0.0454 0.2485 L -0.1189 0.1535 L -0.0281 0.1535 L 0 0 Z",
    ),
    (
        9,
        "Heart",
        "M 0 0 C 0.03 -0.11 0.125 -0.11 0.125 0.03 C 0.125 0.16 0.03 0.25 0 0.34 C -0.03 0.25 -0.125 0.16 -0.125 \
         0.03 C -0.125 -0.11 -0.03 -0.11 0 0 Z",
    ),
    (
        26,
        "Horizontal Figure 8",
        "M 0 0 C 0.03 -0.15 0.125 -0.15 0.125 0 C 0.125 0.15 0.03 0.15 0 0 C -0.03 -0.15 -0.125 -0.15 -0.125 0 C \
         -0.125 0.15 -0.03 0.15 0 0 Z",
    ),
    (
        22,
        "Vertical Figure 8",
        "M 0 0 C 0.085 0.055 0.085 0.2222 0 0.2222 C -0.085 0.2222 -0.085 0.055 0 0 C 0.085 -0.055 0.085 -0.2222 0 \
         -0.2222 C -0.085 -0.2222 -0.085 -0.055 0 0 Z",
    ),
    (38, "Zigzag", "M 0 0 L 0.0417 -0.1111 L 0.0833 0 L 0.125 -0.1111 L 0.1667 0 L 0.2083 -0.1111 L 0.25 0 E"),
    (
        40,
        "Sine Wave",
        "M 0 0 C 0.0227 -0.1111 0.0398 -0.1111 0.0625 0 C 0.0852 0.1111 0.1023 0.1111 0.125 0 C 0.1477 -0.1111 \
         0.1648 -0.1111 0.1875 0 C 0.2102 0.1111 0.2273 0.1111 0.25 0 E",
    ),
    (
        24,
        "Loop de Loop",
        "M 0 0 C 0.08 0 0.17 -0.06 0.17 -0.16 C 0.17 -0.28 0.08 -0.28 0.08 -0.16 C 0.08 -0.06 0.17 0 0.25 0 E",
    ),
    (
        62,
        "Stairs Down",
        "M 0 0 L 0.0625 0 L 0.0625 0.1111 L 0.125 0.1111 L 0.125 0.2222 L 0.1875 0.2222 L 0.1875 \
         0.3333 L 0.25 0.3333 E",
    ),
];

impl Preset {
    /// All effects of the gallery.
    pub fn all() -> &'static [Preset] {
        static ALL: std::sync::OnceLock<Vec<Preset>> = std::sync::OnceLock::new();
        ALL.get_or_init(|| {
            let mut all = Vec::new();
            for class in [EffectClass::Entrance, EffectClass::Exit] {
                for (id, name, options, duration, recipe) in ENTRANCES {
                    all.push(Preset {
                        class,
                        id: *id,
                        name: if class == EffectClass::Exit { exit_name(name) } else { name },
                        options,
                        duration: *duration,
                        recipe: Recipe::Come(*recipe),
                    });
                }
            }
            all.push(Preset {
                class: EffectClass::Entrance,
                id: 11,
                name: "Flash Once",
                options: EffectOption::NONE,
                duration: 1_000.0,
                recipe: Recipe::Flash,
            });
            for (id, name, duration, recipe) in EMPHASES {
                let (options, recipe) = (EffectOption::NONE, Recipe::Emphasis(*recipe));
                let (class, id, duration) = (EffectClass::Emphasis, *id, *duration);
                all.push(Preset { class, id, name, options, duration, recipe });
            }
            for (id, name, path) in PATHS {
                all.push(Preset {
                    class: EffectClass::Path,
                    id: *id,
                    name,
                    options: EffectOption::NONE,
                    duration: 2_000.0,
                    recipe: Recipe::Path(path),
                });
            }
            all
        })
    }

    /// The effect of a file.
    pub fn of(effect: &Effect) -> Option<&'static Preset> {
        Self::find(effect.class, effect.preset)
    }

    pub fn find(class: EffectClass, id: i32) -> Option<&'static Preset> {
        Self::all().iter().find(|preset| preset.class == class && preset.id == id)
    }

    /// Makes the effect. Without an option it is the usual variant.
    pub fn build(&self, target: &Target, option: Option<EffectOption>, trigger: Trigger) -> Effect {
        let option = option.or_else(|| self.options.first().copied()).unwrap_or(EffectOption::None);
        let duration = self.duration;
        let behaviors: Vec<Option<Behavior>> = match &self.recipe {
            Recipe::Come(recipe) => {
                let mut parts = Vec::new();
                recipe(option, &mut parts);
                come(&parts, target, duration, self.class == EffectClass::Exit)
            }
            Recipe::Flash => {
                let visible = p("to").with_child(p("strVal").with_attr("val", "visible"));
                let build = Build::new("set", target, duration).after(0.0).names(&["style.visibility"]);
                vec![build.child(visible).finish()]
            }
            Recipe::Emphasis(recipe) => recipe(target, duration),
            Recipe::Path(path) => vec![motion(target, path, duration)],
        };
        let subtype = option.subtype();
        let mut effect = Effect::from_behaviors(target, self.class, self.id, subtype, trigger, behaviors);
        if self.class == EffectClass::Path {
            (effect.acceleration, effect.deceleration) = (0.5, 0.5);
        }
        if self.class == EffectClass::Emphasis && self.id == 34 {
            let by_letter = Iterate { by_letter: true, interval: 0.1, is_relative: true, is_backward: false };
            effect.iterate = Some(by_letter);
        }
        effect
    }
}

fn motion(target: &Target, path: &str, duration: f64) -> Option<Behavior> {
    Build::new("animMotion", target, duration)
        .attr("origin", "layout")
        .attr("path", path)
        .attr("pathEditMode", "relative")
        .attr("rAng", "0")
        .attr("ptsTypes", "")
        .hold()
        .names(&["ppt_x", "ppt_y"])
        .finish()
}

/// The behaviors that bring a target in, or take it out when `is_exit` is set.
fn come(parts: &[Part], target: &Target, duration: f64, is_exit: bool) -> Vec<Option<Behavior>> {
    let visibility = |value: &str, delay: f64| {
        let value = p("to").with_child(p("strVal").with_attr("val", value));
        Build::new("set", target, 1.0).hold().after(delay).names(&["style.visibility"]).child(value).finish()
    };
    let mut behaviors = Vec::new();
    if !is_exit {
        behaviors.push(visibility("visible", 0.0));
    }
    for part in parts {
        match part {
            Part::Filter(reveal) => behaviors.push(
                Build::new("animEffect", target, duration)
                    .attr("transition", if is_exit { "out" } else { "in" })
                    .attr("filter", reveal.filter())
                    .finish(),
            ),
            Part::Move { property, from, to } => {
                let (from, to) = if is_exit { (to, from) } else { (from, to) };
                behaviors.push(
                    Build::new("anim", target, duration)
                        .hold()
                        .additive("base")
                        .names(&[property])
                        .frames(&[(0.0, from, None), (1.0, to, None)])
                        .finish(),
                );
            }
            Part::Curve { property, formula } => {
                let (from, to) = if is_exit { ("1", "0") } else { ("0", "1") };
                behaviors.push(
                    Build::new("anim", target, duration)
                        .hold()
                        .names(&[property])
                        .frames(&[(0.0, from, Some(*formula)), (1.0, to, None)])
                        .finish(),
                );
            }
            Part::Bounce => bounce(&mut behaviors, target, duration, is_exit),
        }
    }
    if is_exit {
        behaviors.push(visibility("hidden", (duration - 1.0).max(0.0)));
    }
    behaviors
}

fn bounce(behaviors: &mut Vec<Option<Behavior>>, target: &Target, duration: f64, is_exit: bool) {
    // Each hop takes half of the time of the one before it, and a ninth of the height.
    const HOPS: [(f64, f64, &str, &str); 4] = [
        (0.0, 0.332, "0.5", "#ppt_y-sin(pi*$)/3"),
        (0.332, 0.332, "0", "#ppt_y-sin(pi*$)/9"),
        (0.662, 0.166, "0", "#ppt_y-sin(pi*$)/27"),
        (0.828, 0.082, "0", "#ppt_y-sin(pi*$)/81"),
    ];
    const SQUASHES: [(f64, f64); 4] = [(0.325, 0.6), (0.656, 0.8), (0.821, 0.9), (0.904, 0.95)];
    if is_exit {
        let hop = |(start, length, from, formula): &(f64, f64, &str, &str)| {
            Build::new("anim", target, duration * length)
                .after(duration * (1.0 - start - length))
                .names(&["ppt_y"])
                .frames(&[(0.0, "1", Some(*formula)), (1.0, from, None)])
                .finish()
        };
        behaviors.extend(HOPS.iter().rev().map(hop));
        let away = [(0.0, X, None), (1.0, "#ppt_x+0.25", None)];
        behaviors.push(Build::new("anim", target, duration * 0.911).hold().names(&["ppt_x"]).frames(&away).finish());
        let fade = Build::new("animEffect", target, duration * 0.29).attr("transition", "out");
        behaviors.push(fade.attr("filter", "wipe(down)").after(duration * 0.71).finish());
        return;
    }
    let show = Build::new("animEffect", target, duration * 0.29).attr("transition", "in");
    behaviors.push(show.attr("filter", "wipe(down)").after(0.0).finish());
    behaviors.push(
        Build::new("anim", target, duration * 0.911)
            .time("tmFilter", "0,0; 0.14,0.36; 0.43,0.73; 0.71,0.91; 1.0,1.0")
            .names(&["ppt_x"])
            .frames(&[(0.0, "#ppt_x-0.25", None), (1.0, X, None)])
            .finish(),
    );
    for (index, (start, length, from, formula)) in HOPS.iter().enumerate() {
        let filter = match index {
            0 => "0.0,0.0; 0.25,0.07; 0.50,0.2; 0.75,0.467; 1.0,1.0",
            _ => "0, 0; 0.125,0.2665; 0.25,0.4; 0.375,0.465; 0.5,0.5; 0.625,0.535; 0.75,0.6; 0.875,0.7335; 1,1",
        };
        behaviors.push(
            Build::new("anim", target, duration * length)
                .time("tmFilter", filter)
                .after(duration * start)
                .names(&["ppt_y"])
                .frames(&[(0.0, from, Some(*formula)), (1.0, "1", None)])
                .finish(),
        );
    }
    for (start, height) in SQUASHES {
        behaviors.push(scale(target, "to", (1.0, height), duration * 0.013).after(duration * start).finish());
        let back = scale(target, "to", (1.0, 1.0), duration * 0.083).time("decel", "50000");
        behaviors.push(back.after(duration * (start + 0.013)).finish());
    }
}

impl Effect {
    fn from_behaviors(
        target: &Target,
        class: EffectClass,
        preset: i32,
        subtype: i32,
        trigger: Trigger,
        behaviors: Vec<Option<Behavior>>,
    ) -> Self {
        Self {
            target: target.clone(),
            trigger,
            delay: 0.0,
            class,
            preset,
            subtype,
            group: 0,
            repeat: Repeat::Times(1.0),
            auto_reverse: false,
            rewinds: false,
            acceleration: 0.0,
            deceleration: 0.0,
            bounce: 0.0,
            iterate: None,
            behaviors: behaviors.into_iter().flatten().collect(),
            afterwards: Arc::new([]),
            sound: None,
            node: Arc::new(p("cTn")),
        }
    }

    /// A motion along a path of its own, in parts of the slide.
    pub fn along_path(target: &Target, path: &str, trigger: Trigger) -> Self {
        let behaviors = vec![motion(target, path, 2_000.0)];
        let mut effect = Self::from_behaviors(target, EffectClass::Path, 0, 0, trigger, behaviors);
        (effect.acceleration, effect.deceleration) = (0.5, 0.5);
        effect
    }

    /// Plays, pauses or stops the sound or the video of a shape.
    pub fn media(shape: u32, command: MediaCommand, trigger: Trigger) -> Self {
        let (preset, command) = match command {
            MediaCommand::Play => (1, "playFrom(0.0)"),
            MediaCommand::Pause => (2, "togglePause"),
            MediaCommand::Stop => (3, "stop"),
        };
        let target = Target::Shape(shape);
        let behavior = Build::new("cmd", &target, 1.0).attr("type", "call").attr("cmd", command).hold().finish();
        Self::from_behaviors(&target, EffectClass::Media, preset, 0, trigger, vec![behavior])
    }

    /// An effect that somebody puts together out of behaviors of their own.
    pub fn custom(shape: u32, trigger: Trigger) -> Self {
        let target = Target::Shape(shape);
        // A file has no effect without a behavior: this one is not seen, and goes with the first other.
        let visible = p("to").with_child(p("strVal").with_attr("val", "visible"));
        let none = Build::new("set", &target, 1.0).after(0.0).names(&["style.visibility"]).child(visible).finish();
        // As an emphasis the shape is seen before it.
        Self::from_behaviors(&target, EffectClass::Emphasis, 0, 0, trigger, vec![none])
    }

    /// Whether it is a [`custom`](Self::custom) effect that nothing was put into.
    pub fn is_bare(&self) -> bool {
        let own = [self.behaviors.len() == 1, self.preset == 0, self.class == EffectClass::Emphasis];
        let is_visible = |behavior: &Behavior| matches!(&behavior.kind, super::BehaviorKind::Set { property, .. } if property == "style.visibility");
        own == [true; 3] && is_visible(&self.behaviors[0])
    }

    /// What happens to the shape when the effect is over.
    pub fn after_animation(&self) -> AfterAnimation {
        self.afterwards
            .iter()
            .find_map(|behavior| match &behavior.kind {
                super::BehaviorKind::Color { change: super::behavior::ColorChange::To(color), .. } => {
                    Some(AfterAnimation::Color(color.clone()))
                }
                super::BehaviorKind::Set { property, .. } if property == "style.visibility" => {
                    Some(if behavior.is_next_click { AfterAnimation::HideAtClick } else { AfterAnimation::Hide })
                }
                _ => None,
            })
            .unwrap_or(AfterAnimation::Nothing)
    }

    pub fn set_after_animation(&mut self, after: &AfterAnimation) {
        let begin = |local: &str, relation: &str| {
            Build::new(local, &self.target, 1.0)
                .hold()
                .time("display", "0")
                .time("masterRel", relation)
                .time("afterEffect", "1")
        };
        let hidden = || p("to").with_child(p("strVal").with_attr("val", "hidden"));
        let behavior = match after {
            AfterAnimation::Nothing => None,
            AfterAnimation::Color(color) => begin("animClr", "nextClick")
                .attr("clrSpc", "rgb")
                .attr("dir", "cw")
                .overrides()
                .names(&["ppt_c"])
                .child(color.write_in(Ns::P, "to"))
                .finish(),
            AfterAnimation::HideAtClick => {
                begin("set", "nextClick").names(&["style.visibility"]).child(hidden()).finish()
            }
            AfterAnimation::Hide => {
                let node = p("tn").with_attr("val", "0");
                let end = p("cond").with_attr("evt", "end").with_attr("delay", "0").with_child(node);
                begin("set", "sameClick")
                    .condition(p("stCondLst").with_child(end))
                    .names(&["style.visibility"])
                    .child(hidden())
                    .finish()
            }
        };
        self.afterwards = behavior.into_iter().collect();
    }

    /// What it does with a sound or a video, when it is for one.
    pub fn media_command(&self) -> Option<MediaCommand> {
        self.behaviors.iter().find_map(|behavior| match &behavior.kind {
            super::BehaviorKind::Command { command } => match command.trim() {
                "stop" => Some(MediaCommand::Stop),
                "togglePause" | "pause" | "resume" => Some(MediaCommand::Pause),
                command => command.starts_with("playFrom").then_some(MediaCommand::Play),
            },
            _ => None,
        })
    }

    /// What it is called: the name of its preset.
    pub fn name(&self) -> &'static str {
        let preset = Preset::of(self).map(|preset| preset.name);
        preset.or_else(|| self.media_command().map(MediaCommand::name)).unwrap_or("Custom")
    }

    /// Another path for a motion.
    pub fn set_path(&mut self, path: &str) {
        self.behaviors = self
            .behaviors
            .iter()
            .map(|behavior| {
                let has_path = matches!(behavior.kind, super::BehaviorKind::Motion { .. });
                let changed = has_path
                    .then(|| behavior.changed(|element| element.set_attr(Ns::NONE, "path", path.to_owned())))
                    .flatten();
                changed.unwrap_or_else(|| behavior.clone())
            })
            .collect();
    }

    /// The path of a motion.
    pub fn path(&self) -> Option<&str> {
        self.behaviors.iter().find_map(|behavior| match &behavior.kind {
            super::BehaviorKind::Motion { path } => Some(&**path),
            _ => None,
        })
    }

    /// The color an effect changes something to.
    pub fn color(&self) -> Option<&DrawingColor> {
        self.behaviors.iter().find_map(|behavior| match &behavior.kind {
            super::BehaviorKind::Color { change: super::behavior::ColorChange::To(color), .. } => Some(color),
            _ => None,
        })
    }

    pub fn set_color(&mut self, color: &DrawingColor) {
        self.behaviors = self
            .behaviors
            .iter()
            .map(|behavior| {
                let has_color = matches!(
                    behavior.kind,
                    super::BehaviorKind::Color { change: super::behavior::ColorChange::To(_), .. }
                );
                let change = |element: &mut Element| {
                    for child in element.elements_mut().filter(|child| child.local == "to") {
                        *child = p("to").with_child(color.write());
                    }
                };
                has_color.then(|| behavior.changed(change)).flatten().unwrap_or_else(|| behavior.clone())
            })
            .collect();
    }

    /// Makes an effect of a shape one that goes through its text paragraph by paragraph. `levels`
    /// are those of the paragraphs, and `None` for an empty one; a paragraph whose level is not
    /// below `together` comes with the one before it. `has_body` says whether the shape itself is
    /// seen, and comes first.
    pub fn by_paragraph(&self, levels: &[Option<u8>], together: u8, has_body: bool) -> Vec<Effect> {
        let Some(shape) = self.target.shape() else { return vec![self.clone()] };
        let mut effects = Vec::new();
        if has_body {
            effects.push(self.with_target(Target::Body(shape)));
        }
        for (index, level) in levels.iter().enumerate() {
            let Some(level) = level else { continue };
            let index = index as u32;
            let mut effect = self.with_target(Target::Paragraphs(shape, index, index));
            if *level >= together && !effects.is_empty() {
                effect.trigger = Trigger::With;
            }
            effects.push(effect);
        }
        if effects.is_empty() {
            effects.push(self.clone());
        }
        effects
    }
}

/// The ways to bring a chart in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChartBuild {
    #[default]
    AsOne,
    BySeries,
    ByCategory,
    /// Each point, the ones of a series after each other.
    ByPointInSeries,
    /// Each point, the ones of a category after each other.
    ByPointInCategory,
}

impl Effect {
    /// Makes an effect of a chart one that brings its parts in one after the other. `has_background`
    /// says whether the axes and the legend come with an effect of their own, before the others.
    pub fn by_chart_part(&self, build: ChartBuild, series: u32, categories: u32, has_background: bool) -> Vec<Effect> {
        let Some(shape) = self.target.shape() else { return vec![self.clone()] };
        let point = |series, category, by_category| ChartStep::Point { series, category, by_category };
        let steps: Vec<ChartStep> = match build {
            ChartBuild::AsOne => return vec![self.with_target(Target::Shape(shape))],
            ChartBuild::BySeries => (0..series).map(ChartStep::Series).collect(),
            ChartBuild::ByCategory => (0..categories).map(ChartStep::Category).collect(),
            ChartBuild::ByPointInSeries => {
                (0..series).flat_map(|one| (0..categories).map(move |two| point(one, two, false))).collect()
            }
            ChartBuild::ByPointInCategory => {
                (0..categories).flat_map(|two| (0..series).map(move |one| point(one, two, true))).collect()
            }
        };
        let background = has_background.then_some(ChartStep::Background);
        background.into_iter().chain(steps).map(|step| self.with_target(Target::Chart(shape, step))).collect()
    }

    /// Makes an effect of SmartArt one that brings its shapes in one after the other.
    pub fn by_diagram_shape(&self, points: &[SmallStr]) -> Vec<Effect> {
        let Some(shape) = self.target.shape().filter(|_| !points.is_empty()) else { return vec![self.clone()] };
        points.iter().map(|point| self.with_target(Target::Diagram(shape, point.clone()))).collect()
    }
}

/// What happens to a shape when its effect is over.
#[derive(Clone, Debug, PartialEq)]
pub enum AfterAnimation {
    /// It stays as it is.
    Nothing,
    /// It gets another color with the next click.
    Color(DrawingColor),
    HideAtClick,
    /// It is hidden as soon as the effect is over.
    Hide,
}

/// What an effect does with a sound or a video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCommand {
    Play,
    Pause,
    Stop,
}

impl MediaCommand {
    pub const ALL: [Self; 3] = [Self::Play, Self::Pause, Self::Stop];

    pub fn name(self) -> &'static str {
        match self {
            Self::Play => "Play",
            Self::Pause => "Pause",
            Self::Stop => "Stop",
        }
    }
}
