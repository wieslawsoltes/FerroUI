//! Fills: solid colors, gradients, patterns and pictures (ECMA-376 Part 1, 20.1.8).

use crate::color::{ColorContext, DrawingColor, Rgba};
use crate::picture::{PictureFill, PictureMode};
use crate::xml::{a, named_enum, ElementExt, Named};
use ferroui_openxml::{Element, Ns};

/// The elements of a fill.
pub const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];

/// How an area is painted.
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    None,
    Solid(DrawingColor),
    Gradient(Box<GradientFill>),
    Picture(Box<PictureFill>),
    Pattern(Box<PatternFill>),
    /// The fill of the group the shape is in.
    Group,
}

impl Fill {
    /// The fill of a fill element.
    pub fn read(element: &Element) -> Option<Self> {
        Some(match &*element.local {
            "noFill" => Fill::None,
            // Without a color the fill is there and shows nothing.
            "solidFill" => DrawingColor::find(element).map_or(Fill::None, Fill::Solid),
            "gradFill" => Fill::Gradient(Box::new(GradientFill::read(element))),
            "blipFill" => {
                let mut picture = PictureFill::read(element);
                // A picture that does not say how it covers a shape is repeated, unlike one that is a shape.
                picture.mode.get_or_insert(PictureMode::REPEATED);
                Fill::Picture(Box::new(picture))
            }
            "pattFill" => Fill::Pattern(Box::new(PatternFill::read(element))),
            "grpFill" => Fill::Group,
            _ => return None,
        })
    }

    /// The fill inside an element such as `p:spPr`, `a:ln` or `a:rPr`.
    pub fn find(parent: &Element) -> Option<Self> {
        parent.elements().find_map(Self::read)
    }

    /// The fill with each of its colors through a function. The ones of a picture stay.
    pub(crate) fn with_colors(&self, colors: &ColorContext<'_>, change: impl Fn(Rgba) -> Rgba) -> Self {
        let change = |color: &DrawingColor| DrawingColor::from(change(color.resolve(colors)));
        match self {
            Fill::Solid(color) => Fill::Solid(change(color)),
            Fill::Gradient(gradient) => {
                let stops = gradient.stops.iter();
                let stops = stops.map(|stop| GradientStop { color: change(&stop.color), ..*stop }).collect();
                Fill::Gradient(Box::new(GradientFill { stops, ..(**gradient).clone() }))
            }
            Fill::Pattern(pattern) => Fill::Pattern(Box::new(PatternFill {
                foreground: change(&pattern.foreground),
                background: change(&pattern.background),
                kind: pattern.kind,
            })),
            fill => fill.clone(),
        }
    }

    pub fn write(&self) -> Element {
        match self {
            Fill::None => a("noFill"),
            Fill::Solid(color) => color.write_in(Ns::A, "solidFill"),
            Fill::Gradient(gradient) => gradient.write(),
            Fill::Picture(picture) => picture.write(Ns::A),
            Fill::Pattern(pattern) => pattern.write(),
            Fill::Group => a("grpFill"),
        }
    }
}

/// A color at a place along a gradient.
#[derive(Clone, Debug, PartialEq)]
pub struct GradientStop {
    /// In thousandths of a percent.
    pub position: i32,
    pub color: DrawingColor,
}

named_enum! {
    /// The outline that the colors of a path gradient follow.
    pub enum GradientPath { Shape = "shape", Circle = "circle", Rectangle = "rect" }
}

/// The direction of a gradient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GradientKind {
    /// Along a line, at an angle in 60,000ths of a degree. A scaled angle is the one of a square
    /// that is then stretched to the shape.
    Linear { angle: i32, is_scaled: bool },
    /// From the outline to a rectangle inside it.
    Path { path: GradientPath, fill_to: RelativeInsets },
}

named_enum! {
    /// How tiles alternate.
    pub enum TileFlip { None = "none", Horizontal = "x", Vertical = "y", Both = "xy" }
}

