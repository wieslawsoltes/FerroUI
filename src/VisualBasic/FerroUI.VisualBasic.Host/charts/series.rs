//! `SeriesCollection`, `Series`, `Point`, `Trendline` and `ErrorBars`, and the plain parts of a chart.

use super::part::{add_common, add_delete, add_font, add_place, this, ChartPart, PartOf};
use super::{data_of_value, failed, kinds, labels, listed, no, place_of, reference_of, unable, values_of, ChartOwner};
use crate::drawing::{color_number, rgb_of_number, DrawnObject};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{edit as set, ThemeContext};
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::Ns;
use ferroui_openxml_charts::data::{DataCell, DataRange, DataValue};
use ferroui_openxml_charts::edit::{data_of, set_value, DataReference, SeriesData, TrendlineOptions};
use ferroui_openxml_charts::model::{
    BarShape, ErrorAmount, ErrorBarKind, GroupKind, Marker, MarkerSymbol, Series, Trendline, TrendlineKind,
};
use ferroui_openxml_charts::{ChartSpace, Part};
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;

/// The numbers of the series in their order.
pub(super) fn ordered(space: &ChartSpace) -> Vec<u32> {
    let mut all: Vec<(u32, u32)> = space.series().map(|(_, series)| (series.order, series.index)).collect();
    all.sort_unstable();
    all.into_iter().map(|(_, index)| index).collect()
}

/// Changes what the series show.
pub(super) fn change_data(chart: &dyn ChartOwner, change: impl FnOnce(&mut Vec<SeriesData>)) -> Outcome<()> {
    let space = chart.space()?;
    let mut data = Vec::new();
    chart.with_data(&mut |source| data = data_of(&space, source))?;
    change(&mut data);
    chart
        .edit(&mut |editor, _| {
            editor.set_data(&data);
            true
        })
        .map(drop)
}

/// The series of a chart.
pub(super) struct SeriesList {
    pub chart: Rc<dyn ChartOwner>,
    pub class: &'static str,
}

impl HostObject for SeriesList {
    fn class(&self) -> (&'static str, &'static str) {
        (self.chart.library(), self.class)
    }
}

/// The points of a series, or its trendlines.
struct Members {
    of: ChartPart,
    class: &'static str,
}

impl HostObject for Members {
    fn class(&self) -> (&'static str, &'static str) {
        (self.of.chart.library(), self.class)
    }
}

impl SeriesList {
    fn all(&self) -> Outcome<Vec<Value>> {
        let all = ordered(&*self.chart.space()?);
        Ok(all.into_iter().map(|index| Object::new(ChartPart::new(&self.chart, PartOf::Series(index))).into()).collect())
    }

    pub fn item(&self, call: &mut Call<'_>) -> Outcome {
        let space = self.chart.space()?;
        let name = |index: u32| {
            let found = space.series().find(|(_, series)| series.index == index);
            found.and_then(|(_, series)| series.name()).unwrap_or_default()
        };
        let names: Vec<String> = ordered(&space).into_iter().map(name).collect();
        let at = place_of(call, 0, &names).map_err(|fault| match fault.number() {
            1004 => failed(format!("Unable to get the {} property of the Chart class", self.class)),
            _ => fault,
        })?;
        Ok(self.all()?.swap_remove(at))
    }

    /// The last series, after one was added.
    fn last(&self) -> Outcome {
        self.all()?.pop().ok_or_else(|| no("NewSeries", self.class))
    }
}

impl Members {
    fn all(&self) -> Outcome<Vec<Value>> {
        let (index, series) = (self.of.index()?, self.of.series()?);
        Ok(if self.class == "Points" {
            (0..series.values.values.len()).map(|point| self.of.object(PartOf::Point(index, point))).collect()
        } else {
            (0..series.trendlines.len()).map(|line| self.of.object(PartOf::Trendline(index, line))).collect()
        })
    }

    fn item(&self, call: &mut Call<'_>) -> Outcome {
        let mut all = self.all()?;
        let at = place_of(call, 0, &vec![String::new(); all.len()])?;
        Ok(all.swap_remove(at))
    }
}

impl ChartPart {
    /// The series that it is or belongs to.
    pub(super) fn series(&self) -> Outcome<Series> {
        let space = self.space()?;
        let spot = self.spot(&space)?;
        space.series_at(spot.group, spot.series).cloned().ok_or_else(|| Fault::error(9))
    }

    /// The place among the series of the chart, from 0.
    fn place(&self) -> Outcome<usize> {
        let index = self.index()?;
        ordered(&*self.space()?).iter().position(|own| *own == index).ok_or_else(|| Fault::error(9))
    }

    fn data(&self) -> Outcome<SeriesData> {
        let (space, place) = (self.space()?, self.place()?);
        let mut data = Vec::new();
        self.chart.with_data(&mut |source| data = data_of(&space, source))?;
        Ok(if place < data.len() { data.swap_remove(place) } else { SeriesData::default() })
    }

    fn change_own_data(&self, change: impl FnOnce(&mut SeriesData)) -> Outcome<()> {
        let place = self.place()?;
        change_data(&*self.chart, |data| {
            if let Some(own) = data.get_mut(place) {
                change(own);
            }
        })
    }

    /// The marker of a series or of a point.
    pub(super) fn marker(&self, space: &ChartSpace) -> Outcome<Option<Marker>> {
        let spot = self.spot(space)?;
        let series = space.series_at(spot.group, spot.series);
        let own = match self.of {
            PartOf::Point(_, point) => series.and_then(|series| series.point(point)).and_then(|point| point.marker.clone()),
            _ => None,
        };
        Ok(own.or_else(|| series.and_then(|series| series.marker.clone())))
    }

    fn set_marker(&self, symbol: Option<MarkerSymbol>, size: Option<f64>) -> Outcome<()> {
        let known = self.marker(&*self.space()?)?.unwrap_or_default();
        let (symbol, size) = (symbol.or(known.symbol), size.or(known.size));
        self.set("MarkerStyle", |editor, _, part| editor.set_marker(part, symbol, size))
    }

