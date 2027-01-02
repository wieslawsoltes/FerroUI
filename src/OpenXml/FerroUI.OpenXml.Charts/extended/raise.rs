//! Turns a chart in the markup of the other charts back into a part of these kinds.

use super::lower::DIRECTION;
use super::style::gathered;
use super::{cx, renamed, without, Original, KEY, LAYOUTS};
use crate::data::{formula_in, looks_across};
use ferroui_openxml::units::on_off;
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::Ns;
use ferroui_spreadsheet_core::{CellValue, DateSystem, NumberFormat};

/// The order of the children of an element, which the schema of the other parts does not have.
fn order_of(parent: &str) -> &'static [&'static str] {
    match parent {
        "chartSpace" => &["chartData", "chart", "spPr", "txPr", "clrMapOvr", "fmtOvrs", "printSettings"],
        "chartData" => &["externalData", "data"],
        "chart" => &["title", "plotArea", "legend"],
        "title" | "unitsLabel" => &["tx", "spPr", "txPr"],
        "plotArea" => &["plotAreaRegion", "axis", "spPr"],
        "plotAreaRegion" => &["plotSurface", "series"],
        "series" => &["tx", "spPr", "valueColors", "valueColorPositions", "dataPt", "dataLabels", "dataId", "layoutPr", "axisId"],
        "dataLabels" | "dataLabel" => &["numFmt", "spPr", "txPr", "visibility", "separator", "dataLabel", "dataLabelHidden"],
        "axis" => &[
            "catScaling",
            "valScaling",
            "title",
            "units",
            "majorGridlines",
            "minorGridlines",
            "majorTickMarks",
            "minorTickMarks",
            "tickLabels",
            "numFmt",
            "spPr",
            "txPr",
        ],
        "layoutPr" => &[
            "parentLabelLayout",
            "regionLabelLayout",
            "visibility",
            "aggregation",
            "binning",
            "geography",
            "statistics",
            "subtotals",
        ],
        _ => &[],
    }
}

fn sort(element: &mut Element) {
    if element.ns != Ns::CX {
        return;
    }
    let order = order_of(&element.local);
    if !order.is_empty() {
        element.children.sort_by_key(|node| match node {
            Node::Element(child) => order.iter().position(|name| child.local == **name).unwrap_or(order.len()),
            Node::Text(_) => 0,
        });
    }
    element.elements_mut().for_each(sort);
}

fn child_value<'e>(element: &'e Element, name: &str) -> Option<&'e str> {
    element.child(Ns::C, name)?.attr("val")
}

fn is_on(element: &Element, name: &str) -> bool {
    element.child(Ns::C, name).is_some_and(|flag| on_off(flag.attr("val")))
}

fn number(text: Option<&str>) -> Option<f64> {
    text?.trim().parse().ok().filter(|number: &f64| number.is_finite())
}

fn put(element: &mut Element, name: &str) -> usize {
    let found = element.children.iter().position(|node| matches!(node, Node::Element(child) if child.local == *name));
    found.unwrap_or_else(|| {
        element.push(cx(name));
        element.children.len() - 1
    })
}

/// The child with a name, which is made where it is missing.
fn child_or_new<'a>(element: &'a mut Element, name: &str) -> Option<&'a mut Element> {
    let at = put(element, name);
    match &mut element.children[at] {
        Node::Element(child) => Some(child),
        Node::Text(_) => None,
    }
}

/// Changes a number in an attribute, and keeps one that says the same in other words.
fn set_number(element: &mut Element, name: &str, value: Option<f64>) {
    let old = number(element.attr(name));
    match value {
        Some(value) if old.is_none_or(|old| (old - value).abs() > 1e-9 * value.abs().max(1e-9)) => {
            element.set_attr(Ns::NONE, name, value.to_string());
        }
        None if old.is_some() => {
            element.remove_attr(Ns::NONE, name);
        }
        _ => {}
    }
}