/// The distances from the sides of a rectangle, in thousandths of a percent of its size
/// (`CT_RelativeRect`). A negative one is outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RelativeInsets {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RelativeInsets {
    pub const ZERO: RelativeInsets = RelativeInsets { left: 0, top: 0, right: 0, bottom: 0 };

    pub fn read(element: &Element) -> Self {
        let side = |name| element.percent(name).unwrap_or(0);
        Self { left: side("l"), top: side("t"), right: side("r"), bottom: side("b") }
    }

    pub fn write(self, local: &str) -> Element {
        let mut element = a(local);
        for (name, side) in [("l", self.left), ("t", self.top), ("r", self.right), ("b", self.bottom)] {
            element.put(name, (side != 0).then_some(side));
        }
        element
    }

    /// The rectangle inside `outer`.
    pub fn within(self, outer: ferroui_geometry::Rect) -> ferroui_geometry::Rect {
        let part = |value: i32, size: f64| f64::from(value) / 100_000.0 * size;
        let (left, top) = (part(self.left, outer.width), part(self.top, outer.height));
        ferroui_geometry::Rect::new(
            outer.x + left,
            outer.y + top,
            outer.width - left - part(self.right, outer.width),
            outer.height - top - part(self.bottom, outer.height),
        )
    }
}

/// `a:gradFill`.
#[derive(Clone, Debug, PartialEq)]
pub struct GradientFill {
    /// In the order of the document, which is not always the order of the positions.
    pub stops: Vec<GradientStop>,
    pub kind: GradientKind,
    pub flip: TileFlip,
    pub rotates_with_shape: Option<bool>,
    /// The part of the shape that one tile covers.
    pub tile: RelativeInsets,
}

impl GradientFill {
    /// A gradient along a line, with the colors in even steps.
    pub fn linear(angle_degrees: f64, colors: impl IntoIterator<Item = DrawingColor>) -> Self {
        let colors: Vec<_> = colors.into_iter().collect();
        let last = colors.len().saturating_sub(1).max(1) as i32;
        let stops = colors
            .into_iter()
            .enumerate()
            .map(|(index, color)| GradientStop { position: index as i32 * 100_000 / last, color })
            .collect();
        Self {
            stops,
            kind: GradientKind::Linear { angle: (angle_degrees * 60_000.0).round() as i32, is_scaled: false },
            flip: TileFlip::None,
            rotates_with_shape: Some(true),
            tile: RelativeInsets::ZERO,
        }
    }

    pub fn read(element: &Element) -> Self {
        let stops = element
            .child_local("gsLst")
            .into_iter()
            .flat_map(Element::elements)
            .filter_map(|stop| Some(GradientStop { position: stop.percent("pos")?, color: DrawingColor::find(stop)? }))
            .collect();
        let kind = if let Some(path) = element.child_local("path") {
            GradientKind::Path {
                path: path.named("path").unwrap_or(GradientPath::Shape),
                fill_to: path.child_local("fillToRect").map_or(RelativeInsets::ZERO, RelativeInsets::read),
            }
        } else {
            let linear = element.child_local("lin");
            GradientKind::Linear {
                angle: linear.and_then(|linear| linear.int("ang")).unwrap_or(0),
                is_scaled: linear.and_then(|linear| linear.flag("scaled")).unwrap_or(false),
            }
        };
        Self {
            stops,
            kind,
            flip: element.named("flip").unwrap_or(TileFlip::None),
            rotates_with_shape: element.flag("rotWithShape"),
            tile: element.child_local("tileRect").map_or(RelativeInsets::ZERO, RelativeInsets::read),
        }
    }

