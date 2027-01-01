//! The outlines of shapes in VML, the drawing language of older files.

use ferroui_drawingml::geometry::{PathCommand, PathFill, PresetShape, ShapeGeometry, ShapePath};
use ferroui_drawingml::properties::{Geometry, PresetGeometry};
use ferroui_drawingml::text::{Autofit, BodyProperties, TextAnchor, VerticalText};
use ferroui_geometry::{Point, Rect, Size};
use ferroui_openxml::{Element, Ns};
use ferroui_word_model::docx::VmlStyle;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// What a shape and its type say together: the shape comes first.
#[derive(Clone, Copy)]
pub(crate) struct Described<'a> {
    pub shape: &'a Element,
    pub base: Option<&'a Element>,
}

impl<'a> Described<'a> {
    fn both(self) -> impl Iterator<Item = &'a Element> {
        [Some(self.shape), self.base].into_iter().flatten()
    }

    pub fn attr(self, name: &str) -> Option<&'a str> {
        self.both().find_map(|element| element.attr(name))
    }

    /// An attribute of a child.
    pub fn part(self, child: &str, name: &str) -> Option<&'a str> {
        self.both()
            .filter_map(|element| element.child(Ns::V, child))
            .find_map(|part| {
                let found = part
                    .attributes
                    .iter()
                    .find(|attribute| &*attribute.local == name);
                found.map(|attribute| &*attribute.value)
            })
    }

    pub fn child(self, local: &str) -> Option<&'a Element> {
        self.both().find_map(|element| element.child(Ns::V, local))
    }
}

/// Whether a value of VML stands for yes.
pub(crate) fn is_on(value: Option<&str>, usual: bool) -> bool {
    value.map_or(usual, |value| matches!(value, "t" | "true" | "1" | "on"))
}

/// A number that is a fraction, or 65536ths of one with an `f` behind it, or percents.
pub(crate) fn fraction(value: &str) -> Option<f64> {
    let value = value.trim();
    if let Some(parts) = value.strip_suffix('f') {
        return Some(parts.parse::<f64>().ok()? / 65_536.0);
    }
    if let Some(percent) = value.strip_suffix('%') {
        return Some(percent.parse::<f64>().ok()? / 100.0);
    }
    value.parse().ok()
}

/// An angle in degrees; `fd` stands for 65536ths of them.
pub(crate) fn angle(value: &str) -> Option<f64> {
    match value.trim().strip_suffix("fd") {
        Some(parts) => Some(parts.parse::<f64>().ok()? / 65_536.0),
        None => value.trim().parse().ok(),
    }
}

/// The numbers of a list with commas or spaces; what is left out is `None`.
pub(crate) fn numbers(list: &str) -> Vec<Option<f64>> {
    let list = list.trim();
    if list.contains(',') {
        list.split(',')
            .map(|part| part.trim().parse().ok())
            .collect()
    } else {
        list.split_whitespace()
            .map(|part| part.parse().ok())
            .collect()
    }
}

/// Two numbers of a list.
pub(crate) fn pair(list: Option<&str>, usual: (f64, f64)) -> (f64, f64) {
    let list = list.map(numbers).unwrap_or_default();
    let at = |index: usize| list.get(index).copied().flatten();
    match list.is_empty() {
        true => usual,
        false => (at(0).unwrap_or(0.0), at(1).unwrap_or(0.0)),
    }
}

/// A length in pixels.
pub(crate) fn length(value: &str) -> Option<f64> {
    let value = value.trim();
    let digits = value
        .find(|char: char| char.is_ascii_alphabetic() || char == '%')
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(digits);
    let number: f64 = number.trim().parse().ok()?;
    Some(match unit {
        "pt" => number * 96.0 / 72.0,
        "in" => number * 96.0,
        "cm" => number * 96.0 / 2.54,
        "mm" => number * 9.6 / 2.54,
        "pc" | "pi" => number * 16.0,
        "px" | "" => number,
        "emu" => number / 9_525.0,
        _ => return None,
    })
}

/// What the formulas of a shape are calculated with.
struct Values {
    adjusts: Vec<f64>,
    formulas: Vec<f64>,
    size: (f64, f64),
    limits: (f64, f64),
    /// The size of the shape in pixels.
    pixels: Size,
}