fn shape(made: &Element) -> Option<Node> {
    made.child(Ns::C, "spPr").map(|shape| Node::Element(renamed(shape, Ns::CX, "spPr")))
}

/// `cx:txPr`, with the looks also where Excel has them: at the end of the paragraph, or in the
/// runs.
fn text(made: &Element) -> Element {
    let mut text = renamed(&gathered(made), Ns::CX, "txPr");
    for paragraph in text.elements_mut().filter(|child| child.local == "p") {
        let characters = paragraph.child(Ns::A, "pPr").and_then(|properties| properties.child(Ns::A, "defRPr")).cloned();
        let Some(characters) = characters else { continue };
        let spread = |old: Option<&Element>, name: &str| {
            let mut all = old.map_or_else(|| characters.clone(), |own| super::style::over(characters.clone(), own));
            all.local = name.into();
            if all.attr("lang").is_none() {
                all.set_attr(Ns::NONE, "lang", "en-US");
            }
            all
        };
        let mut has_runs = false;
        for run in paragraph.elements_mut().filter(|child| child.local == "r") {
            has_runs = true;
            let new = spread(run.child(Ns::A, "rPr"), "rPr");
            run.children.retain(|node| !matches!(node, Node::Element(child) if child.local == "rPr"));
            run.children.insert(0, Node::Element(new));
        }
        let end = spread(None, "endParaRPr");
        paragraph.children.retain(|node| !matches!(node, Node::Element(child) if child.local == "endParaRPr"));
        if !has_runs {
            paragraph.push(end);
        }
    }
    text
}

fn text_of(made: &Element) -> Option<Node> {
    made.child(Ns::C, "txPr").map(|own| Node::Element(text(own)))
}

/// `cx:txData` of a reference.
fn text_data(reference: &Element) -> Element {
    let mut data = cx("txData");
    if let Some(formula) = reference.child(Ns::C, "f") {
        data.push(cx("f").with_text(formula.text()));
    }
    let value = reference.descendant(Ns::C, "v").map(Element::text).unwrap_or_default();
    data.with_child(cx("v").with_text(value))
}

pub(super) fn raise(space: &Element, originals: &[Original]) -> Element {
    let mut raising = Raising { originals, used: Vec::new(), data: Vec::new() };
    let mut file = raising.space(space);
    sort(&mut file);
    file
}

struct Raising<'a> {
    originals: &'a [Original],
    /// The originals of series that are back already: a copy of a series needs an identity of its own.
    used: Vec<usize>,
    /// The elements `cx:data`.
    data: Vec<Element>,
}