    pub fn write(&self) -> Element {
        let mut element = a("gradFill");
        element.put_named("flip", (self.flip != TileFlip::None).then_some(self.flip));
        element.put_flag("rotWithShape", self.rotates_with_shape);
        if !self.stops.is_empty() {
            let stop = |stop: &GradientStop| {
                a("gs").with_attr("pos", stop.position.to_string()).with_child(stop.color.write())
            };
            element.push(a("gsLst").with_children(self.stops.iter().map(stop)));
        }
        element.push(match self.kind {
            GradientKind::Linear { angle, is_scaled } => {
                a("lin").with_attr("ang", angle.to_string()).with_attr("scaled", if is_scaled { "1" } else { "0" })
            }
            GradientKind::Path { path, fill_to } => {
                a("path").with_attr("path", path.name()).with_child(fill_to.write("fillToRect"))
            }
        });
        if self.tile != RelativeInsets::ZERO {
            element.push(self.tile.write("tileRect"));
        }
        element
    }
}

named_enum! {
    /// The preset patterns (`ST_PresetPatternVal`).
    pub enum PatternKind {
        Percent5 = "pct5", Percent10 = "pct10", Percent20 = "pct20", Percent25 = "pct25", Percent30 = "pct30",
        Percent40 = "pct40", Percent50 = "pct50", Percent60 = "pct60", Percent70 = "pct70", Percent75 = "pct75",
        Percent80 = "pct80", Percent90 = "pct90",
        Horizontal = "horz", Vertical = "vert", LightHorizontal = "ltHorz", LightVertical = "ltVert",
        DarkHorizontal = "dkHorz", DarkVertical = "dkVert", NarrowHorizontal = "narHorz", NarrowVertical = "narVert",
        DashedHorizontal = "dashHorz", DashedVertical = "dashVert",
        Cross = "cross", DownwardDiagonal = "dnDiag", UpwardDiagonal = "upDiag",
        LightDownwardDiagonal = "ltDnDiag", LightUpwardDiagonal = "ltUpDiag",
        DarkDownwardDiagonal = "dkDnDiag", DarkUpwardDiagonal = "dkUpDiag",
        WideDownwardDiagonal = "wdDnDiag", WideUpwardDiagonal = "wdUpDiag",
        DashedDownwardDiagonal = "dashDnDiag", DashedUpwardDiagonal = "dashUpDiag", DiagonalCross = "diagCross",
        SmallCheckerboard = "smCheck", LargeCheckerboard = "lgCheck", SmallGrid = "smGrid", LargeGrid = "lgGrid",
        DottedGrid = "dotGrid", SmallConfetti = "smConfetti", LargeConfetti = "lgConfetti",
        HorizontalBrick = "horzBrick", DiagonalBrick = "diagBrick", SolidDiamond = "solidDmnd",
        OpenDiamond = "openDmnd", DottedDiamond = "dotDmnd", Plaid = "plaid", Sphere = "sphere", Weave = "weave",
        Divot = "divot", Shingle = "shingle", Wave = "wave", Trellis = "trellis", ZigZag = "zigZag",
    }
}