    /// The color of the ground or of the line of the markers.
    fn marker_color(&self, is_line: bool) -> Outcome<Value> {
        let marker = self.marker(&*self.space()?)?.unwrap_or_default();
        let fill =
            if is_line { marker.properties.line.as_deref().and_then(|line| line.fill.clone()) } else { marker.properties.fill };
        let fill = fill.or(DrawnObject::properties(self)?.0.fill);
        let (theme, map) = self.chart.theme()?;
        let context = ThemeContext { theme: &theme, map: &map };
        Ok(Value::Long(match fill {
            Some(Fill::Solid(color)) => color_number(color.resolve(&context.colors(None)).to_color().to_uint32()),
            _ => -1,
        }))
    }

    fn set_marker_fill(&self, is_line: bool, fill: Option<Fill>) -> Outcome<()> {
        self.set("MarkerBackgroundColor", |editor, _, part| {
            editor.format_marker(part, |marker| {
                if marker.child(Ns::C, "spPr").is_none() {
                    marker.push(Element::new(Ns::C, "spPr"));
                }
                let Some(look) = marker.child_mut(Ns::C, "spPr") else { return };
                if is_line {
                    let line = fill.clone().map(|fill| Line { width: Some(9_525), fill: Some(fill), ..Line::default() });
                    set::set_line(look, line.as_ref());
                } else {
                    set::set_fill(look, fill.as_ref());
                }
            })
        })
    }

    fn set_series_child(&self, what: &str, name: &str, value: Option<&str>) -> Outcome<()> {
        self.set(what, |editor, _, part| editor.change_element(part, |series| set_value(series, name, value)))
    }

    fn is_secondary(&self) -> Outcome<bool> {
        let space = self.space()?;
        Ok(space.is_secondary(self.spot(&space)?.group))
    }

    fn kind(&self) -> Outcome<ferroui_openxml_charts::ChartKind> {
        let space = self.space()?;
        let spot = self.spot(&space)?;
        super::chart::group_kinds(&*self.chart)?.get(spot.group).copied().flatten().ok_or_else(|| Fault::error(438))
    }
}

/// A list of values as a formula has it, such as `{1,2,"x"}`.
fn literal(cells: &[DataCell]) -> String {
    let texts: Vec<String> = cells
        .iter()
        .map(|cell| match &cell.value {
            DataValue::Empty => String::new(),
            DataValue::Number(number) => number.to_string(),
            DataValue::Text(text) | DataValue::Error(text) => format!("\"{}\"", text.replace('"', "\"\"")),
        })
        .collect();
    format!("{{{}}}", texts.join(","))
}

/// `=SERIES(name, categories, values, order, sizes)`
fn series_formula(data: &SeriesData, place: usize) -> String {
    let refer = |reference: Option<&DataReference>| match reference {
        None => String::new(),
        Some(reference) if !reference.formula.is_empty() => reference.formula.clone(),
        Some(reference) => literal(&reference.cells.cells),
    };
    let name = match &data.name {
        Some(name) if name.formula.is_empty() => {
            literal(&name.cells.cells[..name.cells.cells.len().min(1)]).trim_matches(['{', '}']).to_owned()
        }
        name => refer(name.as_ref()),
    };
    let sizes = data.sizes.as_ref().map(|sizes| format!(",{}", refer(Some(sizes)))).unwrap_or_default();
    format!("=SERIES({name},{},{},{}{sizes})", refer(data.categories.as_ref()), refer(Some(&data.values)), place + 1)
}

/// The arguments of `=SERIES(…)`.
fn arguments_of(formula: &str) -> Option<Vec<String>> {
    let inner = formula.trim().trim_start_matches('=').trim();
    let inner = inner.get(..6).filter(|name| name.eq_ignore_ascii_case("SERIES")).map(|_| inner[6..].trim())?;
    let inner = inner.strip_prefix('(')?.strip_suffix(')')?;
    let (mut arguments, mut depth, mut quote) = (vec![String::new()], 0, None);
    for sign in inner.chars() {
        match (quote, sign) {
            (Some(open), sign) if sign == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(sign),
            (None, '(' | '{') => depth += 1,
            (None, ')' | '}') => depth -= 1,
            (None, ',') if depth == 0 => {
                arguments.push(String::new());
                continue;
            }
            _ => {}
        }
        arguments.last_mut()?.push(sign);
    }
    Some(arguments.into_iter().map(|argument| argument.trim().to_owned()).collect())
}

/// What an argument of `=SERIES(…)` refers to.
pub(super) fn argument(chart: &dyn ChartOwner, text: &str) -> Outcome<Option<DataReference>> {
    if text.is_empty() {
        return Ok(None);
    }
    let text_of = |text: &str| text.strip_prefix('"')?.strip_suffix('"').map(|text| text.replace("\"\"", "\""));
    if let Some(text) = text_of(text) {
        return Ok(Some(DataReference::of_text(&text)));
    }
    if let Some(list) = text.strip_prefix('{').and_then(|text| text.strip_suffix('}')) {
        let cell = |text: &str| match (text_of(text.trim()), text.trim().parse::<f64>()) {
            (Some(text), _) => DataCell::from(text.as_str()),
            (None, Ok(number)) => DataCell::from(number),
            (None, Err(_)) => DataCell::default(),
        };
        let cells = DataRange { columns: 1, cells: list.split([',', ';']).map(cell).collect() };
        return Ok(Some(DataReference { formula: String::new(), cells }));
    }
    reference_of(chart, text).map(Some)
}