impl<'a> Raising<'a> {
    fn original(&self, made: &Element) -> Option<&'a Original> {
        self.originals.get(made.attr_ns(Ns::NONE, KEY)?.parse::<usize>().ok()?)
    }

    /// What an element was made from, when nothing in it changed since.
    fn unchanged(&self, made: &Element) -> Option<Element> {
        self.original(made).filter(|original| original.made == *made).map(|original| original.file.clone())
    }

    /// An element without what is made again, or a new one.
    fn begin(&self, made: &Element, name: &str, again: &[&str]) -> Element {
        self.original(made).map_or_else(|| cx(name), |original| without(&original.file, again))
    }

    fn file_data(&self) -> Option<&'a Element> {
        self.originals.iter().find(|original| original.file.local == "chartSpace")?.file.child(Ns::CX, "chartData")
    }

    fn data_with(&self, id: &str) -> Option<&'a Element> {
        let mut all = self.file_data()?.elements().filter(|child| child.local == "data");
        all.find(|data| data.attr("id") == Some(id))
    }

    fn space(&mut self, made: &Element) -> Element {
        if let Some(file) = self.unchanged(made) {
            return file;
        }
        let mut file = self.begin(made, "chartSpace", &["chartData", "chart", "spPr", "txPr", "clrMapOvr"]);
        for ns in [Ns::A, Ns::R, Ns::CX] {
            if !file.declarations.iter().any(|(_, known)| *known == ns) {
                file = file.with_declaration(ns);
            }
        }
        let chart = made.child(Ns::C, "chart").map_or_else(|| cx("chart"), |chart| self.chart(chart));
        let mut data = self.file_data().map_or_else(|| cx("chartData"), |data| without(data, &["data"]));
        if let Some(external) = made.child(Ns::C, "externalData").filter(|_| data.child_local("externalData").is_none()) {
            if let Some(id) = external.attr_ns(Ns::R, "id") {
                let external = cx("externalData").with_attr_ns(Ns::R, "id", id);
                data.push(external.with_attr_ns(Ns::CX, "autoUpdate", "0"));
            }
        }
        self.data.sort_by_key(|data| data.attr("id").and_then(|id| id.parse::<u32>().ok()).unwrap_or(u32::MAX));
        data.children.extend(self.data.drain(..).map(Node::Element));
        file.push(data);
        file.push(chart);
        file.children.extend(shape(made));
        file.children.extend(text_of(made));
        file.children.extend(made.child(Ns::C, "clrMapOvr").map(|map| Node::Element(renamed(map, Ns::CX, "clrMapOvr"))));
        file
    }

    /// Takes all the data of the file, for a chart whose series are all as they were.
    fn take_data(&mut self) {
        self.data =
            self.file_data().into_iter().flat_map(Element::elements).filter(|child| child.local == "data").cloned().collect();
    }

    fn chart(&mut self, made: &Element) -> Element {
        if let Some(file) = self.unchanged(made) {
            self.take_data();
            return file;
        }
        let mut file = self.begin(made, "chart", &["title", "plotArea", "legend"]);
        if let Some(title) = made.child(Ns::C, "title") {
            let mut title = self.title(title, "title");
            for (name, missing) in [("pos", "t"), ("align", "ctr")] {
                if title.attr(name).is_none() {
                    title.set_attr(Ns::NONE, name, missing);
                }
            }
            file.push(title);
        }
        file.push(made.child(Ns::C, "plotArea").map_or_else(|| cx("plotArea"), |plot| self.plot(plot)));
        if let Some(legend) = made.child(Ns::C, "legend") {
            file.push(self.unchanged(legend).unwrap_or_else(|| {
                let mut own = self.begin(legend, "legend", &["spPr", "txPr"]);
                // `tr` is the corner at the right, which these have as an alignment.
                let position = child_value(legend, "legendPos").unwrap_or("r");
                let (position, align) = if position == "tr" { ("r", Some("min")) } else { (position, None) };
                if own.attr("pos") != Some(position) {
                    own.set_attr(Ns::NONE, "pos", position);
                }
                if own.attr("align").is_none() || align.is_some() {
                    own.set_attr(Ns::NONE, "align", align.unwrap_or("ctr"));
                }
                set_overlay(&mut own, legend);
                own.children.extend(shape(legend));
                own.children.extend(text_of(legend));
                own
            }));
        }
        file
    }

    fn title(&self, made: &Element, name: &str) -> Element {
        if let Some(file) = self.unchanged(made) {
            return file;
        }
        let mut file = self.begin(made, name, &["tx", "spPr", "txPr"]);
        if name == "title" && (file.attr("overlay").is_some() || is_on(made, "overlay")) {
            set_overlay(&mut file, made);
        }
        file.children.extend(shape(made));
        let content = made.child(Ns::C, "tx").and_then(|text| text.elements().next());
        match content {
            Some(rich) if rich.local == "rich" => {
                // The looks of the title are those of its text, where it says nothing else.
                let looks = made.child(Ns::C, "txPr").map(gathered);
                let own = rich_with(rich, looks.as_ref());
                let words: Vec<String> = rich.children_named(Ns::A, "p").map(Element::text).collect();
                let data = cx("txData").with_child(cx("v").with_text(words.join("\n")));
                file.push(cx("tx").with_child(data));
                file.push(text(&own));
            }
            content => {
                file.children.extend(content.map(|reference| Node::Element(cx("tx").with_child(text_data(reference)))));
                file.children.extend(text_of(made));
            }
        }
        file
    }

    fn plot(&mut self, made: &Element) -> Element {
        if let Some(file) = self.unchanged(made) {
            self.take_data();
            return file;
        }
        let original = self.original(made).map(|original| &original.file);
        let mut file = self.begin(made, "plotArea", &["plotAreaRegion", "axis", "spPr"]);
        let old = original.and_then(|plot| plot.child(Ns::CX, "plotAreaRegion"));
        let mut region = old.map_or_else(|| cx("plotAreaRegion"), |region| without(region, &["series"]));
        let own = original.and_then(|plot| plot.child(Ns::CX, "spPr"));
        let surface = region.child(Ns::CX, "plotSurface").is_some_and(|surface| surface.child(Ns::CX, "spPr").is_some());
        match shape(made) {
            Some(shape) if own.is_some() && !surface => file.children.push(shape),
            Some(shape) => {
                file.children.extend(own.cloned().map(Node::Element));
                if let Some(surface) = child_or_new(&mut region, "plotSurface") {
                    surface.children.retain(|node| !matches!(node, Node::Element(child) if child.local == "spPr"));
                    surface.children.push(shape);
                }
            }
            None => {
                region.children.retain(|node| !matches!(node, Node::Element(child) if child.local == "plotSurface"));
            }
        }
        // What is not shown has no place in the other markup, and keeps the one that it has.
        let known: Vec<usize> =
            self.originals.iter().filter(|original| original.file.local == "series").map(|original| original.place).collect();
        let old: Vec<&Element> = old.into_iter().flat_map(Element::elements).filter(|child| child.local == "series").collect();
        let hidden: Vec<(usize, &Element)> =
            old.iter().enumerate().filter(|(place, _)| !known.contains(place)).map(|(place, series)| (place, *series)).collect();
        for (_, series) in &hidden {
            let id = series.child(Ns::CX, "dataId").and_then(|id| id.attr("val"));
            let data = id.and_then(|id| self.data_with(id)).filter(|data| !self.data.contains(data));
            self.data.extend(data.cloned());
        }
        let groups = || made.elements().filter(|child| LAYOUTS.iter().any(|(_, name)| child.local == **name));
        let values: Vec<&Element> = made.children_named(Ns::C, "valAx").collect();
        let axis_id = |index: usize| {
            let own = values.get(index).filter(|axis| self.original(axis).is_some());
            own.and_then(|axis| child_value(axis, "axId")).map_or_else(|| (index + 1).to_string(), str::to_owned)
        };
        let axis_ids = [axis_id(0), axis_id(1)];
        let mut all: Vec<Element> = Vec::new();
        let mut line = None;
        for group in groups() {
            let layout = LAYOUTS.iter().find(|(_, name)| group.local == **name).map_or("clusteredColumn", |(name, _)| name);
            let lines = group.child(Ns::C, "serLines");
            let first = all.len();
            for series in group.children_named(Ns::C, "ser") {
                let place = all.len() + hidden.iter().filter(|(place, _)| *place <= all.len()).count();
                let mut series = self.series(series, layout, place);
                if layout == "waterfall" {
                    show_connectors(&mut series, lines.is_some());
                }
                if layout == "clusteredColumn" && lines.is_some() && series.child(Ns::CX, "axisId").is_none() {
                    series.push(cx("axisId").with_attr("val", &*axis_ids[0]));
                }
                all.push(series);
            }
            if let Some(lines) = lines.filter(|_| layout == "clusteredColumn" && line.is_none()) {
                let mut own = self.begin(lines, "series", &["spPr"]);
                own.children.extend(shape(lines));
                if self.original(lines).is_none() {
                    own.set_attr(Ns::NONE, "layoutId", "paretoLine");
                    own.set_attr(Ns::NONE, "uniqueId", unique_id(0x100 + all.len()));
                    own.push(cx("axisId").with_attr("val", &*axis_ids[1]));
                }
                line = Some((all.len(), first));
                all.push(own);
            }
        }
        for (place, series) in &hidden {
            let place = (*place).min(all.len());
            all.insert(place, (*series).clone());
            if let Some((line, owner)) = &mut line {
                *line += usize::from(place <= *line);
                *owner += usize::from(place <= *owner);
            }
        }
        if let Some((line, owner)) = line {
            let owner = owner.to_string();
            if all[line].attr("ownerIdx") != Some(&*owner) {
                all[line].set_attr(Ns::NONE, "ownerIdx", owner);
            }
        }
        region.children.extend(all.into_iter().map(Node::Element));
        file.push(region);
        let gap = groups().next().and_then(|group| number(child_value(group, "gapWidth")));
        for axis in made.children_named(Ns::C, "catAx") {
            let mut own = self.axis(axis, "0");
            if let Some(scaling) = child_or_new(&mut own, "catScaling") {
                let missing = groups().next().map_or(100.0, |group| crate::looks::gap_width(&group.local));
                let gap = gap.filter(|gap| scaling.attr("gapWidth").is_some() || *gap != missing);
                set_number(scaling, "gapWidth", gap.map(|gap| gap / 100.0));
            }
            file.push(own);
        }
        for (index, axis) in values.iter().enumerate() {
            let mut own = self.axis(axis, if index == 0 { "1" } else { "2" });
            if let Some(scaling) = child_or_new(&mut own, "valScaling") {
                let limits = axis.child(Ns::C, "scaling");
                for name in ["max", "min"] {
                    set_number(scaling, name, limits.and_then(|limits| number(child_value(limits, name))));
                }
                for name in ["majorUnit", "minorUnit"] {
                    set_number(scaling, name, number(child_value(axis, name)));
                }
            }
            file.push(own);
        }
        file
    }

    fn axis(&self, made: &Element, id: &str) -> Element {
        if let Some(file) = self.unchanged(made) {
            return file;
        }
        const AGAIN: [&str; 9] = [
            "title",
            "units",
            "majorGridlines",
            "minorGridlines",
            "majorTickMarks",
            "minorTickMarks",
            "tickLabels",
            "numFmt",
            "spPr",
        ];
        let mut file = self.begin(made, "axis", &[&AGAIN[..], &["txPr"]].concat());
        if file.attr("id").is_none() {
            file.set_attr(Ns::NONE, "id", id);
        }
        let is_hidden = is_on(made, "delete");
        if is_hidden != file.attr("hidden").is_some_and(|hidden| on_off(Some(hidden))) {
            file.set_attr(Ns::NONE, "hidden", if is_hidden { "1" } else { "0" });
        }
        file.children.extend(made.child(Ns::C, "title").map(|title| Node::Element(self.title(title, "title"))));
        if let Some(units) = made.child(Ns::C, "dispUnits") {
            let mut own = cx("units");
            if let Some(unit) = child_value(units, "builtInUnit") {
                own.set_attr(Ns::NONE, "unit", unit);
            }
            own.children.extend(units.child(Ns::C, "dispUnitsLbl").map(|label| Node::Element(self.title(label, "unitsLabel"))));
            file.push(own);
        }
        for name in ["majorGridlines", "minorGridlines"] {
            if let Some(lines) = made.child(Ns::C, name) {
                let mut own = cx(name);
                own.children.extend(shape(lines));
                file.push(own);
            }
        }
        for (from, to) in [("majorTickMark", "majorTickMarks"), ("minorTickMark", "minorTickMarks")] {
            if let Some(kind) = child_value(made, from).filter(|kind| *kind != "none") {
                file.push(cx(to).with_attr("type", kind));
            }
        }
        if child_value(made, "tickLblPos") != Some("none") {
            file.push(cx("tickLabels"));
        }
        if let Some(format) = made.child(Ns::C, "numFmt") {
            file.push(renamed(format, Ns::CX, "numFmt"));
        }
        file.children.extend(shape(made));
        file.children.extend(text_of(made));
        file
    }

    fn series(&mut self, made: &Element, layout: &str, place: usize) -> Element {
        let original = self.original(made);
        let key = made.attr_ns(Ns::NONE, KEY).and_then(|key| key.parse::<usize>().ok()).filter(|_| original.is_some());
        let is_copy = key.is_some_and(|key| self.used.contains(&key));
        self.used.extend(key);
        let data_id = original.filter(|_| !is_copy).and_then(|original| original.file.child(Ns::CX, "dataId")?.attr("val"));
        let id = self.data_of(made, original, data_id, layout);
        if let Some(file) = self.unchanged(made).filter(|file| !is_copy && file.attr("layoutId") == Some(layout)) {
            return file;
        }
        let mut file = self.begin(made, "series", &["tx", "spPr", "dataPt", "dataLabels", "dataId", "layoutPr"]);
        file.set_attr(Ns::NONE, "layoutId", layout);
        if is_copy || file.attr("uniqueId").is_none() {
            file.set_attr(Ns::NONE, "uniqueId", unique_id(place));
        }
        let index = child_value(made, "idx").and_then(|index| index.trim().parse::<u32>().ok());
        if let Some(index) = index.filter(|index| file.attr("formatIdx").is_some() || *index as usize != place) {
            file.set_attr(Ns::NONE, "formatIdx", index.to_string());
        }
        if let Some(name) = made.child(Ns::C, "tx").and_then(|name| name.elements().next()) {
            let data = if name.local == "v" { cx("txData").with_child(cx("v").with_text(name.text())) } else { text_data(name) };
            file.push(cx("tx").with_child(data));
        }
        file.children.extend(shape(made));
        for point in made.children_named(Ns::C, "dPt") {
            file.push(self.unchanged(point).unwrap_or_else(|| {
                let mut own = self.begin(point, "dataPt", &["spPr"]);
                own.set_attr(Ns::NONE, "idx", child_value(point, "idx").unwrap_or("0"));
                own.children.extend(shape(point));
                own
            }));
        }
        file.children.extend(made.child(Ns::C, "dLbls").and_then(|labels| self.labels(labels)).map(Node::Element));
        if let Some(id) = id {
            file.push(cx("dataId").with_attr("val", id));
        }
        file.children
            .extend(made.child(Ns::CX, "layoutPr").filter(|layout| !layout.children.is_empty()).cloned().map(Node::Element));
        file
    }

    fn labels(&self, made: &Element) -> Option<Element> {
        if let Some(file) = self.unchanged(made) {
            return Some(file);
        }
        if is_on(made, "delete") {
            return None;
        }
        const AGAIN: [&str; 7] = ["numFmt", "spPr", "txPr", "visibility", "separator", "dataLabel", "dataLabelHidden"];
        let mut file = self.begin(made, "dataLabels", &AGAIN);
        self.label(&mut file, made);
        for one in made.children_named(Ns::C, "dLbl") {
            let index = child_value(one, "idx").unwrap_or("0");
            file.push(if is_on(one, "delete") {
                cx("dataLabelHidden").with_attr("idx", index)
            } else {
                self.unchanged(one).unwrap_or_else(|| {
                    let mut own = self.begin(one, "dataLabel", &AGAIN);
                    own.set_attr(Ns::NONE, "idx", index);
                    self.label(&mut own, one);
                    own
                })
            });
        }
        Some(file)
    }

    fn label(&self, file: &mut Element, made: &Element) {
        match child_value(made, "dLblPos") {
            Some(position) => file.set_attr(Ns::NONE, "pos", position),
            None => {
                file.remove_attr(Ns::NONE, "pos");
            }
        }
        file.children.extend(made.child(Ns::C, "numFmt").map(|own| Node::Element(renamed(own, Ns::CX, "numFmt"))));
        file.children.extend(shape(made));
        file.children.extend(text_of(made));
        const SHOWN: [(&str, &str); 3] = [("seriesName", "showSerName"), ("categoryName", "showCatName"), ("value", "showVal")];
        if SHOWN.iter().any(|(_, name)| made.child(Ns::C, name).is_some()) {
            let mut shown = cx("visibility");
            for (to, from) in SHOWN {
                shown.set_attr(Ns::NONE, to, if is_on(made, from) { "1" } else { "0" });
            }
            file.push(shown);
        }
        file.children.extend(made.child(Ns::C, "separator").map(|own| Node::Element(renamed(own, Ns::CX, "separator"))));
    }

    /// Adds the data of a series, and gives the number that it has.
    fn data_of(&mut self, made: &Element, original: Option<&Original>, id: Option<&str>, layout: &str) -> Option<String> {
        let (categories, values) = (made.child(Ns::C, "cat"), made.child(Ns::C, "val"));
        let old =
            original.and_then(|original| original.file.child(Ns::CX, "dataId")?.attr("val")).and_then(|id| self.data_with(id));
        let is_same = original.is_some_and(|original| {
            original.made.child(Ns::C, "cat") == categories && original.made.child(Ns::C, "val") == values
        });
        let mut data = match old {
            Some(old) if is_same => old.clone(),
            old => {
                let mut data = old.cloned().unwrap_or_else(|| cx("data"));
                let across = values.and_then(formula_in).is_some_and(|formula| looks_across(&formula));
                let kind = match layout {
                    "treemap" | "sunburst" => "size",
                    "regionMap" => "colorVal",
                    _ => "val",
                };
                replace(&mut data, "numDim", kind, values, across);
                replace(&mut data, "strDim", "cat", categories, across);
                data
            }
        };
        if data.children.is_empty() {
            return None;
        }
        // Several series can share their data.
        let id = id.map(str::to_owned).filter(|id| {
            let other = self.data.iter().find(|data| data.attr("id") == Some(id));
            other.is_none_or(|other| *other == data)
        });
        let id = id.unwrap_or_else(|| {
            let used = |id: &u32| {
                let id = id.to_string();
                let is_kept = self
                    .originals
                    .iter()
                    .any(|original| original.file.child(Ns::CX, "dataId").and_then(|own| own.attr("val")) == Some(&*id));
                is_kept || self.data.iter().any(|data| data.attr("id") == Some(&*id))
            };
            (0..).find(|id| !used(id)).unwrap_or(0).to_string()
        });
        if data.attr("id") != Some(&*id) {
            data.set_attr(Ns::NONE, "id", &*id);
        }
        if !self.data.contains(&data) {
            self.data.push(data);
        }
        Some(id)
    }
}

