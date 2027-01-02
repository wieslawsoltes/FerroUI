//! Reads a chart part into the model.

use crate::extended;
use crate::model::*;
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::ShapeProperties;
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::xml::Named;
use ferroui_openxml::{units, Element, Error, Ns, Result};
use std::sync::Arc;

/// The most points that are read of one range: a column of a worksheet.
pub(crate) const MAXIMUM_POINTS: usize = 1 << 20;

/// What a setting means that is not in the file. Office 2007 leaves out what is off; for later
/// versions most of what is left out is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Defaults {
    Office2007,
    #[default]
    Later,
}

impl Defaults {
    /// The ones of the program that wrote a file, by the `AppVersion` of its properties.
    pub fn of_version(version: Option<&str>) -> Self {
        match version.and_then(|version| version.split('.').next()?.trim().parse::<u32>().ok()) {
            Some(12) => Defaults::Office2007,
            _ => Defaults::Later,
        }
    }

    fn is_later(self) -> bool {
        self == Defaults::Later
    }
}

fn value<'e>(element: &'e Element, name: &str) -> Option<&'e str> {
    element.child_local(name)?.attr("val")
}

fn number(element: &Element, name: &str) -> Option<f64> {
    let text = value(element, name)?.trim();
    // A percentage of the strict form has its sign.
    text.strip_suffix('%').unwrap_or(text).parse().ok().filter(|number: &f64| number.is_finite())
}

fn integer(element: &Element, name: &str) -> Option<u32> {
    number(element, name).filter(|number| (0.0..=f64::from(u32::MAX)).contains(number)).map(|number| number as u32)
}

fn named<T: Named>(element: &Element, name: &str) -> Option<T> {
    T::from_name(value(element, name)?)
}

/// A flag: on when its element has no value, and `missing` when there is no element.
fn flag(element: &Element, name: &str, missing: bool) -> bool {
    flag_of(element, name).unwrap_or(missing)
}

fn flag_of(element: &Element, name: &str) -> Option<bool> {
    element.child_local(name).map(|child| units::on_off(child.attr("val")))
}

fn text_of(element: &Element, name: &str) -> Option<Arc<str>> {
    element.child_local(name).map(|child| child.text().into())
}

fn properties(element: &Element) -> ShapeProperties {
    lines(element, "spPr").unwrap_or_default()
}

fn lines(element: &Element, name: &str) -> Option<ShapeProperties> {
    element.child_local(name).map(ShapeProperties::read)
}

/// The properties of a line that has an element of its own, such as `c:majorGridlines`.
fn line_element(element: &Element, name: &str) -> Option<ShapeProperties> {
    element.child_local(name).map(properties)
}

fn text_body(element: &Element, name: &str) -> Option<Arc<TextBody>> {
    element.child_local(name).map(|text| Arc::new(TextBody::read(text)))
}

/// The element of an extension of a name, wherever it is in the list.
fn extension<'e>(element: &'e Element, name: &str) -> Option<&'e Element> {
    let extensions = element.child_local("extLst")?;
    extensions.elements().find_map(|extension| extension.child_local(name))
}

impl ChartSpace {
    /// Reads a part.
    pub fn parse(bytes: &[u8], defaults: Defaults) -> Result<Self> {
        Self::read(&Element::parse_bytes(bytes)?, defaults)
    }

    /// Reads `c:chartSpace`, or the `cx:chartSpace` of the kinds that came with Office 2016.
    pub fn read(element: &Element, defaults: Defaults) -> Result<Self> {
        Self::read_styled(element, None, defaults)
    }