pub(super) fn add(library: &mut Library) {
    for name in ["SeriesCollection", "FullSeriesCollection"] {
        library.class::<SeriesList>(name, add_collection);
    }
    for name in ["Points", "Trendlines"] {
        library.class::<Members>(name, |class| add_members(class, name));
    }
    library.class::<ChartPart>("Series", |class| {
        add_common(class);
        add_delete(class);
        add_marks(class);
        add_data(class);
        add_series(class);
    });
    library.class::<ChartPart>("Point", |class| {
        add_common(class);
        add_marks(class);
        add_place(class, false);
        add_point(class);
    });
    library.class::<ChartPart>("Trendline", |class| {
        add_common(class);
        add_delete(class);
        add_trendline(class);
    });
    library.class::<ChartPart>("ErrorBars", |class| {
        add_common(class);
        add_delete(class);
        class
            .get("Name As String", |_, _| Ok(Value::text("Error Bars")))
            .get("EndStyle As XlEndStyleCap", |_, this| {
                let has_cap = this.series()?.error_bars.first().is_some_and(|bars| !bars.has_no_cap);
                Ok(Value::Long(if has_cap { 1 } else { 2 }))
            })
            .set("EndStyle(Value As XlEndStyleCap)", |call, this| {
                let value = if call.long(0)? == 2 { "1" } else { "0" };
                let count = this.series()?.error_bars.len();
                this.set("EndStyle", |editor, _, part| {
                    let Part::ErrorBars { group, series, .. } = part else { return false };
                    (0..count).all(|index| {
                        editor.change_element(Part::ErrorBars { group, series, index }, |bars| {
                            set_value(bars, "noEndCap", Some(value))
                        })
                    })
                })
            });
    });
    // Parts that have only a look, and a name.
    for (name, can_delete) in [
        ("SeriesLines", true),
        ("DropLines", true),
        ("HiLoLines", true),
        ("UpBars", true),
        ("DownBars", true),
        ("LeaderLines", false),
        ("Floor", false),
        ("Walls", false),
    ] {
        library.class::<ChartPart>(name, |class| {
            add_common(class);
            if can_delete {
                add_delete(class);
            }
            class
                .get("Name As String", |_, this| Ok(Value::text(this.class_name())))
                .get("Thickness As Long", |_, this| {
                    let space = this.space()?;
                    let wall = if this.of == PartOf::Plain(Part::Floor) { &space.chart.floor } else { &space.chart.back_wall };
                    Ok(Value::Long(wall.as_ref().map_or(0, |wall| wall.thickness as i32)))
                })
                .set("Thickness(Value As Long)", |call, this| {
                    this.set_series_child("Thickness", "thickness", Some(&call.long(0)?.clamp(0, 100).to_string()))
                });
        });
    }
    library.class::<ChartPart>("ChartArea", |class| {
        add_common(class);
        add_font(class);
        add_place(class, false);
        class
            .get("Name As String", |_, _| Ok(Value::text("Chart Area")))
            .get("RoundedCorners As Boolean", |_, this| Ok(Value::Boolean(this.space()?.has_rounded_corners)))
            .set("RoundedCorners(Value As Boolean)", |call, this| {
                let is_rounded = call.flag(0)?;
                this.set("RoundedCorners", |editor, _, _| {
                    editor.set_rounded_corners(is_rounded);
                    true
                })
            })
            .function("ClearContents As Variant", |_, this| change_data(&*this.chart, Vec::clear).map(|()| Value::TRUE))
            .function("Clear As Variant", |_, this| change_data(&*this.chart, Vec::clear).map(|()| Value::TRUE))
            .function("Copy As Variant", |_, this| this.chart.copy().map(|()| Value::TRUE));
    });
    library.class::<ChartPart>("PlotArea", |class| {
        add_common(class);
        add_place(class, false);
        add_place(class, true);
        class.get("Name As String", |_, _| Ok(Value::text("Plot Area")));
    });
    library.class::<ChartPart>("DataTable", |class| {
        add_common(class);
        add_delete(class);
        add_font(class);
        use ferroui_openxml_charts::model::DataTable;
        type Flag = (&'static str, &'static str, fn(&DataTable) -> bool);
        const FLAGS: [Flag; 4] = [
            ("HasBorderHorizontal", "showHorzBorder", |table| table.has_horizontal_lines),
            ("HasBorderVertical", "showVertBorder", |table| table.has_vertical_lines),
            ("HasBorderOutline", "showOutline", |table| table.has_outline),
            ("ShowLegendKey", "showKeys", |table| table.has_keys),
        ];
        for (name, element, read) in FLAGS {
            class.member(CallKind::Get, format!("{name} As Boolean"), move |call| {
                let space = this(call)?.space()?;
                Ok(Value::Boolean(space.chart.plot.table.as_ref().is_some_and(read)))
            });
            class.member(CallKind::Let, format!("{name}(Value As Boolean)"), move |call| {
                let value = if call.flag(0)? { "1" } else { "0" };
                this(call)?.set_series_child(name, element, Some(value)).map(|()| Value::Empty)
            });
        }
    });
}

fn add_collection(class: &mut ClassBuilder<'_, SeriesList>) {
    class
        .get("Application As Object", |_, this| Ok(this.chart.application().into()))
        .get("Parent As Object", |_, this| Ok(this.chart.object().into()))
        .get("Count As Long", |_, this| Ok(Value::Long(this.chart.space()?.series().count() as i32)))
        .function("Item(Index) As Series", |call, this| this.item(call))
        .is_default()
        .items(|_, this| Ok(listed(this.all()?)))
        .function("NewSeries As Series", |_, this| {
            let one = DataReference { formula: String::new(), cells: DataRange { columns: 1, cells: vec![DataCell::from(1.0)] } };
            change_data(&*this.chart, |data| data.push(SeriesData { values: one, ..SeriesData::default() }))?;
            this.last()
        })
        .function("Add(Source, [Rowcol As Long = 2], [SeriesLabels], [CategoryLabels], [Replace]) As Series", |call, this| {
            let source = call.argument(0).clone();
            let by_rows = call.long_or(1, 2)? == 1;
            let mut new =
                if call.flag_or(2, true)? { this.chart.series_of(call.machine, &source, Some(by_rows))? } else { Vec::new() };
            if new.is_empty() {
                let values = data_of_value(&*this.chart, call.machine, &source, false)?;
                new.push(SeriesData { values, ..SeriesData::default() });
            }
            change_data(&*this.chart, |data| data.append(&mut new))?;
            this.last()
        })
        .function("Extend(Source, [Rowcol], [CategoryLabels]) As Variant", |call, this| {
            let source = call.argument(0).clone();
            let more = data_of_value(&*this.chart, call.machine, &source, false)?;
            change_data(&*this.chart, |data| {
                // Both ranges together are the values of the first series.
                if let Some(first) = data.first_mut() {
                    first.values.cells.cells.extend(more.cells.cells);
                    if !first.values.formula.is_empty() && !more.formula.is_empty() {
                        first.values.formula = format!("({},{})", first.values.formula, more.formula);
                    }
                }
            })?;
            Ok(Value::TRUE)
        });
}