impl Values {
    fn new(shape: Described<'_>, size: (f64, f64), pixels: Size) -> Self {
        let mut adjusts: Vec<f64> = Vec::new();
        for element in [shape.base, Some(shape.shape)].into_iter().flatten() {
            for (index, value) in element
                .attr("adj")
                .map(numbers)
                .unwrap_or_default()
                .into_iter()
                .enumerate()
            {
                if adjusts.len() <= index {
                    adjusts.push(0.0);
                }
                if let Some(value) = value {
                    adjusts[index] = value;
                }
            }
        }
        let limits = pair(shape.part("path", "limo"), (0.0, 0.0));
        let mut values = Self {
            adjusts,
            formulas: Vec::new(),
            size,
            limits,
            pixels,
        };
        let formulas = shape.child("formulas");
        for formula in formulas.into_iter().flat_map(Element::elements) {
            let value = values.formula(formula.attr("eqn").unwrap_or_default());
            values
                .formulas
                .push(if value.is_finite() { value } else { 0.0 });
        }
        values
    }

    fn operand(&self, name: &str) -> f64 {
        let at = |list: &[f64], index: &str| {
            index
                .parse::<usize>()
                .ok()
                .and_then(|index| list.get(index))
                .copied()
                .unwrap_or(0.0)
        };
        if let Some(index) = name.strip_prefix('@') {
            return at(&self.formulas, index);
        }
        if let Some(index) = name.strip_prefix('#') {
            return at(&self.adjusts, index);
        }
        let (width, height) = self.size;
        match name {
            "width" => width,
            "height" => height,
            "xcenter" => width / 2.0,
            "ycenter" => height / 2.0,
            "xlimo" => self.limits.0,
            "ylimo" => self.limits.1,
            "hasstroke" | "hasfill" | "pixellinewidth" | "pixelLineWidth" | "lineDrawn" => 1.0,
            "pixelwidth" | "pixelWidth" => self.pixels.width,
            "pixelheight" | "pixelHeight" => self.pixels.height,
            "emuwidth" | "emuWidth" => self.pixels.width * 9_525.0,
            "emuheight" | "emuHeight" => self.pixels.height * 9_525.0,
            "emuwidth2" | "emuWidth2" => self.pixels.width * 4_762.5,
            "emuheight2" | "emuHeight2" => self.pixels.height * 4_762.5,
            _ => name.parse().unwrap_or(0.0),
        }
    }

    fn formula(&self, formula: &str) -> f64 {
        let mut words = formula.split_whitespace();
        let name = words.next().unwrap_or_default();
        let mut next = || words.next().map_or(0.0, |word| self.operand(word));
        let (a, b, c) = (next(), next(), next());
        // Angles are 65536ths of a degree.
        let radians = |angle: f64| (angle / 65_536.0).to_radians();
        let degrees = |angle: f64| angle.to_degrees() * 65_536.0;
        match name {
            "sum" => a + b - c,
            "prod" | "product" => a * b / if c == 0.0 { 1.0 } else { c },
            "mid" => (a + b) / 2.0,
            "abs" => a.abs(),
            "min" => a.min(b),
            "max" => a.max(b),
            "if" => {
                if a > 0.0 {
                    b
                } else {
                    c
                }
            }
            "mod" => (a * a + b * b + c * c).sqrt(),
            "atan2" => degrees(b.atan2(a)),
            "sin" => a * radians(b).sin(),
            "cos" => a * radians(b).cos(),
            "tan" => a * radians(b).tan(),
            "cosatan2" => a * c.atan2(b).cos(),
            "sinatan2" => a * c.atan2(b).sin(),
            "sqrt" => a.max(0.0).sqrt(),
            "sumangle" => a + (b - c) * 65_536.0,
            "ellipse" => {
                c * (1.0 - (a / if b == 0.0 { 1.0 } else { b }).powi(2))
                    .max(0.0)
                    .sqrt()
            }
            _ => a,
        }
    }