    /// Reads a part with the one that its relationship [`CHART_STYLE`] leads to. The kinds of Office
    /// 2016 have there what they do not say themselves.
    ///
    /// [`CHART_STYLE`]: ferroui_openxml::rel::CHART_STYLE
    pub fn read_styled(element: &Element, style: Option<&Element>, defaults: Defaults) -> Result<Self> {
        if extended::is_extended(element) {
            let mut space = Self::read_plain(&extended::lower(element, style), defaults)?;
            let points = style.and_then(|style| style.child_local("dataPoint")).map(|style| Arc::new(properties(style)));
            for axis in &mut space.chart.plot.axes {
                axis.label_offset = 200.0;
                if axis.kind != AxisKind::Value {
                    // The categories are below everything, wherever zero is.
                    axis.crossing = Crossing::Minimum;
                }
            }
            for series in space.chart.plot.groups.iter_mut().flat_map(|group| &mut group.series) {
                series.style = points.clone();
                series.inverts_negative = false;
            }
            return Ok(space);
        }
        Self::read_plain(element, defaults)
    }

    fn read_plain(element: &Element, defaults: Defaults) -> Result<Self> {
        let chart = element
            .child(Ns::C, "chart")
            .filter(|_| element.is(Ns::C, "chartSpace"))
            .ok_or_else(|| Error::Xml { offset: 0, message: "a chart part without a chart".to_owned() })?;
        let later = defaults.is_later();
        // The styles of 2010 are those of 2007 with 100 added, in a choice before the old number.
        let style = element
            .descendant(Ns::C14, "style")
            .and_then(|style| style.attr("val")?.parse::<u32>().ok())
            .and_then(|style| style.checked_sub(100))
            .or_else(|| integer(element, "style"))
            .filter(|style| (1..=48).contains(style));
        let relationship = |name| element.child_local(name).and_then(|child| child.attr_ns(Ns::R, "id")).map(Arc::from);
        Ok(Self {
            date_1904: flag(element, "date1904", false),
            has_rounded_corners: flag(element, "roundedCorners", later),
            style: style.unwrap_or(2),
            color_map: element.child_local("clrMapOvr").map(ColorMap::read),
            chart: Reader { later }.chart(chart),
            properties: properties(element),
            text: text_body(element, "txPr"),
            user_shapes: relationship("userShapes"),
            external_data: relationship("externalData"),
            pivot_source: element.child_local("pivotSource").and_then(|source| text_of(source, "name")),
            field_buttons: Vec::new(),
        })
    }
}

struct Reader {
    later: bool,
}

impl Reader {
    fn chart(&self, element: &Element) -> Chart {
        let wall = |name| {
            element.child_local(name).map(|wall| Wall {
                thickness: number(wall, "thickness").unwrap_or(0.0).clamp(0.0, 100.0),
                properties: properties(wall),
            })
        };
        Chart {
            title: element.child_local("title").map(|title| self.title(title)),
            has_no_automatic_title: flag(element, "autoTitleDeleted", self.later),
            view: element.child_local("view3D").map(|view| self.view(view)),
            floor: wall("floor"),
            side_wall: wall("sideWall"),
            back_wall: wall("backWall"),
            plot: element.child_local("plotArea").map(|plot| self.plot(plot)).unwrap_or_default(),
            legend: element.child_local("legend").map(|legend| self.legend(legend)),
            shows_only_visible: flag(element, "plotVisOnly", self.later),
            blanks: named(element, "dispBlanksAs").unwrap_or(if self.later { BlankCells::Zero } else { BlankCells::Gap }),
        }
    }

    fn view(&self, element: &Element) -> View3D {
        View3D {
            elevation: number(element, "rotX").map(|angle| angle.clamp(-90.0, 90.0)),
            turn: number(element, "rotY").map(|angle| angle.rem_euclid(360.0)),
            height: number(element, "hPercent").map(|height| height.clamp(5.0, 500.0)),
            depth: number(element, "depthPercent").unwrap_or(100.0).clamp(20.0, 2000.0),
            has_right_angles: flag(element, "rAngAx", self.later),
            perspective: number(element, "perspective").unwrap_or(30.0).clamp(0.0, 240.0),
        }
    }