fn set_overlay(file: &mut Element, made: &Element) {
    let is_over = is_on(made, "overlay");
    if file.attr("overlay").is_none_or(|overlay| on_off(Some(overlay)) != is_over) {
        file.set_attr(Ns::NONE, "overlay", if is_over { "1" } else { "0" });
    }
}

/// An identity for a series that has none, which only has to be another one than those beside it.
fn unique_id(place: usize) -> String {
    format!("{{{:08X}-5E21-4C6F-9D0A-7B3F1E8C2A64}}", 0x4F2A_0000_u32.wrapping_add(place as u32))
}

fn show_connectors(series: &mut Element, is_shown: bool) {
    let layout = series.child(Ns::CX, "layoutPr");
    let shown = layout.and_then(|layout| layout.child(Ns::CX, "visibility")?.attr("connectorLines"));
    if shown.is_none_or(|shown| on_off(Some(shown))) == is_shown {
        return;
    }
    if let Some(shown) = child_or_new(series, "layoutPr").and_then(|layout| child_or_new(layout, "visibility")) {
        shown.set_attr(Ns::NONE, "connectorLines", if is_shown { "1" } else { "0" });
    }
}

/// The text of a title with the looks of the whole title.
fn rich_with(rich: &Element, looks: Option<&Element>) -> Element {
    let mut rich = rich.clone();
    let Some(looks) = looks else { return rich };
    let body = looks.child(Ns::A, "bodyPr").filter(|body| !body.attributes.is_empty());
    if let (Some(own), Some(body)) = (rich.child_mut(Ns::A, "bodyPr"), body) {
        *own = super::style::over(body.clone(), own);
    }
    let characters = looks.child(Ns::A, "p").and_then(|paragraph| paragraph.child(Ns::A, "pPr")?.child(Ns::A, "defRPr"));
    for paragraph in rich.elements_mut().filter(|child| child.local == "p") {
        let Some(characters) = characters else { break };
        if paragraph.child(Ns::A, "pPr").is_none() {
            paragraph.children.insert(0, Node::Element(Element::new(Ns::A, "pPr")));
        }
        if let Some(properties) = paragraph.child_mut(Ns::A, "pPr") {
            match properties.child_mut(Ns::A, "defRPr") {
                Some(own) => *own = super::style::over(characters.clone(), own),
                None => properties.push(characters.clone()),
            }
        }
    }
    rich
}

