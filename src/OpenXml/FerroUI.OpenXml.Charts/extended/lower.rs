//! Turns a part of these kinds into the markup of the other charts.

use super::style::{gathered, Style};
use super::{c, flag, renamed, val, Original, KEY, LAYOUTS};
use crate::looks;
use ferroui_openxml::units::on_off;
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::{schema, Ns, SmallStr};

/// The attribute of data that lies in a row.
pub(super) const DIRECTION: &str = "dir";

/// The chart with the looks of everything written down, to be read.
pub(crate) fn lower(file: &Element, style: Option<&Element>) -> Element {
    let first = file.descendant(Ns::CX, "series").and_then(|series| series.attr("layoutId"));
    let style = Style { part: style, layout: first.unwrap_or_default() };
    Lowering { style: Some(style), originals: Vec::new() }.space(file)
}

/// The chart to be changed, with what its elements were made from.
pub(super) fn open(file: &Element) -> (Element, Vec<Original>) {
    let mut lowering = Lowering { style: None, originals: Vec::new() };
    let mut space = lowering.space(file);
    // A chart that was changed has this order, too.
    schema::sort_children(&mut space);
    space.visit(&mut |element| {
        let original = element.attr_ns(Ns::NONE, KEY).and_then(|key| lowering.originals.get_mut(key.parse::<usize>().ok()?));
        if let Some(original) = original {
            original.made = element.clone();
        }
    });
    (space, lowering.originals)
}

struct Lowering<'a> {
    style: Option<Style<'a>>,
    originals: Vec<Original>,
}

pub(super) fn is_on(element: &Element, name: &str) -> bool {
    element.attr(name).is_some_and(|value| on_off(Some(value)))
}

/// A number of an attribute that can also say `auto`.
fn number(element: &Element, name: &str) -> Option<f64> {
    element.attr(name)?.trim().parse().ok().filter(|number: &f64| number.is_finite())
}

pub(super) fn series_in(region: &Element) -> impl Iterator<Item = &Element> {
    region.elements().filter(|child| child.local == "series")
}

