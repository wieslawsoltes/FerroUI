//! The groups, the series and the axes of a chart: their kinds and their data.

use super::{
    child_or_new, child_value, flag, index_of, is_axis, is_group, is_named, put, put_or_remove, remove, val, ChartEditor,
    DataReference, SeriesData,
};
use crate::data::{self, dates_of, text_reference, Purpose};
use crate::kind::{Axes, ChartFamily, ChartKind, ScatterLines, Stacking};
use crate::looks::{self, ChartColors, NewAxis};
use crate::model::{BinLimit, BinsBy, ChartSpace, LabelPosition, SeriesLayout};
use crate::read::Defaults;
use ferroui_drawingml::xml::Named;
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::Ns;
use ferroui_spreadsheet_core::{DateSystem, NumberFormat};

/// More points than this do not get a color of their own in the file.
const MAXIMUM_COLORED: usize = 1000;
/// The identifier of the first axis of a new chart.
const FIRST_AXIS: u32 = 500_000_001;

/// What a series of a kind has beside its format and its data.
fn complete(series: &mut Element, kind: ChartKind, colors: ChartColors) {
    match kind {
        ChartKind::Line { .. } | ChartKind::Line3D | ChartKind::Stock { .. } => put(series, flag("smooth", false)),
        ChartKind::Scatter { lines, .. } => put(series, flag("smooth", lines == ScatterLines::Smooth)),
        ChartKind::Bubble | ChartKind::Bubble3D => {
            put(series, flag("invertIfNegative", false));
            put(series, flag("bubble3D", kind == ChartKind::Bubble3D));
        }
        kind if kind.allows("invertIfNegative") && series.child(Ns::C, "invertIfNegative").is_none() => {
            put(series, flag("invertIfNegative", false));
        }
        _ => {}
    }
    if kind.varies_colors() {
        color_points(series, kind, colors);
    }
}

/// Gives each part of a pie its color, and takes away those of points that are not there.
fn color_points(series: &mut Element, kind: ChartKind, colors: ChartColors) {
    let count = point_count(series);
    let known: Vec<u32> =
        series.elements().filter(|child| child.local == "dPt").filter_map(|point| index_of(point, "idx")).collect();
    series.children.retain(|node| {
        !matches!(node, Node::Element(point) if point.local == "dPt"
            && index_of(point, "idx").is_none_or(|index| index as usize >= count))
    });
    for index in (0..count.min(MAXIMUM_COLORED)).filter(|index| !known.contains(&(*index as u32))) {
        let point = Element::new(Ns::C, "dPt")
            .with_child(val("idx", index.to_string()))
            .with_child(flag("bubble3D", false))
            .with_child(looks::slice_format(kind, &colors.color(index, count).write()));
        series.push(point);
    }
}

fn put_data(series: &mut Element, kind: ChartKind, data: &SeriesData, dates: DateSystem) {
    let across = data.values.cells.columns > data.values.cells.rows();
    let refer = |name: &str, reference: &DataReference, is_value: bool| {
        let purpose = Purpose { is_value, across, dates };
        Element::new(Ns::C, name).with_child(data::reference(&reference.formula, &reference.cells, purpose))
    };
    let name = data.name.as_ref().map(|name| {
        let text = || name.cells.cells.first().and_then(|cell| cell.text(dates)).unwrap_or_default();
        Element::new(Ns::C, "tx").with_child(match name.formula.is_empty() {
            true => Element::new(Ns::C, "v").with_text(&*text()),
            false => text_reference(&name.formula, &name.cells, dates),
        })
    });
    put_or_remove(series, "tx", name);
    let (categories, values) = if kind.has_x_values() { ("xVal", "yVal") } else { ("cat", "val") };
    put_or_remove(series, categories, data.categories.as_ref().map(|data| refer(categories, data, false)));
    put(series, refer(values, &data.values, true));
    let sizes = data.sizes.as_ref().filter(|_| kind.has_sizes());
    put_or_remove(series, "bubbleSize", sizes.map(|data| refer("bubbleSize", data, true)));
}