    fn layout(&self, element: &Element) -> Option<ManualLayout> {
        let manual = element.child_local("layout")?.child_local("manualLayout")?;
        let part = |mode: &str, name: &str| {
            let value = number(manual, name)?;
            Some(LayoutValue { is_edge: self::value(manual, mode) == Some("edge"), value })
        };
        Some(ManualLayout {
            is_inner: value(manual, "layoutTarget") == Some("inner"),
            x: part("xMode", "x"),
            y: part("yMode", "y"),
            width: part("wMode", "w"),
            height: part("hMode", "h"),
        })
    }

    fn text(&self, element: &Element) -> Option<ChartText> {
        if let Some(rich) = element.child_local("rich") {
            return Some(ChartText::Rich(Arc::new(TextBody::read(rich))));
        }
        let reference = element.child_local("strRef");
        let texts = texts(reference.or_else(|| element.child_local("strLit"))?);
        let parts: Vec<&str> = texts.levels.iter().flatten().flatten().map(|text| &**text).collect();
        Some(ChartText::Cell { formula: texts.formula.unwrap_or_default(), text: parts.join(" ").into() })
    }

    fn title(&self, element: &Element) -> Title {
        Title {
            text: element.child_local("tx").and_then(|text| self.text(text)),
            layout: self.layout(element),
            is_overlay: flag(element, "overlay", self.later),
            properties: properties(element),
            text_properties: text_body(element, "txPr"),
        }
    }

    fn legend(&self, element: &Element) -> Legend {
        Legend {
            position: named(element, "legendPos").unwrap_or(LegendPosition::Right),
            layout: self.layout(element),
            is_overlay: flag(element, "overlay", self.later),
            entries: element
                .elements()
                .filter(|child| child.local == "legendEntry")
                .map(|entry| LegendEntry {
                    index: integer(entry, "idx").unwrap_or(0),
                    is_deleted: flag(entry, "delete", false),
                    text: text_body(entry, "txPr"),
                })
                .collect(),
            properties: properties(element),
            text: text_body(element, "txPr"),
        }
    }

    fn plot(&self, element: &Element) -> PlotArea {
        PlotArea {
            layout: self.layout(element),
            groups: element.elements().filter_map(|child| self.group(child)).collect(),
            axes: element.elements().filter_map(|child| self.axis(child)).collect(),
            table: element.child_local("dTable").map(|table| DataTable {
                has_horizontal_lines: flag(table, "showHorzBorder", self.later),
                has_vertical_lines: flag(table, "showVertBorder", self.later),
                has_outline: flag(table, "showOutline", self.later),
                has_keys: flag(table, "showKeys", self.later),
                properties: properties(table),
                text: text_body(table, "txPr"),
            }),
            properties: properties(element),
        }
    }