impl Lowering<'_> {
    /// Remembers what an element is made from.
    fn keep(&mut self, made: &mut Element, file: &Element, place: usize) {
        if self.style.is_none() {
            made.set_attr(Ns::NONE, KEY, self.originals.len().to_string());
            self.originals.push(Original { file: file.clone(), made: Element::default(), place });
        }
    }

    /// Adds `c:spPr` of an object.
    fn shape(&self, made: &mut Element, file: Option<&Element>, object: &str) {
        let own = file.and_then(|file| file.child_local("spPr"));
        let shape = match &self.style {
            Some(style) => style.shape(object, own),
            None => own.map(|own| renamed(own, Ns::C, "spPr")),
        };
        made.children.extend(shape.map(Node::Element));
    }

    /// Adds `c:txPr` of an object.
    fn text(&self, made: &mut Element, file: Option<&Element>, object: &str) {
        let own = file.and_then(|file| file.child_local("txPr"));
        let text = match &self.style {
            Some(style) => style.text(object, own),
            None => own.map(|own| renamed(&gathered(own), Ns::C, "txPr")),
        };
        made.children.extend(text.map(Node::Element));
    }

    fn space(&mut self, file: &Element) -> Element {
        let mut space = c("chartSpace").with_declaration(Ns::A).with_declaration(Ns::R);
        let data = file.child_local("chartData");
        let chart = file.child_local("chart");
        self.keep(&mut space, file, 0);
        space.push(flag("roundedCorners", false));
        space.children.extend(file.child_local("clrMapOvr").map(|map| Node::Element(renamed(map, Ns::C, "clrMapOvr"))));
        let mut made = c("chart");
        if let Some(chart) = chart {
            self.keep(&mut made, chart, 0);
            let title = chart.child_local("title").map(|title| self.title(title, "title"));
            made.children.extend(title.map(Node::Element));
            made.push(flag("autoTitleDeleted", true));
            let plot = chart.child_local("plotArea").map_or_else(|| c("plotArea"), |plot| self.plot(plot, data));
            made.push(plot);
            if let Some(legend) = chart.child_local("legend") {
                let mut made_legend = c("legend");
                self.keep(&mut made_legend, legend, 0);
                made_legend.push(val("legendPos", legend.attr("pos").unwrap_or("r")));
                made_legend.push(flag("overlay", is_on(legend, "overlay")));
                self.shape(&mut made_legend, Some(legend), "legend");
                self.text(&mut made_legend, Some(legend), "legend");
                made.push(made_legend);
            }
        }
        made.push(flag("plotVisOnly", true));
        made.push(val("dispBlanksAs", "gap"));
        space.push(made);
        self.shape(&mut space, Some(file), "chartArea");
        space.children.extend(file.child_local("txPr").map(|text| Node::Element(renamed(&gathered(text), Ns::C, "txPr"))));
        let external = data.and_then(|data| data.child_local("externalData"));
        if let Some(id) = external.and_then(|external| external.attr_ns(Ns::R, "id")) {
            space.push(c("externalData").with_attr_ns(Ns::R, "id", id));
        }
        space
    }

    fn title(&mut self, file: &Element, object: &str) -> Element {
        let mut made = c("title");
        self.keep(&mut made, file, 0);
        let text = file.child_local("tx");
        let data = text.and_then(|text| text.child_local("txData"));
        let own = file.child_local("txPr");
        let text = match (text.and_then(|text| text.child_local("rich")), data) {
            (Some(rich), _) => Some(renamed(rich, Ns::C, "rich")),
            (None, Some(data)) if data.child_local("f").is_some() => Some(reference(data)),
            // Excel writes the text a second time, with its looks, where those of a text are.
            (None, Some(data)) => {
                let has_runs = |text: &&Element| text.elements().any(|paragraph| paragraph.child(Ns::A, "r").is_some());
                Some(own.filter(has_runs).map_or_else(
                    || {
                        let text = data.child_local("v").map(Element::text).unwrap_or_default();
                        let run = Element::new(Ns::A, "r").with_child(Element::new(Ns::A, "t").with_text(text));
                        let body = own.and_then(|own| own.child(Ns::A, "bodyPr")).cloned();
                        c("rich")
                            .with_child(body.unwrap_or_else(|| Element::new(Ns::A, "bodyPr")))
                            .with_child(Element::new(Ns::A, "p").with_child(run))
                    },
                    |own| renamed(own, Ns::C, "rich"),
                ))
            }
            (None, None) => None,
        };
        made.children.extend(text.map(|text| Node::Element(c("tx").with_child(text))));
        made.push(flag("overlay", is_on(file, "overlay")));
        self.shape(&mut made, Some(file), object);
        self.text(&mut made, Some(file), object);
        made
    }

    fn plot(&mut self, file: &Element, data: Option<&Element>) -> Element {
        let mut made = c("plotArea");
        let region = file.child_local("plotAreaRegion");
        let surface = region.and_then(|region| region.child_local("plotSurface"));
        self.keep(&mut made, file, 0);
        let mut groups: Vec<Element> = Vec::new();
        let mut line = None;
        for (index, series) in region.into_iter().flat_map(series_in).enumerate() {
            let is_hidden = is_on(series, "hidden");
            let layout = series.attr("layoutId").unwrap_or("clusteredColumn");
            if is_hidden || (layout == "paretoLine" && line.is_some()) {
                continue;
            }
            if layout == "paretoLine" {
                let mut lines = c("serLines");
                self.keep(&mut lines, series, index);
                lines.children.extend(series.child_local("spPr").map(|own| Node::Element(renamed(own, Ns::C, "spPr"))));
                line = Some(lines);
            } else {
                let name = LAYOUTS.iter().find(|(name, _)| *name == layout).map_or("histogramChart", |(_, group)| group);
                let id = series.child_local("dataId").and_then(|id| id.attr("val"));
                let data = data.into_iter().flat_map(Element::elements);
                let data = data.filter(|child| child.local == "data").find(|data| data.attr("id") == id);
                let made = self.series(series, index, data);
                match groups.last_mut() {
                    Some(group) if group.local == *name => group.push(made),
                    _ => groups.push(c(name).with_child(flag("varyColors", false)).with_child(made)),
                }
            }
        }
        self.axes(&mut made, file, &mut groups, line);
        // The ground of the chart without its labels, or with them.
        let ground = surface.filter(|surface| surface.child_local("spPr").is_some()).unwrap_or(file);
        self.shape(&mut made, Some(ground), "plotArea");
        made
    }

    fn axes(&mut self, plot: &mut Element, file: &Element, groups: &mut Vec<Element>, line: Option<Element>) {
        let is_funnel = groups.first().is_some_and(|group| group.local == "funnelChart");
        let all: Vec<&Element> = file.elements().filter(|child| child.local == "axis").collect();
        let is_category = |axis: &&&Element| axis.child_local("catScaling").is_some();
        let category = all.iter().find(is_category).copied();
        let values: Vec<&Element> = all.iter().filter(|axis| !is_category(axis)).copied().collect();
        let id = |axis: &Element, missing: &str| -> SmallStr { axis.attr("id").unwrap_or(missing).into() };
        let category_id = category.map(|axis| id(axis, "0")).unwrap_or_else(|| "0".into());
        let value_id = values.first().map(|axis| id(axis, "1")).unwrap_or_else(|| "1".into());
        let gap = category.and_then(|axis| number(axis.child_local("catScaling")?, "gapWidth"));
        for group in groups.iter_mut() {
            let gap = gap.map_or_else(|| looks::gap_width(&group.local), |gap| gap * 100.0);
            group.push(val("gapWidth", gap.clamp(0.0, 500.0).to_string()));
            group.push(val("axId", category_id.clone()));
            group.push(val("axId", value_id.clone()));
        }
        if let (Some(line), Some(group)) = (line, groups.iter_mut().find(|group| group.local == "histogramChart")) {
            group.push(line);
            if let Some(axis) = values.get(1) {
                group.push(val("axId", id(axis, "2")));
            }
        } else if let Some(waterfall) = groups.iter_mut().find(|group| group.local == "waterfallChart") {
            let hides = |series: &Element| {
                let shown =
                    series.child(Ns::CX, "layoutPr").and_then(|layout| layout.child_local("visibility")?.attr("connectorLines"));
                shown.is_some_and(|shown| !on_off(Some(shown)))
            };
            if !waterfall.elements().any(hides) {
                let style = self.style.as_ref().and_then(|style| style.shape("seriesLine", None));
                waterfall.push(style.map_or_else(looks::connectors, |style| c("serLines").with_child(style)));
            }
        }
        plot.children.extend(groups.drain(..).map(Node::Element));
        if let Some(axis) = category {
            let mut made = self.axis(axis, "catAx", category_id.clone(), value_id.clone());
            made.push(val("axPos", if is_funnel { "l" } else { "b" }));
            made.push(c("scaling").with_child(val("orientation", if is_funnel { "maxMin" } else { "minMax" })));
            made.push(val("crosses", "autoZero"));
            made.push(flag("noMultiLvlLbl", false));
            plot.push(made);
        }
        for (index, axis) in values.into_iter().enumerate() {
            let own = id(axis, if index == 0 { "1" } else { "2" });
            let mut made = self.axis(axis, "valAx", own, category_id.clone());
            made.push(val("axPos", if index == 0 { "l" } else { "r" }));
            let scale = axis.child_local("valScaling");
            let scaling = |name: &str| number(scale?, name).map(|value| value.to_string());
            let mut limits = c("scaling");
            for name in ["max", "min"] {
                limits.children.extend(scaling(name).map(|value| Node::Element(val(name, value))));
            }
            limits.push(val("orientation", "minMax"));
            made.push(limits);
            for name in ["majorUnit", "minorUnit"] {
                made.children.extend(scaling(name).map(|value| Node::Element(val(name, value))));
            }
            made.push(val("crosses", if index == 0 { "autoZero" } else { "max" }));
            made.push(val("crossBetween", "between"));
            plot.push(made);
        }
    }

    fn axis(&mut self, file: &Element, name: &str, id: SmallStr, crosses: SmallStr) -> Element {
        let mut made = c(name);
        self.keep(&mut made, file, 0);
        made.push(val("axId", id));
        made.push(val("crossAx", crosses));
        made.push(flag("delete", is_on(file, "hidden")));
        for (name, object) in [("majorGridlines", "gridlineMajor"), ("minorGridlines", "gridlineMinor")] {
            if let Some(lines) = file.child_local(name) {
                let mut grid = c(name);
                self.shape(&mut grid, Some(lines), object);
                made.push(grid);
            }
        }
        if let Some(title) = file.child_local("title") {
            made.push(self.title(title, "axisTitle"));
        }
        let units = file.child_local("units");
        let unit = units.and_then(|units| units.attr("unit"));
        match file.child_local("numFmt") {
            Some(format) => {
                let mut format = renamed(format, Ns::C, "numFmt");
                if let Some(code) = format.attr("formatCode").map(|code| format_code(code).to_owned()) {
                    format.set_attr(Ns::NONE, "formatCode", code);
                }
                made.push(format);
            }
            None if self.style.is_some() && unit == Some("percentage") => {
                made.push(c("numFmt").with_attr("formatCode", "0%").with_attr("sourceLinked", "0"));
            }
            None => {}
        }
        for (from, to) in [("majorTickMarks", "majorTickMark"), ("minorTickMarks", "minorTickMark")] {
            let marks = file.child_local(from).map(|marks| marks.attr("type").unwrap_or("out"));
            made.push(val(to, marks.unwrap_or("none")));
        }
        made.push(val("tickLblPos", if file.child_local("tickLabels").is_some() { "nextTo" } else { "none" }));
        let object = if name == "catAx" { "categoryAxis" } else { "valueAxis" };
        self.shape(&mut made, Some(file), object);
        self.text(&mut made, Some(file), object);
        if let Some(unit) = unit {
            let mut display = c("dispUnits").with_child(val("builtInUnit", unit));
            if let Some(label) = units.and_then(|units| units.child_local("unitsLabel")) {
                let mut title = self.title(label, "axisTitle");
                title.local = "dispUnitsLbl".into();
                display.push(title);
            }
            made.push(display);
        }
        made
    }

    fn series(&mut self, file: &Element, index: usize, data: Option<&Element>) -> Element {
        let mut made = c("ser");
        self.keep(&mut made, file, index);
        made.push(val("idx", file.attr("formatIdx").map_or_else(|| index.to_string(), ToOwned::to_owned)));
        made.push(val("order", index.to_string()));
        if let Some(data) = file.child_local("tx").and_then(|text| text.child_local("txData")) {
            let text = || c("v").with_text(data.child_local("v").map(Element::text).unwrap_or_default());
            made.push(c("tx").with_child(if data.child_local("f").is_some() { reference(data) } else { text() }));
        }
        made.children.extend(file.child_local("spPr").map(|own| Node::Element(renamed(own, Ns::C, "spPr"))));
        for point in file.elements().filter(|child| child.local == "dataPt") {
            let mut one = c("dPt");
            self.keep(&mut one, point, 0);
            let mut one = one.with_child(val("idx", point.attr("idx").unwrap_or("0")));
            one.children.extend(point.child_local("spPr").map(|own| Node::Element(renamed(own, Ns::C, "spPr"))));
            made.push(one);
        }
        if let Some(labels) = file.child_local("dataLabels") {
            let mut all = c("dLbls");
            self.keep(&mut all, labels, 0);
            for label in labels.elements() {
                let index = val("idx", label.attr("idx").unwrap_or("0"));
                match &*label.local {
                    "dataLabel" => {
                        let mut one = c("dLbl").with_child(index);
                        self.keep(&mut one, label, 0);
                        self.label(&mut one, label, label.child_local("txPr").is_some());
                        all.push(one);
                    }
                    "dataLabelHidden" => all.push(c("dLbl").with_child(index).with_child(flag("delete", true))),
                    _ => {}
                }
            }
            self.label(&mut all, labels, true);
            made.push(all);
        }
        if let Some(data) = data {
            let texts = data.elements().find(|child| child.local == "strDim");
            let numbers = data.elements().find(|child| child.local == "numDim");
            if let Some(texts) = texts {
                made.push(with_direction(c("cat"), texts).with_child(categories(texts)));
            }
            if let Some(numbers) = numbers {
                made.push(with_direction(c("val"), numbers).with_child(values(numbers)));
            }
        }
        made.children.extend(file.child_local("layoutPr").cloned().map(Node::Element));
        made
    }

    /// What `cx:dataLabels` and `cx:dataLabel` say of their labels.
    fn label(&self, made: &mut Element, file: &Element, has_text: bool) {
        made.children.extend(file.child_local("numFmt").map(|own| Node::Element(renamed(own, Ns::C, "numFmt"))));
        made.children.extend(file.child_local("spPr").map(|own| Node::Element(renamed(own, Ns::C, "spPr"))));
        if has_text {
            self.text(made, Some(file), "dataLabel");
        }
        made.children.extend(file.attr("pos").map(|position| Node::Element(val("dLblPos", position))));
        let shown = file.child_local("visibility");
        if shown.is_some() || made.local == "dLbls" {
            let is_shown = |name: &str| shown.is_some_and(|shown| is_on(shown, name));
            made.push(flag("showLegendKey", false));
            made.push(flag("showVal", shown.is_none() || is_shown("value")));
            made.push(flag("showCatName", is_shown("categoryName")));
            made.push(flag("showSerName", is_shown("seriesName")));
            made.push(flag("showPercent", false));
            made.push(flag("showBubbleSize", false));
        }
        made.children.extend(file.child_local("separator").map(|own| Node::Element(renamed(own, Ns::C, "separator"))));
    }
}