/// `cx:layoutPr` with what a kind has of a form.
fn written_layout(mut element: Element, kind: ChartKind, layout: &SeriesLayout) -> Element {
    let cx = |name: &str| Element::new(Ns::CX, name);
    match kind {
        ChartKind::Treemap => {
            put(&mut element, cx("parentLabelLayout").with_attr("val", layout.parent_labels.name()));
        }
        ChartKind::Waterfall => {
            let totals = layout.totals.iter().map(|total| cx("idx").with_attr("val", total.to_string()));
            put(&mut element, cx("subtotals").with_children(totals));
        }
        ChartKind::BoxWhisker => {
            let shown = [
                ("meanLine", layout.has_mean_line),
                ("meanMarker", layout.has_mean_markers),
                ("nonoutliers", layout.has_inner_points),
                ("outliers", layout.has_outliers),
            ];
            let shown = shown
                .into_iter()
                .fold(cx("visibility"), |element, (name, is_shown)| element.with_attr(name, if is_shown { "1" } else { "0" }));
            put(&mut element, shown);
            let method = if layout.is_inclusive { "inclusive" } else { "exclusive" };
            put(&mut element, cx("statistics").with_attr("quartileMethod", method));
        }
        ChartKind::Histogram | ChartKind::Pareto => {
            remove(&mut element, "binning");
            remove(&mut element, "aggregation");
            let bins = layout.bins;
            if bins.by == BinsBy::Category {
                element.push(cx("aggregation"));
                return element;
            }
            let mut binning = cx("binning").with_attr("intervalClosed", if bins.is_left_closed { "l" } else { "r" });
            for (name, limit) in [("underflow", bins.underflow), ("overflow", bins.overflow)] {
                match limit {
                    Some(BinLimit::Automatic) => binning.set_attr(Ns::NONE, name, "auto"),
                    Some(BinLimit::At(number)) => binning.set_attr(Ns::NONE, name, number.to_string()),
                    None => {}
                }
            }
            match bins.by {
                BinsBy::Width(width) => binning.push(cx("binSize").with_attr("val", width.to_string())),
                BinsBy::Count(count) => binning.push(cx("binCount").with_attr("val", count.to_string())),
                _ => {}
            }
            element.push(binning);
        }
        _ => {}
    }
    element
}

/// How many points a series has.
fn point_count(series: &Element) -> usize {
    let count = |name: &str| {
        let reference = series.child(Ns::C, name)?.elements().next()?;
        let cache = reference.elements().find(|child| child.local.ends_with("Cache")).unwrap_or(reference);
        index_of(cache, "ptCount")
    };
    ["val", "yVal", "cat", "xVal"].into_iter().filter_map(count).max().unwrap_or(0) as usize
}

fn has_date_categories(series: &Element) -> bool {
    let Some(reference) = series.child(Ns::C, "cat").and_then(|categories| categories.child(Ns::C, "numRef")) else {
        return false;
    };
    let code = reference.child(Ns::C, "numCache").and_then(|cache| cache.child(Ns::C, "formatCode")).map(Element::text);
    code.is_some_and(|code| NumberFormat::parse(&code).is_date())
}

/// An axis of a chart before, if there was one, as `new` is to be: its title, its format and its
/// scale stay.
fn fitted(old: Option<Element>, new: Element, is_vertical: bool) -> Element {
    let Some(old) = old else { return new };
    let mut axis = old;
    let is_other = axis.local != new.local;
    for name in ["axId", "axPos", "crossAx"] {
        if let Some(child) = new.child(Ns::C, name) {
            put(&mut axis, child.clone());
        }
    }
    if is_other {
        // What only the other type of axis has goes, and what the new one needs comes.
        const OWN: [&str; 15] = [
            "auto",
            "lblAlgn",
            "lblOffset",
            "tickLblSkip",
            "tickMarkSkip",
            "noMultiLvlLbl",
            "baseTimeUnit",
            "majorUnit",
            "majorTimeUnit",
            "minorUnit",
            "minorTimeUnit",
            "crossBetween",
            "dispUnits",
            "numFmt",
            "extLst",
        ];
        axis.children.retain(|node| !matches!(node, Node::Element(child) if OWN.contains(&&*child.local)));
        if let Some(scaling) = axis.child_mut(Ns::C, "scaling") {
            scaling.children.retain(|node| is_named(node, "orientation"));
        }
        for child in new.elements() {
            if OWN.contains(&&*child.local) || child.local == "majorGridlines" {
                put(&mut axis, child.clone());
            }
        }
        axis.local = new.local.clone();
    } else if let Some(between) = new.child(Ns::C, "crossBetween") {
        put(&mut axis, between.clone());
    }
    if let Some(title) = axis.child_mut(Ns::C, "title") {
        turn_title(title, is_vertical);
    }
    axis
}

/// Turns the title of an axis as its axis goes.
fn turn_title(title: &mut Element, is_vertical: bool) {
    title.visit_mut(&mut |element| {
        if element.is(Ns::A, "bodyPr") {
            let turn = element.attr("rot").and_then(|turn| turn.parse::<i32>().ok());
            if matches!(turn, None | Some(0 | -5_400_000)) {
                element.set_attr(Ns::NONE, "rot", if is_vertical { "-5400000" } else { "0" });
                element.set_attr(Ns::NONE, "vert", "horz");
            }
        }
    });
}