fn add_members(class: &mut ClassBuilder<'_, Members>, name: &str) {
    class
        .get("Application As Object", |_, this| Ok(this.of.chart.application().into()))
        .get("Parent As Object", |_, this| Ok(Object::new(this.of.clone()).into()))
        .get("Count As Long", |_, this| Ok(Value::Long(this.all()?.len() as i32)))
        .function("Item([Index]) As Object", |call, this| this.item(call))
        .is_default()
        .items(|_, this| Ok(listed(this.all()?)));
    if name == "Trendlines" {
        class.function(
            "Add([Type As Long = -4132], [Order], [Period], [Forward], [Backward], [Intercept], [DisplayEquation], \
             [DisplayRSquared], [Name]) As Trendline",
            |call, this| {
                let options = TrendlineOptions {
                    name: call.optional_text(8)?.map(|name| name.to_str()),
                    kind: kinds::of_number(&kinds::TRENDS, call.long_or(0, -4132)?)?,
                    order: call.long_or(1, 2)?.max(0) as u32,
                    period: call.long_or(2, 2)?.max(0) as u32,
                    forward: call.number_or(3, 0.0)?,
                    backward: call.number_or(4, 0.0)?,
                    intercept: if call.has(5) { Some(call.number(5)?) } else { None },
                    shows_equation: call.flag_or(6, false)?,
                    shows_r_squared: call.flag_or(7, false)?,
                };
                let index = this.of.series()?.trendlines.len();
                let space = this.of.space()?;
                let spot = this.of.spot(&space)?;
                let part = Part::Trendline { group: spot.group, series: spot.series, index };
                let is_done = this.of.edit_series(|editor, number| {
                    editor.add_trendline(number, options.kind) && editor.set_trendline(part, &options)
                })?;
                if !is_done {
                    return Err(no("Add", "Trendlines"));
                }
                Ok(this.of.object(PartOf::Trendline(this.of.index()?, index)))
            },
        );
    }
}

/// What series and points have: markers, labels, and how far a part of a pie is out.
fn add_marks(class: &mut ClassBuilder<'_, ChartPart>) {
    class
        .get("MarkerStyle As XlMarkerStyle", |_, this| {
            let marker = this.marker(&*this.space()?)?.and_then(|marker| marker.symbol);
            Ok(kinds::number(&kinds::MARKERS, &marker.unwrap_or(MarkerSymbol::Automatic)))
        })
        .set("MarkerStyle(Value As XlMarkerStyle)", |call, this| {
            this.set_marker(Some(kinds::of_number(&kinds::MARKERS, call.long(0)?)?), None)
        })
        .get("MarkerSize As Long", |_, this| {
            Ok(Value::Long(this.marker(&*this.space()?)?.and_then(|marker| marker.size).unwrap_or(5.0) as i32))
        })
        .set("MarkerSize(Value As Long)", |call, this| this.set_marker(None, Some(f64::from(call.long(0)?))))
        .get("Explosion As Long", |_, this| {
            let series = this.series()?;
            let own = match this.of {
                PartOf::Point(_, point) => series.point(point).and_then(|point| point.explosion),
                _ => None,
            };
            Ok(Value::Long(own.unwrap_or(series.explosion) as i32))
        })
        .set("Explosion(Value As Long)", |call, this| {
            let percent = f64::from(call.long(0)?);
            this.set("Explosion", |editor, _, part| editor.set_explosion(part, percent))
        })
        .get("InvertIfNegative As Boolean", |_, this| Ok(Value::Boolean(this.series()?.inverts_negative)))
        .set("InvertIfNegative(Value As Boolean)", |call, this| {
            this.set_series_child("InvertIfNegative", "invertIfNegative", Some(if call.flag(0)? { "1" } else { "0" }))
        })
        .get("Has3DEffect As Boolean", |_, this| Ok(Value::Boolean(this.kind()? == ferroui_openxml_charts::ChartKind::Bubble3D)))
        .set("Has3DEffect(Value As Boolean)", |call, this| {
            let has_depth = call.flag(0)?;
            let is_done = this.edit_series(|editor, number| editor.set_bubble_depth(number, has_depth))?;
            if is_done {
                Ok(())
            } else {
                Err(unable("Has3DEffect", this.class_name()))
            }
        })
        .method(labels::APPLY, |call, this| {
            let wanted = labels::wanted(call)?;
            let of = match this.of {
                PartOf::Point(index, point) => PartOf::Label(index, point),
                _ => PartOf::Labels(this.index()?),
            };
            wanted.apply(&ChartPart::new(&this.chart, of))
        })
        .get("PictureType As Long", |_, _| Ok(Value::Long(1)))
        .set("PictureType(Value As Long)", |_, _| Ok(()));
    for (name, is_line) in [("MarkerBackgroundColor", false), ("MarkerForegroundColor", true)] {
        class.member(CallKind::Get, format!("{name} As Long"), move |call| this(call)?.marker_color(is_line));
        class.member(CallKind::Let, format!("{name}(Value As Long)"), move |call| {
            let color = Fill::Solid(DrawingColor::rgb(rgb_of_number(call.long(0)?)));
            this(call)?.set_marker_fill(is_line, Some(color)).map(|()| Value::Empty)
        });
        class.member(CallKind::Get, format!("{name}Index As Long"), move |call| {
            let this = this(call)?;
            let marker = this.marker(&*this.space()?)?.unwrap_or_default();
            let fill = if is_line {
                marker.properties.line.as_deref().and_then(|line| line.fill.clone())
            } else {
                marker.properties.fill
            };
            Ok(Value::Long(match fill {
                None => -4105,
                Some(Fill::None) => -4142,
                Some(_) => {
                    let Value::Long(color) = this.marker_color(is_line)? else { return Ok(Value::Long(-4105)) };
                    let index = (1..=56).find(|index| this.chart.indexed_color(*index) == Some(rgb_of_number(color)));
                    index.unwrap_or(-4105)
                }
            }))
        });
        class.member(CallKind::Let, format!("{name}Index(Value As Long)"), move |call| {
            let index = call.long(0)?;
            let this = this(call)?;
            let fill = match index {
                -4105 => None,
                -4142 => Some(Fill::None),
                index => {
                    let color = this.chart.indexed_color(index).ok_or_else(Fault::argument)?;
                    Some(Fill::Solid(DrawingColor::rgb(color)))
                }
            };
            this.set_marker_fill(is_line, fill).map(|()| Value::Empty)
        });
    }
}