/// Replaces the first dimension of a kind in `cx:data`.
fn replace(data: &mut Element, name: &str, kind: &str, made: Option<&Element>, across: bool) {
    let old = data.children.iter().position(|node| matches!(node, Node::Element(child) if child.local == *name));
    let Some(made) = made else {
        old.map(|old| data.children.remove(old));
        return;
    };
    let mut dimension = match old.map(|old| &data.children[old]) {
        Some(Node::Element(old)) => without(old, &["f", "lvl"]),
        _ => cx(name).with_attr("type", kind),
    };
    let content = made.elements().next();
    let direction = made.attr_ns(Ns::NONE, DIRECTION).or(if across { Some("row") } else { None });
    if let Some(formula) = content.and_then(|content| content.child(Ns::C, "f")) {
        let mut own = cx("f").with_text(formula.text());
        if let Some(direction) = direction {
            own.set_attr(Ns::NONE, "dir", direction);
        }
        dimension.children.insert(0, Node::Element(own));
    }
    let cache = content.map(|content| content.elements().find(|child| child.local.ends_with("Cache")).unwrap_or(content));
    dimension.children.extend(cache.into_iter().flat_map(|cache| levels(cache, name == "numDim")).map(Node::Element));
    match old {
        Some(old) => data.children[old] = Node::Element(dimension),
        None => data.children.insert(0, Node::Element(dimension)),
    }
}