impl PatternKind {
    /// The 8 rows of the pattern from the top, 8 pixels each from the highest bit: a set bit is
    /// the foreground color.
    pub fn rows(self) -> [u8; 8] {
        use PatternKind::*;
        match self {
            Percent5 => [0x80, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00],
            Percent10 => [0x80, 0x00, 0x08, 0x00, 0x80, 0x00, 0x08, 0x00],
            Percent20 => [0x88, 0x00, 0x22, 0x00, 0x88, 0x00, 0x22, 0x00],
            Percent25 => [0x88, 0x22, 0x88, 0x22, 0x88, 0x22, 0x88, 0x22],
            Percent30 => [0xAA, 0x44, 0xAA, 0x11, 0xAA, 0x44, 0xAA, 0x11],
            Percent40 => [0xAA, 0x55, 0xAA, 0x51, 0xAA, 0x55, 0xAA, 0x15],
            Percent50 => [0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55],
            Percent60 => [0x55, 0xBB, 0x55, 0xEE, 0x55, 0xBB, 0x55, 0xEE],
            Percent70 => [0x77, 0xDD, 0x77, 0xDD, 0x77, 0xDD, 0x77, 0xDD],
            Percent75 => [0x77, 0xFF, 0xDD, 0xFF, 0x77, 0xFF, 0xDD, 0xFF],
            Percent80 => [0xEF, 0xFF, 0xFE, 0xFF, 0xEF, 0xFF, 0xFE, 0xFF],
            Percent90 => [0xFF, 0xFF, 0xFF, 0xF7, 0xFF, 0xFF, 0xFF, 0x7F],
            Horizontal => [0xFF, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
            Vertical => [0x80; 8],
            LightHorizontal => [0xFF, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00],
            LightVertical => [0x88; 8],
            DarkHorizontal => [0xFF, 0xFF, 0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00],
            DarkVertical => [0xCC; 8],
            NarrowHorizontal => [0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00],
            NarrowVertical => [0xAA; 8],
            DashedHorizontal => [0xF0, 0x00, 0x00, 0x00, 0x0F, 0x00, 0x00, 0x00],
            DashedVertical => [0x80, 0x80, 0x80, 0x80, 0x08, 0x08, 0x08, 0x08],
            Cross => [0xFF, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80],
            DownwardDiagonal => [0x80, 0x40, 0x20, 0x10, 0x08, 0x04, 0x02, 0x01],
            UpwardDiagonal => [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80],
            LightDownwardDiagonal => [0x88, 0x44, 0x22, 0x11, 0x88, 0x44, 0x22, 0x11],
            LightUpwardDiagonal => [0x11, 0x22, 0x44, 0x88, 0x11, 0x22, 0x44, 0x88],
            DarkDownwardDiagonal => [0xCC, 0x66, 0x33, 0x99, 0xCC, 0x66, 0x33, 0x99],
            DarkUpwardDiagonal => [0x33, 0x66, 0xCC, 0x99, 0x33, 0x66, 0xCC, 0x99],
            WideDownwardDiagonal => [0xC1, 0xE0, 0x70, 0x38, 0x1C, 0x0E, 0x07, 0x83],
            WideUpwardDiagonal => [0x83, 0x07, 0x0E, 0x1C, 0x38, 0x70, 0xE0, 0xC1],
            DashedDownwardDiagonal => [0x00, 0x00, 0x88, 0x44, 0x22, 0x11, 0x00, 0x00],
            DashedUpwardDiagonal => [0x00, 0x00, 0x11, 0x22, 0x44, 0x88, 0x00, 0x00],
            DiagonalCross => [0x81, 0x42, 0x24, 0x18, 0x18, 0x24, 0x42, 0x81],
            SmallCheckerboard => [0x99, 0x66, 0x66, 0x99, 0x99, 0x66, 0x66, 0x99],
            LargeCheckerboard => [0xF0, 0xF0, 0xF0, 0xF0, 0x0F, 0x0F, 0x0F, 0x0F],
            SmallGrid => [0xFF, 0x88, 0x88, 0x88, 0xFF, 0x88, 0x88, 0x88],
            LargeGrid => [0xFF, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80],
            DottedGrid => [0xAA, 0x00, 0x80, 0x00, 0x80, 0x00, 0x80, 0x00],
            SmallConfetti => [0x80, 0x08, 0x40, 0x02, 0x10, 0x01, 0x20, 0x04],
            LargeConfetti => [0xB1, 0x30, 0x03, 0x1B, 0xD8, 0xC0, 0x0C, 0x8D],
            HorizontalBrick => [0xFF, 0x80, 0x80, 0x80, 0xFF, 0x08, 0x08, 0x08],
            DiagonalBrick => [0x01, 0x02, 0x04, 0x08, 0x18, 0x24, 0x42, 0x81],
            SolidDiamond => [0x10, 0x38, 0x7C, 0xFE, 0x7C, 0x38, 0x10, 0x00],
            OpenDiamond => [0x82, 0x44, 0x28, 0x10, 0x28, 0x44, 0x82, 0x01],
            DottedDiamond => [0x80, 0x00, 0x22, 0x00, 0x08, 0x00, 0x22, 0x00],
            Plaid => [0xAA, 0x55, 0xAA, 0x55, 0xF0, 0xF0, 0xF0, 0xF0],
            Sphere => [0x77, 0x98, 0xF8, 0xF8, 0x77, 0x89, 0x8F, 0x8F],
            Weave => [0x88, 0x54, 0x22, 0x45, 0x88, 0x14, 0x22, 0x51],
            Divot => [0x00, 0x10, 0x08, 0x10, 0x00, 0x80, 0x01, 0x80],
            Shingle => [0x03, 0x84, 0x48, 0x30, 0x0C, 0x02, 0x01, 0x01],
            Wave => [0x00, 0x18, 0x25, 0xC0, 0x00, 0x18, 0x25, 0xC0],
            Trellis => [0xFF, 0x66, 0xFF, 0x99, 0xFF, 0x66, 0xFF, 0x99],
            ZigZag => [0x81, 0x42, 0x24, 0x18, 0x81, 0x42, 0x24, 0x18],
        }
    }
}

/// `a:pattFill`.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternFill {
    pub kind: PatternKind,
    pub foreground: DrawingColor,
    pub background: DrawingColor,
}