/// What a series shows.
fn add_data(class: &mut ClassBuilder<'_, ChartPart>) {
    fn set_formula(call: &mut Call<'_>, this: &ChartPart) -> Outcome<()> {
        let arguments = arguments_of(&call.string(0)?).filter(|arguments| (3..=5).contains(&arguments.len()));
        let arguments = arguments.ok_or_else(|| unable("Formula", "Series"))?;
        let chart = &*this.chart;
        let data = SeriesData {
            name: argument(chart, &arguments[0])?,
            categories: argument(chart, &arguments[1])?,
            values: argument(chart, &arguments[2])?.ok_or_else(|| unable("Formula", "Series"))?,
            sizes: arguments.get(4).map_or(Ok(None), |sizes| argument(chart, sizes))?,
        };
        this.change_own_data(|own| *own = data)?;
        match arguments.get(3).and_then(|order| order.parse::<usize>().ok()) {
            Some(order) => move_to(this, order.saturating_sub(1)),
            None => Ok(()),
        }
    }
    class
        .get("Name As String", |call, this| {
            this.chart.settle(call.machine)?;
            let (data, place) = (this.data()?, this.place()?);
            let space = this.space()?;
            let dates = if space.date_1904 { ferroui_spreadsheet_core::DateSystem::Date1904 } else { Default::default() };
            let name = data.name.and_then(|name| name.cells.cells.first().and_then(|cell| cell.text(dates)));
            Ok(Value::text(name.map_or_else(|| format!("Series{}", place + 1), |name| name.to_string())))
        })
        .set("Name(Value)", |call, this| {
            let value = call.argument(0).clone();
            let name = data_of_value(&*this.chart, call.machine, &value, true)?;
            let is_empty = name.formula.is_empty() && name.cells.cells.iter().all(|cell| cell.text(Default::default()).is_none());
            this.change_own_data(|own| own.name = (!is_empty).then_some(name))
        })
        .get("Values As Variant", |call, this| {
            this.chart.settle(call.machine)?;
            Ok(values_of(&this.data()?.values.cells.cells))
        })
        .set("Values(Value As Any)", |call, this| {
            let value = call.argument(0).clone();
            let values = data_of_value(&*this.chart, call.machine, &value, false)?;
            this.change_own_data(|own| own.values = values)
        })
        .get("XValues As Variant", |call, this| {
            this.chart.settle(call.machine)?;
            let data = this.data()?;
            match data.categories {
                Some(categories) => Ok(values_of(&categories.cells.cells)),
                None => {
                    Ok(values_of(&(1..=data.values.cells.cells.len()).map(|at| DataCell::from(at as f64)).collect::<Vec<_>>()))
                }
            }
        })
        .set("XValues(Value As Any)", |call, this| {
            let value = call.argument(0).clone();
            let categories = data_of_value(&*this.chart, call.machine, &value, false)?;
            this.change_own_data(|own| own.categories = Some(categories))
        })
        .get("BubbleSizes As Variant", |_, this| match this.data()?.sizes {
            Some(sizes) if !sizes.formula.is_empty() => Ok(Value::text(format!("={}", sizes.formula))),
            Some(sizes) => Ok(values_of(&sizes.cells.cells)),
            None => Err(failed("Unable to get the BubbleSizes property of the Series class")),
        })
        .set("BubbleSizes(Value As Any)", |call, this| {
            let value = call.argument(0).clone();
            let sizes = data_of_value(&*this.chart, call.machine, &value, false)?;
            this.change_own_data(|own| own.sizes = Some(sizes))
        });
    for name in ["Formula", "FormulaLocal"] {
        class.member(CallKind::Get, format!("{name} As String"), |call| {
            let this = this(call)?;
            Ok(Value::text(series_formula(&this.data()?, this.place()?)))
        });
        class.member(CallKind::Let, format!("{name}(Value As String)"), |call| {
            let this = this(call)?.clone();
            set_formula(call, &this).map(|()| Value::Empty)
        });
    }
}

/// Moves a series to another place among all.
fn move_to(this: &ChartPart, to: usize) -> Outcome<()> {
    loop {
        let at = this.place()?;
        let count = this.space()?.series().count();
        if at == to.min(count - 1) {
            return Ok(());
        }
        if !this.edit_series(|editor, number| editor.move_series(number, at < to))? {
            return Err(unable("PlotOrder", "Series"));
        }
    }
}