/// `cx:lvl` of a copy of cells.
fn levels(cache: &Element, are_numbers: bool) -> Vec<Element> {
    let count = child_value(cache, "ptCount").unwrap_or("0");
    let format = cache.child(Ns::C, "formatCode").map(Element::text);
    let levels: Vec<&Element> = cache.children_named(Ns::C, "lvl").collect();
    let all = if levels.is_empty() { vec![cache] } else { levels };
    all.into_iter()
        .map(|level| {
            let mut own = cx("lvl").with_attr("ptCount", count);
            if are_numbers {
                own.set_attr(Ns::NONE, "formatCode", format.as_deref().unwrap_or("General"));
            }
            for point in level.children_named(Ns::C, "pt") {
                let (Some(index), Some(value)) = (point.attr("idx"), point.child(Ns::C, "v").map(Element::text)) else {
                    continue;
                };
                let as_number = value.trim().parse::<f64>().ok();
                let value = match (&format, as_number) {
                    (_, None) if are_numbers => continue,
                    // A number as a category has the text that its cell shows.
                    (Some(format), Some(value)) if !are_numbers => {
                        let format = point.attr("formatCode").unwrap_or(format);
                        NumberFormat::parse(format).format(&CellValue::Number(value), DateSystem::Date1900).text
                    }
                    _ => value,
                };
                own.push(cx("pt").with_attr("idx", index).with_text(value));
            }
            own
        })
        .collect()
}
