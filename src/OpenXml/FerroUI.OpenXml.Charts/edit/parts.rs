//! The elements of a chart: titles, axes, labels, lines, and the formats of all of them.

use super::{
    child_or, child_or_new, child_value, flag, index_of, is_named, parse_id, put, put_or_remove, remove, val, AxisScale,
    ChartEditor, DataReference, GroupLines, GroupSetting, LabelContent, TrendlineOptions,
};
use crate::data::{self, dates_of, text_reference, Purpose};
use crate::draw::Part;
use crate::kind::{ChartKind, Stacking};
use crate::looks;
use crate::model::{BlankCells, ErrorAmount, ErrorBarKind, LabelPosition, LegendPosition, TrendlineKind};
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::xml::Named;
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::{units, Ns};

/// What a label of a point has for itself as soon as it has anything.
const LABEL_PARTS: [&str; 11] = [
    "numFmt",
    "spPr",
    "txPr",
    "dLblPos",
    "showLegendKey",
    "showVal",
    "showCatName",
    "showSerName",
    "showPercent",
    "showBubbleSize",
    "separator",
];

pub(super) const EMPTY_TEXT: &str =
    r#"<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr/></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr>"#;

/// Calls `change` with the properties that the paragraphs of a text start with.
pub(super) fn default_properties(body: &mut Element, change: &mut impl FnMut(&mut Element)) {
    for paragraph in body.elements_mut().filter(|child| child.is(Ns::A, "p")) {
        if paragraph.child(Ns::A, "pPr").is_none() {
            paragraph.children.insert(0, Node::Element(Element::new(Ns::A, "pPr")));
        }
        let Some(properties) = paragraph.child_mut(Ns::A, "pPr") else { continue };
        if properties.child(Ns::A, "defRPr").is_none() {
            put(properties, Element::new(Ns::A, "defRPr"));
        }
        if let Some(properties) = properties.child_mut(Ns::A, "defRPr") {
            change(properties);
        }
    }
}

/// The rich text of a title, or a new one that looks like its automatic text.
fn rich_of(title: &Element) -> Element {
    if let Some(rich) = title.child(Ns::C, "tx").and_then(|text| text.child(Ns::C, "rich")) {
        return rich.clone();
    }
    let mut body = title.child(Ns::C, "txPr").cloned().unwrap_or_else(|| looks::fragment(EMPTY_TEXT));
    body.local = "rich".into();
    body
}

/// The child with a number, which is made by `new` where it is missing.
fn indexed<'a>(parent: &'a mut Element, name: &str, index: u32, new: impl FnOnce(Element) -> Element) -> Option<&'a mut Element> {
    let is_it = |child: &Element| child.local == *name && index_of(child, "idx") == Some(index);
    if !parent.elements().any(is_it) {
        // They are in the order of their numbers.
        let at = parent.children.iter().position(|node| {
            matches!(node, Node::Element(child) if child.local == *name && index_of(child, "idx").is_some_and(|other| other > index))
        });
        let child = new(Element::new(Ns::C, name).with_child(val("idx", index.to_string())));
        match at {
            Some(at) => parent.children.insert(at, Node::Element(child)),
            None => parent.children.push(Node::Element(child)),
        }
    }
    parent.elements_mut().find(|child| is_it(child))
}

fn nth<'a>(parent: &'a mut Element, name: &str, index: usize) -> Option<&'a mut Element> {
    parent.elements_mut().filter(|child| child.local == *name).nth(index)
}