    fn group(&self, element: &Element) -> Option<Group> {
        let name = &*element.local;
        let has_depth = matches!(name, "bar3DChart" | "line3DChart" | "area3DChart" | "pie3DChart" | "surface3DChart");
        let grouping = |missing| named(element, "grouping").unwrap_or(missing);
        let first_angle = number(element, "firstSliceAng").unwrap_or(0.0).rem_euclid(360.0);
        let kind = match name {
            "barChart" | "bar3DChart" => GroupKind::Bar {
                is_horizontal: value(element, "barDir") == Some("bar"),
                grouping: grouping(Grouping::Clustered),
                shape: named(element, "shape").unwrap_or_default(),
            },
            "lineChart" | "line3DChart" => GroupKind::Line {
                grouping: grouping(Grouping::Standard),
                has_markers: flag(element, "marker", self.later) && !has_depth,
            },
            "areaChart" | "area3DChart" => GroupKind::Area { grouping: grouping(Grouping::Standard) },
            "pieChart" | "pie3DChart" => GroupKind::Pie { first_angle },
            "doughnutChart" => GroupKind::Doughnut {
                first_angle,
                hole: number(element, "holeSize").unwrap_or(if self.later { 10.0 } else { 50.0 }).clamp(1.0, 90.0),
            },
            "ofPieChart" => GroupKind::PieOfPie {
                is_bar: value(element, "ofPieType") == Some("bar"),
                split: named(element, "splitType").unwrap_or(PieSplit::Automatic),
                position: number(element, "splitPos").unwrap_or(2.0),
                custom: element
                    .child_local("custSplit")
                    .into_iter()
                    .flat_map(Element::elements)
                    .filter_map(|point| point.attr("val")?.parse().ok())
                    .collect(),
                second_size: number(element, "secondPieSize").unwrap_or(75.0).clamp(5.0, 200.0),
            },
            "scatterChart" => GroupKind::Scatter,
            "bubbleChart" => GroupKind::Bubble {
                scale: number(element, "bubbleScale").unwrap_or(100.0).clamp(0.0, 300.0),
                shows_negative: flag(element, "showNegBubbles", self.later),
                size_is_width: value(element, "sizeRepresents") == Some("w"),
            },
            "radarChart" => GroupKind::Radar { style: named(element, "radarStyle").unwrap_or(RadarStyle::Standard) },
            "stockChart" => GroupKind::Stock,
            "surfaceChart" | "surface3DChart" => GroupKind::Surface {
                is_wireframe: flag(element, "wireframe", self.later),
                bands: element
                    .child_local("bandFmts")
                    .into_iter()
                    .flat_map(Element::elements)
                    .filter_map(|band| Some((integer(band, "idx")?, properties(band))))
                    .collect(),
            },
            "waterfallChart" => GroupKind::Waterfall,
            "histogramChart" => GroupKind::Histogram,
            "boxWhiskerChart" => GroupKind::BoxWhisker,
            "treemapChart" => GroupKind::Treemap,
            "sunburstChart" => GroupKind::Sunburst,
            "funnelChart" => GroupKind::Funnel,
            "regionMapChart" => GroupKind::Map,
            _ => return None,
        };
        // What a line does on its own: lines of a line chart are smooth unless it says otherwise,
        // and those of a scatter chart where its style says so.
        let is_smooth = match kind {
            GroupKind::Line { .. } => self.later,
            GroupKind::Scatter => value(element, "scatterStyle").is_some_and(|style| style.starts_with("smooth")),
            _ => false,
        };
        let overlap = match &kind {
            GroupKind::Bar { grouping, .. } if grouping.is_stacked() && !self.later => 100.0,
            _ => 0.0,
        };
        Some(Group {
            has_depth,
            varies_colors: flag(element, "varyColors", self.later),
            series: element
                .elements()
                .filter(|child| child.local == "ser")
                .map(|series| self.series(series, is_smooth))
                .collect(),
            axes: element
                .elements()
                .filter(|child| child.local == "axId")
                .filter_map(|axis| parse_id(axis.attr("val")))
                .collect(),
            labels: element.child_local("dLbls").map(|labels| Arc::new(self.labels(labels))),
            gap_width: number(element, "gapWidth").unwrap_or(150.0).clamp(0.0, 500.0),
            overlap: number(element, "overlap").unwrap_or(overlap).clamp(-100.0, 100.0),
            gap_depth: number(element, "gapDepth").unwrap_or(150.0).clamp(0.0, 500.0),
            series_lines: line_element(element, "serLines"),
            drop_lines: line_element(element, "dropLines"),
            high_low_lines: line_element(element, "hiLowLines"),
            up_down_bars: element.child_local("upDownBars").map(|bars| UpDownBars {
                gap_width: number(bars, "gapWidth").unwrap_or(150.0).clamp(0.0, 500.0),
                up: line_element(bars, "upBars"),
                down: line_element(bars, "downBars"),
            }),
            kind,
        })
    }