    /// The numbers of a command. What is left out between commas is 0.
    fn arguments(&self, text: &str) -> Vec<f64> {
        let mut values = Vec::new();
        let (mut expected, mut listed) = (true, false);
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            if first == ',' {
                if expected {
                    values.push(0.0);
                }
                (expected, listed) = (true, true);
                rest = &rest[1..];
                continue;
            }
            if first.is_whitespace() {
                rest = &rest[first.len_utf8()..];
                continue;
            }
            let number = |char: char| char.is_ascii_digit() || char == '.';
            let end = rest[first.len_utf8()..]
                .find(|char| !number(char))
                .map_or(rest.len(), |end| end + first.len_utf8());
            values.push(self.operand(&rest[..end]));
            expected = false;
            rest = &rest[end..];
        }
        if expected && listed {
            values.push(0.0);
        }
        values
    }
}

/// An outline that is being drawn.
#[derive(Default)]
struct Pencil {
    commands: Vec<PathCommand>,
    at: Point,
    start: Point,
}

impl Pencil {
    fn move_to(&mut self, to: Point) {
        self.commands.push(PathCommand::MoveTo(to));
        (self.at, self.start) = (to, to);
    }

    fn line_to(&mut self, to: Point) {
        if self.commands.is_empty() {
            self.move_to(Point::new(0.0, 0.0));
        }
        self.commands.push(PathCommand::LineTo(to));
        self.at = to;
    }

    fn cubic_to(&mut self, a: Point, b: Point, to: Point) {
        if self.commands.is_empty() {
            self.move_to(Point::new(0.0, 0.0));
        }
        self.commands.push(PathCommand::CubicTo(a, b, to));
        self.at = to;
    }

    fn quadratic_to(&mut self, control: Point, to: Point) {
        let toward = |from: Point| {
            Point::new(
                from.x + (control.x - from.x) * 2.0 / 3.0,
                from.y + (control.y - from.y) * 2.0 / 3.0,
            )
        };
        self.cubic_to(toward(self.at), toward(to), to);
    }

    fn close(&mut self) {
        self.commands.push(PathCommand::Close);
        self.at = self.start;
    }

    /// A part of an ellipse, by parametric angles: clockwise where they grow.
    fn arc(&mut self, center: Point, radius: (f64, f64), start: f64, sweep: f64, moves: bool) {
        let point = |angle: f64| {
            Point::new(
                center.x + radius.0 * angle.cos(),
                center.y + radius.1 * angle.sin(),
            )
        };
        let first = point(start);
        if moves || self.commands.is_empty() {
            self.move_to(first);
        } else {
            self.line_to(first);
        }
        let steps = (sweep.abs() / FRAC_PI_2 - 1e-9).ceil().max(1.0);
        let step = sweep / steps;
        let reach = 4.0 / 3.0 * (step / 4.0).tan();
        let mut from = start;
        for _ in 0..steps as usize {
            let to = from + step;
            let (one, other) = (point(from), point(to));
            self.cubic_to(
                Point::new(
                    one.x - radius.0 * from.sin() * reach,
                    one.y + radius.1 * from.cos() * reach,
                ),
                Point::new(
                    other.x + radius.0 * to.sin() * reach,
                    other.y - radius.1 * to.cos() * reach,
                ),
                other,
            );
            from = to;
        }
    }
}

const TWO_LETTERS: [&str; 20] = [
    "nf", "ns", "ae", "al", "at", "ar", "wa", "wr", "qx", "qy", "qb", "ha", "hb", "hc", "hd", "he",
    "hf", "hg", "hh", "hi",
];

