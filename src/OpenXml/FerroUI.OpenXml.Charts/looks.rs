//! What new charts and new parts of charts look like, and the markup they are made of.

use crate::kind::{ChartKind, ScatterLines, Stacking};
use ferroui_drawingml::color::{DrawingColor, SchemeColor, SchemeSlot, TransformKind};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::edit::set_fill;
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::Ns;

const NAMESPACES: &str = concat!(
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex""#,
);

/// Where a chart is, which says how large its texts are and whether it has a ground.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Place {
    #[default]
    Worksheet,
    Document,
    Slide,
}

impl Place {
    /// The size of texts in 1/100 points.
    pub(crate) const fn text_size(self) -> u32 {
        match self {
            Self::Slide => 1197,
            _ => 900,
        }
    }

    const fn title_size(self) -> u32 {
        match self {
            Self::Slide => 1862,
            _ => 1400,
        }
    }
}

/// The colors of the series of a chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartColors {
    /// The accent colors with these numbers one after the other, and then darker and lighter ones.
    Accents(&'static [u8]),
    /// An accent color from dark to light.
    Shades(u8),
}

fn accent_color(number: u8) -> DrawingColor {
    DrawingColor::scheme(SchemeColor::from_name(&format!("accent{number}")).unwrap_or(SchemeColor::Slot(SchemeSlot::Accent1)))
}

impl Default for ChartColors {
    fn default() -> Self {
        Self::Accents(&[1, 2, 3, 4, 5, 6])
    }
}

impl ChartColors {
    /// The choices of a menu, with several colors first.
    pub const ALL: [Self; 10] = [
        Self::Accents(&[1, 2, 3, 4, 5, 6]),
        Self::Accents(&[1, 3, 5]),
        Self::Accents(&[2, 4, 6]),
        Self::Accents(&[6, 5, 4]),
        Self::Shades(1),
        Self::Shades(2),
        Self::Shades(3),
        Self::Shades(4),
        Self::Shades(5),
        Self::Shades(6),
    ];

    /// The color of a series or a point, by its number among `count`.
    pub fn color(self, index: usize, count: usize) -> DrawingColor {
        match self {
            Self::Accents(accents) => {
                let accent = accents.get(index % accents.len().max(1)).copied().unwrap_or(1);
                let color = accent_color(accent);
                // After all accents come darker and lighter ones.
                let (modulation, offset) = match index / accents.len().max(1) % 9 {
                    0 => (100, 0),
                    1 => (60, 0),
                    2 => (80, 20),
                    3 => (80, 0),
                    4 => (60, 40),
                    5 => (50, 0),
                    6 => (70, 30),
                    7 => (70, 0),
                    _ => (50, 50),
                };
                let color =
                    if modulation == 100 { color } else { color.with(TransformKind::LuminanceModulation, modulation * 1000) };
                if offset == 0 {
                    color
                } else {
                    color.with(TransformKind::LuminanceOffset, offset * 1000)
                }
            }
            Self::Shades(accent) => {
                let color = accent_color(accent);
                let count = count.max(1) as f64;
                let place = index as f64 + 1.0 - (count + 1.0) / 2.0;
                let amount = ((1.0 - place.abs() * 1.4 / (count + 1.0)) * 100_000.0).round().max(0.0) as i32;
                match place {
                    place if place < 0.0 => color.with(TransformKind::Shade, amount),
                    place if place > 0.0 => color.with(TransformKind::Tint, amount),
                    _ => color,
                }
            }
        }
    }
}

/// The elements of a markup.
pub(crate) fn fragments(markup: &str) -> Vec<Element> {
    let root = Element::parse(&format!("<c:x {NAMESPACES}>{markup}</c:x>"));
    debug_assert!(root.is_ok(), "{markup}");
    let children = root.map(|root| root.children).unwrap_or_default();
    children.into_iter().filter_map(|node| if let Node::Element(element) = node { Some(element) } else { None }).collect()
}

/// The element of a markup that has one.
pub(crate) fn fragment(markup: &str) -> Element {
    fragments(markup).pop().unwrap_or_else(|| Element::new(Ns::C, "x"))
}