impl PatternFill {
    pub fn read(element: &Element) -> Self {
        let color = |name, default| {
            element.child_local(name).and_then(DrawingColor::find).unwrap_or_else(|| DrawingColor::rgb(default))
        };
        Self {
            kind: element.named("prst").unwrap_or(PatternKind::Percent5),
            foreground: color("fgClr", 0x00_0000),
            background: color("bgClr", 0xFF_FFFF),
        }
    }

    pub fn write(&self) -> Element {
        a("pattFill")
            .with_attr("prst", self.kind.name())
            .with_child(self.foreground.write_in(Ns::A, "fgClr"))
            .with_child(self.background.write_in(Ns::A, "bgClr"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;

    #[test]
    fn every_fill_is_written_as_it_was_read() {
        for text in [
            r#"<a:noFill/>"#,
            r#"<a:solidFill><a:schemeClr val="accent1"><a:lumMod val="75000"/><a:alpha val="40000"/></a:schemeClr></a:solidFill>"#,
            r#"<a:gradFill flip="xy" rotWithShape="1"><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:prstClr val="blue"/></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill>"#,
            r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:sysClr val="window" lastClr="FFFFFF"/></a:gs></a:gsLst><a:path path="circle"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path><a:tileRect r="-100000" b="-100000"/></a:gradFill>"#,
            r#"<a:gradFill rotWithShape="1"><a:lin ang="0" scaled="0"/></a:gradFill>"#,
            r#"<a:pattFill prst="ltUpDiag"><a:fgClr><a:srgbClr val="010203"/></a:fgClr><a:bgClr><a:srgbClr val="FFFFFF"/></a:bgClr></a:pattFill>"#,
            r#"<a:blipFill dpi="0" rotWithShape="1"><a:blip r:embed="rId2"><a:alphaModFix amt="50000"/></a:blip><a:srcRect l="10000" b="-5000"/><a:tile tx="0" ty="0" sx="100000" sy="100000" flip="none" algn="tl"/></a:blipFill>"#,
            r#"<a:grpFill/>"#,
        ] {
            let element = parse(text);
            let fill = Fill::read(&element).unwrap();
            assert_eq!(fill.write(), element, "{text}");
        }
    }

    #[test]
    fn a_pattern_of_a_higher_percentage_is_denser() {
        let mut last = 0;
        for (kind, name) in PatternKind::NAMES {
            let set: u32 = kind.rows().iter().map(|row| row.count_ones()).sum();
            assert!((1..64).contains(&set), "{name}");
            if name.starts_with("pct") {
                assert!(set > last, "{name} covers {set} of 64");
                last = set;
            }
        }
    }

    #[test]
    fn insets_give_the_rectangle_inside() {
        let insets = RelativeInsets { left: 25_000, top: 50_000, right: 25_000, bottom: -50_000 };
        let rect = insets.within(ferroui_geometry::Rect::new(10.0, 0.0, 100.0, 10.0));
        assert_eq!(rect, ferroui_geometry::Rect::new(35.0, 5.0, 50.0, 10.0));
    }
}