fn add_series(class: &mut ClassBuilder<'_, ChartPart>) {
    class
        .get("ChartType As XlChartType", |_, this| {
            let space = this.space()?;
            let kind = super::chart::numbered(&space, this.spot(&space)?.group, this.kind()?);
            Ok(Value::Long(kinds::kind_number(kind)))
        })
        .set("ChartType(Value As XlChartType)", |call, this| {
            let wanted = kinds::kind_of_number(call.long(0)?).ok_or_else(|| unable("ChartType", "Series"))?;
            if !wanted.kind.can_combine() {
                return Err(unable("ChartType", "Series"));
            }
            let is_secondary = this.is_secondary()?;
            this.edit_series(|editor, number| {
                editor.set_series_kind(number, wanted.kind, is_secondary);
                true
            })
            .map(drop)
        })
        .get("AxisGroup As XlAxisGroup", |_, this| Ok(Value::Long(if this.is_secondary()? { 2 } else { 1 })))
        .set("AxisGroup(Value As XlAxisGroup)", |call, this| {
            let (is_secondary, kind) = (call.long(0)? == 2, this.kind()?);
            if !kind.can_combine() || (is_secondary && this.space()?.series().count() < 2) {
                return Err(unable("AxisGroup", "Series"));
            }
            if is_secondary == this.is_secondary()? {
                return Ok(());
            }
            this.edit_series(|editor, number| {
                editor.set_series_kind(number, kind, is_secondary);
                true
            })
            .map(drop)
        })
        .get("PlotOrder As Long", |_, this| Ok(Value::Long(this.place()? as i32 + 1)))
        .set("PlotOrder(Value As Long)", |call, this| move_to(this, usize::try_from(call.long(0)? - 1).unwrap_or(0)))
        .get("Type As Long", |_, this| {
            let space = this.space()?;
            let spot = this.spot(&space)?;
            Ok(Value::Long(match space.chart.plot.groups[spot.group].kind {
                GroupKind::Bar { is_horizontal: true, .. } => 2,
                GroupKind::Bar { .. } => 3,
                GroupKind::Line { .. } => 4,
                GroupKind::Pie { .. } | GroupKind::PieOfPie { .. } => 5,
                GroupKind::Scatter => -4169,
                GroupKind::Doughnut { .. } => -4120,
                GroupKind::Radar { .. } => -4151,
                GroupKind::Surface { .. } => 83,
                _ => 1,
            }))
        })
        .get("Smooth As Boolean", |_, this| Ok(Value::Boolean(this.series()?.is_smooth)))
        .set("Smooth(Value As Boolean)", |call, this| {
            let is_smooth = call.flag(0)?;
            let is_done = this.edit_series(|editor, number| editor.set_smooth(number, is_smooth))?;
            if is_done {
                Ok(())
            } else {
                Err(unable("Smooth", "Series"))
            }
        })
        .get("BarShape As XlBarShape", |_, this| Ok(kinds::number(&kinds::BARS, &this.series()?.shape.unwrap_or(BarShape::Box))))
        .set("BarShape(Value As XlBarShape)", |call, this| {
            let shape = kinds::of_number(&kinds::BARS, call.long(0)?)?;
            let is_done = this.edit_series(|editor, number| editor.set_bar_shape(Some(number), shape))?;
            if is_done {
                Ok(())
            } else {
                Err(unable("BarShape", "Series"))
            }
        })
        .get("HasDataLabels As Boolean", |_, this| {
            let labels = this.series()?.labels;
            Ok(Value::Boolean(
                labels
                    .is_some_and(|labels| labels.format.is_shown() || labels.points.iter().any(|label| label.format.is_shown())),
            ))
        })
        .set("HasDataLabels(Value As Boolean)", |call, this| {
            let content = call.flag(0)?.then(Default::default);
            this.edit_series(|editor, number| {
                editor.set_labels(Some(number), content, None);
                true
            })
            .map(drop)
        })
        .function("DataLabels([Index]) As Object", |call, this| {
            let (index, series) = (this.index()?, this.series()?);
            if series.labels.is_none() {
                return Err(failed("Unable to get the DataLabels property of the Series class"));
            }
            if !call.has(0) {
                return Ok(this.object(PartOf::Labels(index)));
            }
            let at = place_of(call, 0, &vec![String::new(); series.values.values.len()])?;
            Ok(this.object(PartOf::Label(index, at)))
        })
        .get("HasLeaderLines As Boolean", |_, this| {
            Ok(Value::Boolean(this.series()?.labels.is_some_and(|labels| labels.leader_lines.is_some())))
        })
        .set("HasLeaderLines(Value As Boolean)", |call, this| {
            let value = if call.flag(0)? { "1" } else { "0" };
            ChartPart::new(&this.chart, PartOf::Labels(this.index()?))
                .change_labels(|labels| {
                    if labels.local == "dLbls" {
                        set_value(labels, "showLeaderLines", Some(value));
                    }
                })
                .map(drop)
        })
        .get("LeaderLines As LeaderLines", |_, this| Ok(this.object(PartOf::LeaderLines(this.index()?))))
        .function("Points([Index]) As Object", |call, this| {
            let all = Members { of: this.clone(), class: "Points" };
            if call.has(0) {
                all.item(call)
            } else {
                Ok(Object::new(all).into())
            }
        })
        .function("Trendlines([Index]) As Object", |call, this| {
            let all = Members { of: this.clone(), class: "Trendlines" };
            if call.has(0) {
                all.item(call)
            } else {
                Ok(Object::new(all).into())
            }
        })
        .get("HasErrorBars As Boolean", |_, this| Ok(Value::Boolean(!this.series()?.error_bars.is_empty())))
        .set("HasErrorBars(Value As Boolean)", |call, this| {
            let bars = call.flag(0)?.then_some((ErrorBarKind::Both, ErrorAmount::StandardError, 0.0));
            this.edit_series(|editor, number| {
                let is_level = editor.set_error_bars(number, true, bars);
                editor.set_error_bars(number, false, bars) || is_level
            })
            .map(drop)
        })
        .get("ErrorBars As ErrorBars", |_, this| {
            if this.series()?.error_bars.is_empty() {
                return Err(failed("Unable to get the ErrorBars property of the Series class"));
            }
            Ok(this.object(PartOf::ErrorBars(this.index()?)))
        })
        .function(
            "ErrorBar(Direction As Long, Include As Long, Type As Long, [Amount], [MinusValues]) As Variant",
            |call, this| {
                let is_level = call.long(0)? == -4168;
                let kind = match call.long(1)? {
                    1 => Some(ErrorBarKind::Both),
                    2 => Some(ErrorBarKind::Plus),
                    3 => Some(ErrorBarKind::Minus),
                    -4142 => None,
                    _ => return Err(Fault::argument()),
                };
                let amount = match call.long(2)? {
                    -4114 => ErrorAmount::Custom,
                    1 => ErrorAmount::Fixed,
                    2 => ErrorAmount::Percentage,
                    -4155 => ErrorAmount::StandardDeviation,
                    4 => ErrorAmount::StandardError,
                    _ => return Err(Fault::argument()),
                };
                let number = if amount != ErrorAmount::Custom && call.has(3) { call.number(3)? } else { 1.0 };
                let bars = kind.map(|kind| (kind, amount, number));
                if !this.edit_series(|editor, series| editor.set_error_bars(series, is_level, bars))? {
                    return Err(no("ErrorBar", "Series"));
                }
                if amount == ErrorAmount::Custom && kind.is_some() {
                    let none = DataReference {
                        formula: String::new(),
                        cells: DataRange { columns: 1, cells: vec![DataCell::from(0.0)] },
                    };
                    let mut lengths = [none.clone(), none];
                    for (at, length) in lengths.iter_mut().enumerate() {
                        if call.has(3 + at) {
                            let value = call.argument(3 + at).clone();
                            *length = data_of_value(&*this.chart, call.machine, &value, false)?;
                        }
                    }
                    let index = this.series()?.error_bars.iter().position(|bars| bars.is_horizontal == is_level);
                    this.edit(|editor, _, part| {
                        let (Part::Series { group, series }, Some(index)) = (part, index) else { return false };
                        editor.set_error_cells(Part::ErrorBars { group, series, index }, &lengths[0], &lengths[1])
                    })?;
                }
                Ok(Value::TRUE)
            },
        )
        .get("IsFiltered As Boolean", |_, _| Ok(Value::FALSE))
        .get("InvertColor As Long", |_, this| {
            let (theme, map) = this.chart.theme()?;
            let context = ThemeContext { theme: &theme, map: &map };
            Ok(Value::Long(match this.series()?.inverted.as_deref() {
                Some(Fill::Solid(color)) => color_number(color.resolve(&context.colors(None)).to_color().to_uint32()),
                _ => 0xFF_FFFF,
            }))
        })
        .set("InvertColor(Value As Long)", |call, this| {
            let color = Fill::Solid(DrawingColor::rgb(rgb_of_number(call.long(0)?)));
            this.set("InvertColor", |editor, _, part| editor.change_element(part, |series| set_inverted(series, &color)))
        })
        .get("QuartileCalculationInclusiveMedian As Boolean", |_, this| Ok(Value::Boolean(this.series()?.layout().is_inclusive)))
        .set("QuartileCalculationInclusiveMedian(Value As Boolean)", |call, this| {
            let is_inclusive = call.flag(0)?;
            let is_done =
                this.edit_series(|editor, number| editor.change_layout(number, |own| own.is_inclusive = is_inclusive))?;
            if is_done {
                Ok(())
            } else {
                Err(unable("QuartileCalculationInclusiveMedian", "Series"))
            }
        });
}