/// The outlines of a path, in the coordinates of the shape.
fn outlines(path: &str, values: &Values) -> Vec<ShapePath> {
    let mut done = Vec::new();
    let mut pencil = Pencil::default();
    let (mut filled, mut stroked) = (true, true);
    let mut rest = path;
    let mut finish = |pencil: &mut Pencil, filled: &mut bool, stroked: &mut bool| {
        let commands = std::mem::take(&mut pencil.commands);
        if !commands.is_empty() {
            done.push(ShapePath {
                commands,
                fill: if *filled {
                    PathFill::Normal
                } else {
                    PathFill::None
                },
                is_stroked: *stroked,
                is_extrusion_allowed: true,
            });
        }
        *pencil = Pencil::default();
        (*filled, *stroked) = (true, true);
    };
    while let Some(start) = rest.find(|char: char| char.is_ascii_alphabetic()) {
        rest = &rest[start..];
        let known = rest.get(..2).filter(|name| TWO_LETTERS.contains(name));
        let name = known.unwrap_or(&rest[..1]);
        rest = &rest[name.len()..];
        let end = rest
            .find(|char: char| char.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let numbers = values.arguments(&rest[..end]);
        rest = &rest[end..];
        let points: Vec<Point> = numbers
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| Point::new(pair[0], pair[1]))
            .collect();
        let from = |base: Point, point: Point| Point::new(base.x + point.x, base.y + point.y);
        match name {
            "m" => points.iter().for_each(|point| pencil.move_to(*point)),
            "t" => points
                .iter()
                .for_each(|point| pencil.move_to(from(pencil.at, *point))),
            "l" => points.iter().for_each(|point| pencil.line_to(*point)),
            "r" => points
                .iter()
                .for_each(|point| pencil.line_to(from(pencil.at, *point))),
            "c" => points
                .as_chunks::<3>()
                .0
                .iter()
                .for_each(|curve| pencil.cubic_to(curve[0], curve[1], curve[2])),
            "v" => points.as_chunks::<3>().0.iter().for_each(|curve| {
                let base = pencil.at;
                pencil.cubic_to(
                    from(base, curve[0]),
                    from(base, curve[1]),
                    from(base, curve[2]),
                );
            }),
            "x" => pencil.close(),
            "e" => finish(&mut pencil, &mut filled, &mut stroked),
            "nf" => filled = false,
            "ns" => stroked = false,
            "ae" | "al" => {
                for arc in numbers.as_chunks::<6>().0 {
                    let angle = |value: f64| (value / 65_536.0).to_radians();
                    let radius = (arc[2], arc[3]);
                    // The angles of VML grow against the clock.
                    pencil.arc(
                        Point::new(arc[0], arc[1]),
                        radius,
                        -angle(arc[4]),
                        -angle(arc[5]),
                        name == "al",
                    );
                }
            }
            "at" | "ar" | "wa" | "wr" => {
                for arc in numbers.as_chunks::<8>().0 {
                    let center = Point::new((arc[0] + arc[2]) / 2.0, (arc[1] + arc[3]) / 2.0);
                    let radius = ((arc[2] - arc[0]).abs() / 2.0, (arc[3] - arc[1]).abs() / 2.0);
                    let angle = |x: f64, y: f64| {
                        ((y - center.y) / radius.1.max(1e-9))
                            .atan2((x - center.x) / radius.0.max(1e-9))
                    };
                    let (start, end) = (angle(arc[4], arc[5]), angle(arc[6], arc[7]));
                    let clockwise = name.starts_with('w');
                    let mut sweep = (end - start) % TAU;
                    if clockwise && sweep <= 1e-9 {
                        sweep += TAU;
                    } else if !clockwise && sweep >= -1e-9 {
                        sweep -= TAU;
                    }
                    pencil.arc(center, radius, start, sweep, matches!(name, "ar" | "wr"));
                }
            }
            "qx" | "qy" => {
                let mut level = name == "qx";
                for to in &points {
                    let from = pencil.at;
                    const REACH: f64 = 0.552_284_75;
                    let (dx, dy) = ((to.x - from.x) * REACH, (to.y - from.y) * REACH);
                    let (a, b) = match level {
                        true => (Point::new(from.x + dx, from.y), Point::new(to.x, to.y - dy)),
                        false => (Point::new(from.x, from.y + dy), Point::new(to.x - dx, to.y)),
                    };
                    pencil.cubic_to(a, b, *to);
                    level = !level;
                }
            }
            "qb" => {
                let Some((last, controls)) = points.split_last() else {
                    continue;
                };
                for (index, control) in controls.iter().enumerate() {
                    let to = match controls.get(index + 1) {
                        Some(next) => {
                            Point::new((control.x + next.x) / 2.0, (control.y + next.y) / 2.0)
                        }
                        None => *last,
                    };
                    pencil.quadratic_to(*control, to);
                }
            }
            _ => {}
        }
    }
    finish(&mut pencil, &mut filled, &mut stroked);
    done
}