impl ChartEditor<'_> {
    pub(super) fn axis(&mut self, id: u32) -> Option<&mut Element> {
        self.axes_mut().find(|axis| child_value(axis, "axId").and_then(parse_id) == Some(id))
    }

    /// The element that describes a part of the chart. One is made for a point, a label or an entry
    /// that has no description of its own yet.
    fn element_of(&mut self, part: Part) -> Option<&mut Element> {
        let series_of = |editor: &Self, group: usize, series: usize| editor.series_number(group, series);
        match part {
            Part::ChartArea => Some(&mut self.space),
            Part::PlotArea => Some(self.plot()),
            Part::Title => self.chart().child_mut(Ns::C, "title"),
            Part::Legend => self.chart().child_mut(Ns::C, "legend"),
            Part::LegendEntry(index) => {
                let legend = self.chart().child_mut(Ns::C, "legend")?;
                indexed(legend, "legendEntry", index, |entry| entry)
            }
            Part::Axis(id) => self.axis(id),
            Part::AxisTitle(id) => self.axis(id)?.child_mut(Ns::C, "title"),
            Part::AxisUnit(id) => self.axis(id)?.child_mut(Ns::C, "dispUnits")?.child_mut(Ns::C, "dispUnitsLbl"),
            Part::MajorGrid(id) => self.axis(id)?.child_mut(Ns::C, "majorGridlines"),
            Part::MinorGrid(id) => self.axis(id)?.child_mut(Ns::C, "minorGridlines"),
            Part::Series { group, series } => {
                let index = series_of(self, group, series);
                self.series_mut(index).map(|(_, series)| series)
            }
            Part::Point { group, series, point } => {
                let index = series_of(self, group, series);
                let (_, series) = self.series_mut(index)?;
                let format = series.child(Ns::C, "spPr").cloned();
                let marker = series.child(Ns::C, "marker").cloned();
                indexed(series, "dPt", point as u32, |mut point| {
                    point.push(flag("bubble3D", false));
                    point.children.extend(marker.into_iter().chain(format).map(Node::Element));
                    point
                })
            }
            Part::Label { group, series, point } => {
                let index = series_of(self, group, series);
                let (_, series) = self.series_mut(index)?;
                let labels = series.child_mut(Ns::C, "dLbls")?;
                // A label of its own says everything again.
                let shared: Vec<Node> = labels
                    .children
                    .iter()
                    .filter(|node| matches!(node, Node::Element(child) if LABEL_PARTS.contains(&&*child.local)))
                    .cloned()
                    .collect();
                indexed(labels, "dLbl", point as u32, |mut label| {
                    label.children.extend(shared);
                    label
                })
            }
            Part::Trendline { group, series, index } => {
                let number = series_of(self, group, series);
                nth(self.series_mut(number)?.1, "trendline", index)
            }
            Part::TrendlineLabel { group, series, index } => {
                let number = series_of(self, group, series);
                Some(child_or_new(nth(self.series_mut(number)?.1, "trendline", index)?, "trendlineLbl"))
            }
            Part::ErrorBars { group, series, index } => {
                let number = series_of(self, group, series);
                nth(self.series_mut(number)?.1, "errBars", index)
            }
            Part::SeriesLines(group) => self.groups_mut().nth(group)?.child_mut(Ns::C, "serLines"),
            Part::DropLines(group) => self.groups_mut().nth(group)?.child_mut(Ns::C, "dropLines"),
            Part::HighLowLines(group) => self.groups_mut().nth(group)?.child_mut(Ns::C, "hiLowLines"),
            Part::UpBars(group) => self.groups_mut().nth(group)?.child_mut(Ns::C, "upDownBars")?.child_mut(Ns::C, "upBars"),
            Part::DownBars(group) => self.groups_mut().nth(group)?.child_mut(Ns::C, "upDownBars")?.child_mut(Ns::C, "downBars"),
            Part::DataTable => self.plot().child_mut(Ns::C, "dTable"),
            Part::Floor => Some(child_or_new(self.chart(), "floor")),
            Part::SideWall => Some(child_or_new(self.chart(), "sideWall")),
            Part::BackWall => Some(child_or_new(self.chart(), "backWall")),
        }
    }

    /// Changes the element of a part, for what has no function here. Its children go to their places
    /// afterwards. `false` where the chart does not have the part.
    pub fn change_element(&mut self, part: Part, change: impl FnOnce(&mut Element)) -> bool {
        let Some(element) = self.element_of(part) else { return false };
        change(element);
        self.finish();
        true
    }

    /// Changes the element of a group of series, such as `c:barChart`.
    pub fn change_group(&mut self, group: usize, change: impl FnOnce(&mut Element)) -> bool {
        let Some(element) = self.groups_mut().nth(group) else { return false };
        change(element);
        self.finish();
        true
    }

    /// Changes `c:chart`.
    pub fn change_chart(&mut self, change: impl FnOnce(&mut Element)) {
        change(self.chart());
        self.finish();
    }

    /// Changes the format of a part: `change` gets its `c:spPr`, for the setters of
    /// [`ShapeProperties`]. `false` where the chart does not have the part.
    ///
    /// [`ShapeProperties`]: ferroui_drawingml::properties::ShapeProperties
    pub fn format(&mut self, part: Part, change: impl FnOnce(&mut Element)) -> bool {
        // A label is not formatted by itself but with its text.
        let Some(element) = self.element_of(part) else { return false };
        change(child_or_new(element, "spPr"));
        self.finish();
        true
    }

    /// Changes the format of the markers of a series or of one point.
    pub fn format_marker(&mut self, part: Part, change: impl FnOnce(&mut Element)) -> bool {
        if !matches!(part, Part::Series { .. } | Part::Point { .. }) {
            return false;
        }
        let Some(element) = self.element_of(part) else { return false };
        change(child_or_new(element, "marker"));
        self.finish();
        true
    }

    /// Changes the look of the texts of a part: `change` gets the properties that its text starts
    /// with (`a:defRPr`), and those of each of its runs.
    pub fn format_text(&mut self, part: Part, mut change: impl FnMut(&mut Element)) -> bool {
        let Some(element) = self.element_of(part) else { return false };
        let has_rich = element.child(Ns::C, "tx").is_some_and(|text| text.child(Ns::C, "rich").is_some());
        if !has_rich {
            let body = child_or(element, "txPr", || looks::fragment(EMPTY_TEXT));
            default_properties(body, &mut change);
        } else if let Some(rich) = element.child_mut(Ns::C, "tx").and_then(|text| text.child_mut(Ns::C, "rich")) {
            default_properties(rich, &mut change);
            rich.visit_mut(&mut |element| {
                if matches!(&*element.local, "rPr" | "endParaRPr") && element.ns == Ns::A {
                    change(element);
                }
            });
        }
        self.finish();
        true
    }

    /// Takes a part away, as the Delete key does. `false` where it cannot be.
    pub fn delete(&mut self, part: Part) -> bool {
        let is_done = match part {
            Part::Title => {
                let is_there = remove(self.chart(), "title");
                put(self.chart(), flag("autoTitleDeleted", true));
                is_there
            }
            Part::Legend => remove(self.chart(), "legend"),
            Part::LegendEntry(_) => self.element_of(part).is_some_and(|entry| {
                put(entry, flag("delete", true));
                true
            }),
            Part::Axis(id) => self.axis(id).is_some_and(|axis| {
                put(axis, flag("delete", true));
                true
            }),
            Part::AxisTitle(id) => self.axis(id).is_some_and(|axis| remove(axis, "title")),
            Part::AxisUnit(id) => {
                self.axis(id).and_then(|axis| axis.child_mut(Ns::C, "dispUnits")).is_some_and(|unit| remove(unit, "dispUnitsLbl"))
            }
            Part::MajorGrid(id) => self.axis(id).is_some_and(|axis| remove(axis, "majorGridlines")),
            Part::MinorGrid(id) => self.axis(id).is_some_and(|axis| remove(axis, "minorGridlines")),
            Part::Series { group, series } => {
                let index = self.series_number(group, series);
                self.remove_series(index)
            }
            Part::Label { .. } => self.element_of(part).is_some_and(|label| {
                label.children.retain(|node| is_named(node, "idx"));
                label.push(flag("delete", true));
                true
            }),
            Part::Trendline { group, series, index } => self.delete_nth(group, series, "trendline", index),
            Part::ErrorBars { group, series, index } => self.delete_nth(group, series, "errBars", index),
            Part::TrendlineLabel { group, series, index } => {
                let parent = self.element_of(Part::Trendline { group, series, index });
                parent.is_some_and(|line| {
                    put(line, flag("dispRSqr", false));
                    put(line, flag("dispEq", false));
                    remove(line, "trendlineLbl");
                    true
                })
            }
            Part::SeriesLines(group) => self.groups_mut().nth(group).is_some_and(|group| remove(group, "serLines")),
            Part::DropLines(group) => self.groups_mut().nth(group).is_some_and(|group| remove(group, "dropLines")),
            Part::HighLowLines(group) => self.groups_mut().nth(group).is_some_and(|group| remove(group, "hiLowLines")),
            Part::UpBars(group) | Part::DownBars(group) => {
                self.groups_mut().nth(group).is_some_and(|group| remove(group, "upDownBars"))
            }
            Part::DataTable => remove(self.plot(), "dTable"),
            Part::ChartArea | Part::PlotArea | Part::Point { .. } | Part::Floor | Part::SideWall | Part::BackWall => false,
        };
        self.finish();
        is_done
    }

    fn delete_nth(&mut self, group: usize, series: usize, name: &str, index: usize) -> bool {
        let number = self.series_number(group, series);
        let Some((_, series)) = self.series_mut(number) else { return false };
        let at = series.children.iter().enumerate().filter(|(_, node)| is_named(node, name)).nth(index);
        let Some(at) = at.map(|(at, _)| at) else { return false };
        series.children.remove(at);
        true
    }

    /// Shows the title of the chart or of an axis. Without a text, the title has the automatic one:
    /// the name of the only series.
    pub fn set_title(&mut self, part: Part, text: Option<&str>) -> bool {
        let place = self.place;
        let title = match part {
            Part::Title => {
                let chart = self.chart();
                put(chart, flag("autoTitleDeleted", false));
                child_or(chart, "title", || looks::title(place))
            }
            Part::AxisTitle(id) => {
                let Some(axis) = self.axis(id) else { return false };
                let is_vertical = matches!(child_value(axis, "axPos"), Some("l" | "r"));
                child_or(axis, "title", || looks::axis_title(place, is_vertical))
            }
            Part::AxisUnit(_) => match self.element_of(part) {
                Some(label) => label,
                None => return false,
            },
            _ => return false,
        };
        match text {
            Some(text) => {
                let mut rich = rich_of(title);
                let run_properties = rich.descendant(Ns::A, "rPr").cloned();
                let paragraph = rich.child(Ns::A, "p").cloned();
                rich.children.retain(|node| !is_named(node, "p"));
                for line in text.split('\n') {
                    let mut new = Element::new(Ns::A, "p");
                    if let Some(properties) = paragraph.as_ref().and_then(|paragraph| paragraph.child(Ns::A, "pPr")) {
                        new.push(properties.clone());
                    }
                    let properties =
                        run_properties.clone().unwrap_or_else(|| Element::new(Ns::A, "rPr").with_attr("lang", "en-US"));
                    if !line.is_empty() {
                        let text = Element::new(Ns::A, "t").with_text(line);
                        new.push(Element::new(Ns::A, "r").with_child(properties).with_child(text));
                    }
                    rich.push(new);
                }
                put(title, Element::new(Ns::C, "tx").with_child(rich));
                remove(title, "txPr");
            }
            None => {
                let body = title.child(Ns::C, "tx").and_then(|text| text.child(Ns::C, "rich")).cloned();
                if let Some(mut body) = body {
                    body.local = "txPr".into();
                    body.visit_mut(&mut |element| {
                        element.children.retain(|node| !is_named(node, "r") && !is_named(node, "fld") && !is_named(node, "br"));
                    });
                    put(title, body);
                }
                remove(title, "tx");
            }
        }
        self.finish();
        true
    }

    /// Gives a title a text with formats of its own, as an editor of texts makes it.
    pub fn set_title_body(&mut self, part: Part, text: &TextBody) -> bool {
        if !self.set_title(part, Some("")) {
            return false;
        }
        let body = text.write(Ns::C, "rich");
        let Some(title) = self.element_of(part) else { return false };
        put(title, Element::new(Ns::C, "tx").with_child(body));
        self.finish();
        true
    }

    /// Takes the text of a title, or the name of a series, from a cell.
    pub fn set_title_reference(&mut self, part: Part, text: &DataReference) -> bool {
        if !matches!(part, Part::Series { .. }) && !self.set_title(part, None) {
            return false;
        }
        let dates = dates_of(&self.space);
        let Some(element) = self.element_of(part) else { return false };
        put(element, Element::new(Ns::C, "tx").with_child(text_reference(&text.formula, &text.cells, dates)));
        self.finish();
        true
    }

    /// Lets a title or the legend lie over the plot area.
    pub fn set_overlay(&mut self, part: Part, is_over: bool) -> bool {
        if !matches!(part, Part::Title | Part::Legend | Part::AxisTitle(_)) {
            return false;
        }
        let Some(element) = self.element_of(part) else { return false };
        put(element, flag("overlay", is_over));
        self.finish();
        true
    }

    /// Shows the legend at a side of the chart, or takes it away.
    pub fn set_legend(&mut self, position: Option<LegendPosition>) {
        let place = self.place;
        let chart = self.chart();
        match position {
            Some(position) => {
                let legend = child_or(chart, "legend", || looks::legend(place, position.name()));
                put(legend, val("legendPos", position.name()));
                remove(legend, "layout");
            }
            None => {
                remove(chart, "legend");
            }
        }
        self.finish();
    }

    /// Puts a part where the user has moved it: from the corner, in parts of the size of the chart.
    /// Without a place it goes back to the automatic one.
    pub fn set_layout(&mut self, part: Part, area: Option<ferroui_geometry::Rect>) -> bool {
        let has_size = matches!(part, Part::PlotArea | Part::Legend);
        if !has_size && !matches!(part, Part::Title | Part::AxisTitle(_) | Part::AxisUnit(_)) {
            return false;
        }
        let Some(element) = self.element_of(part) else { return false };
        let layout = area.map(|area| {
            let mut manual = Element::new(Ns::C, "manualLayout");
            if part == Part::PlotArea {
                manual.push(val("layoutTarget", "inner"));
            }
            manual.push(val("xMode", "edge"));
            manual.push(val("yMode", "edge"));
            let mut values = vec![("x", area.x), ("y", area.y)];
            if has_size {
                values.extend([("w", area.width), ("h", area.height)]);
            }
            for (name, value) in values {
                manual.push(val(name, value.clamp(0.0, 1.0).to_string()));
            }
            Element::new(Ns::C, "layout").with_child(manual)
        });
        put_or_remove(element, "layout", layout);
        self.finish();
        true
    }

    /// Shows or hides an axis.
    pub fn set_axis_shown(&mut self, id: u32, is_shown: bool) -> bool {
        let Some(axis) = self.axis(id) else { return false };
        put(axis, flag("delete", !is_shown));
        self.finish();
        true
    }

    /// Shows or hides the gridlines of an axis.
    pub fn set_grid(&mut self, id: u32, is_major: bool, is_shown: bool) -> bool {
        let Some(axis) = self.axis(id) else { return false };
        let name = if is_major { "majorGridlines" } else { "minorGridlines" };
        if !is_shown {
            remove(axis, name);
        } else if axis.child(Ns::C, name).is_none() {
            put(axis, looks::grid(name));
        }
        self.finish();
        true
    }

    /// Says where an axis begins and ends and how far its marks are apart.
    pub fn set_scale(&mut self, id: u32, scale: &AxisScale) -> bool {
        let Some(axis) = self.axis(id) else { return false };
        let number = |name: &str, number: Option<f64>| {
            number.filter(|number| number.is_finite()).map(|number| val(name, number.to_string()))
        };
        let positive = |number: Option<f64>| number.filter(|number| *number > 0.0);
        let scaling = child_or_new(axis, "scaling");
        put(scaling, val("orientation", if scale.is_reversed { "maxMin" } else { "minMax" }));
        put_or_remove(scaling, "min", number("min", scale.minimum));
        put_or_remove(scaling, "max", number("max", scale.maximum));
        put_or_remove(scaling, "logBase", number("logBase", scale.log_base.map(|base| base.clamp(2.0, 1000.0))));
        if matches!(&*axis.local, "valAx" | "dateAx") {
            put_or_remove(axis, "majorUnit", number("majorUnit", positive(scale.major_unit)));
            put_or_remove(axis, "minorUnit", number("minorUnit", positive(scale.minor_unit)));
        }
        self.finish();
        true
    }

    /// Gives the labels of an axis or of a series a number format. Without one they have that of
    /// the cells.
    pub fn set_number_format(&mut self, part: Part, code: Option<&str>) -> bool {
        let element = match part {
            Part::Axis(_) => self.element_of(part),
            Part::Series { .. } => self.element_of(part).and_then(|series| series.child_mut(Ns::C, "dLbls")),
            Part::Label { .. } | Part::TrendlineLabel { .. } => self.element_of(part),
            _ => None,
        };
        let Some(element) = element else { return false };
        let is_linked = if code.is_some() { "0" } else { "1" };
        put(
            element,
            Element::new(Ns::C, "numFmt").with_attr("formatCode", code.unwrap_or("General")).with_attr("sourceLinked", is_linked),
        );
        self.finish();
        true
    }

    /// Shows labels at the points of a series, or of all of them, or takes them away. A position
    /// that the kind of the series does not have is left out.
    pub fn set_labels(&mut self, series: Option<usize>, content: Option<LabelContent>, position: Option<LabelPosition>) {
        let place = self.place;
        let count = self.all_series().count();
        for index in (0..count).filter(|index| series.is_none_or(|series| series == *index)) {
            let Some((kind, series)) = self.series_mut(index) else { continue };
            if !kind.allows("dLbls") {
                continue;
            }
            let Some(content) = content else {
                remove(series, "dLbls");
                continue;
            };
            let is_off = series
                .child(Ns::C, "dLbls")
                .is_some_and(|labels| labels.child(Ns::C, "delete").is_some_and(|delete| units::on_off(delete.attr("val"))));
            if is_off {
                remove(series, "dLbls");
            }
            let labels = child_or(series, "dLbls", || looks::labels(place));
            // Labels of single points say it for themselves, and are to follow.
            let own = labels.elements_mut().filter(|child| child.local == "dLbl" && child.child(Ns::C, "delete").is_none());
            let mut own: Vec<&mut Element> = own.collect();
            let allowed = position.filter(|position| kind.label_positions().contains(position));
            let set = |element: &mut Element| {
                for (name, is_on) in [
                    ("showLegendKey", content.key),
                    ("showVal", content.value),
                    ("showCatName", content.category),
                    ("showSerName", content.series),
                    ("showPercent", content.percent),
                    ("showBubbleSize", content.size),
                ] {
                    put(element, flag(name, is_on));
                }
                put_or_remove(element, "dLblPos", allowed.map(|position| val("dLblPos", position.name())));
            };
            for label in &mut own {
                set(label);
            }
            set(labels);
            if kind.varies_colors() && kind != ChartKind::Doughnut {
                put(labels, flag("showLeaderLines", true));
            }
        }
        self.finish();
    }

    /// Shows the data below the chart, with the keys of the legend or without, or hides it.
    pub fn set_data_table(&mut self, keys: Option<bool>) -> bool {
        let allowed = self.groups().filter_map(ChartKind::of_group).all(ChartKind::allows_data_table);
        if !allowed && keys.is_some() {
            return false;
        }
        let place = self.place;
        let plot = self.plot();
        match keys {
            Some(has_keys) => {
                let table = child_or(plot, "dTable", || looks::data_table(place, has_keys));
                put(table, flag("showKeys", has_keys));
            }
            None => {
                remove(plot, "dTable");
            }
        }
        self.finish();
        true
    }

    /// Adds a trendline to a series. Its numbers and its name are set with [`set_trendline`].
    ///
    /// [`set_trendline`]: Self::set_trendline
    pub fn add_trendline(&mut self, series: usize, kind: TrendlineKind) -> bool {
        let count = self.all_series().count();
        let automatic = self.color(series, count);
        let Some((chart, series)) = self.series_mut(series) else { return false };
        if !chart.allows_trendline() {
            return false;
        }
        let color = series.child(Ns::C, "spPr").and_then(looks::color_in).unwrap_or(automatic);
        let line = Element::new(Ns::A, "ln")
            .with_attr("w", "19050")
            .with_attr("cap", "rnd")
            .with_child(Element::new(Ns::A, "solidFill").with_child(color))
            .with_child(Element::new(Ns::A, "prstDash").with_attr("val", "sysDot"));
        let mut trendline = Element::new(Ns::C, "trendline")
            .with_child(Element::new(Ns::C, "spPr").with_child(line))
            .with_child(val("trendlineType", kind.name()))
            .with_child(flag("dispRSqr", false))
            .with_child(flag("dispEq", false));
        match kind {
            TrendlineKind::Polynomial => trendline.push(val("order", "2")),
            TrendlineKind::MovingAverage => trendline.push(val("period", "2")),
            _ => {}
        }
        series.push(trendline);
        self.finish();
        true
    }

    /// Changes the settings of a trendline.
    pub fn set_trendline(&mut self, part: Part, options: &TrendlineOptions) -> bool {
        if !matches!(part, Part::Trendline { .. }) {
            return false;
        }
        let Some(line) = self.element_of(part) else { return false };
        let number = |name: &str, number: Option<f64>| {
            number.filter(|number| number.is_finite()).map(|number| val(name, number.to_string()))
        };
        let kind = options.kind;
        let name = options.name.as_deref().filter(|name| !name.is_empty());
        put_or_remove(line, "name", name.map(|name| Element::new(Ns::C, "name").with_text(name)));
        put(line, val("trendlineType", kind.name()));
        let order = (kind == TrendlineKind::Polynomial).then(|| val("order", options.order.clamp(2, 6).to_string()));
        put_or_remove(line, "order", order);
        let period = (kind == TrendlineKind::MovingAverage).then(|| val("period", options.period.max(2).to_string()));
        put_or_remove(line, "period", period);
        let is_average = kind == TrendlineKind::MovingAverage;
        let distance = |distance: f64| Some(distance).filter(|distance| *distance > 0.0 && !is_average);
        put_or_remove(line, "forward", number("forward", distance(options.forward)));
        put_or_remove(line, "backward", number("backward", distance(options.backward)));
        let can_cross = matches!(kind, TrendlineKind::Linear | TrendlineKind::Exponential | TrendlineKind::Polynomial);
        put_or_remove(line, "intercept", number("intercept", options.intercept.filter(|_| can_cross)));
        put(line, flag("dispRSqr", options.shows_r_squared && !is_average));
        put(line, flag("dispEq", options.shows_equation && !is_average));
        self.finish();
        true
    }

    /// Shows error bars at a series, or takes them away. Only scatter and bubble charts have
    /// horizontal ones.
    pub fn set_error_bars(&mut self, series: usize, is_horizontal: bool, bars: Option<(ErrorBarKind, ErrorAmount, f64)>) -> bool {
        let Some((chart, series)) = self.series_mut(series) else { return false };
        if !chart.allows_error_bars() || (is_horizontal && !chart.has_x_values()) {
            return false;
        }
        let direction = if is_horizontal { "x" } else { "y" };
        let is_it = |child: &Element| child.local == "errBars" && child_value(child, "errDir").unwrap_or("y") == direction;
        let old = series.elements().find(|child| is_it(child)).cloned();
        series.children.retain(|node| !matches!(node, Node::Element(child) if is_it(child)));
        if let Some((kind, amount, value)) = bars {
            let mut element = old.unwrap_or_else(|| {
                let line = looks::thin_line(65).replace("<c:spPr>", "<c:spPr><a:noFill/>");
                Element::new(Ns::C, "errBars").with_child(flag("noEndCap", false)).with_child(looks::fragment(&line))
            });
            put(&mut element, val("errDir", direction));
            put(&mut element, val("errBarType", kind.name()));
            put(&mut element, val("errValType", amount.name()));
            let has_value = matches!(amount, ErrorAmount::Fixed | ErrorAmount::Percentage | ErrorAmount::StandardDeviation);
            put_or_remove(&mut element, "val", has_value.then(|| val("val", value.abs().to_string())));
            if amount != ErrorAmount::Custom {
                remove(&mut element, "plus");
                remove(&mut element, "minus");
            }
            series.push(element);
        }
        self.finish();
        true
    }

    /// Takes the lengths of error bars from cells.
    pub fn set_error_cells(&mut self, part: Part, plus: &DataReference, minus: &DataReference) -> bool {
        let purpose = Purpose { is_value: true, across: false, dates: dates_of(&self.space) };
        if !matches!(part, Part::ErrorBars { .. }) {
            return false;
        }
        let Some(bars) = self.element_of(part) else { return false };
        put(bars, val("errValType", ErrorAmount::Custom.name()));
        remove(bars, "val");
        for (name, data) in [("plus", plus), ("minus", minus)] {
            put(bars, Element::new(Ns::C, name).with_child(data::reference(&data.formula, &data.cells, purpose)));
        }
        self.finish();
        true
    }

    /// Shows or hides lines between the series of a group.
    pub fn set_lines(&mut self, group: usize, lines: GroupLines, is_shown: bool) -> bool {
        let Some(group) = self.groups_mut().nth(group) else { return false };
        let kind = ChartKind::of_group(group);
        let is_line = matches!(kind, Some(ChartKind::Line { .. } | ChartKind::Stock { .. }));
        let is_stacked_bar = matches!(
            kind,
            Some(ChartKind::Column(stacking) | ChartKind::Bar(stacking)) if stacking != Stacking::None
        );
        let (name, is_allowed) = match lines {
            GroupLines::Drop => {
                ("dropLines", is_line || matches!(kind, Some(ChartKind::Line3D | ChartKind::Area(_) | ChartKind::Area3D(_))))
            }
            GroupLines::HighLow => ("hiLowLines", is_line),
            GroupLines::Series => {
                let has_connectors = matches!(kind, Some(ChartKind::PieOfPie | ChartKind::BarOfPie | ChartKind::Waterfall));
                ("serLines", is_stacked_bar || has_connectors)
            }
            GroupLines::UpDownBars => ("upDownBars", is_line),
        };
        if !is_shown {
            remove(group, name);
        } else if !is_allowed {
            return false;
        } else if group.child(Ns::C, name).is_none() {
            let new = match lines {
                GroupLines::UpDownBars => {
                    looks::group(ChartKind::Stock { has_open: true, has_volume: false }).child(Ns::C, name).cloned()
                }
                _ => Some(Element::new(Ns::C, name).with_child(looks::fragment(&looks::thin_line(75)))),
            };
            if let Some(new) = new {
                group.push(new);
            }
        }
        self.finish();
        true
    }

    /// Changes a number that all series of a group share.
    pub fn set_group_value(&mut self, group: usize, setting: GroupSetting, value: f64) -> bool {
        let Some(group) = self.groups_mut().nth(group) else { return false };
        let element = &*group.local;
        let is_bar = matches!(element, "barChart" | "bar3DChart");
        let (name, range, is_allowed) = match setting {
            GroupSetting::GapWidth => {
                let is_extended = matches!(element, "waterfallChart" | "histogramChart" | "boxWhiskerChart" | "funnelChart");
                ("gapWidth", (0.0, 500.0), is_bar || is_extended || element == "ofPieChart")
            }
            GroupSetting::Overlap => ("overlap", (-100.0, 100.0), element == "barChart"),
            GroupSetting::GapDepth => ("gapDepth", (0.0, 500.0), matches!(element, "bar3DChart" | "line3DChart" | "area3DChart")),
            GroupSetting::FirstAngle => ("firstSliceAng", (0.0, 360.0), matches!(element, "pieChart" | "doughnutChart")),
            GroupSetting::HoleSize => ("holeSize", (1.0, 90.0), element == "doughnutChart"),
            GroupSetting::BubbleScale => ("bubbleScale", (0.0, 300.0), element == "bubbleChart"),
            GroupSetting::SecondPlotSize => ("secondPieSize", (5.0, 200.0), element == "ofPieChart"),
        };
        if !is_allowed || !value.is_finite() {
            return false;
        }
        put(group, val(name, (value.clamp(range.0, range.1).round() as i64).to_string()));
        self.finish();
        true
    }

    /// How far the parts of a pie are from its middle, or one of them, in percent of its radius.
    pub fn set_explosion(&mut self, part: Part, percent: f64) -> bool {
        let (Part::Series { group, series } | Part::Point { group, series, .. }) = part else { return false };
        let number = self.series_number(group, series);
        if !self.series_mut(number).is_some_and(|(kind, _)| kind.allows("explosion")) {
            return false;
        }
        let Some(element) = self.element_of(part) else { return false };
        let percent = percent.clamp(0.0, 400.0).round();
        put_or_remove(element, "explosion", (percent > 0.0).then(|| val("explosion", percent.to_string())));
        self.finish();
        true
    }

    /// How empty cells are shown, and whether hidden cells are.
    pub fn set_blanks(&mut self, blanks: BlankCells, shows_hidden: bool) {
        let chart = self.chart();
        put(chart, val("dispBlanksAs", blanks.name()));
        put(chart, flag("plotVisOnly", !shows_hidden));
        self.finish();
    }

    /// Turns a chart with depth.
    pub fn set_view(&mut self, elevation: f64, turn: f64, perspective: Option<f64>) -> bool {
        let Some(view) = self.chart().child_mut(Ns::C, "view3D") else { return false };
        put(view, val("rotX", elevation.clamp(-90.0, 90.0).round().to_string()));
        put(view, val("rotY", turn.rem_euclid(360.0).round().to_string()));
        if let Some(perspective) = perspective {
            put(view, val("perspective", perspective.clamp(0.0, 240.0).round().to_string()));
            put(view, flag("rAngAx", false));
        }
        self.finish();
        true
    }

    /// Gives the chart rounded corners.
    pub fn set_rounded_corners(&mut self, is_rounded: bool) {
        put(&mut self.space, flag("roundedCorners", is_rounded));
        self.finish();
    }
}