    fn series(&self, element: &Element, is_smooth: bool) -> Series {
        let data = |name| element.child_local(name).and_then(categories);
        let numbers_of = |name| data(name).map(numbers_from);
        let range = extension(element, "datalabelsRange");
        let labels = element.child_local("dLbls").map(|labels| {
            let mut labels = self.labels(labels);
            labels.range = range
                .and_then(|range| range.child_local("dlblRangeCache"))
                .map(|cache| points(cache, |point| text_of(point, "v")))
                .unwrap_or_default();
            Arc::new(labels)
        });
        let inverted =
            extension(element, "invertSolidFillFmt").and_then(|format| Fill::find(format.child_local("spPr")?)).map(Arc::new);
        Series {
            index: integer(element, "idx").unwrap_or(0),
            order: integer(element, "order").unwrap_or(0),
            name: element.child_local("tx").and_then(|text| match text.child_local("v") {
                Some(text) => Some(ChartText::Cell { formula: "".into(), text: text.text().into() }),
                None => self.text(text),
            }),
            properties: properties(element),
            categories: data("cat").or_else(|| data("xVal")),
            values: numbers_of("val").or_else(|| numbers_of("yVal")).unwrap_or_default(),
            sizes: numbers_of("bubbleSize"),
            marker: element.child_local("marker").map(marker),
            points: element
                .elements()
                .filter(|child| child.local == "dPt")
                .map(|point| DataPoint {
                    index: integer(point, "idx").unwrap_or(0),
                    properties: properties(point),
                    marker: point.child_local("marker").map(marker),
                    explosion: number(point, "explosion"),
                    inverts_negative: flag_of(point, "invertIfNegative"),
                })
                .collect(),
            labels,
            trendlines: element
                .elements()
                .filter(|child| child.local == "trendline")
                .map(|trendline| self.trendline(trendline))
                .collect(),
            error_bars: element
                .elements()
                .filter(|child| child.local == "errBars")
                .map(|bars| ErrorBars {
                    is_horizontal: value(bars, "errDir") == Some("x"),
                    kind: named(bars, "errBarType").unwrap_or(ErrorBarKind::Both),
                    amount: named(bars, "errValType").unwrap_or(ErrorAmount::Fixed),
                    value: number(bars, "val").unwrap_or(0.0),
                    has_no_cap: flag(bars, "noEndCap", self.later),
                    plus: bars.child_local("plus").and_then(categories).map(numbers_from),
                    minus: bars.child_local("minus").and_then(categories).map(numbers_from),
                    properties: properties(bars),
                })
                .collect(),
            is_smooth: flag(element, "smooth", is_smooth),
            inverts_negative: flag(element, "invertIfNegative", self.later),
            inverted,
            explosion: number(element, "explosion").unwrap_or(0.0).clamp(0.0, 400.0),
            shape: named(element, "shape"),
            style: None,
            layout: element.child(Ns::CX, "layoutPr").map(|layout| Arc::new(series_layout(layout))),
        }
    }

    fn trendline(&self, element: &Element) -> Trendline {
        let label = element.child_local("trendlineLbl");
        Trendline {
            name: text_of(element, "name").filter(|name| !name.is_empty()),
            kind: named(element, "trendlineType").unwrap_or(TrendlineKind::Linear),
            order: integer(element, "order").unwrap_or(2).clamp(2, 6),
            period: integer(element, "period").unwrap_or(2).max(2),
            forward: number(element, "forward").unwrap_or(0.0).max(0.0),
            backward: number(element, "backward").unwrap_or(0.0).max(0.0),
            intercept: number(element, "intercept"),
            shows_equation: flag(element, "dispEq", self.later),
            shows_r_squared: flag(element, "dispRSqr", self.later),
            properties: properties(element),
            label: label.map(|label| self.title(label)),
            label_format: label.and_then(number_format),
        }
    }