/// The shape of DrawingML for a number of `o:spt`.
pub(crate) fn preset_name(number: u32) -> &'static str {
    const NAMES: [&str; 203] = [
        "rect",
        "rect",
        "roundRect",
        "ellipse",
        "diamond",
        "triangle",
        "rtTriangle",
        "parallelogram",
        "trapezoid",
        "hexagon",
        "octagon",
        "plus",
        "star5",
        "rightArrow",
        "rightArrow",
        "homePlate",
        "cube",
        "wedgeRoundRectCallout",
        "star16",
        "arc",
        "line",
        "plaque",
        "can",
        "donut",
        "rect",
        "rect",
        "rect",
        "rect",
        "rect",
        "rect",
        "rect",
        "rect",
        "straightConnector1",
        "bentConnector2",
        "bentConnector3",
        "bentConnector4",
        "bentConnector5",
        "curvedConnector2",
        "curvedConnector3",
        "curvedConnector4",
        "curvedConnector5",
        "callout1",
        "callout2",
        "callout3",
        "accentCallout1",
        "accentCallout2",
        "accentCallout3",
        "borderCallout1",
        "borderCallout2",
        "borderCallout3",
        "accentBorderCallout1",
        "accentBorderCallout2",
        "accentBorderCallout3",
        "ribbon",
        "ribbon2",
        "chevron",
        "pentagon",
        "noSmoking",
        "star8",
        "star16",
        "star32",
        "wedgeRectCallout",
        "wedgeRoundRectCallout",
        "wedgeEllipseCallout",
        "wave",
        "foldedCorner",
        "leftArrow",
        "downArrow",
        "upArrow",
        "leftRightArrow",
        "upDownArrow",
        "irregularSeal1",
        "irregularSeal2",
        "lightningBolt",
        "heart",
        "rect",
        "quadArrow",
        "leftArrowCallout",
        "rightArrowCallout",
        "upArrowCallout",
        "downArrowCallout",
        "leftRightArrowCallout",
        "upDownArrowCallout",
        "quadArrowCallout",
        "bevel",
        "leftBracket",
        "rightBracket",
        "leftBrace",
        "rightBrace",
        "leftUpArrow",
        "bentUpArrow",
        "bentArrow",
        "star24",
        "stripedRightArrow",
        "notchedRightArrow",
        "blockArc",
        "smileyFace",
        "verticalScroll",
        "horizontalScroll",
        "circularArrow",
        "circularArrow",
        "uturnArrow",
        "curvedRightArrow",
        "curvedLeftArrow",
        "curvedUpArrow",
        "curvedDownArrow",
        "cloudCallout",
        "ellipseRibbon",
        "ellipseRibbon2",
        "flowChartProcess",
        "flowChartDecision",
        "flowChartInputOutput",
        "flowChartPredefinedProcess",
        "flowChartInternalStorage",
        "flowChartDocument",
        "flowChartMultidocument",
        "flowChartTerminator",
        "flowChartPreparation",
        "flowChartManualInput",
        "flowChartManualOperation",
        "flowChartConnector",
        "flowChartPunchedCard",
        "flowChartPunchedTape",
        "flowChartSummingJunction",
        "flowChartOr",
        "flowChartCollate",
        "flowChartSort",
        "flowChartExtract",
        "flowChartMerge",
        "flowChartOfflineStorage",
        "flowChartOnlineStorage",
        "flowChartMagneticTape",
        "flowChartMagneticDisk",
        "flowChartMagneticDrum",
        "flowChartDisplay",
        "flowChartDelay",
        "textPlain",
        "textStop",
        "textTriangle",
        "textTriangleInverted",
        "textChevron",
        "textChevronInverted",
        "textRingInside",
        "textRingOutside",
        "textArchUp",
        "textArchDown",
        "textCircle",
        "textButton",
        "textArchUpPour",
        "textArchDownPour",
        "textCirclePour",
        "textButtonPour",
        "textCurveUp",
        "textCurveDown",
        "textCascadeUp",
        "textCascadeDown",
        "textWave1",
        "textWave2",
        "textDoubleWave1",
        "textWave4",
        "textInflate",
        "textDeflate",
        "textInflateBottom",
        "textDeflateBottom",
        "textInflateTop",
        "textDeflateTop",
        "textDeflateInflate",
        "textDeflateInflateDeflate",
        "textFadeRight",
        "textFadeLeft",
        "textFadeUp",
        "textFadeDown",
        "textSlantUp",
        "textSlantDown",
        "textCanUp",
        "textCanDown",
        "flowChartAlternateProcess",
        "flowChartOffpageConnector",
        "callout1",
        "accentCallout1",
        "borderCallout1",
        "accentBorderCallout1",
        "leftRightUpArrow",
        "sun",
        "moon",
        "bracketPair",
        "bracePair",
        "star4",
        "doubleWave",
        "actionButtonBlank",
        "actionButtonHome",
        "actionButtonHelp",
        "actionButtonInformation",
        "actionButtonForwardNext",
        "actionButtonBackPrevious",
        "actionButtonEnd",
        "actionButtonBeginning",
        "actionButtonReturn",
        "actionButtonDocument",
        "actionButtonSound",
        "actionButtonMovie",
        "rect",
        "rect",
    ];
    NAMES.get(number as usize).copied().unwrap_or("rect")
}