fn with_direction(made: Element, dimension: &Element) -> Element {
    match dimension.child_local("f").and_then(|formula| formula.attr("dir")) {
        Some(direction) => made.with_attr(DIRECTION, direction),
        None => made,
    }
}

fn formula(of: &Element) -> Option<Element> {
    of.child_local("f").map(|formula| c("f").with_text(formula.text()))
}

fn point(index: &str, text: String) -> Element {
    c("pt").with_attr("idx", index).with_child(c("v").with_text(text))
}

/// `c:strRef` of one cell.
fn reference(data: &Element) -> Element {
    let text = data.child_local("v").map(Element::text).unwrap_or_default();
    let cache = c("strCache").with_child(val("ptCount", "1")).with_child(point("0", text));
    let mut made = c("strRef");
    made.children.extend(formula(data).map(Node::Element));
    made.with_child(cache)
}

fn points(level: &Element) -> impl Iterator<Item = Element> + '_ {
    let points = level.elements().filter(|child| child.local == "pt").map(|one| (one.attr("idx").unwrap_or("0"), one.text()));
    points.filter(|(_, text)| !text.is_empty()).map(|(index, text)| point(index, text))
}

fn count(level: Option<&Element>) -> Element {
    val("ptCount", level.and_then(|level| level.attr("ptCount")).unwrap_or("0"))
}