    fn label_format(&self, element: &Element) -> LabelFormat {
        LabelFormat {
            is_deleted: flag(element, "delete", false),
            position: named(element, "dLblPos"),
            shows_key: flag_of(element, "showLegendKey"),
            shows_value: flag_of(element, "showVal"),
            shows_category: flag_of(element, "showCatName"),
            shows_series: flag_of(element, "showSerName"),
            shows_percent: flag_of(element, "showPercent"),
            shows_size: flag_of(element, "showBubbleSize"),
            shows_range: extension(element, "showDataLabelsRange").map(|range| units::on_off(range.attr("val"))),
            separator: text_of(element, "separator"),
            number_format: number_format(element),
            properties: lines(element, "spPr").map(Arc::new),
            text: text_body(element, "txPr"),
        }
    }

    fn labels(&self, element: &Element) -> DataLabels {
        let leader_lines = flag(element, "showLeaderLines", false)
            || extension(element, "showLeaderLines").is_some_and(|lines| units::on_off(lines.attr("val")));
        DataLabels {
            format: self.label_format(element),
            points: element
                .elements()
                .filter(|child| child.local == "dLbl")
                .map(|label| PointLabel {
                    index: integer(label, "idx").unwrap_or(0),
                    layout: self.layout(label),
                    text: label.child_local("tx").and_then(|text| text_body(text, "rich")),
                    format: self.label_format(label),
                })
                .collect(),
            leader_lines: leader_lines.then(|| {
                let lines = element.child_local("leaderLines").or_else(|| extension(element, "leaderLines"));
                lines.map(properties).unwrap_or_default()
            }),
            range: Vec::new(),
        }
    }

    fn axis(&self, element: &Element) -> Option<Axis> {
        let kind = match &*element.local {
            "catAx" => AxisKind::Category,
            "dateAx" => AxisKind::Date,
            "valAx" => AxisKind::Value,
            "serAx" => AxisKind::Series,
            _ => return None,
        };
        let scaling = element.child_local("scaling");
        let scale = |name| scaling.and_then(|scaling| number(scaling, name));
        let positive = |name| number(element, name).filter(|number| *number > 0.0);
        let skip = |name| integer(element, name).filter(|skip| *skip > 0);
        let (major_tick, minor_tick) =
            if self.later { (TickMark::Cross, TickMark::Cross) } else { (TickMark::Outside, TickMark::None) };
        let crossing = match value(element, "crosses") {
            Some("min") => Crossing::Minimum,
            Some("max") => Crossing::Maximum,
            _ => number(element, "crossesAt").map_or(Crossing::Automatic, Crossing::At),
        };
        let format = element.child_local("numFmt");
        Some(Axis {
            id: parse_id(value(element, "axId"))?,
            kind,
            is_deleted: flag(element, "delete", self.later),
            position: named(element, "axPos").unwrap_or(match kind {
                AxisKind::Value => AxisPosition::Left,
                _ => AxisPosition::Bottom,
            }),
            is_reversed: scaling.and_then(|scaling| value(scaling, "orientation")) == Some("maxMin"),
            minimum: scale("min"),
            maximum: scale("max"),
            log_base: scale("logBase").filter(|base| (2.0..=1000.0).contains(base)),
            major_grid: line_element(element, "majorGridlines"),
            minor_grid: line_element(element, "minorGridlines"),
            title: element.child_local("title").map(|title| self.title(title)),
            number_format: format.and_then(|format| format.attr("formatCode")).map(Arc::from),
            is_format_linked: format
                .is_none_or(|format| format.attr("sourceLinked").is_some_and(|linked| units::on_off(Some(linked)))),
            major_tick: named(element, "majorTickMark").unwrap_or(major_tick),
            minor_tick: named(element, "minorTickMark").unwrap_or(minor_tick),
            tick_labels: named(element, "tickLblPos").unwrap_or(TickLabels::NextTo),
            properties: properties(element),
            text: text_body(element, "txPr"),
            crosses_axis: parse_id(value(element, "crossAx")).unwrap_or(0),
            crossing,
            crosses_in_category: value(element, "crossBetween") == Some("midCat"),
            is_automatic: flag(element, "auto", self.later),
            label_offset: number(element, "lblOffset").unwrap_or(100.0).clamp(0.0, 1000.0),
            label_skip: skip("tickLblSkip"),
            mark_skip: skip("tickMarkSkip"),
            has_one_level: flag(element, "noMultiLvlLbl", self.later),
            major_unit: positive("majorUnit"),
            minor_unit: positive("minorUnit"),
            base_time: named(element, "baseTimeUnit"),
            major_time: named(element, "majorTimeUnit"),
            minor_time: named(element, "minorTimeUnit"),
            display_unit: element.child_local("dispUnits").and_then(|units| self.display_unit(units)),
        })
    }