/// The number of a shape type: `o:spt`, or the one in its name.
pub(crate) fn type_number(shape: Described<'_>) -> Option<u32> {
    let number = |element: &Element| {
        element
            .attr_ns(Ns::O, "spt")
            .and_then(|number| number.parse::<f64>().ok())
    };
    if let Some(number) = shape.both().find_map(number) {
        return Some(number as u32);
    }
    shape.shape.attr("type")?.rsplit_once("_t")?.1.parse().ok()
}

fn scaled(mut paths: Vec<ShapePath>, origin: (f64, f64), scale: (f64, f64)) -> Vec<ShapePath> {
    for path in &mut paths {
        *path = path.map(|point| {
            Point::new(
                (point.x - origin.0) * scale.0,
                (point.y - origin.1) * scale.1,
            )
        });
    }
    paths
}

fn simple(commands: Vec<PathCommand>, filled: bool, size: Size) -> ShapeGeometry {
    let fill = if filled {
        PathFill::Normal
    } else {
        PathFill::None
    };
    ShapeGeometry {
        paths: vec![ShapePath {
            commands,
            fill,
            is_stroked: true,
            is_extrusion_allowed: true,
        }],
        text_rectangle: Rect::new(0.0, 0.0, size.width, size.height),
        ..ShapeGeometry::default()
    }
}

/// The outlines of a shape at a size in pixels.
pub(crate) fn geometry(shape: Described<'_>, size: Size) -> ShapeGeometry {
    let whole = Rect::new(0.0, 0.0, size.width, size.height);
    let preset = Geometry::of_name;
    match &*shape.shape.local {
        "rect" | "image" => return preset("rect").evaluate(size),
        "oval" => return preset("ellipse").evaluate(size),
        "roundrect" => {
            let arc = shape
                .attr("arcsize")
                .and_then(fraction)
                .unwrap_or(0.2)
                .clamp(0.0, 0.5);
            let shape = PresetShape::from_name("roundRect").expect("a known name");
            let adjusts = vec![("adj".into(), arc * 100_000.0)];
            return Geometry::Preset(PresetGeometry { shape, adjusts }).evaluate(size);
        }
        "line" => {
            // The box of a line goes from one end to the other.
            let (from, to) = line_ends(shape.shape);
            let x = |value: f64| value - from.x.min(to.x);
            let y = |value: f64| value - from.y.min(to.y);
            let ends = [
                PathCommand::MoveTo(Point::new(x(from.x), y(from.y))),
                PathCommand::LineTo(Point::new(x(to.x), y(to.y))),
            ];
            return simple(ends.to_vec(), false, size);
        }
        "polyline" | "curve" => {
            let points = drawn_points(shape.shape);
            let (left, top) = points.iter().fold((f64::MAX, f64::MAX), |low, point| {
                (low.0.min(point.x), low.1.min(point.y))
            });
            let points: Vec<Point> = points
                .iter()
                .map(|point| Point::new(point.x - left, point.y - top))
                .collect();
            let commands = match (&*shape.shape.local, &*points) {
                ("curve", [from, a, b, to]) => vec![
                    PathCommand::MoveTo(*from),
                    PathCommand::CubicTo(*a, *b, *to),
                ],
                _ => points
                    .iter()
                    .enumerate()
                    .map(|(index, point)| {
                        if index == 0 {
                            PathCommand::MoveTo(*point)
                        } else {
                            PathCommand::LineTo(*point)
                        }
                    })
                    .collect(),
            };
            return simple(commands, true, size);
        }
        "arc" => {
            // From the top, with the clock.
            let degrees =
                |name: &str, usual: f64| shape.attr(name).and_then(angle).unwrap_or(usual);
            let (start, end) = (degrees("startAngle", 0.0), degrees("endAngle", 90.0));
            let mut sweep = (end - start) % 360.0;
            if sweep <= 0.0 {
                sweep += 360.0;
            }
            let mut pencil = Pencil::default();
            let radius = (size.width / 2.0, size.height / 2.0);
            pencil.arc(
                Point::new(radius.0, radius.1),
                radius,
                start.to_radians() - PI / 2.0,
                sweep.to_radians(),
                true,
            );
            return simple(pencil.commands, true, size);
        }
        _ => {}
    }
    let box_size = pair(shape.attr("coordsize"), (1_000.0, 1_000.0));
    let origin = pair(shape.attr("coordorigin"), (0.0, 0.0));
    let path = shape.attr("path").or_else(|| shape.part("path", "v"));
    let Some(path) = path.filter(|path| !path.trim().is_empty()) else {
        return match type_number(shape) {
            Some(number) => preset(preset_name(number)).evaluate(size),
            None => preset("rect").evaluate(size),
        };
    };
    let values = Values::new(shape, box_size, size);
    let scale = (
        size.width / box_size.0.abs().max(1.0),
        size.height / box_size.1.abs().max(1.0),
    );
    let mut paths = scaled(outlines(path, &values), origin, scale);
    if !is_on(shape.part("path", "fillok"), true) {
        paths.iter_mut().for_each(|path| path.fill = PathFill::None);
    }
    if !is_on(shape.part("path", "strokeok"), true) {
        paths.iter_mut().for_each(|path| path.is_stroked = false);
    }
    let text = shape.part("path", "textboxrect").and_then(|list| {
        let sides = values.arguments(list.split(';').next()?);
        let [left, top, right, bottom] = sides.try_into().ok()?;
        let (x, y) = ((left - origin.0) * scale.0, (top - origin.1) * scale.1);
        Some(Rect::new(
            x,
            y,
            (right - left) * scale.0,
            (bottom - top) * scale.1,
        ))
    });
    ShapeGeometry {
        paths,
        text_rectangle: text.unwrap_or(whole),
        ..ShapeGeometry::default()
    }
}