/// The texts of `cx:strDim`, on one level or on several.
fn categories(dimension: &Element) -> Element {
    let levels: Vec<&Element> = dimension.elements().filter(|child| child.local == "lvl").collect();
    let formula = formula(dimension).map(Node::Element);
    let (name, mut cache) = if levels.len() > 1 {
        let mut cache = c("multiLvlStrCache").with_child(count(levels.first().copied()));
        for level in levels {
            cache.push(c("lvl").with_children(points(level)));
        }
        ("multiLvlStrRef", cache)
    } else {
        let cache = c("strCache").with_child(count(levels.first().copied()));
        ("strRef", cache.with_children(levels.into_iter().flat_map(points)))
    };
    if formula.is_none() && name == "strRef" {
        cache.local = "strLit".into();
        return cache;
    }
    let mut made = c(name);
    made.children.extend(formula);
    made.with_child(cache)
}

/// A format as the other charts have it. Office writes the name of the general one in its language:
/// a German waterfall has `Standard`, which read as a format is made of seconds, days and years.
fn format_code(code: &str) -> &str {
    const GENERAL: [&str; 17] = [
        "standard",
        "standaard",
        "standardowy",
        "estándar",
        "generale",
        "geral",
        "ogólny",
        "všeobecný",
        "obecný",
        "yleinen",
        "normál",
        "genel",
        "основной",
        "загальний",
        "g/標準",
        "g/通用格式",
        "g/표준",
    ];
    if GENERAL.contains(&&*code.trim().to_lowercase()) {
        "General"
    } else {
        code
    }
}

/// The numbers of `cx:numDim`.
fn values(dimension: &Element) -> Element {
    let level = dimension.child_local("lvl");
    let format = level.and_then(|level| level.attr("formatCode")).map_or("General", format_code);
    let mut cache = c("numCache").with_child(c("formatCode").with_text(format)).with_child(count(level));
    cache.children.extend(level.into_iter().flat_map(points).map(Node::Element));
    match formula(dimension) {
        Some(formula) => c("numRef").with_child(formula).with_child(cache),
        None => {
            cache.local = "numLit".into();
            cache
        }
    }
}