    fn display_unit(&self, element: &Element) -> Option<DisplayUnit> {
        let (divisor, name) = match value(element, "builtInUnit") {
            Some(name) => DISPLAY_UNITS.iter().find(|unit| unit.0 == name).map(|unit| (unit.1, unit.2))?,
            None => (number(element, "custUnit").filter(|unit| *unit > 0.0)?, ""),
        };
        Some(DisplayUnit { divisor, name, label: element.child_local("dispUnitsLbl").map(|label| self.title(label)) })
    }
}

/// Reads `cx:layoutPr`.
pub(crate) fn series_layout(element: &Element) -> SeriesLayout {
    let default = SeriesLayout::default();
    let shown = element.child_local("visibility");
    let is_shown = |name: &str, missing: bool| match shown.and_then(|shown| shown.attr(name)) {
        Some(value) => units::on_off(Some(value)),
        None => missing,
    };
    let finite = |text: &str| text.trim().parse::<f64>().ok().filter(|number| number.is_finite());
    let binning = element.child_local("binning");
    let limit = |name: &str| match binning?.attr(name)? {
        "auto" => Some(BinLimit::Automatic),
        number => finite(number).map(BinLimit::At),
    };
    // Some writers have the size in an attribute and some as a text.
    let size = |name: &str| {
        let size = binning?.child_local(name)?;
        size.attr("val").and_then(finite).or_else(|| finite(&size.text())).filter(|size| *size > 0.0)
    };
    let by = match (size("binSize"), size("binCount")) {
        (Some(width), _) => BinsBy::Width(width),
        (None, Some(count)) => BinsBy::Count(count.min(1e6) as u32),
        _ if element.child_local("aggregation").is_some() => BinsBy::Category,
        _ => BinsBy::Automatic,
    };
    SeriesLayout {
        totals: element
            .child_local("subtotals")
            .into_iter()
            .flat_map(Element::elements)
            .filter_map(|total| total.attr("val")?.parse().ok())
            .collect(),
        bins: Bins {
            by,
            underflow: limit("underflow"),
            overflow: limit("overflow"),
            is_left_closed: binning.and_then(|binning| binning.attr("intervalClosed")) == Some("l"),
        },
        parent_labels: named(element, "parentLabelLayout").unwrap_or(ParentLabels::None),
        has_mean_line: is_shown("meanLine", default.has_mean_line),
        has_mean_markers: is_shown("meanMarker", default.has_mean_markers),
        has_inner_points: is_shown("nonoutliers", default.has_inner_points),
        has_outliers: is_shown("outliers", default.has_outliers),
        is_inclusive: element.child_local("statistics").and_then(|statistics| statistics.attr("quartileMethod"))
            == Some("inclusive"),
    }
}

/// The identifier of an axis, which some writers give a sign.
fn parse_id(text: Option<&str>) -> Option<u32> {
    let text = text?.trim();
    text.parse().ok().or_else(|| text.parse::<i32>().ok().map(|id| id as u32))
}