/// The fill of columns below zero, which Office 2010 added (`c14:invertSolidFillFmt`).
fn set_inverted(series: &mut Element, color: &Fill) {
    const URI: &str = "{6F2FDCE9-48DA-4B69-8628-5D25D57E5C99}";
    let mut look = Element::new(Ns::C14, "spPr");
    set::set_fill(&mut look, Some(color));
    let format = Element::new(Ns::C14, "invertSolidFillFmt").with_child(look);
    if series.child(Ns::C, "extLst").is_none() {
        series.push(Element::new(Ns::C, "extLst"));
    }
    let Some(list) = series.child_mut(Ns::C, "extLst") else { return };
    list.children.retain(|node| !matches!(node, Node::Element(child) if child.attr("uri") == Some(URI)));
    list.push(Element::new(Ns::C, "ext").with_attr("uri", URI).with_child(format));
}

fn add_point(class: &mut ClassBuilder<'_, ChartPart>) {
    fn place(this: &ChartPart) -> Outcome<(u32, usize)> {
        match this.of {
            PartOf::Point(index, point) => Ok((index, point)),
            _ => Err(Fault::error(438)),
        }
    }
    class
        .get("Name As String", |_, this| Ok(Value::text(format!("S{}P{}", this.place()? + 1, place(this)?.1 + 1))))
        .get("HasDataLabel As Boolean", |_, this| {
            let (_, point) = place(this)?;
            let labels = this.series()?.labels;
            Ok(Value::Boolean(labels.is_some_and(
                |labels| match labels.points.iter().find(|label| label.index as usize == point) {
                    Some(own) => !own.format.is_deleted && (own.format.is_shown() || labels.format.is_shown()),
                    None => labels.format.is_shown(),
                },
            )))
        })
        .set("HasDataLabel(Value As Boolean)", |call, this| {
            let (index, point) = place(this)?;
            let label = ChartPart::new(&this.chart, PartOf::Label(index, point));
            if call.flag(0)? {
                labels::show_one(&label, index)?;
                label.change_labels(|own| set_value(own, "showVal", Some("1"))).map(drop)
            } else if this.series()?.labels.is_some() {
                label.edit(|editor, _, part| editor.delete(part)).map(drop)
            } else {
                Ok(())
            }
        })
        .get("DataLabel As DataLabel", |_, this| {
            let (index, point) = place(this)?;
            Ok(this.object(PartOf::Label(index, point)))
        })
        .get("SecondaryPlot As Boolean", |_, this| {
            let (space, (_, point)) = (this.space()?, place(this)?);
            let spot = this.spot(&space)?;
            Ok(Value::Boolean(match &space.chart.plot.groups[spot.group].kind {
                GroupKind::PieOfPie { custom, .. } => custom.contains(&(point as u32)),
                _ => false,
            }))
        })
        .get("IsTotal As Boolean", |_, this| {
            let (_, point) = place(this)?;
            Ok(Value::Boolean(this.series()?.layout().totals.contains(&(point as u32))))
        })
        .set("IsTotal(Value As Boolean)", |call, this| {
            let (is_total, (_, point)) = (call.flag(0)?, place(this)?);
            let is_done = this
                .edit_series(|editor, number| editor.change_layout(number, |layout| layout.set_total(point as u32, is_total)))?;
            if is_done {
                Ok(())
            } else {
                Err(unable("IsTotal", "Point"))
            }
        });
}