fn point_of(text: &str) -> Option<Point> {
    let mut parts = text.split(',').map(|part| length(part).unwrap_or(0.0));
    Some(Point::new(parts.next()?, parts.next().unwrap_or(0.0)))
}

/// The ends of `v:line`.
pub(crate) fn line_ends(element: &Element) -> (Point, Point) {
    let end = |name: &str, usual: f64| {
        element
            .attr(name)
            .and_then(point_of)
            .unwrap_or(Point::new(usual, usual))
    };
    (end("from", 0.0), end("to", 10.0 * 96.0 / 72.0))
}

/// The points of `v:polyline` and `v:curve`.
fn drawn_points(element: &Element) -> Vec<Point> {
    if &*element.local == "curve" {
        let point = |name: &str| {
            element
                .attr(name)
                .and_then(point_of)
                .unwrap_or(Point::new(0.0, 0.0))
        };
        return ["from", "control1", "control2", "to"].map(point).to_vec();
    }
    let lengths: Vec<f64> = element
        .attr("points")
        .unwrap_or_default()
        .split([',', ' '])
        .filter(|part| !part.is_empty())
        .filter_map(length)
        .collect();
    lengths
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| Point::new(pair[0], pair[1]))
        .collect()
}

/// The box of a shape that names its points and not its size.
pub(crate) fn box_of_points(element: &Element) -> Option<Rect> {
    let points = match &*element.local {
        "line" => {
            let (from, to) = line_ends(element);
            vec![from, to]
        }
        "polyline" | "curve" => drawn_points(element),
        _ => return None,
    };
    let path = ShapePath {
        commands: points.into_iter().map(PathCommand::LineTo).collect(),
        ..ShapePath::default()
    };
    path.bounds()
}

