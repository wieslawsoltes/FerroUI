//! Lines: width, color, dashes, joins and ends (ECMA-376 Part 1, 20.1.2.2.24 and 20.1.8).

use crate::color::DrawingColor;
use crate::fill::Fill;
use crate::xml::{a, named_enum, ElementExt, Named};
use ferroui_openxml::Element;
use std::sync::Arc;

named_enum! {
    pub enum LineCap { Round = "rnd", Square = "sq", Flat = "flat" }
}

named_enum! {
    /// How many strokes a line has, and which are thick.
    pub enum CompoundLine {
        Single = "sng", Double = "dbl", ThickThin = "thickThin", ThinThick = "thinThick", Triple = "tri",
    }
}

impl CompoundLine {
    /// The strokes across the line, from the outside (0) to the inside (1).
    pub fn strokes(self) -> &'static [(f64, f64)] {
        match self {
            CompoundLine::Single => &[(0.0, 1.0)],
            CompoundLine::Double => &[(0.0, 1.0 / 3.0), (2.0 / 3.0, 1.0)],
            CompoundLine::ThickThin => &[(0.0, 0.6), (0.8, 1.0)],
            CompoundLine::ThinThick => &[(0.0, 0.2), (0.4, 1.0)],
            CompoundLine::Triple => &[(0.0, 1.0 / 6.0), (1.0 / 3.0, 2.0 / 3.0), (5.0 / 6.0, 1.0)],
        }
    }
}

named_enum! {
    /// Where the line is beside the outline.
    pub enum PenAlignment { Center = "ctr", Inside = "in" }
}

named_enum! {
    pub enum DashKind {
        Solid = "solid", Dot = "dot", Dash = "dash", LongDash = "lgDash", DashDot = "dashDot",
        LongDashDot = "lgDashDot", LongDashDotDot = "lgDashDotDot", SystemDash = "sysDash", SystemDot = "sysDot",
        SystemDashDot = "sysDashDot", SystemDashDotDot = "sysDashDotDot",
    }
}