fn add_trendline(class: &mut ClassBuilder<'_, ChartPart>) {
    fn line(this: &ChartPart) -> Outcome<Trendline> {
        let PartOf::Trendline(_, index) = this.of else { return Err(Fault::error(438)) };
        this.series()?.trendlines.into_iter().nth(index).ok_or_else(|| failed("The specified trendline is gone."))
    }
    fn change(this: &ChartPart, what: &str, change: impl Fn(&mut TrendlineOptions)) -> Outcome<()> {
        let mut options = TrendlineOptions::from(&line(this)?);
        change(&mut options);
        this.set(what, |editor, _, part| editor.set_trendline(part, &options))
    }
    fn usual_name(this: &ChartPart, line: &Trendline) -> Outcome<String> {
        let kind = match line.kind {
            TrendlineKind::Exponential => "Expon.".to_owned(),
            TrendlineKind::Linear => "Linear".to_owned(),
            TrendlineKind::Logarithmic => "Log.".to_owned(),
            TrendlineKind::MovingAverage => format!("{} per. Mov. Avg.", line.period),
            TrendlineKind::Polynomial => "Poly.".to_owned(),
            TrendlineKind::Power => "Power".to_owned(),
        };
        let name = this.series()?.name().unwrap_or_else(|| format!("Series{}", this.place().unwrap_or(0) + 1));
        Ok(format!("{kind} ({name})"))
    }
    class
        .get("Type As XlTrendlineType", |_, this| Ok(kinds::number(&kinds::TRENDS, &line(this)?.kind)))
        .set("Type(Value As XlTrendlineType)", |call, this| {
            let kind = kinds::of_number(&kinds::TRENDS, call.long(0)?)?;
            change(this, "Type", |options| options.kind = kind)
        })
        .get("Name As String", |_, this| {
            let own = line(this)?;
            match &own.name {
                Some(name) => Ok(Value::text(&**name)),
                None => Ok(Value::text(usual_name(this, &own)?)),
            }
        })
        .set("Name(Value As String)", |call, this| {
            let name = call.string(0)?;
            change(this, "Name", |options| options.name = Some(name.clone()))
        })
        .get("NameIsAuto As Boolean", |_, this| Ok(Value::Boolean(line(this)?.name.is_none())))
        .set("NameIsAuto(Value As Boolean)", |call, this| {
            let own = line(this)?;
            let name =
                if call.flag(0)? { None } else { Some(own.name.as_deref().map_or(usual_name(this, &own)?, str::to_owned)) };
            change(this, "NameIsAuto", |options| options.name.clone_from(&name))
        })
        .get("Index As Long", |_, this| match this.of {
            PartOf::Trendline(_, index) => Ok(Value::Long(index as i32 + 1)),
            _ => Err(Fault::error(438)),
        })
        .get("Order As Long", |_, this| Ok(Value::Long(line(this)?.order as i32)))
        .set("Order(Value As Long)", |call, this| {
            let order = call.long(0)?.max(0) as u32;
            change(this, "Order", |options| options.order = order)
        })
        .get("Period As Long", |_, this| Ok(Value::Long(line(this)?.period as i32)))
        .set("Period(Value As Long)", |call, this| {
            let period = call.long(0)?.max(0) as u32;
            change(this, "Period", |options| options.period = period)
        })
        .get("Intercept As Double", |_, this| Ok(Value::Double(line(this)?.intercept.unwrap_or(0.0))))
        .set("Intercept(Value As Double)", |call, this| {
            let at = call.number(0)?;
            change(this, "Intercept", |options| options.intercept = Some(at))
        })
        .get("InterceptIsAuto As Boolean", |_, this| Ok(Value::Boolean(line(this)?.intercept.is_none())))
        .set("InterceptIsAuto(Value As Boolean)", |call, this| {
            let is_automatic = call.flag(0)?;
            change(this, "InterceptIsAuto", |options| {
                options.intercept = if is_automatic { None } else { options.intercept.or(Some(0.0)) };
            })
        })
        .get("DisplayEquation As Boolean", |_, this| Ok(Value::Boolean(line(this)?.shows_equation)))
        .set("DisplayEquation(Value As Boolean)", |call, this| {
            let is_shown = call.flag(0)?;
            change(this, "DisplayEquation", |options| options.shows_equation = is_shown)
        })
        .get("DisplayRSquared As Boolean", |_, this| Ok(Value::Boolean(line(this)?.shows_r_squared)))
        .set("DisplayRSquared(Value As Boolean)", |call, this| {
            let is_shown = call.flag(0)?;
            change(this, "DisplayRSquared", |options| options.shows_r_squared = is_shown)
        })
        .get("DataLabel As DataLabel", |_, this| match this.of {
            PartOf::Trendline(index, at) => Ok(this.object(PartOf::TrendlineLabel(index, at))),
            _ => Err(Fault::error(438)),
        });
    for (name, is_forward) in [("Forward", true), ("Forward2", true), ("Backward", false), ("Backward2", false)] {
        class.member(CallKind::Get, format!("{name} As Double"), move |call| {
            let own = line(this(call)?)?;
            Ok(Value::Double(if is_forward { own.forward } else { own.backward }))
        });
        class.member(CallKind::Let, format!("{name}(Value As Double)"), move |call| {
            let distance = call.number(0)?;
            change(this(call)?, name, |options| {
                *(if is_forward { &mut options.forward } else { &mut options.backward }) = distance;
            })?;
            Ok(Value::Empty)
        });
    }
}
