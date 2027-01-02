//! The members of `Chart`, and its groups of series.

use super::kinds::{self, kind_number, kind_of_number, NumberedKind};
use super::part::{ChartPart, PartOf};
use super::{axis, failed, is_same, labels, listed, place_of, series, unable, ChartOwner};
use ferroui_drawingml::xml::Named;
use ferroui_geometry::Point;
use ferroui_openxml_charts::edit::{set_value, ChartEditor, GroupLines, GroupSetting, LabelContent, TrendlineOptions};
use ferroui_openxml_charts::model::{
    BarShape, BinsBy, ErrorAmount, ErrorBarKind, Group, GroupKind, LabelPosition, LegendPosition, PieSplit, TrendlineKind,
};
use ferroui_openxml_charts::{ChartColors, ChartKind, ChartSpace, Part};
use ferroui_visualbasic_runtime::{CallKind, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;

/// An object that is a chart.
pub trait HasChart: HostObject {
    fn chart(&self) -> Outcome<Rc<dyn ChartOwner>>;
}

/// One or more series that are drawn in the same way.
struct ChartGroup {
    chart: Rc<dyn ChartOwner>,
    group: usize,
}

struct ChartGroups(Rc<dyn ChartOwner>);

impl PartialEq for ChartGroup {
    fn eq(&self, other: &Self) -> bool {
        self.group == other.group && self.chart.key() == other.chart.key()
    }
}

impl HostObject for ChartGroup {
    fn class(&self) -> (&'static str, &'static str) {
        (self.chart.library(), "ChartGroup")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        is_same(self, other)
    }
}

impl HostObject for ChartGroups {
    fn class(&self) -> (&'static str, &'static str) {
        (self.0.library(), "ChartGroups")
    }
}

/// The kind of each group.
pub(super) fn group_kinds(chart: &dyn ChartOwner) -> Outcome<Vec<Option<ChartKind>>> {
    let mut kinds = Vec::new();
    chart.edit(&mut |editor, _| {
        kinds = editor.group_kinds();
        false
    })?;
    Ok(kinds)
}

/// The kind with what only the numbers of macros tell apart.
pub(super) fn numbered(space: &ChartSpace, group: usize, kind: ChartKind) -> NumberedKind {
    let content = space.chart.plot.groups.get(group);
    let shape = content.and_then(|content| match &content.kind {
        GroupKind::Bar { shape, .. } => content.series.first().and_then(|series| series.shape).or(Some(*shape)),
        _ => None,
    });
    let is_exploded =
        content.is_some_and(|content| !content.series.is_empty() && content.series.iter().all(|series| series.explosion > 0.0));
    NumberedKind { kind, shape: shape.filter(|shape| kind.has_depth() && *shape != BarShape::Box), is_exploded }
}

fn kind_of(chart: &dyn ChartOwner) -> Outcome<i32> {
    const SEVERAL: i32 = -4152;
    let mut kind = None;
    chart.edit(&mut |editor, _| {
        kind = editor.kind();
        false
    })?;
    Ok(kind.map_or(SEVERAL, |kind| chart.space().map_or(51, |space| kind_number(numbered(&space, 0, kind)))))
}

/// Makes a chart one of another kind: a number of `XlChartType`.
pub fn set_chart_kind(chart: &dyn ChartOwner, number: i32) -> Outcome<()> {
    let wanted = kind_of_number(number).ok_or_else(|| unable("ChartType", "Chart"))?;
    let is_done = chart.edit(&mut |editor, space| {
        if !editor.set_kind(wanted.kind) {
            return false;
        }
        let count = space.series().count();
        if matches!(wanted.kind, ChartKind::Column3D(_) | ChartKind::ColumnRows3D | ChartKind::Bar3D(_)) {
            editor.set_bar_shape(None, wanted.shape.unwrap_or(BarShape::Box));
        }
        if wanted.is_exploded {
            for series in 0..count {
                editor.set_explosion(Part::Series { group: 0, series }, 25.0);
            }
        }
        true
    })?;
    if is_done {
        Ok(())
    } else {
        Err(unable("ChartType", "Chart"))
    }
}

/// The axis for a kind of axis, and whether it is a second one: the primary ones come first.
pub(super) fn axis_of(space: &ChartSpace, kind: i32, is_secondary: bool) -> Option<u32> {
    let groups = &space.chart.plot.groups;
    let group = (0..groups.len()).find(|group| space.is_secondary(*group) == is_secondary)?;
    let at = usize::try_from(kind - 1).ok()?;
    groups[group].axes.get(at).copied().filter(|id| space.axis(*id).is_some())
}

fn plain(chart: &Rc<dyn ChartOwner>, part: Part) -> Value {
    Object::new(ChartPart::new(chart, PartOf::Plain(part))).into()
}

/// A part that may not be there.
fn there(chart: &Rc<dyn ChartOwner>, part: Part, is_there: bool, name: &str) -> Outcome {
    if is_there {
        Ok(plain(chart, part))
    } else {
        Err(failed(format!("Unable to get the {name} property of the Chart class")))
    }
}

/// Lines and bars of a chart that `SetElement` and `ChartGroup` show.
fn show_lines(chart: &dyn ChartOwner, group: Option<usize>, lines: GroupLines, is_shown: bool) -> Outcome<bool> {
    chart.edit(&mut |editor, space| {
        let all = 0..space.chart.plot.groups.len();
        let groups = all.filter(|own| group.is_none_or(|group| group == *own));
        groups.fold(false, |is_done, group| editor.set_lines(group, lines, is_shown) | is_done)
    })
}

/// `SetElement`: the choices of the menus that showed the elements of a chart.
fn set_element(chart: &dyn ChartOwner, element: i32) -> Outcome<()> {
    let edit = |work: &mut dyn FnMut(&mut ChartEditor<'_>, &ChartSpace) -> bool| chart.edit(work);
    let label = |position: Option<LabelPosition>| (Some(LabelContent::default()), position);
    let labels = match element {
        200 => Some((None, None)),
        201 => Some(label(None)),
        202 => Some(label(Some(LabelPosition::Center))),
        203 => Some(label(Some(LabelPosition::InsideEnd))),
        204 => Some(label(Some(LabelPosition::InsideBase))),
        205 => Some(label(Some(LabelPosition::OutsideEnd))),
        206 => Some(label(Some(LabelPosition::Left))),
        207 => Some(label(Some(LabelPosition::Right))),
        208 => Some(label(Some(LabelPosition::Top))),
        209 => Some(label(Some(LabelPosition::Bottom))),
        210 | 211 => Some(label(Some(LabelPosition::BestFit))),
        _ => None,
    };
    if let Some((content, position)) = labels {
        edit(&mut |editor, _| {
            editor.set_labels(None, content, position);
            true
        })?;
        return Ok(());
    }
    match element {
        0 => edit(&mut |editor, _| editor.delete(Part::Title)).map(drop),
        1 | 2 => edit(&mut |editor, space| {
            (space.chart.title.is_some() || editor.set_title(Part::Title, None)) && editor.set_overlay(Part::Title, element == 1)
        })
        .map(drop),
        100..=106 => {
            let position = match element {
                100 => None,
                101 | 105 => Some(LegendPosition::Right),
                102 => Some(LegendPosition::Top),
                103 | 106 => Some(LegendPosition::Left),
                _ => Some(LegendPosition::Bottom),
            };
            edit(&mut |editor, _| {
                editor.set_legend(position);
                editor.set_overlay(Part::Legend, element > 104);
                true
            })
            .map(drop)
        }
        300..=327 => axis::show_title(chart, element),
        328..=347 => axis::show_grid(chart, element),
        348..=379 => axis::show_axis(chart, element),
        500..=502 => edit(&mut |editor, _| {
            editor.set_data_table(match element {
                500 => None,
                501 => Some(false),
                _ => Some(true),
            })
        })
        .map(drop),
        600..=604 => edit(&mut |editor, space| {
            let kind = match element {
                602 => TrendlineKind::Exponential,
                604 => TrendlineKind::MovingAverage,
                _ => TrendlineKind::Linear,
            };
            for (group, content) in space.chart.plot.groups.iter().enumerate() {
                for (series, own) in content.series.iter().enumerate() {
                    if element == 600 {
                        for index in (0..own.trendlines.len()).rev() {
                            editor.delete(Part::Trendline { group, series, index });
                        }
                        continue;
                    }
                    if editor.add_trendline(space.series_number(group, series), kind) && element == 603 {
                        let options = TrendlineOptions {
                            name: None,
                            kind,
                            order: 2,
                            period: 2,
                            forward: 0.5,
                            backward: 0.0,
                            intercept: None,
                            shows_equation: false,
                            shows_r_squared: false,
                        };
                        editor.set_trendline(Part::Trendline { group, series, index: own.trendlines.len() }, &options);
                    }
                }
            }
            true
        })
        .map(drop),
        700..=703 => edit(&mut |editor, space| {
            let bars = match element {
                700 => None,
                701 => Some((ErrorBarKind::Both, ErrorAmount::StandardError, 0.0)),
                702 => Some((ErrorBarKind::Both, ErrorAmount::Percentage, 5.0)),
                _ => Some((ErrorBarKind::Both, ErrorAmount::StandardDeviation, 1.0)),
            };
            for series in 0..space.series().count() {
                editor.set_error_bars(series, false, bars);
            }
            true
        })
        .map(drop),
        800 => {
            for lines in [GroupLines::Drop, GroupLines::HighLow, GroupLines::Series] {
                show_lines(chart, None, lines, false)?;
            }
            Ok(())
        }
        801..=804 => {
            if matches!(element, 801 | 804) {
                show_lines(chart, None, GroupLines::Drop, true)?;
            }
            if matches!(element, 802 | 804) {
                show_lines(chart, None, GroupLines::HighLow, true)?;
            }
            if element == 803 {
                show_lines(chart, None, GroupLines::Series, true)?;
            }
            Ok(())
        }
        900 | 901 => show_lines(chart, None, GroupLines::UpDownBars, element == 901).map(drop),
        // The ground of the plot area, and of the walls and the floor of charts with depth.
        1000 | 1001 | 1100 | 1101 | 1200 | 1201 => {
            let part = match element {
                1000 | 1001 => Part::PlotArea,
                1100 | 1101 => Part::BackWall,
                _ => Part::Floor,
            };
            let is_shown = element % 2 == 1;
            edit(&mut |editor, space| match is_shown {
                true => editor.clear_fill(space, part),
                false => editor.set_fill(space, part, &ferroui_drawingml::fill::Fill::None),
            })
            .map(drop)
        }
        _ => Err(failed("The specified value is out of range.")),
    }
}

/// `ApplyLayout`: the quick layouts that most charts have.
fn apply_layout(chart: &dyn ChartOwner, layout: i32) -> Outcome<()> {
    const NOTHING: [i32; 4] = [0, 100, 200, 500];
    let shown: &[i32] = match layout {
        1 => &[2, 101],
        2 => &[2, 104, 205, 352],
        3 => &[2, 104],
        4 => &[104, 205, 328],
        5 => &[2, 501, 309],
        6 => &[2, 101, 309],
        7 => &[101, 301, 309, 328],
        8 => &[2, 301, 309, 328],
        9 => &[2, 101, 301, 309],
        10 => &[2, 101, 205],
        11 => &[101],
        _ => return Err(failed("The specified value is out of range.")),
    };
    for element in NOTHING.into_iter().chain([300, 306]).chain(shown.iter().copied()) {
        // What a kind of chart does not have is left out.
        let _ = set_element(chart, element);
    }
    Ok(())
}

/// `ChartColor`: the numbers of the menu of colors.
fn colors_of(number: i32) -> Option<ChartColors> {
    ChartColors::ALL.get(usize::try_from(number - 10).ok()?).copied()
}

/// Members of an object that is a chart.
pub fn add_chart_members<T: HasChart>(class: &mut ClassBuilder<'_, T>) {
    add_contents(class);
    add_view(class);
}

fn add_contents<T: HasChart>(class: &mut ClassBuilder<'_, T>) {
    class
        .get("ChartType As XlChartType", |_, this| Ok(Value::Long(kind_of(&*this.chart()?)?)))
        .set("ChartType(Value As XlChartType)", |call, this| set_chart_kind(&*this.chart()?, call.long(0)?))
        .get("ChartStyle As Variant", |_, this| Ok(Value::Long(this.chart()?.space()?.style as i32)))
        .set("ChartStyle(Value As Variant)", |call, this| {
            let style = call.long(0)?;
            match style {
                1..=48 => this.chart()?.edit(&mut |editor, _| {
                    editor.set_style(style as u32);
                    true
                }),
                // The styles since Office 2013 are in parts of their own.
                201..=353 => Ok(true),
                _ => return Err(unable("ChartStyle", "Chart")),
            }
            .map(drop)
        })
        .get("ChartColor As Variant", |_, _| Ok(Value::Long(10)))
        .set("ChartColor(Value As Variant)", |call, this| {
            let colors = colors_of(call.long(0)?).ok_or_else(|| unable("ChartColor", "Chart"))?;
            this.chart()?
                .edit(&mut |editor, _| {
                    editor.set_colors(colors);
                    true
                })
                .map(drop)
        })
        .get("HasTitle As Boolean", |_, this| Ok(Value::Boolean(this.chart()?.space()?.has_title())))
        .set("HasTitle(Value As Boolean)", |call, this| {
            let (chart, is_shown) = (this.chart()?, call.flag(0)?);
            let space = chart.space()?;
            if space.has_title() != is_shown || space.chart.title.is_some() != is_shown {
                chart.edit(&mut |editor, _| {
                    if is_shown {
                        editor.set_title(Part::Title, None)
                    } else {
                        editor.delete(Part::Title)
                    }
                })?;
            }
            Ok(())
        })
        .get("ChartTitle As ChartTitle", |_, this| {
            let chart = this.chart()?;
            let space = chart.space()?;
            if space.chart.title.is_none() && space.has_title() {
                // The automatic title gets an element of its own, for its look.
                chart.edit(&mut |editor, _| editor.set_title(Part::Title, None))?;
            }
            there(&chart, Part::Title, space.has_title(), "ChartTitle")
        })
        .get("HasLegend As Boolean", |_, this| Ok(Value::Boolean(this.chart()?.space()?.chart.legend.is_some())))
        .set("HasLegend(Value As Boolean)", |call, this| {
            let (chart, is_shown) = (this.chart()?, call.flag(0)?);
            if chart.space()?.chart.legend.is_some() != is_shown {
                chart.edit(&mut |editor, _| {
                    editor.set_legend(is_shown.then_some(LegendPosition::Right));
                    true
                })?;
            }
            Ok(())
        })
        .get("Legend As Legend", |_, this| {
            let chart = this.chart()?;
            let is_there = chart.space()?.chart.legend.is_some();
            there(&chart, Part::Legend, is_there, "Legend")
        })
        .get("HasDataTable As Boolean", |_, this| Ok(Value::Boolean(this.chart()?.space()?.chart.plot.table.is_some())))
        .set("HasDataTable(Value As Boolean)", |call, this| {
            let (chart, is_shown) = (this.chart()?, call.flag(0)?);
            let is_done = chart.edit(&mut |editor, _| editor.set_data_table(is_shown.then_some(true)))?;
            if is_done {
                Ok(())
            } else {
                Err(unable("HasDataTable", "Chart"))
            }
        })
        .get("DataTable As DataTable", |_, this| {
            let chart = this.chart()?;
            let is_there = chart.space()?.chart.plot.table.is_some();
            there(&chart, Part::DataTable, is_there, "DataTable")
        })
        .get("HasAxis([Index1], [Index2]) As Variant", |call, this| {
            let space = this.chart()?.space()?;
            let id = axis_of(&space, call.long_or(0, 1)?, call.long_or(1, 1)? == 2);
            Ok(Value::Boolean(id.and_then(|id| space.axis(id)).is_some_and(|axis| !axis.is_deleted)))
        })
        .set("HasAxis([Index1], [Index2], Value)", |call, this| {
            let (chart, is_shown) = (this.chart()?, call.flag(call.count() - 1)?);
            let (kind, is_secondary) = if call.count() > 2 {
                (call.long_or(0, 1)?, call.long_or(1, 1)? == 2)
            } else {
                (if call.count() > 1 { call.long_or(0, 1)? } else { 1 }, false)
            };
            match axis_of(&*chart.space()?, kind, is_secondary) {
                Some(id) => chart.edit(&mut |editor, _| editor.set_axis_shown(id, is_shown)).map(drop),
                None if is_shown => Err(unable("HasAxis", "Chart")),
                None => Ok(()),
            }
        })
        .function("Axes([Type], [AxisGroup As Long = 1]) As Object", |call, this| {
            let chart = this.chart()?;
            if !call.has(0) {
                return Ok(Object::new(axis::Axes(chart)).into());
            }
            axis::named(&chart, call.long(0)?, call.long_or(1, 1)?)
        })
        .function("SeriesCollection([Index]) As Object", |call, this| {
            let all = series::SeriesList { chart: this.chart()?, class: "SeriesCollection" };
            if call.has(0) {
                all.item(call)
            } else {
                Ok(Object::new(all).into())
            }
        })
        .function("FullSeriesCollection([Index]) As Object", |call, this| {
            let all = series::SeriesList { chart: this.chart()?, class: "FullSeriesCollection" };
            if call.has(0) {
                all.item(call)
            } else {
                Ok(Object::new(all).into())
            }
        })
        .function("ChartGroups([Index]) As Object", |call, this| {
            let all = ChartGroups(this.chart()?);
            if call.has(0) {
                all.item(call)
            } else {
                Ok(Object::new(all).into())
            }
        })
        .get("ChartArea As ChartArea", |_, this| Ok(plain(&this.chart()?, Part::ChartArea)))
        .get("PlotArea As PlotArea", |_, this| Ok(plain(&this.chart()?, Part::PlotArea)))
        .get("Floor As Floor", |_, this| Ok(plain(&this.chart()?, Part::Floor)))
        .get("BackWall As Walls", |_, this| Ok(plain(&this.chart()?, Part::BackWall)))
        .get("SideWall As Walls", |_, this| Ok(plain(&this.chart()?, Part::SideWall)))
        .get("Walls([fBackWall]) As Walls", |_, this| Ok(Object::new(ChartPart::new(&this.chart()?, PartOf::Walls)).into()))
        .method("SetSourceData(Source As Object, [PlotBy])", |call, this| {
            let by_rows = if call.has(1) { Some(call.long(1)? == 1) } else { None };
            let (chart, source) = (this.chart()?, call.argument(0).clone());
            chart.set_source(call.machine, &source, by_rows)
        })
        .get("PlotBy As XlRowCol", |_, this| {
            let space = this.chart()?.space()?;
            let first = space.series().next().and_then(|(_, series)| series.values.formula.clone());
            let is_row = first.is_some_and(|formula| {
                // The cells of a row have the same row at both ends.
                let ends: Vec<&str> = formula.rsplit('!').next().unwrap_or("").split(':').collect();
                let row = |end: &str| end.rsplit('$').next().map(str::to_owned);
                matches!(ends[..], [first, last] if row(first) == row(last))
            });
            Ok(Value::Long(if is_row { 1 } else { 2 }))
        })
        .method("SetElement(Element As Long)", |call, this| set_element(&*this.chart()?, call.long(0)?))
        .method("ApplyLayout(Layout As Long, [ChartType])", |call, this| apply_layout(&*this.chart()?, call.long(0)?))
        .method(labels::APPLY, |call, this| {
            let chart = this.chart()?;
            let wanted = labels::wanted(call)?;
            for series in series::ordered(&*chart.space()?) {
                wanted.apply(&ChartPart::new(&chart, PartOf::Labels(series)))?;
            }
            Ok(())
        })
        .method(
            "ChartWizard([Source], [Gallery], [Format], [PlotBy], [CategoryLabels], [SeriesLabels], [HasLegend], [Title], \
             [CategoryTitle], [ValueTitle], [ExtraTitle])",
            |call, this| {
                let chart = this.chart()?;
                if call.has(0) {
                    let by_rows = if call.has(3) { Some(call.long(3)? == 1) } else { None };
                    let source = call.argument(0).clone();
                    chart.set_source(call.machine, &source, by_rows)?;
                }
                if call.has(1) {
                    set_chart_kind(&*chart, call.long(1)?)?;
                }
                if call.has(6) {
                    let position = call.flag(6)?.then_some(LegendPosition::Right);
                    chart.edit(&mut |editor, _| {
                        editor.set_legend(position);
                        true
                    })?;
                }
                for (at, kind) in [(7, None), (8, Some(1)), (9, Some(2))] {
                    let Some(text) = call.optional_text(at)? else { continue };
                    let text = text.to_str();
                    chart.edit(&mut |editor, space| {
                        let part = kind.map_or(Some(Part::Title), |kind| axis_of(space, kind, false).map(Part::AxisTitle));
                        part.is_some_and(|part| editor.set_title_text(part, &text))
                    })?;
                }
                Ok(())
            },
        )
        .method("Refresh", |_, _| Ok(()))
        .method("ClearToMatchStyle", |_, this| {
            this.chart()?
                .edit(&mut |editor, _| {
                    editor.set_colors(ChartColors::default());
                    true
                })
                .map(drop)
        })
        .method("ClearToMatchColorStyle", |_, this| {
            this.chart()?
                .edit(&mut |editor, _| {
                    editor.set_colors(ChartColors::default());
                    true
                })
                .map(drop)
        })
        .method("SetDefaultChart(Name)", |_, _| Ok(()))
        .method("GetChartElement(x As Long, y As Long, ElementID As Long, Arg1 As Long, Arg2 As Long)", |call, this| {
            let chart = this.chart()?;
            let found = chart.drawing().and_then(|drawing| {
                // The places are in pixels of the window.
                drawing.hit(Point::new(f64::from(call.long(0).ok()?), f64::from(call.long(1).ok()?)))
            });
            let space = chart.space()?;
            let (element, first, second) = element_number(&space, found);
            for (at, number) in [(2, element), (3, first), (4, second)] {
                call.set(at, Value::Long(number));
            }
            Ok(())
        });
    // The groups of one family, which older macros ask for.
    type Family = (&'static str, fn(&GroupKind) -> bool);
    const FAMILIES: [Family; 7] = [
        ("AreaGroups", |kind| matches!(kind, GroupKind::Area { .. })),
        ("BarGroups", |kind| matches!(kind, GroupKind::Bar { is_horizontal: true, .. })),
        ("ColumnGroups", |kind| matches!(kind, GroupKind::Bar { is_horizontal: false, .. })),
        ("DoughnutGroups", |kind| matches!(kind, GroupKind::Doughnut { .. })),
        ("LineGroups", |kind| matches!(kind, GroupKind::Line { .. })),
        ("PieGroups", |kind| matches!(kind, GroupKind::Pie { .. } | GroupKind::PieOfPie { .. })),
        ("XYGroups", |kind| matches!(kind, GroupKind::Scatter | GroupKind::Bubble { .. })),
    ];
    for (name, is_it) in FAMILIES {
        class.member(CallKind::Method, format!("{name}([Index]) As Object"), move |call| {
            let this = call.this.as_ref().and_then(|this| this.downcast::<T>()).ok_or_else(|| Fault::error(91))?;
            let chart = this.chart()?;
            let groups = chart.space()?;
            let groups: Vec<usize> =
                groups.chart.plot.groups.iter().enumerate().filter(|own| is_it(&own.1.kind)).map(|own| own.0).collect();
            let at = usize::try_from(call.long_or(0, 1)? - 1).ok().and_then(|at| groups.get(at).copied());
            let group = at.ok_or_else(|| failed("Unable to get the group of the chart"))?;
            Ok(Object::new(ChartGroup { chart, group }).into())
        });
    }
}

/// `XlChartItem` with its two arguments.
fn element_number(space: &ChartSpace, part: Option<Part>) -> (i32, i32, i32) {
    let order = |group: usize, series: usize| {
        let order = space.series_at(group, series).map_or(0, |series| series.order);
        space.series().filter(|(_, series)| series.order <= order).count() as i32
    };
    let axis = |id: u32| {
        let found = [(1, 1), (1, 2), (1, 3), (2, 1), (2, 2)];
        found.into_iter().find(|(group, kind)| axis_of(space, *kind, *group == 2) == Some(id)).unwrap_or((1, 1))
    };
    let of_axis = |item: i32, id: u32| {
        let (group, kind) = axis(id);
        (item, group, kind)
    };
    match part {
        None => (28, 0, 0),
        Some(part) => match part {
            Part::ChartArea => (2, 0, 0),
            Part::PlotArea => (19, 0, 0),
            Part::Title => (4, 0, 0),
            Part::Legend => (24, 0, 0),
            Part::LegendEntry(index) => (12, index as i32 + 1, 0),
            Part::Axis(id) => of_axis(21, id),
            Part::AxisTitle(id) => of_axis(17, id),
            Part::AxisUnit(id) => of_axis(30, id),
            Part::MajorGrid(id) => of_axis(15, id),
            Part::MinorGrid(id) => of_axis(16, id),
            Part::Series { group, series } => (3, order(group, series), -1),
            Part::Point { group, series, point } => (3, order(group, series), point as i32 + 1),
            Part::Label { group, series, point } => (0, order(group, series), point as i32 + 1),
            Part::Trendline { group, series, index } | Part::TrendlineLabel { group, series, index } => {
                (8, order(group, series), index as i32 + 1)
            }
            Part::ErrorBars { group, series, .. } => (9, order(group, series), 0),
            Part::SeriesLines(group) => (22, group as i32 + 1, 0),
            Part::DropLines(group) => (26, group as i32 + 1, 0),
            Part::HighLowLines(group) => (25, group as i32 + 1, 0),
            Part::UpBars(group) => (18, group as i32 + 1, 0),
            Part::DownBars(group) => (20, group as i32 + 1, 0),
            Part::DataTable => (7, 0, 0),
            Part::Floor => (23, 0, 0),
            Part::SideWall | Part::BackWall => (5, 0, 0),
        },
    }
}

/// How the chart shows its cells, and how one with depth is turned.
fn add_view<T: HasChart>(class: &mut ClassBuilder<'_, T>) {
    fn view(chart: &dyn ChartOwner) -> Outcome<ferroui_openxml_charts::model::View3D> {
        chart.space()?.chart.view.ok_or_else(|| failed("This chart has no depth."))
    }
    fn set_view(chart: &dyn ChartOwner, name: &'static str, value: i32) -> Outcome<()> {
        view(chart)?;
        let text = value.to_string();
        chart
            .edit(&mut |editor, _| {
                editor.change_chart(|element| {
                    if let Some(view) = element.child_mut(ferroui_openxml::Ns::C, "view3D") {
                        set_value(view, name, Some(&text));
                    }
                });
                true
            })
            .map(drop)
    }
    class
        .get("DisplayBlanksAs As XlDisplayBlanksAs", |_, this| {
            Ok(kinds::number(&kinds::BLANKS, &this.chart()?.space()?.chart.blanks))
        })
        .set("DisplayBlanksAs(Value As XlDisplayBlanksAs)", |call, this| {
            let (chart, blanks) = (this.chart()?, kinds::of_number(&kinds::BLANKS, call.long(0)?)?);
            let shows_hidden = !chart.space()?.chart.shows_only_visible;
            chart
                .edit(&mut |editor, _| {
                    editor.set_blanks(blanks, shows_hidden);
                    true
                })
                .map(drop)
        })
        .get("PlotVisibleOnly As Boolean", |_, this| Ok(Value::Boolean(this.chart()?.space()?.chart.shows_only_visible)))
        .set("PlotVisibleOnly(Value As Boolean)", |call, this| {
            let (chart, only_visible) = (this.chart()?, call.flag(0)?);
            let blanks = chart.space()?.chart.blanks;
            chart
                .edit(&mut |editor, _| {
                    editor.set_blanks(blanks, !only_visible);
                    true
                })
                .map(drop)
        })
        .get("Elevation As Long", |_, this| Ok(Value::Long(view(&*this.chart()?)?.elevation.unwrap_or(15.0) as i32)))
        .set("Elevation(Value As Long)", |call, this| set_view(&*this.chart()?, "rotX", call.long(0)?.clamp(-90, 90)))
        .get("Rotation As Variant", |_, this| Ok(Value::Double(view(&*this.chart()?)?.turn.unwrap_or(20.0))))
        .set("Rotation(Value As Variant)", |call, this| set_view(&*this.chart()?, "rotY", call.long(0)?.rem_euclid(360)))
        // The file has twice the angle that is shown.
        .get("Perspective As Long", |_, this| Ok(Value::Long((view(&*this.chart()?)?.perspective / 2.0) as i32)))
        .set("Perspective(Value As Long)", |call, this| set_view(&*this.chart()?, "perspective", call.long(0)?.clamp(0, 100) * 2))
        .get("RightAngleAxes As Variant", |_, this| Ok(Value::Boolean(view(&*this.chart()?)?.has_right_angles)))
        .set("RightAngleAxes(Value As Variant)", |call, this| set_view(&*this.chart()?, "rAngAx", i32::from(call.flag(0)?)))
        .get("DepthPercent As Long", |_, this| Ok(Value::Long(view(&*this.chart()?)?.depth as i32)))
        .set("DepthPercent(Value As Long)", |call, this| set_view(&*this.chart()?, "depthPercent", call.long(0)?.clamp(20, 2000)))
        .get("HeightPercent As Long", |_, this| Ok(Value::Long(view(&*this.chart()?)?.height.unwrap_or(100.0) as i32)))
        .set("HeightPercent(Value As Long)", |call, this| set_view(&*this.chart()?, "hPercent", call.long(0)?.clamp(5, 500)))
        .get("AutoScaling As Boolean", |_, this| Ok(Value::Boolean(view(&*this.chart()?)?.height.is_none())))
        .set("AutoScaling(Value As Boolean)", |call, this| {
            let chart = this.chart()?;
            let height = view(&*chart)?.height.unwrap_or(100.0).to_string();
            let height = if call.flag(0)? { None } else { Some(height) };
            chart
                .edit(&mut |editor, _| {
                    editor.change_chart(|element| {
                        if let Some(view) = element.child_mut(ferroui_openxml::Ns::C, "view3D") {
                            set_value(view, "hPercent", height.as_deref());
                        }
                    });
                    true
                })
                .map(drop)
        })
        .get("GapDepth As Long", |_, this| {
            let space = this.chart()?.space()?;
            Ok(Value::Long(space.chart.plot.groups.first().map_or(150, |group| group.gap_depth as i32)))
        })
        .set("GapDepth(Value As Long)", |call, this| {
            let depth = f64::from(call.long(0)?);
            this.chart()?.edit(&mut |editor, _| editor.set_group_value(0, GroupSetting::GapDepth, depth)).map(drop)
        })
        .get("BarShape As XlBarShape", |_, this| {
            let space = this.chart()?.space()?;
            let shape = match space.chart.plot.groups.first().map(|group| &group.kind) {
                Some(GroupKind::Bar { shape, .. }) => *shape,
                _ => BarShape::Box,
            };
            Ok(kinds::number(&kinds::BARS, &shape))
        })
        .set("BarShape(Value As XlBarShape)", |call, this| {
            let shape = kinds::of_number(&kinds::BARS, call.long(0)?)?;
            this.chart()?.edit(&mut |editor, _| editor.set_bar_shape(None, shape)).map(drop)
        });
    // The buttons of pivot charts are shown or hidden together.
    for name in [
        "ShowAllFieldButtons",
        "ShowAxisFieldButtons",
        "ShowLegendFieldButtons",
        "ShowReportFilterFieldButtons",
        "ShowValueFieldButtons",
    ] {
        fn chart<T: HasChart>(call: &ferroui_visualbasic_runtime::Call<'_>) -> Outcome<Rc<dyn ChartOwner>> {
            call.this.as_ref().and_then(|this| this.downcast::<T>()).ok_or_else(|| Fault::error(91))?.chart()
        }
        class.member(CallKind::Get, format!("{name} As Boolean"), |call| {
            Ok(Value::Boolean(!chart::<T>(call)?.space()?.field_buttons.is_empty()))
        });
        class.member(CallKind::Let, format!("{name}(Value As Boolean)"), |call| {
            let is_shown = call.flag(0)?;
            chart::<T>(call)?.edit(&mut |editor, _| {
                editor.show_field_buttons(is_shown);
                true
            })?;
            Ok(Value::Empty)
        });
    }
}

impl ChartGroups {
    fn count(&self) -> Outcome<usize> {
        Ok(self.0.space()?.chart.plot.groups.len())
    }

    fn item(&self, call: &mut ferroui_visualbasic_runtime::Call<'_>) -> Outcome {
        let names = vec![String::new(); self.count()?];
        let group = place_of(call, 0, &names)?;
        Ok(Object::new(ChartGroup { chart: self.0.clone(), group }).into())
    }
}

impl ChartGroup {
    fn read<T>(&self, read: impl FnOnce(&Group) -> T) -> Outcome<T> {
        let space = self.chart.space()?;
        space.chart.plot.groups.get(self.group).map(read).ok_or_else(|| failed("The group of the chart is gone."))
    }

    fn set_number(&self, what: &str, setting: GroupSetting, value: i32) -> Outcome<()> {
        let is_done = self.chart.edit(&mut |editor, _| editor.set_group_value(self.group, setting, f64::from(value)))?;
        if is_done {
            Ok(())
        } else {
            Err(unable(what, "ChartGroup"))
        }
    }

    /// Gives the element of the group a child with a value.
    fn set_child(&self, name: &str, value: &str) -> Outcome<()> {
        self.chart.edit(&mut |editor, _| editor.change_group(self.group, |group| set_value(group, name, Some(value)))).map(drop)
    }

    fn change_bins(&self, change: impl Fn(&mut ferroui_openxml_charts::model::SeriesLayout)) -> Outcome<()> {
        let space = self.chart.space()?;
        let first = space.series_number(self.group, 0);
        let is_done = self.chart.edit(&mut |editor, _| editor.change_layout(first, &change))?;
        if is_done {
            Ok(())
        } else {
            Err(unable("BinsType", "ChartGroup"))
        }
    }

    fn bins(&self) -> Outcome<ferroui_openxml_charts::model::Bins> {
        self.read(|group| group.series.first().map(|series| series.layout().bins).unwrap_or_default())
    }
}

const SPLITS: [(PieSplit, i32); 4] =
    [(PieSplit::Position, 1), (PieSplit::Value, 2), (PieSplit::Percent, 3), (PieSplit::Custom, 4)];

pub(super) fn add(library: &mut Library) {
    library.class::<ChartGroups>("ChartGroups", |class| {
        class
            .get("Application As Object", |_, this| Ok(this.0.application().into()))
            .get("Parent As Object", |_, this| Ok(this.0.object().into()))
            .get("Count As Long", |_, this| Ok(Value::Long(this.count()? as i32)))
            .function("Item(Index) As ChartGroup", |call, this| this.item(call))
            .is_default()
            .items(|_, this| {
                let all = (0..this.count()?).map(|group| Object::new(ChartGroup { chart: this.0.clone(), group }).into());
                Ok(listed(all.collect()))
            });
    });
    library.class::<ChartGroup>("ChartGroup", |class| {
        class
            .get("Application As Object", |_, this| Ok(this.chart.application().into()))
            .get("Parent As Object", |_, this| Ok(this.chart.object().into()))
            .get("Index As Long", |_, this| Ok(Value::Long(this.group as i32 + 1)))
            .get("AxisGroup As XlAxisGroup", |_, this| {
                Ok(Value::Long(if this.chart.space()?.is_secondary(this.group) { 2 } else { 1 }))
            })
            .function("SeriesCollection([Index]) As Object", |call, this| {
                let space = this.chart.space()?;
                let group = space.chart.plot.groups.get(this.group).ok_or_else(|| Fault::error(9))?;
                let mut own: Vec<(u32, u32)> = group.series.iter().map(|series| (series.order, series.index)).collect();
                own.sort_unstable();
                let objects = || own.iter().map(|own| Object::new(ChartPart::new(&this.chart, PartOf::Series(own.1))).into());
                if call.has(0) {
                    let at = place_of(call, 0, &vec![String::new(); own.len()])?;
                    return Ok(objects().nth(at).unwrap_or_default());
                }
                Ok(Object::new(ferroui_visualbasic_runtime::Collection::of_values(objects())).into())
            })
            .get("GapWidth As Long", |_, this| Ok(Value::Long(this.read(|group| group.gap_width as i32)?)))
            .set("GapWidth(Value As Long)", |call, this| this.set_number("GapWidth", GroupSetting::GapWidth, call.long(0)?))
            .get("Overlap As Long", |_, this| Ok(Value::Long(this.read(|group| group.overlap as i32)?)))
            .set("Overlap(Value As Long)", |call, this| this.set_number("Overlap", GroupSetting::Overlap, call.long(0)?))
            .get("FirstSliceAngle As Long", |_, this| {
                let angle = this.read(|group| match group.kind {
                    GroupKind::Pie { first_angle } | GroupKind::Doughnut { first_angle, .. } => Some(first_angle as i32),
                    _ => None,
                })?;
                angle.map(Value::Long).ok_or_else(|| Fault::error(438))
            })
            .set("FirstSliceAngle(Value As Long)", |call, this| {
                this.set_number("FirstSliceAngle", GroupSetting::FirstAngle, call.long(0)?)
            })
            .get("DoughnutHoleSize As Long", |_, this| {
                let size = this.read(|group| match group.kind {
                    GroupKind::Doughnut { hole, .. } => Some(hole as i32),
                    _ => None,
                })?;
                size.map(Value::Long).ok_or_else(|| Fault::error(438))
            })
            .set("DoughnutHoleSize(Value As Long)", |call, this| {
                this.set_number("DoughnutHoleSize", GroupSetting::HoleSize, call.long(0)?)
            })
            .get("BubbleScale As Long", |_, this| {
                let scale = this.read(|group| match group.kind {
                    GroupKind::Bubble { scale, .. } => Some(scale as i32),
                    _ => None,
                })?;
                scale.map(Value::Long).ok_or_else(|| Fault::error(438))
            })
            .set("BubbleScale(Value As Long)", |call, this| {
                this.set_number("BubbleScale", GroupSetting::BubbleScale, call.long(0)?)
            })
            .get("ShowNegativeBubbles As Boolean", |_, this| {
                Ok(Value::Boolean(this.read(|group| matches!(group.kind, GroupKind::Bubble { shows_negative: true, .. }))?))
            })
            .set("ShowNegativeBubbles(Value As Boolean)", |call, this| {
                this.set_child("showNegBubbles", if call.flag(0)? { "1" } else { "0" })
            })
            .get("SizeRepresents As Long", |_, this| {
                let is_width = this.read(|group| matches!(group.kind, GroupKind::Bubble { size_is_width: true, .. }))?;
                Ok(Value::Long(if is_width { 2 } else { 1 }))
            })
            .set("SizeRepresents(Value As Long)", |call, this| {
                this.set_child("sizeRepresents", if call.long(0)? == 2 { "w" } else { "area" })
            })
            .get("SecondPlotSize As Long", |_, this| {
                let size = this.read(|group| match group.kind {
                    GroupKind::PieOfPie { second_size, .. } => Some(second_size as i32),
                    _ => None,
                })?;
                size.map(Value::Long).ok_or_else(|| Fault::error(438))
            })
            .set("SecondPlotSize(Value As Long)", |call, this| {
                this.set_number("SecondPlotSize", GroupSetting::SecondPlotSize, call.long(0)?)
            })
            .get("SplitType As XlChartSplitType", |_, this| {
                this.read(|group| match &group.kind {
                    GroupKind::PieOfPie { split: PieSplit::Automatic, .. } => Ok(Value::Long(1)),
                    GroupKind::PieOfPie { split, .. } => Ok(kinds::number(&SPLITS, split)),
                    _ => Err(Fault::error(438)),
                })?
            })
            .set("SplitType(Value As XlChartSplitType)", |call, this| {
                this.set_child("splitType", kinds::of_number(&SPLITS, call.long(0)?)?.name())
            })
            .get("SplitValue As Variant", |_, this| {
                this.read(|group| match group.kind {
                    GroupKind::PieOfPie { position, .. } => Ok(Value::Double(position)),
                    _ => Err(Fault::error(438)),
                })?
            })
            .set("SplitValue(Value As Variant)", |call, this| this.set_child("splitPos", &call.number(0)?.to_string()))
            .get("VaryByCategories As Boolean", |_, this| Ok(Value::Boolean(this.read(|group| group.varies_colors)?)))
            .set("VaryByCategories(Value As Boolean)", |call, this| {
                this.set_child("varyColors", if call.flag(0)? { "1" } else { "0" })
            })
            .get("Has3DShading As Boolean", |_, this| Ok(Value::Boolean(this.read(|group| group.has_depth)?)))
            .set("Has3DShading(Value As Boolean)", |_, _| Ok(()))
            .get("HasRadarAxisLabels As Boolean", |_, this| {
                let space = this.chart.space()?;
                let axis = this.read(|group| group.axes.first().copied())?.and_then(|id| space.axis(id));
                Ok(Value::Boolean(axis.is_some_and(|axis| !axis.is_deleted)))
            })
            .get("RadarAxisLabels As TickLabels", |_, this| {
                let id = this.read(|group| group.axes.first().copied())?.ok_or_else(|| Fault::error(438))?;
                Ok(Object::new(ChartPart::new(&this.chart, PartOf::TickLabels(id))).into())
            });
        type Lines = (&'static str, &'static str, GroupLines, fn(&Group) -> bool, fn(usize) -> Part);
        const LINES: [Lines; 5] = [
            ("HasDropLines", "DropLines", GroupLines::Drop, |group| group.drop_lines.is_some(), Part::DropLines),
            ("HasHiLoLines", "HiLoLines", GroupLines::HighLow, |group| group.high_low_lines.is_some(), Part::HighLowLines),
            ("HasSeriesLines", "SeriesLines", GroupLines::Series, |group| group.series_lines.is_some(), Part::SeriesLines),
            ("HasUpDownBars", "UpBars", GroupLines::UpDownBars, |group| group.up_down_bars.is_some(), Part::UpBars),
            ("HasUpDownBars", "DownBars", GroupLines::UpDownBars, |group| group.up_down_bars.is_some(), Part::DownBars),
        ];
        fn own<'c>(call: &'c ferroui_visualbasic_runtime::Call<'_>) -> Outcome<&'c ChartGroup> {
            call.this.as_ref().and_then(|this| this.downcast::<ChartGroup>()).ok_or_else(|| Fault::error(91))
        }
        for (has, name, lines, is_there, part) in LINES {
            if !class.has(has) {
                class.member(CallKind::Get, format!("{has} As Boolean"), move |call| {
                    Ok(Value::Boolean(own(call)?.read(is_there)?))
                });
                class.member(CallKind::Let, format!("{has}(Value As Boolean)"), move |call| {
                    let is_shown = call.flag(0)?;
                    let this = own(call)?;
                    if show_lines(&*this.chart, Some(this.group), lines, is_shown)? || !is_shown {
                        Ok(Value::Empty)
                    } else {
                        Err(unable(has, "ChartGroup"))
                    }
                });
            }
            class.member(CallKind::Get, format!("{name} As {name}"), move |call| {
                let this = own(call)?;
                there(&this.chart, part(this.group), this.read(is_there)?, name)
            });
        }
        class
            .get("BinsType As XlBinsType", |_, this| {
                Ok(Value::Long(match this.bins()?.by {
                    BinsBy::Automatic => 0,
                    BinsBy::Category => 1,
                    BinsBy::Width(_) => 3,
                    BinsBy::Count(_) => 4,
                }))
            })
            .set("BinsType(Value As XlBinsType)", |call, this| {
                let by = match call.long(0)? {
                    0 => BinsBy::Automatic,
                    1 => BinsBy::Category,
                    2 | 3 => BinsBy::Width(1.0),
                    4 => BinsBy::Count(5),
                    _ => return Err(Fault::argument()),
                };
                this.change_bins(|layout| layout.bins.by = by)
            })
            .get("BinsCountValue As Long", |_, this| match this.bins()?.by {
                BinsBy::Count(count) => Ok(Value::Long(count as i32)),
                _ => Ok(Value::Long(0)),
            })
            .set("BinsCountValue(Value As Long)", |call, this| {
                let count = call.long(0)?.max(1) as u32;
                this.change_bins(|layout| layout.bins.by = BinsBy::Count(count))
            })
            .get("BinWidthValue As Double", |_, this| match this.bins()?.by {
                BinsBy::Width(width) => Ok(Value::Double(width)),
                _ => Ok(Value::Double(0.0)),
            })
            .set("BinWidthValue(Value As Double)", |call, this| {
                let width = call.number(0)?;
                this.change_bins(|layout| layout.bins.by = BinsBy::Width(width))
            });
        use ferroui_openxml_charts::model::{BinLimit, Bins};
        type Limit = (&'static str, fn(&mut Bins) -> &mut Option<BinLimit>);
        const LIMITS: [Limit; 2] = [("BinsOverflow", |bins| &mut bins.overflow), ("BinsUnderflow", |bins| &mut bins.underflow)];
        for (name, limit) in LIMITS {
            class.member(CallKind::Get, format!("{name}Enabled As Boolean"), move |call| {
                Ok(Value::Boolean(limit(&mut own(call)?.bins()?).is_some()))
            });
            class.member(CallKind::Let, format!("{name}Enabled(Value As Boolean)"), move |call| {
                let new = call.flag(0)?.then_some(BinLimit::Automatic);
                own(call)?.change_bins(|layout| *limit(&mut layout.bins) = new).map(|()| Value::Empty)
            });
            class.member(CallKind::Get, format!("{name}Value As Double"), move |call| {
                Ok(Value::Double(match limit(&mut own(call)?.bins()?) {
                    Some(BinLimit::At(at)) => *at,
                    _ => 0.0,
                }))
            });
            class.member(CallKind::Let, format!("{name}Value(Value As Double)"), move |call| {
                let at = call.number(0)?;
                own(call)?.change_bins(|layout| *limit(&mut layout.bins) = Some(BinLimit::At(at))).map(|()| Value::Empty)
            });
        }
    });
}