/// A color between the text and the ground: `strength` percent of the text color.
pub(crate) fn soft(strength: u32) -> String {
    let (modulation, offset) = (strength * 1000, (100 - strength) * 1000);
    format!(r#"<a:schemeClr val="tx1"><a:lumMod val="{modulation}"/><a:lumOff val="{offset}"/></a:schemeClr>"#)
}

/// `c:spPr` of a thin line.
pub(crate) fn thin_line(strength: u32) -> String {
    format!(
        r#"<c:spPr><a:ln w="9525" cap="flat" cmpd="sng" algn="ctr"><a:solidFill>{}</a:solidFill><a:round/></a:ln></c:spPr>"#,
        soft(strength)
    )
}

const NOTHING: &str = "<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>";

/// `c:txPr` of a text.
pub(crate) fn text_properties(size: u32, rotation: Option<i32>) -> String {
    let rotation = rotation.map(|angle| {
        format!(r#" rot="{angle}" spcFirstLastPara="1" vertOverflow="ellipsis" wrap="square" anchor="ctr" anchorCtr="1""#)
    });
    format!(
        r#"<c:txPr><a:bodyPr{}/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="{size}" b="0" i="0" u="none" strike="noStrike" kern="1200" baseline="0"><a:solidFill>{}</a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr>"#,
        rotation.unwrap_or_default(),
        soft(65)
    )
}

pub(crate) fn title(place: Place) -> Element {
    fragment(&format!(r#"<c:title><c:overlay val="0"/>{NOTHING}{}</c:title>"#, text_properties(place.title_size(), Some(0))))
}

pub(crate) fn axis_title(place: Place, is_vertical: bool) -> Element {
    let size = place.text_size() * 10 / 9;
    let turn = if is_vertical { -5_400_000 } else { 0 };
    fragment(&format!(r#"<c:title><c:overlay val="0"/>{NOTHING}{}</c:title>"#, text_properties(size, Some(turn))))
}

pub(crate) fn legend(place: Place, position: &str) -> Element {
    fragment(&format!(
        r#"<c:legend><c:legendPos val="{position}"/><c:overlay val="0"/>{NOTHING}{}</c:legend>"#,
        text_properties(place.text_size(), Some(0))
    ))
}

/// Gridlines: `name` is `majorGridlines` or `minorGridlines`.
pub(crate) fn grid(name: &str) -> Element {
    let strength = if name == "minorGridlines" { 5 } else { 15 };
    fragment(&format!("<c:{name}>{}</c:{name}>", thin_line(strength)))
}

pub(crate) fn data_table(place: Place, has_keys: bool) -> Element {
    fragment(&format!(
        r#"<c:dTable><c:showHorzBorder val="1"/><c:showVertBorder val="1"/><c:showOutline val="1"/><c:showKeys val="{}"/>{}{}</c:dTable>"#,
        u8::from(has_keys),
        thin_line(15).replace("<c:spPr>", "<c:spPr><a:noFill/>"),
        text_properties(place.text_size(), Some(0))
    ))
}

/// `c:dLbls` with the values, or with the categories in the color of the ground, for labels that are
/// on their points.
fn labels_with(place: Place, are_names: bool) -> Element {
    let mut text = text_properties(place.text_size(), Some(0));
    if are_names {
        text = text.replace(&soft(65), r#"<a:schemeClr val="bg1"/>"#);
    }
    fragment(&format!(
        r#"<c:dLbls>{NOTHING}{text}<c:showLegendKey val="0"/><c:showVal val="{}"/><c:showCatName val="{}"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls>"#,
        u8::from(!are_names),
        u8::from(are_names),
    ))
}

/// `c:dLbls` or `c:dLbl` with only what is shown.
pub(crate) fn labels(place: Place) -> Element {
    labels_with(place, false)
}

/// The labels of a group whose series have none.
fn no_labels(kind: ChartKind) -> &'static str {
    match kind {
        ChartKind::Surface { .. } | ChartKind::Contour { .. } => "",
        kind if kind.is_extended() => "",
        _ => {
            r#"<c:dLbls><c:showLegendKey val="0"/><c:showVal val="0"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls>"#
        }
    }
}

/// The room between the categories of one of the kinds of Office 2016, in percent, by the name of its
/// group.
pub(crate) fn gap_width(group: &str) -> f64 {
    match group {
        "histogramChart" => 0.0,
        "funnelChart" => 6.0,
        "waterfallChart" => 50.0,
        _ => 100.0,
    }
}

/// The lines from a column of a waterfall to the next.
pub(crate) fn connectors() -> Element {
    fragment(&format!("<c:serLines>{}</c:serLines>", thin_line(15)))
}

/// What a series of one of the kinds of Office 2016 says of its form.
pub(crate) fn series_layout(kind: ChartKind, has_categories: bool) -> Option<Element> {
    let content = match kind {
        ChartKind::Treemap => r#"<cx:parentLabelLayout val="overlapping"/>"#,
        ChartKind::Histogram => r#"<cx:binning intervalClosed="r"/>"#,
        ChartKind::Pareto if has_categories => "<cx:aggregation/>",
        ChartKind::Pareto => r#"<cx:binning intervalClosed="r"/>"#,
        ChartKind::BoxWhisker => {
            r#"<cx:visibility meanLine="0" meanMarker="1" nonoutliers="0" outliers="1"/><cx:statistics quartileMethod="exclusive"/>"#
        }
        ChartKind::Waterfall => "<cx:subtotals/>",
        _ => return None,
    };
    Some(fragment(&format!("<cx:layoutPr>{content}</cx:layoutPr>")))
}

/// The labels that a new chart of one of these kinds has.
pub(crate) fn series_labels(kind: ChartKind, place: Place) -> Option<Element> {
    match kind {
        ChartKind::Treemap | ChartKind::Sunburst => Some(labels_with(place, true)),
        ChartKind::Waterfall | ChartKind::Funnel => Some(labels(place)),
        _ => None,
    }
}

/// The group of a kind without series and axes.
pub(crate) fn group(kind: ChartKind) -> Element {
    let stacking = |stacking: Stacking, none: &str| match stacking {
        Stacking::None => none.to_owned(),
        Stacking::Stacked => "stacked".to_owned(),
        Stacking::Percent => "percentStacked".to_owned(),
    };
    let val = |name: &str, value: &str| format!(r#"<c:{name} val="{value}"/>"#);
    let bars = |direction: &str, grouping: String| val("barDir", direction) + &val("grouping", &grouping);
    let gap = gap_width(kind.element()).to_string();
    // What is before the series and what is behind them.
    let (before, after) = match kind {
        ChartKind::Column(value) | ChartKind::Bar(value) => {
            let is_bar = matches!(kind, ChartKind::Bar(_));
            let room = match (value, is_bar) {
                (Stacking::None, false) => val("gapWidth", "219") + &val("overlap", "-27"),
                (Stacking::None, true) => val("gapWidth", "182"),
                _ => val("gapWidth", "150") + &val("overlap", "100"),
            };
            (bars(if is_bar { "bar" } else { "col" }, stacking(value, "clustered")), room)
        }
        ChartKind::Column3D(value) => (bars("col", stacking(value, "clustered")), val("gapWidth", "150") + &val("shape", "box")),
        ChartKind::Bar3D(value) => (bars("bar", stacking(value, "clustered")), val("gapWidth", "150") + &val("shape", "box")),
        ChartKind::ColumnRows3D => (bars("col", "standard".to_owned()), val("gapWidth", "150") + &val("shape", "box")),
        ChartKind::Line { stacking: value, .. } => (val("grouping", &stacking(value, "standard")), val("marker", "1")),
        ChartKind::Line3D => (val("grouping", "standard"), String::new()),
        ChartKind::Area(value) | ChartKind::Area3D(value) => (val("grouping", &stacking(value, "standard")), String::new()),
        ChartKind::Pie => (String::new(), val("firstSliceAng", "0")),
        ChartKind::Pie3D => (String::new(), String::new()),
        ChartKind::PieOfPie | ChartKind::BarOfPie => (
            val("ofPieType", if kind == ChartKind::BarOfPie { "bar" } else { "pie" }),
            val("gapWidth", "100") + &val("secondPieSize", "75") + "<c:serLines>" + &thin_line(35) + "</c:serLines>",
        ),
        ChartKind::Doughnut => (String::new(), val("firstSliceAng", "0") + &val("holeSize", "75")),
        ChartKind::Scatter { lines, .. } => {
            (val("scatterStyle", if lines == ScatterLines::Smooth { "smoothMarker" } else { "lineMarker" }), String::new())
        }
        ChartKind::Bubble | ChartKind::Bubble3D => (String::new(), val("bubbleScale", "100") + &val("showNegBubbles", "0")),
        ChartKind::Radar { .. } => (val("radarStyle", "marker"), String::new()),
        ChartKind::FilledRadar => (val("radarStyle", "filled"), String::new()),
        ChartKind::Stock { has_open, .. } => {
            let bars = format!(
                r#"<c:upDownBars><c:gapWidth val="150"/><c:upBars>{}</c:upBars><c:downBars>{}</c:downBars></c:upDownBars>"#,
                bar_format(r#"<a:schemeClr val="bg1"/>"#),
                bar_format(&soft(65))
            );
            let lines = format!("<c:hiLowLines>{}</c:hiLowLines>", thin_line(75));
            (String::new(), if has_open { lines + &bars } else { lines })
        }
        ChartKind::Surface { is_wireframe } | ChartKind::Contour { is_wireframe } => {
            (val("wireframe", if is_wireframe { "1" } else { "0" }), "<c:bandFmts/>".to_owned())
        }
        ChartKind::Treemap | ChartKind::Sunburst => (String::new(), String::new()),
        ChartKind::Histogram | ChartKind::BoxWhisker | ChartKind::Funnel => (String::new(), val("gapWidth", &gap)),
        ChartKind::Waterfall => (String::new(), val("gapWidth", &gap) + "<c:serLines>" + &thin_line(15) + "</c:serLines>"),
        ChartKind::Pareto => (String::new(), val("gapWidth", &gap) + "<c:serLines/>"),
    };
    let colors = match kind {
        ChartKind::Surface { .. } | ChartKind::Contour { .. } | ChartKind::Stock { .. } => String::new(),
        kind => val("varyColors", if kind.varies_colors() { "1" } else { "0" }),
    };
    let name = kind.element();
    fragment(&format!("<c:{name}>{before}{colors}{}{after}</c:{name}>", no_labels(kind)))
}

fn bar_format(fill: &str) -> String {
    format!(r#"<c:spPr><a:solidFill>{fill}</a:solidFill><a:ln w="9525"><a:solidFill>{}</a:solidFill></a:ln></c:spPr>"#, soft(65))
}

/// The view of a chart with depth.
pub(crate) fn view(kind: ChartKind) -> Option<Element> {
    let (elevation, turn, rest) = match kind {
        ChartKind::Pie3D => (30, 0, r#"<c:rAngAx val="0"/>"#),
        ChartKind::ColumnRows3D | ChartKind::Line3D | ChartKind::Area3D(Stacking::None) | ChartKind::Surface { .. } => {
            (15, 20, r#"<c:rAngAx val="0"/>"#)
        }
        ChartKind::Contour { .. } => (90, 0, r#"<c:rAngAx val="0"/><c:perspective val="0"/>"#),
        kind if kind.has_depth() => (15, 20, r#"<c:rAngAx val="1"/>"#),
        _ => return None,
    };
    Some(fragment(&format!(
        r#"<c:view3D><c:rotX val="{elevation}"/><c:rotY val="{turn}"/><c:depthPercent val="100"/>{rest}</c:view3D>"#
    )))
}

/// The walls and the floor of a chart with depth.
pub(crate) fn walls() -> Vec<Element> {
    let wall = |name: &str| {
        fragment(&format!(
            r#"<c:{name}><c:thickness val="0"/><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln><a:sp3d/></c:spPr></c:{name}>"#
        ))
    };
    ["floor", "sideWall", "backWall"].map(wall).to_vec()
}

/// What is needed for an axis.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NewAxis {
    /// `catAx`, `dateAx`, `valAx` or `serAx`.
    pub element: &'static str,
    pub id: u32,
    pub crosses: u32,
    /// `b`, `l`, `r` or `t`.
    pub position: &'static str,
    pub has_grid: bool,
    /// The values cross in the middle of a category.
    pub in_category: bool,
    pub is_deleted: bool,
    pub crosses_at_maximum: bool,
    pub has_line: bool,
}

pub(crate) fn axis(place: Place, axis: NewAxis) -> Element {
    let NewAxis { element, id, crosses, position, .. } = axis;
    let grid = if axis.has_grid { format!("<c:majorGridlines>{}</c:majorGridlines>", thin_line(15)) } else { String::new() };
    let line = if axis.has_line { thin_line(15).replace("<c:spPr>", "<c:spPr><a:noFill/>") } else { NOTHING.to_owned() };
    let rest = match element {
        "catAx" => r#"<c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/><c:noMultiLvlLbl val="0"/>"#.to_owned(),
        "dateAx" => r#"<c:auto val="1"/><c:lblOffset val="100"/><c:baseTimeUnit val="days"/>"#.to_owned(),
        "valAx" => format!(r#"<c:crossBetween val="{}"/>"#, if axis.in_category { "midCat" } else { "between" }),
        _ => String::new(),
    };
    fragment(&format!(
        r#"<c:{element}><c:axId val="{id}"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="{}"/><c:axPos val="{position}"/>{grid}<c:numFmt formatCode="General" sourceLinked="1"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/>{line}{}<c:crossAx val="{crosses}"/><c:crosses val="{}"/>{rest}</c:{element}>"#,
        u8::from(axis.is_deleted),
        text_properties(place.text_size(), Some(-60_000_000)),
        if axis.crosses_at_maximum { "max" } else { "autoZero" },
    ))
}

/// The axis at the right of a Pareto chart, with the sums in percent.
pub(crate) fn sums_axis(place: Place, id: u32, crosses: u32) -> Element {
    let mut made = axis(
        place,
        NewAxis {
            element: "valAx",
            id,
            crosses,
            position: "r",
            has_grid: false,
            in_category: false,
            is_deleted: false,
            crosses_at_maximum: true,
            has_line: false,
        },
    );
    for child in made.elements_mut() {
        match &*child.local {
            "scaling" => {
                for (name, value) in [("max", "1"), ("min", "0")] {
                    child.push(Element::new(Ns::C, name).with_attr("val", value));
                }
            }
            "numFmt" => *child = child.clone().with_attr("formatCode", "0%").with_attr("sourceLinked", "0"),
            _ => {}
        }
    }
    let unit = Element::new(Ns::C, "builtInUnit").with_attr("val", "percentage");
    made.with_child(Element::new(Ns::C, "dispUnits").with_child(unit))
}

/// A chart without series.
pub(crate) fn chart_space(place: Place, is_1904: bool) -> Element {
    let (ground, line) = match place {
        Place::Slide => ("<a:noFill/>".to_owned(), "<a:ln><a:noFill/></a:ln>".to_owned()),
        _ => (
            r#"<a:solidFill><a:schemeClr val="bg1"/></a:solidFill>"#.to_owned(),
            format!(
                r#"<a:ln w="9525" cap="flat" cmpd="sng" algn="ctr"><a:solidFill>{}</a:solidFill><a:round/></a:ln>"#,
                soft(15)
            ),
        ),
    };
    fragment(&format!(
        r#"<c:chartSpace><c:date1904 val="{}"/><c:lang val="en-US"/><c:roundedCorners val="0"/><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:layout/>{NOTHING}</c:plotArea><c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart><c:spPr>{ground}{line}</c:spPr><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr/></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr></c:chartSpace>"#,
        u8::from(is_1904),
    ))
    .with_declaration(Ns::A)
    .with_declaration(Ns::R)
}

fn solid(color: &Element) -> Element {
    Element::new(Ns::A, "solidFill").with_child(color.clone())
}

fn round_line(width: u32, fill: Element) -> Element {
    Element::new(Ns::A, "ln")
        .with_attr("w", width.to_string())
        .with_attr("cap", "rnd")
        .with_child(fill)
        .with_child(Element::new(Ns::A, "round"))
}

/// The color that a series or a point has in its own format, if it is one color.
pub(crate) fn color_in(properties: &Element) -> Option<Element> {
    let solid = |parent: &Element| parent.child(Ns::A, "solidFill")?.elements().next().cloned();
    solid(properties).or_else(|| properties.child(Ns::A, "ln").and_then(solid))
}

/// The marker of a point in a color.
pub(crate) fn marker(color: &Element) -> Element {
    let properties = Element::new(Ns::C, "spPr")
        .with_child(solid(color))
        .with_child(Element::new(Ns::A, "ln").with_attr("w", "9525").with_child(solid(color)));
    Element::new(Ns::C, "marker")
        .with_child(Element::new(Ns::C, "symbol").with_attr("val", "circle"))
        .with_child(Element::new(Ns::C, "size").with_attr("val", "5"))
        .with_child(properties)
}

pub(crate) fn no_marker() -> Element {
    Element::new(Ns::C, "marker").with_child(Element::new(Ns::C, "symbol").with_attr("val", "none"))
}

/// The format of a series of a kind in a color: `c:spPr`, and `c:marker` where it has one.
pub(crate) fn series_format(kind: ChartKind, color: &Element) -> Vec<Element> {
    let properties = Element::new(Ns::C, "spPr");
    let no_fill = || Element::new(Ns::A, "noFill");
    match kind {
        ChartKind::Line { has_markers, .. } => {
            vec![properties.with_child(round_line(28_575, solid(color))), if has_markers { marker(color) } else { no_marker() }]
        }
        ChartKind::Radar { has_markers } => {
            vec![properties.with_child(round_line(28_575, solid(color))), if has_markers { marker(color) } else { no_marker() }]
        }
        ChartKind::Scatter { lines, has_markers } => vec![
            properties.with_child(round_line(
                if lines == ScatterLines::None { 25_400 } else { 19_050 },
                if lines == ScatterLines::None { no_fill() } else { solid(color) },
            )),
            if has_markers { marker(color) } else { no_marker() },
        ],
        ChartKind::Stock { .. } => vec![properties.with_child(round_line(28_575, no_fill())), no_marker()],
        ChartKind::Bubble | ChartKind::Bubble3D => {
            let mut color = color.clone();
            color.push(Element::new(Ns::A, "alpha").with_attr("val", "75000"));
            vec![properties.with_child(solid(&color)).with_child(Element::new(Ns::A, "ln").with_child(no_fill()))]
        }
        ChartKind::Area(_) | ChartKind::Area3D(_) | ChartKind::FilledRadar => {
            vec![properties.with_child(solid(color)).with_child(Element::new(Ns::A, "ln").with_child(no_fill()))]
        }
        // The points have the colors.
        kind if kind.varies_colors() => Vec::new(),
        ChartKind::Waterfall | ChartKind::Treemap | ChartKind::Sunburst => Vec::new(),
        // The lines around a box are made from its color.
        kind if kind.is_extended() => vec![properties.with_child(solid(color))],
        kind => {
            let line = Element::new(Ns::A, "ln").with_child(no_fill());
            let mut properties = properties.with_child(solid(color)).with_child(line);
            if kind.has_depth() {
                properties.push(Element::new(Ns::A, "sp3d"));
            }
            vec![properties]
        }
    }
}

/// The format of a part of a pie.
pub(crate) fn slice_format(kind: ChartKind, color: &Element) -> Element {
    let edge = Element::new(Ns::A, "solidFill").with_child(Element::new(Ns::A, "schemeClr").with_attr("val", "lt1"));
    let width = if kind == ChartKind::Pie3D { "25400" } else { "19050" };
    Element::new(Ns::C, "spPr")
        .with_child(solid(color))
        .with_child(Element::new(Ns::A, "ln").with_attr("w", width).with_child(edge))
}

/// Gives the lines and the markers, or the fill, of a series or a point another color, and keeps
/// everything else of its format.
pub(crate) fn recolor(properties: &mut Element, kind: ChartKind, color: &DrawingColor) {
    let has_line = properties.child(Ns::A, "ln").is_some_and(|line| line.child(Ns::A, "noFill").is_none());
    if kind.is_line() {
        if has_line || properties.child(Ns::A, "ln").is_none() {
            let mut line =
                properties.child(Ns::A, "ln").cloned().unwrap_or_else(|| round_line(28_575, Element::new(Ns::A, "noFill")));
            line.children.retain(|node| {
                !matches!(node, Node::Element(child) if matches!(&*child.local, "noFill" | "solidFill" | "gradFill" | "pattFill"))
            });
            line.children.insert(0, Node::Element(solid(&color.write())));
            properties.children.retain(|node| !matches!(node, Node::Element(child) if child.local == "ln"));
            properties.push(line);
        }
    } else {
        set_fill(properties, Some(&Fill::Solid(color.clone())));
    }
}