impl ChartEditor<'_> {
    pub(super) fn chart(&mut self) -> &mut Element {
        child_or_new(&mut self.space, "chart")
    }

    pub(super) fn plot(&mut self) -> &mut Element {
        child_or_new(self.chart(), "plotArea")
    }

    pub(super) fn groups(&self) -> impl Iterator<Item = &Element> {
        let plot = self.space.path(Ns::C, &["chart", "plotArea"]);
        plot.into_iter().flat_map(Element::elements).filter(|child| is_group(child))
    }

    pub(super) fn groups_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.plot().elements_mut().filter(|child| is_group(child))
    }

    pub(super) fn axes_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.plot().elements_mut().filter(|child| is_axis(child))
    }

    /// The series in the order of the part, which is the one of [`ChartSpace::series`].
    ///
    /// [`ChartSpace::series`]: crate::ChartSpace::series
    pub(super) fn all_series(&self) -> impl Iterator<Item = (ChartKind, &Element)> {
        self.groups().flat_map(|group| {
            let kind = ChartKind::of_group(group).unwrap_or(ChartKind::Column(Stacking::None));
            group.elements().filter(|child| child.local == "ser").map(move |series| (kind, series))
        })
    }

    pub(super) fn series_mut(&mut self, index: usize) -> Option<(ChartKind, &mut Element)> {
        self.groups_mut()
            .flat_map(|group| {
                let kind = ChartKind::of_group(group).unwrap_or(ChartKind::Column(Stacking::None));
                group.elements_mut().filter(|child| child.local == "ser").map(move |series| (kind, series))
            })
            .nth(index)
    }

    /// The number of a series among all, from the places of its group and of the series in it.
    pub fn series_number(&self, group: usize, series: usize) -> usize {
        let before = self.groups().take(group).map(|group| group.elements().filter(|child| child.local == "ser").count());
        before.sum::<usize>() + series
    }

    /// The kind of each group of series.
    pub fn group_kinds(&self) -> Vec<Option<ChartKind>> {
        self.groups().map(ChartKind::of_group).collect()
    }

    /// The kind of the chart; `None` for a combination of several.
    pub fn kind(&self) -> Option<ChartKind> {
        match *self.group_kinds() {
            [kind] => kind,
            [Some(ChartKind::Column(Stacking::None)), Some(ChartKind::Stock { .. })] => {
                let has_open = self.all_series().count() > 4;
                Some(ChartKind::Stock { has_open, has_volume: true })
            }
            _ => None,
        }
    }

    /// The accent color of a series or a point that has none of its own.
    pub(super) fn color(&self, index: usize, count: usize) -> Element {
        self.colors.color(index, count).write()
    }

    pub(super) fn new_series(&self, kind: ChartKind, index: usize, count: usize, data: &SeriesData) -> Element {
        let number = index.to_string();
        let mut series = Element::new(Ns::C, "ser").with_child(val("idx", &*number)).with_child(val("order", &*number));
        for part in looks::series_format(kind, &self.color(index, count)) {
            series.push(part);
        }
        put_data(&mut series, kind, data, dates_of(&self.space));
        complete(&mut series, kind, self.colors);
        self.complete_extended(&mut series, kind);
        series
    }

    /// What a series of one of the kinds of Office 2016 has beside what the others have.
    fn complete_extended(&self, series: &mut Element, kind: ChartKind) {
        if !kind.is_extended() {
            return;
        }
        remove(series, "layoutPr");
        if let Some(layout) = looks::series_layout(kind, series.child(Ns::C, "cat").is_some()) {
            put(series, layout);
        }
        if series.child(Ns::C, "dLbls").is_none() {
            series.children.extend(looks::series_labels(kind, self.place).map(Node::Element));
        }
    }

    /// An identifier that no axis has.
    fn new_id(&self, used: &[u32]) -> u32 {
        let plot = self.space.path(Ns::C, &["chart", "plotArea"]);
        let known = plot.into_iter().flat_map(Element::elements).filter(|child| is_axis(child));
        let known = known.filter_map(|axis| index_of(axis, "axId")).chain(used.iter().copied());
        known.max().unwrap_or(FIRST_AXIS - 1).max(FIRST_AXIS - 1).wrapping_add(1)
    }

    /// The axes for a kind: those of `old` that fit, and new ones.
    fn axes(&self, kind: ChartKind, old: &mut Vec<Element>, is_secondary: bool, has_dates: bool) -> Vec<Element> {
        let mut used: Vec<u32> = old.iter().filter_map(|axis| index_of(axis, "axId")).collect();
        let mut id = || {
            let id = self.new_id(&used);
            used.push(id);
            id
        };
        let is_flat = matches!(kind.axes(), Axes::None);
        if is_flat {
            return Vec::new();
        }
        let is_bar = matches!(kind.family(), ChartFamily::Bar | ChartFamily::Funnel);
        let in_category = matches!(kind.family(), ChartFamily::Area | ChartFamily::Surface) || kind == ChartKind::Line3D;
        let (along, up) = match (is_bar, is_secondary) {
            (false, false) => ("b", "l"),
            (false, true) => ("b", "r"),
            (true, false) => ("l", "b"),
            (true, true) => ("l", "t"),
        };
        let mut take = |fits: &dyn Fn(&Element) -> bool| old.iter().position(fits).map(|index| old.remove(index));
        let is_horizontal = |axis: &Element| matches!(child_value(axis, "axPos"), Some("b" | "t"));
        let has_x_values = kind.has_x_values();
        // The axis with the values goes up in every kind but bars.
        let value = take(&|axis| axis.local == "valAx" && !(is_horizontal(axis) && !is_bar))
            .or_else(|| take(&|axis| axis.local == "valAx"));
        let first = if has_x_values {
            take(&|axis| axis.local == "valAx").or_else(|| take(&|axis| matches!(&*axis.local, "catAx" | "dateAx")))
        } else {
            take(&|axis| matches!(&*axis.local, "catAx" | "dateAx")).or_else(|| take(&|axis| axis.local == "valAx"))
        };
        let depth = take(&|axis| axis.local == "serAx");
        let id_of = |axis: &Option<Element>| axis.as_ref().and_then(|axis| index_of(axis, "axId"));
        let first_id = id_of(&first).unwrap_or_else(&mut id);
        let value_id = id_of(&value).unwrap_or_else(&mut id);
        let first_element = match (has_x_values, has_dates) {
            (true, _) => "valAx",
            (false, true) => "dateAx",
            (false, false) => "catAx",
        };
        let is_radar = kind.family() == ChartFamily::Radar;
        let new_first = looks::axis(
            self.place,
            NewAxis {
                element: first_element,
                id: first_id,
                crosses: value_id,
                position: along,
                has_grid: has_x_values || is_radar,
                in_category: true,
                is_deleted: is_secondary,
                crosses_at_maximum: false,
                has_line: true,
            },
        );
        let new_value = looks::axis(
            self.place,
            NewAxis {
                element: "valAx",
                id: value_id,
                crosses: first_id,
                position: up,
                has_grid: !is_secondary,
                in_category: in_category || has_x_values,
                is_deleted: false,
                crosses_at_maximum: is_secondary,
                has_line: has_x_values,
            },
        );
        let mut axes = vec![fitted(first, new_first, is_bar), fitted(value, new_value, !is_bar)];
        if kind.axes() == Axes::Depth {
            let depth = depth.unwrap_or_else(|| {
                let id = id();
                looks::axis(
                    self.place,
                    NewAxis {
                        element: "serAx",
                        id,
                        crosses: first_id,
                        position: "b",
                        has_grid: false,
                        in_category: false,
                        is_deleted: false,
                        crosses_at_maximum: false,
                        has_line: true,
                    },
                )
            });
            axes.push(depth);
        }
        // A funnel goes from the top to the bottom, and nothing tells how long its bars are.
        if kind == ChartKind::Funnel {
            axes.truncate(1);
        }
        let is_reversed =
            axes[0].child(Ns::C, "scaling").and_then(|scaling| child_value(scaling, "orientation")) == Some("maxMin");
        if kind == ChartKind::Funnel || (kind.is_extended() && is_reversed) {
            put(child_or_new(&mut axes[0], "scaling"), val("orientation", if is_bar { "maxMin" } else { "minMax" }));
        }
        if kind == ChartKind::Pareto {
            axes.push(looks::sums_axis(self.place, id(), first_id));
        }
        axes
    }

    /// Makes the groups and the axes of a chart of a kind, from its series. Axes that are there and
    /// that fit stay.
    pub(super) fn build(&mut self, kind: ChartKind, series: Vec<Element>) {
        let has_dates = series.first().is_some_and(has_date_categories)
            && matches!(
                kind.family(),
                ChartFamily::Column | ChartFamily::Line | ChartFamily::Area | ChartFamily::Stock | ChartFamily::Bar
            );
        let plot = self.plot();
        let mut old: Vec<Element> = Vec::new();
        plot.children.retain(|node| match node {
            Node::Element(child) if is_axis(child) => {
                old.push(child.clone());
                false
            }
            Node::Element(child) => !is_group(child),
            Node::Text(_) => true,
        });
        // The volume has columns on axes of its own behind the prices.
        let parts = match kind {
            ChartKind::Stock { has_open, has_volume: true } if series.len() > 1 => {
                let mut series = series.into_iter();
                let volume: Vec<Element> = series.by_ref().take(1).collect();
                vec![
                    (ChartKind::Column(Stacking::None), volume, false),
                    (ChartKind::Stock { has_open, has_volume: false }, series.collect(), true),
                ]
            }
            kind => vec![(kind, series, false)],
        };
        let mut made = Vec::new();
        for (kind, mut series, is_secondary) in parts {
            // Nothing else shows the last price where there are no bars for it.
            if let (ChartKind::Stock { has_open: false, .. }, Some(close)) = (kind, series.last_mut()) {
                let is_hidden = close.child(Ns::C, "marker").and_then(|marker| child_value(marker, "symbol")) == Some("none");
                if is_hidden {
                    let marker = Element::new(Ns::C, "marker").with_child(val("symbol", "dot")).with_child(val("size", "5"));
                    put(close, marker.with_child(looks::fragment(&looks::thin_line(75))));
                }
            }
            let axes = self.axes(kind, &mut old, is_secondary, has_dates);
            let mut group = looks::group(kind);
            group.children.extend(series.into_iter().map(Node::Element));
            for axis in &axes {
                if let Some(id) = index_of(axis, "axId") {
                    group.push(val("axId", id.to_string()));
                }
            }
            if group.local == "bar3DChart" && axes.len() == 2 {
                group.push(val("axId", "0"));
            }
            made.push(group);
            // The identifiers of the next axes are to be others.
            for axis in axes {
                self.plot().push(axis);
            }
        }
        for group in made {
            self.plot().push(group);
        }
        if !kind.allows_data_table() {
            remove(self.plot(), "dTable");
        }
        let chart = self.chart();
        match looks::view(kind) {
            Some(view) => {
                if chart.child(Ns::C, "view3D").is_none() || matches!(kind, ChartKind::Contour { .. } | ChartKind::Pie3D) {
                    put(chart, view);
                }
                if kind != ChartKind::Pie3D && chart.child(Ns::C, "floor").is_none() {
                    for wall in looks::walls() {
                        put(chart, wall);
                    }
                }
            }
            None => {
                for name in ["view3D", "floor", "sideWall", "backWall"] {
                    remove(chart, name);
                }
            }
        }
    }

    /// What a new chart has: a title, and a legend where there is something to tell apart.
    pub(super) fn add_title_and_legend(&mut self, kind: ChartKind, count: usize) {
        let place = self.place;
        let chart = self.chart();
        put(chart, flag("autoTitleDeleted", false));
        put(chart, looks::title(place));
        if matches!(kind, ChartKind::Waterfall | ChartKind::Treemap) || (kind == ChartKind::BoxWhisker && count > 1) {
            put(chart, looks::legend(place, "t"));
        } else if count > 1 || kind.varies_colors() {
            put(chart, looks::legend(place, "b"));
        }
    }

    /// Makes the chart one of another kind. The series keep their data, names and colors. `false`
    /// where the kind needs another number of series.
    pub fn set_kind(&mut self, kind: ChartKind) -> bool {
        if kind.series_count().is_some_and(|count| count != self.all_series().count()) {
            return false;
        }
        let old = self.kind();
        if old == Some(ChartKind::Pareto) && kind != ChartKind::Pareto {
            // The axis of the sums goes with their line.
            for group in self.groups_mut() {
                let mut axes = 0;
                group.children.retain(|node| {
                    axes += usize::from(is_named(node, "axId"));
                    !is_named(node, "axId") || axes < 3
                });
            }
            self.remove_unused();
        }
        if !kind.is_extended() {
            self.space.complete();
            if old == Some(ChartKind::Funnel) {
                let scaling = self.axes_mut().next().map(|axis| child_or_new(axis, "scaling"));
                scaling.into_iter().for_each(|scaling| put(scaling, val("orientation", "minMax")));
            }
        }
        let mut series: Vec<(ChartKind, Element)> = self.all_series().map(|(kind, series)| (kind, series.clone())).collect();
        series.sort_by_key(|(_, series)| index_of(series, "order"));
        let count = series.len();
        let series: Vec<Element> = series
            .into_iter()
            .enumerate()
            .map(|(index, (old, mut series))| {
                self.convert(&mut series, old, kind.of_series(index), count);
                series
            })
            .collect();
        self.build(kind, series);
        if kind.varies_colors() && self.chart().child(Ns::C, "legend").is_none() {
            let legend = looks::legend(self.place, "b");
            put(self.chart(), legend);
        }
        self.finish();
        true
    }

    /// Makes a series one of another kind.
    fn convert(&self, series: &mut Element, old: ChartKind, kind: ChartKind, count: usize) {
        let index = index_of(series, "idx").unwrap_or(0) as usize;
        let own_color = series
            .child(Ns::C, "spPr")
            .and_then(looks::color_in)
            .or_else(|| series.child(Ns::C, "marker")?.child(Ns::C, "spPr").and_then(looks::color_in));
        // A series without a format has the one of the style of the chart; it stays so.
        let has_format = series.child(Ns::C, "spPr").is_some()
            || series.elements().any(|child| child.local == "dPt" && child.child(Ns::C, "spPr").is_some());
        let (categories, values) = if kind.has_x_values() { ("xVal", "yVal") } else { ("cat", "val") };
        for child in series.elements_mut() {
            match &*child.local {
                "cat" | "xVal" => child.local = categories.into(),
                "val" | "yVal" => child.local = values.into(),
                _ => {}
            }
        }
        series.children.retain(|node| match node {
            Node::Element(child) if child.local == "errBars" => {
                kind.allows("errBars") && (kind.has_x_values() || child_value(child, "errDir") != Some("x"))
            }
            Node::Element(child) => kind.allows(&child.local),
            Node::Text(_) => true,
        });
        let is_alike = |kind: ChartKind| (kind.is_line(), kind.varies_colors(), kind.has_sizes(), kind.has_depth());
        let is_same_look = is_alike(old) == is_alike(kind) && old.family() == kind.family();
        let color = own_color.unwrap_or_else(|| self.color(index, count));
        if !is_same_look {
            if has_format {
                remove(series, "spPr");
                remove(series, "marker");
                for part in looks::series_format(kind, &color) {
                    put(series, part);
                }
            }
            series.children.retain(|node| !is_named(node, "dPt"));
        }
        // What of the kind is in the format of the series.
        match kind {
            ChartKind::Line { has_markers, .. } | ChartKind::Scatter { has_markers, .. } | ChartKind::Radar { has_markers } => {
                let symbol = series.child(Ns::C, "marker").and_then(|marker| child_value(marker, "symbol"));
                if !has_markers {
                    put(series, looks::no_marker());
                } else if symbol == Some("none") || (has_format && symbol.is_none()) {
                    put(series, looks::marker(&color));
                }
            }
            _ => {}
        }
        if let ChartKind::Scatter { lines, .. } = kind {
            let properties = child_or_new(series, "spPr");
            let has_line = properties.child(Ns::A, "ln").is_some_and(|line| line.child(Ns::A, "noFill").is_none());
            let wants_line = lines != ScatterLines::None;
            if has_line != wants_line {
                let new = looks::series_format(kind, &color).into_iter().next();
                if let Some(new) = new {
                    put(series, new);
                }
            }
        }
        let positions = kind.label_positions();
        series.visit_mut(&mut |element| {
            if matches!(&*element.local, "dLbls" | "dLbl") {
                let position = child_value(element, "dLblPos").and_then(LabelPosition::from_name);
                if position.is_some_and(|position| !positions.contains(&position)) {
                    remove(element, "dLblPos");
                }
            }
        });
        complete(series, kind, self.colors);
        if old.element() != kind.element() {
            self.complete_extended(series, kind);
        }
        if kind.varies_colors() && !has_format {
            // The style of the chart gives the colors.
            series.children.retain(|node| !is_named(node, "dPt"));
        }
    }

    /// Shows one series as another kind, on the second axes or on the first ones.
    pub fn set_series_kind(&mut self, index: usize, kind: ChartKind, is_secondary: bool) {
        if !kind.can_combine() {
            return;
        }
        let count = self.all_series().count();
        let Some((old, series)) = self.series_mut(index) else {
            return;
        };
        let mut series = series.clone();
        let mut at = index;
        for group in self.groups_mut() {
            let own = group.elements().filter(|child| child.local == "ser").count();
            if at < own {
                let mut number = 0;
                group.children.retain(|node| {
                    let is_it = is_named(node, "ser") && number == at;
                    number += usize::from(is_named(node, "ser"));
                    !is_it
                });
                break;
            }
            at -= own;
        }
        // The axes of the first group are the first ones, also when its last series just left it.
        let axes_of = |group: &Element| -> Vec<u32> {
            group.elements().filter(|child| child.local == "axId").filter_map(|id| id.attr("val")?.trim().parse().ok()).collect()
        };
        let first = self.groups().map(&axes_of).find(|axes| !axes.is_empty()).unwrap_or_default();
        self.convert(&mut series, old, kind, count);
        let plain = |kind: ChartKind| match kind {
            ChartKind::Line { stacking, .. } => ChartKind::Line { stacking, has_markers: true },
            ChartKind::Radar { .. } => ChartKind::Radar { has_markers: true },
            ChartKind::Scatter { lines, .. } => ChartKind::Scatter {
                lines: if lines == ScatterLines::Smooth { lines } else { ScatterLines::None },
                has_markers: true,
            },
            kind => kind,
        };
        let is_there = |group: &Element| {
            let axes = axes_of(group);
            ChartKind::of_group(group).is_some_and(|own| plain(own) == plain(kind))
                && (axes.is_empty() || (axes != first) == is_secondary)
        };
        let known = self.groups().position(is_there);
        if let Some(group) = known.and_then(|known| self.groups_mut().nth(known)) {
            group.push(series);
        } else {
            let mut group = looks::group(kind);
            group.push(series);
            // Axes of another group on the same side that suit this kind too.
            let is_bar = kind.family() == ChartFamily::Bar;
            let suits = |other: &Element| {
                let axes = axes_of(other);
                let own = ChartKind::of_group(other);
                !axes.is_empty()
                    && (axes != first) == is_secondary
                    && own.is_some_and(|own| own.axes() == kind.axes() && (own.family() == ChartFamily::Bar) == is_bar)
            };
            let ids =
                if kind.axes() == Axes::None { Some(Vec::new()) } else { self.groups().find(|other| suits(other)).map(axes_of) };
            let ids = ids.unwrap_or_else(|| {
                let axes = self.axes(kind, &mut Vec::new(), is_secondary || !first.is_empty(), false);
                let ids = axes.iter().filter_map(|axis| index_of(axis, "axId")).collect();
                for axis in axes {
                    self.plot().push(axis);
                }
                ids
            });
            for id in ids {
                group.push(val("axId", id.to_string()));
            }
            // Areas are behind columns, and these behind lines.
            let rank = |group: &Element| match ChartKind::of_group(group).map(ChartKind::family) {
                Some(ChartFamily::Pie) => 0,
                Some(ChartFamily::Area) => 1,
                Some(ChartFamily::Column | ChartFamily::Bar) => 2,
                Some(ChartFamily::Line) => 3,
                _ => 4,
            };
            let own = rank(&group);
            let plot = self.plot();
            let after = |node: &Node| matches!(node, Node::Element(child) if is_group(child) && rank(child) > own);
            let end = |node: &Node| matches!(node, Node::Element(child) if is_axis(child));
            let at = plot.children.iter().position(|node| after(node) || end(node)).unwrap_or(plot.children.len());
            plot.children.insert(at, Node::Element(group));
        }
        self.remove_unused();
        self.finish();
    }

    /// Takes away groups without series and axes without a group.
    fn remove_unused(&mut self) {
        let plot = self.plot();
        plot.children
            .retain(|node| !matches!(node, Node::Element(child) if is_group(child) && child.child(Ns::C, "ser").is_none()));
        let used: Vec<String> = plot
            .elements()
            .filter(|child| is_group(child))
            .flat_map(|group| group.elements().filter(|child| child.local == "axId"))
            .filter_map(|id| id.attr("val").map(str::to_owned))
            .collect();
        if used.is_empty() && plot.elements().any(is_group) {
            plot.children.retain(|node| !matches!(node, Node::Element(child) if is_axis(child)));
        } else if !used.is_empty() {
            plot.children.retain(|node| {
                !matches!(node, Node::Element(child) if is_axis(child)
                    && child_value(child, "axId").is_none_or(|id| !used.iter().any(|used| used == id)))
            });
        }
    }

    /// Gives the chart other data. Each series keeps its format; further ones look like new ones.
    pub fn set_data(&mut self, data: &[SeriesData]) {
        let count = data.len();
        let mut order: Vec<(Option<u32>, usize)> =
            self.all_series().enumerate().map(|(index, (_, series))| (index_of(series, "order"), index)).collect();
        order.sort_unstable();
        let (dates, colors) = (dates_of(&self.space), self.colors);
        let mut surplus = Vec::new();
        for (place, (_, index)) in order.iter().enumerate() {
            let Some((kind, series)) = self.series_mut(*index) else {
                continue;
            };
            match data.get(place) {
                Some(data) => {
                    put_data(series, kind, data, dates);
                    let has_points = series.child(Ns::C, "dPt").is_some();
                    if kind.varies_colors() && has_points {
                        color_points(series, kind, colors);
                    }
                }
                None => surplus.push(*index),
            }
        }
        surplus.sort_unstable();
        for index in surplus.into_iter().rev() {
            self.take_series(index);
        }
        let first_new = order.len();
        if count > first_new {
            let indexes = self.all_series().filter_map(|(_, series)| index_of(series, "idx")).max();
            let next = indexes.map_or(0, |index| index as usize + 1);
            let last = order.last().map(|(_, index)| *index);
            let last_group = last.and_then(|index| self.group_of(index));
            let kind = match last_group {
                Some(group) => self.group_kinds().get(group).copied().flatten(),
                None => self.groups().next().and_then(ChartKind::of_group),
            };
            let kind = kind.unwrap_or(ChartKind::Column(Stacking::None));
            let has_format = last
                .and_then(|index| self.all_series().nth(index))
                .is_none_or(|(_, series)| series.child(Ns::C, "spPr").is_some() || series.child(Ns::C, "dPt").is_some());
            let mut made = Vec::new();
            for (next, (place, data)) in (next..).zip(data.iter().enumerate().skip(first_new)) {
                let mut series = self.new_series(kind, next, count, data);
                if !has_format {
                    series.children.retain(|node| !["spPr", "dPt"].iter().any(|name| is_named(node, name)));
                }
                put(&mut series, val("order", place.to_string()));
                made.push(series);
            }
            let group = last_group.unwrap_or(0);
            if self.groups().next().is_none() {
                self.build(kind, made);
            } else if let Some(group) = self.groups_mut().nth(group) {
                group.children.extend(made.into_iter().map(Node::Element));
            }
        }
        if count > 0 {
            self.remove_unused();
        }
        self.finish();
    }

    /// The group that a series is in.
    fn group_of(&self, mut index: usize) -> Option<usize> {
        for (number, group) in self.groups().enumerate() {
            let own = group.elements().filter(|child| child.local == "ser").count();
            if index < own {
                return Some(number);
            }
            index -= own;
        }
        None
    }

    /// Takes a series out of its group, which stays also without series.
    fn take_series(&mut self, index: usize) -> bool {
        let Some(group) = self.group_of(index) else {
            return false;
        };
        let within = index - self.series_number(group, 0);
        let Some(group) = self.groups_mut().nth(group) else {
            return false;
        };
        let at = group.children.iter().enumerate().filter(|(_, node)| is_named(node, "ser")).nth(within);
        let Some(at) = at.map(|(at, _)| at) else {
            return false;
        };
        group.children.remove(at);
        true
    }

    /// Takes a series away. The last one stays, as a chart has to have one.
    pub fn remove_series(&mut self, index: usize) -> bool {
        if self.all_series().count() < 2 || !self.take_series(index) {
            return false;
        }
        self.remove_unused();
        self.finish();
        true
    }

    /// Changes the place of a series with the one before or after it.
    pub fn move_series(&mut self, index: usize, is_later: bool) -> bool {
        let mut order: Vec<(u32, usize)> =
            self.all_series().enumerate().map(|(at, (_, series))| (index_of(series, "order").unwrap_or(at as u32), at)).collect();
        order.sort_unstable();
        let Some(at) = order.iter().position(|(_, series)| *series == index) else {
            return false;
        };
        let other = if is_later { at + 1 } else { at.wrapping_sub(1) };
        if other >= order.len() {
            return false;
        }
        order.swap(at, other);
        for (place, (_, series)) in order.iter().enumerate() {
            if let Some((_, series)) = self.series_mut(*series) {
                put(series, val("order", place.to_string()));
            }
        }
        // The series of a group are in their order.
        for group in self.groups_mut() {
            let mut series: Vec<Element> = group.elements().filter(|child| child.local == "ser").cloned().collect();
            series.sort_by_key(|series| index_of(series, "order"));
            let mut series = series.into_iter();
            for child in group.elements_mut().filter(|child| child.local == "ser") {
                if let Some(next) = series.next() {
                    *child = next;
                }
            }
        }
        self.finish();
        true
    }

    /// Gives all series the colors of a palette.
    pub fn set_colors(&mut self, colors: ChartColors) {
        self.colors = colors;
        let count = self.all_series().count();
        for index in 0..count {
            let Some((kind, series)) = self.series_mut(index) else {
                continue;
            };
            if kind.varies_colors() {
                let points = point_count(series);
                let mut known = Vec::new();
                for point in series.elements_mut().filter(|child| child.local == "dPt") {
                    let Some(number) = index_of(point, "idx") else {
                        continue;
                    };
                    known.push(number);
                    looks::recolor(child_or_new(point, "spPr"), kind, &colors.color(number as usize, points));
                }
                for number in (0..points.min(MAXIMUM_COLORED) as u32).filter(|number| !known.contains(number)) {
                    let color = colors.color(number as usize, points).write();
                    let point = Element::new(Ns::C, "dPt")
                        .with_child(val("idx", number.to_string()))
                        .with_child(flag("bubble3D", false))
                        .with_child(looks::slice_format(kind, &color));
                    series.push(point);
                }
                continue;
            }
            if matches!(kind, ChartKind::Waterfall | ChartKind::Treemap | ChartKind::Sunburst) {
                self.color_classes(index, colors);
                continue;
            }
            let color = colors.color(index, count);
            if series.child(Ns::C, "spPr").is_none() {
                for part in looks::series_format(kind, &color.write()) {
                    if series.child(Ns::C, &part.local).is_none() {
                        put(series, part);
                    }
                }
            } else {
                looks::recolor(child_or_new(series, "spPr"), kind, &color);
                let marker = series.child(Ns::C, "marker");
                if marker.is_some_and(|marker| marker.child(Ns::C, "spPr").is_some()) {
                    let new = looks::marker(&color.write());
                    let new = new.child(Ns::C, "spPr").cloned();
                    if let (Some(new), Some(marker)) = (new, series.child_mut(Ns::C, "marker")) {
                        put(marker, new);
                    }
                }
            }
        }
        self.finish();
    }

    /// Gives the points that have one color, such as all increases of a waterfall, another one.
    fn color_classes(&mut self, index: usize, colors: ChartColors) {
        let Ok(space) = ChartSpace::read(&self.space, Defaults::Later) else { return };
        let Some((group, series)) = space.series().nth(index) else { return };
        let (classes, count) = space.chart.plot.groups[group].kind.color_classes(series);
        let Some((kind, series)) = self.series_mut(index) else { return };
        for (point, class) in classes.into_iter().take(MAXIMUM_COLORED) {
            let is_it = |node: &Node| matches!(node, Node::Element(child) if child.local == "dPt" && index_of(child, "idx") == Some(point as u32));
            let color = colors.color(class, count);
            let known = series.children.iter().position(is_it);
            if let Some(Node::Element(known)) = known.map(|known| &mut series.children[known]) {
                looks::recolor(child_or_new(known, "spPr"), kind, &color);
            } else {
                let fill = Element::new(Ns::A, "solidFill").with_child(color.write());
                let format = Element::new(Ns::C, "spPr").with_child(fill);
                series.push(Element::new(Ns::C, "dPt").with_child(val("idx", point.to_string())).with_child(format));
            }
        }
    }

    /// Changes what a series of one of [`ChartKind::EXTENDED`] says of its form.
    pub fn change_layout(&mut self, index: usize, change: impl FnOnce(&mut SeriesLayout)) -> bool {
        let Some((kind, series)) = self.series_mut(index) else { return false };
        if !kind.is_extended() {
            return false;
        }
        let old = series.child(Ns::CX, "layoutPr").cloned().unwrap_or_else(|| Element::new(Ns::CX, "layoutPr"));
        let mut layout = crate::read::series_layout(&old);
        change(&mut layout);
        put(series, written_layout(old, kind, &layout));
        self.finish();
        true
    }

    /// Chooses one of the 48 styles for everything that has no format of its own.
    pub fn set_style(&mut self, style: u32) {
        let style = style.clamp(1, 48);
        // The choice with the style of Office 2010 would hide this one.
        self.space.children.retain(|node| {
            !matches!(node, Node::Element(child) if child.local == "AlternateContent" && child.descendant(Ns::C14, "style").is_some())
        });
        put(&mut self.space, val("style", style.to_string()));
        self.finish();
    }

    // Elements of the chart.
}