/// How the text of a text box stands in it.
pub(crate) fn body_of(shape: &Element, text: &Element) -> BodyProperties {
    let own = VmlStyle::new(text.attr("style").unwrap_or_default());
    let style = VmlStyle::new(shape.attr("style").unwrap_or_default());
    let mut body = BodyProperties::default();
    let insets: Vec<Option<f64>> = text
        .attr("inset")
        .unwrap_or_default()
        .split(',')
        .map(length)
        .collect();
    let side = |index: usize| {
        insets
            .get(index)
            .copied()
            .flatten()
            .map(|inset| (inset * 9_525.0) as i64)
    };
    (body.left, body.top, body.right, body.bottom) = (side(0), side(1), side(2), side(3));
    let anchor = style.get("v-text-anchor").unwrap_or_default();
    body.anchor = Some(match anchor {
        _ if anchor.starts_with("middle") => TextAnchor::Center,
        _ if anchor.starts_with("bottom") => TextAnchor::Bottom,
        _ => TextAnchor::Top,
    });
    if own
        .get("layout-flow")
        .is_some_and(|flow| flow.starts_with("vertical"))
    {
        let upward = own.get("mso-layout-flow-alt") == Some("bottom-to-top");
        body.vertical = Some(if upward {
            VerticalText::Rotated270
        } else {
            VerticalText::Rotated90
        });
    }
    if own.get("mso-fit-shape-to-text") == Some("t") {
        body.autofit = Some(Autofit::Shape);
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(xml: &str) -> Element {
        Element::parse(&format!(
            r#"<x xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office">{xml}</x>"#
        ))
        .expect("well-formed")
        .elements()
        .next()
        .expect("a shape")
        .clone()
    }

    fn drawn(xml: &str) -> ShapeGeometry {
        let shape = shape(xml);
        geometry(
            Described {
                shape: &shape,
                base: None,
            },
            Size::new(216.0, 108.0),
        )
    }

    #[test]
    fn paths_leave_zeros_out() {
        let text_box =
            drawn(r#"<v:shape coordsize="21600,21600" path="m,l,21600r21600,l21600,xe"/>"#);
        let to = PathCommand::LineTo;
        let at = Point::new;
        assert_eq!(
            text_box.paths[0].commands,
            [
                PathCommand::MoveTo(at(0.0, 0.0)),
                to(at(0.0, 108.0)),
                to(at(216.0, 108.0)),
                to(at(216.0, 0.0)),
                PathCommand::Close
            ]
        );
    }

    #[test]
    fn formulas_use_adjusts_and_each_other() {
        let arrow = drawn(
            r##"<v:shape coordsize="21600,21600" adj="16200,5400" path="m@0,l@0@1,0@1,0@2@0@2@0,21600,21600,10800xe">
                <v:formulas><v:f eqn="val #0"/><v:f eqn="val #1"/><v:f eqn="sum height 0 #1"/></v:formulas></v:shape>"##,
        );
        let commands = &arrow.paths[0].commands;
        assert_eq!(commands.len(), 8);
        assert_eq!(commands[0], PathCommand::MoveTo(Point::new(162.0, 0.0)));
        assert_eq!(commands[1], PathCommand::LineTo(Point::new(162.0, 27.0)));
        assert_eq!(commands[6], PathCommand::LineTo(Point::new(216.0, 54.0)));
    }

    #[test]
    fn arcs_go_around_their_box() {
        // The left half of an ellipse, against the clock from its top to its bottom.
        let arc = drawn(r#"<v:shape coordsize="200,100" path="ar0,0,200,100,100,0,100,100nfe"/>"#);
        let bounds = arc.paths[0].bounds().expect("points");
        assert!((bounds.x, bounds.width) == (0.0, 108.0), "{bounds:?}");
        assert_eq!(arc.paths[0].fill, PathFill::None);
        let quarter = drawn(r#"<v:arc startAngle="0" endAngle="90"/>"#);
        let bounds = quarter.paths[0].bounds().expect("points");
        assert!(
            (bounds.x - 108.0).abs() < 1e-6 && (bounds.height - 54.0).abs() < 1e-6,
            "{bounds:?}"
        );
    }

    #[test]
    fn every_number_has_a_shape() {
        for number in 0..203 {
            let name = preset_name(number);
            let known = PresetShape::from_name(name).is_some() || name.starts_with("text");
            assert!(known, "{number} {name}");
        }
        assert_eq!(
            (
                preset_name(13),
                preset_name(61),
                preset_name(136),
                preset_name(176),
                preset_name(202)
            ),
            (
                "rightArrow",
                "wedgeRectCallout",
                "textPlain",
                "flowChartAlternateProcess",
                "rect"
            )
        );
    }
}