impl DashKind {
    /// The lengths of the dashes and the gaps, in widths of the line (20.1.10.49).
    pub fn pattern(self) -> &'static [f64] {
        match self {
            DashKind::Solid => &[],
            DashKind::Dot => &[1.0, 3.0],
            DashKind::Dash => &[4.0, 3.0],
            DashKind::LongDash => &[8.0, 3.0],
            DashKind::DashDot => &[4.0, 3.0, 1.0, 3.0],
            DashKind::LongDashDot => &[8.0, 3.0, 1.0, 3.0],
            DashKind::LongDashDotDot => &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0],
            DashKind::SystemDash => &[3.0, 1.0],
            DashKind::SystemDot => &[1.0, 1.0],
            DashKind::SystemDashDot => &[3.0, 1.0, 1.0, 1.0],
            DashKind::SystemDashDotDot => &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LineDash {
    Preset(DashKind),
    /// Pairs of a dash and the gap after it, in thousandths of a percent of the width.
    Custom(Vec<(i32, i32)>),
}

impl LineDash {
    /// The lengths of the dashes and the gaps, in widths of the line.
    pub fn pattern(&self) -> Vec<f64> {
        match self {
            LineDash::Preset(kind) => kind.pattern().to_vec(),
            LineDash::Custom(pairs) => {
                pairs.iter().flat_map(|(dash, gap)| [dash, gap]).map(|part| f64::from(*part) / 100_000.0).collect()
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineJoin {
    Round,
    Bevel,
    /// With the limit in thousandths of a percent, when there is one.
    Miter(Option<i32>),
}

named_enum! {
    pub enum ArrowKind {
        None = "none", Triangle = "triangle", Stealth = "stealth", Diamond = "diamond", Oval = "oval", Arrow = "arrow",
    }
}

named_enum! {
    pub enum ArrowSize { Small = "sm", Medium = "med", Large = "lg" }
}

impl ArrowSize {
    /// The size in widths of the line.
    pub fn factor(self) -> f64 {
        match self {
            ArrowSize::Small => 2.0,
            ArrowSize::Medium => 3.0,
            ArrowSize::Large => 5.0,
        }
    }
}

/// The end of a line (`a:headEnd`, `a:tailEnd`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineEnd {
    pub kind: ArrowKind,
    pub width: ArrowSize,
    pub length: ArrowSize,
}

impl LineEnd {
    pub fn new(kind: ArrowKind) -> Self {
        Self { kind, width: ArrowSize::Medium, length: ArrowSize::Medium }
    }

    fn read(element: &Element) -> Self {
        Self {
            kind: element.named("type").unwrap_or(ArrowKind::None),
            width: element.named("w").unwrap_or(ArrowSize::Medium),
            length: element.named("len").unwrap_or(ArrowSize::Medium),
        }
    }

    fn write(self, local: &str) -> Element {
        let element = a(local).with_attr("type", self.kind.name());
        if self.kind == ArrowKind::None {
            return element;
        }
        element.with_attr("w", self.width.name()).with_attr("len", self.length.name())
    }
}

/// `a:ln`. What is `None` comes from the style of the shape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// In EMU.
    pub width: Option<i64>,
    pub cap: Option<LineCap>,
    pub compound: Option<CompoundLine>,
    pub alignment: Option<PenAlignment>,
    pub fill: Option<Fill>,
    pub dash: Option<LineDash>,
    pub join: Option<LineJoin>,
    pub head: Option<LineEnd>,
    pub tail: Option<LineEnd>,
    pub extensions: Option<Arc<Element>>,
}

impl Line {
    /// The width of a line that does not say one: 0.75 points.
    pub const DEFAULT_WIDTH: i64 = 9_525;

    pub fn solid(color: DrawingColor, width: i64) -> Self {
        Self { width: Some(width), fill: Some(Fill::Solid(color)), ..Self::default() }
    }

    pub fn none() -> Self {
        Self { fill: Some(Fill::None), ..Self::default() }
    }

    pub fn read(element: &Element) -> Self {
        let mut line = Self {
            width: element.emu("w"),
            cap: element.named("cap"),
            compound: element.named("cmpd"),
            alignment: element.named("algn"),
            extensions: element.extensions(),
            ..Self::default()
        };
        for child in element.elements() {
            match &*child.local {
                "prstDash" => line.dash = child.named("val").map(LineDash::Preset),
                "custDash" => {
                    let part = |stop: &Element, name| stop.percent(name).unwrap_or(0);
                    line.dash = Some(LineDash::Custom(
                        child.elements().map(|stop| (part(stop, "d"), part(stop, "sp"))).collect(),
                    ));
                }
                "round" => line.join = Some(LineJoin::Round),
                "bevel" => line.join = Some(LineJoin::Bevel),
                "miter" => line.join = Some(LineJoin::Miter(child.percent("lim"))),
                "headEnd" => line.head = Some(LineEnd::read(child)),
                "tailEnd" => line.tail = Some(LineEnd::read(child)),
                _ => line.fill = line.fill.take().or_else(|| Fill::read(child)),
            }
        }
        line
    }

    /// Writes the line as an element of a name: `a:ln`, or a border of a table cell.
    pub fn write(&self, local: &str) -> Element {
        let mut element = a(local);
        element.put("w", self.width);
        element.put_named("cap", self.cap);
        element.put_named("cmpd", self.compound);
        element.put_named("algn", self.alignment);
        element.push_some(self.fill.as_ref().map(Fill::write));
        element.push_some(self.dash.as_ref().map(|dash| {
            match dash {
                LineDash::Preset(kind) => a("prstDash").with_attr("val", kind.name()),
                LineDash::Custom(pairs) => a("custDash").with_children(
                    pairs
                        .iter()
                        .map(|(dash, gap)| a("ds").with_attr("d", dash.to_string()).with_attr("sp", gap.to_string())),
                ),
            }
        }));
        element.push_some(self.join.map(|join| match join {
            LineJoin::Round => a("round"),
            LineJoin::Bevel => a("bevel"),
            LineJoin::Miter(limit) => {
                let mut element = a("miter");
                element.put("lim", limit);
                element
            }
        }));
        element.push_some(self.head.map(|end| end.write("headEnd")));
        element.push_some(self.tail.map(|end| end.write("tailEnd")));
        element.push_some(self.extensions.as_deref().cloned());
        element
    }

    /// Takes from `base` what this line does not say.
    pub fn inherit(&mut self, base: &Line) {
        fn take<T: Clone>(own: &mut Option<T>, base: &Option<T>) {
            if own.is_none() {
                own.clone_from(base);
            }
        }
        take(&mut self.width, &base.width);
        take(&mut self.cap, &base.cap);
        take(&mut self.compound, &base.compound);
        take(&mut self.alignment, &base.alignment);
        take(&mut self.fill, &base.fill);
        take(&mut self.dash, &base.dash);
        take(&mut self.join, &base.join);
        take(&mut self.head, &base.head);
        take(&mut self.tail, &base.tail);
    }

    /// Whether anything of the line is drawn.
    pub fn is_visible(&self) -> bool {
        self.fill.as_ref().is_some_and(|fill| *fill != Fill::None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;

    #[test]
    fn a_line_is_written_as_it_was_read() {
        let element = parse(
            r#"<a:ln w="38100" cap="rnd" cmpd="dbl" algn="ctr"><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill><a:custDash><a:ds d="300000" sp="100000"/></a:custDash><a:miter lim="800000"/><a:headEnd type="triangle" w="lg" len="sm"/><a:tailEnd type="none"/></a:ln>"#,
        );
        let line = Line::read(&element);
        assert_eq!(line.write("ln"), element);
        assert_eq!(line.dash.unwrap().pattern(), [3.0, 1.0]);
    }

    #[test]
    fn a_line_takes_from_its_style_what_it_does_not_say() {
        let style = Line { cap: Some(LineCap::Flat), ..Line::solid(DrawingColor::rgb(1), 12_700) };
        let mut line = Line { width: Some(100), ..Line::default() };
        line.inherit(&style);
        assert_eq!((line.width, line.cap, line.fill), (Some(100), Some(LineCap::Flat), style.fill));
    }
}