/// The code of a number format that is not the one of the data.
fn number_format(element: &Element) -> Option<Arc<str>> {
    let format = element.child_local("numFmt")?;
    let is_linked = format.attr("sourceLinked").is_some_and(|linked| units::on_off(Some(linked)));
    format.attr("formatCode").filter(|_| !is_linked).map(Arc::from)
}

fn marker(element: &Element) -> Marker {
    Marker {
        symbol: named(element, "symbol"),
        size: number(element, "size").map(|size| size.clamp(2.0, 72.0)),
        properties: properties(element),
    }
}

/// The points of a cache in their places.
fn points<T: Clone>(cache: &Element, read: impl Fn(&Element) -> Option<T>) -> Vec<Option<T>> {
    let declared = integer(cache, "ptCount").map_or(0, |count| count as usize).min(MAXIMUM_POINTS);
    let mut points = vec![None; declared];
    for point in cache.elements().filter(|child| child.local == "pt") {
        let Some(index) = point.attr("idx").and_then(|index| index.parse::<usize>().ok()) else { continue };
        if index >= MAXIMUM_POINTS {
            continue;
        }
        if index >= points.len() {
            points.resize(index + 1, None);
        }
        points[index] = read(point);
    }
    points
}

/// Reads `c:numRef` and `c:numLit`.
fn numbers(element: &Element) -> Numbers {
    let cache = element.child_local("numCache").unwrap_or(element);
    Numbers {
        formula: text_of(element, "f"),
        format: text_of(cache, "formatCode"),
        values: points(cache, |point| {
            let text = point.child_local("v")?.text();
            text.trim().parse().ok().filter(|number: &f64| number.is_finite())
        }),
        formats: cache
            .elements()
            .filter(|child| child.local == "pt")
            .filter_map(|point| Some((point.attr("idx")?.parse().ok()?, Arc::from(point.attr("formatCode")?))))
            .collect(),
    }
}

/// Reads `c:strRef`, `c:strLit` and `c:multiLvlStrRef`.
fn texts(element: &Element) -> Texts {
    let cache = ["strCache", "multiLvlStrCache"].iter().find_map(|name| element.child_local(name)).unwrap_or(element);
    let read = |point: &Element| text_of(point, "v");
    let levels: Vec<Vec<Option<Arc<str>>>> = match cache.child_local("lvl") {
        Some(_) => cache.elements().filter(|child| child.local == "lvl").map(|level| points(level, read)).collect(),
        None => vec![points(cache, read)],
    };
    let declared = integer(cache, "ptCount").map_or(0, |count| count as usize).min(MAXIMUM_POINTS);
    let count = levels.iter().map(Vec::len).max().unwrap_or(0).max(declared);
    Texts { formula: text_of(element, "f"), count, levels }
}

/// Reads what a series refers to: `c:cat`, `c:val` and their like.
fn categories(element: &Element) -> Option<Categories> {
    element.elements().find_map(|child| match &*child.local {
        "numRef" | "numLit" => Some(Categories::Numbers(numbers(child))),
        "strRef" | "strLit" | "multiLvlStrRef" => Some(Categories::Texts(texts(child))),
        _ => None,
    })
}

/// The values of a series: texts among them have the value zero.
fn numbers_from(categories: Categories) -> Numbers {
    match categories {
        Categories::Numbers(numbers) => numbers,
        Categories::Texts(texts) => {
            Numbers { formula: texts.formula, values: vec![Some(0.0); texts.count], ..Numbers::default() }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const NAMESPACES: &str = r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

    pub fn element(name: &str, markup: &str) -> Element {
        Element::parse(&format!("<c:{name} {NAMESPACES}>{markup}</c:{name}>")).unwrap()
    }

    pub fn axis(name: &str, markup: &str) -> Axis {
        let element = element(name, &format!(r#"<c:axId val="1"/>{markup}"#));
        Reader { later: false }.axis(&element).unwrap()
    }
}
