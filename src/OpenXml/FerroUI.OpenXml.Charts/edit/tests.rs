use super::*;
use crate::data;
use crate::model::{
    BarShape, Crossing, ErrorAmount, ErrorBarKind, LabelPosition, LegendPosition, MarkerSymbol, TickLabels, TickMark,
};
use crate::{sample_workbook, ChartSpace, Defaults, Part, ScatterLines, Stacking};
use ferroui_spreadsheet_core::{CalculationEnvironment, CellValue, Workbook};

fn new_chart(kind: ChartKind) -> (Element, Vec<SeriesData>) {
    let (workbook, range) = sample_workbook(kind);
    let environment = CalculationEnvironment::default();
    let data = WorkbookData { workbook: &workbook, environment: &environment, sheet: workbook.sheet_at(0).unwrap().id };
    let series = series_of_table(data, range, kind, SeriesIn::Columns);
    (create(kind, &series, Place::Worksheet, DateSystem::Date1900), series)
}

/// The chart follows the schema, and the reader finds the same in it after writing it.
fn check(space: &Element, what: &str) -> ChartSpace {
    let issues = schema::validate(space, 5);
    assert!(issues.is_empty(), "{what}: {issues:?}\n{}", space.to_xml());
    let again = Element::parse_bytes(&space.to_part()).unwrap();
    assert!(again == *space, "{what}: changed by writing");
    let read = ChartSpace::read(space, Defaults::Later).unwrap();
    let ids: Vec<u32> = read.chart.plot.axes.iter().map(|axis| axis.id).collect();
    for group in &read.chart.plot.groups {
        for (place, id) in group.axes.iter().enumerate() {
            assert!(ids.contains(id) || (*id == 0 && place == 2), "{what}: no axis {id} in {ids:?}");
        }
    }
    for axis in &read.chart.plot.axes {
        assert!(ids.contains(&axis.crosses_axis), "{what}: axis {} crosses {}", axis.id, axis.crosses_axis);
    }
    read
}

#[test]
fn creates_every_kind() {
    for kind in ChartKind::ALL {
        let (mut space, data) = new_chart(*kind);
        let read = check(&space, kind.name());
        assert_eq!(read.series().count(), data.len(), "{kind:?}");
        assert_eq!(ChartEditor::new(&mut space, Place::Worksheet).unwrap().kind(), Some(*kind));
        let (_, first) = read.series().next().unwrap();
        assert!(first.values.values.iter().all(Option::is_some) && !first.values.values.is_empty(), "{kind:?}");
        assert!(first.name().is_some_and(|name| !name.is_empty()), "{kind:?}");
        assert_eq!(first.categories.as_ref().unwrap().len(), first.values.values.len());
    }
}

/// Every kind becomes every other one and the chart stays valid, with its data, and the same colors
/// where there is one for each series.
#[test]
fn changes_every_kind_into_every_other() {
    for from in ChartKind::ALL {
        for to in ChartKind::ALL {
            let what = format!("{} to {}", from.name(), to.name());
            let (mut space, data) = new_chart(*from);
            let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
            // Positions of labels that only some kinds have, and lines that only some can have.
            editor.set_labels(None, Some(LabelContent::default()), from.label_positions().last().copied());
            editor.add_trendline(0, TrendlineKind::Linear);
            editor.set_error_bars(0, false, Some((ErrorBarKind::Both, ErrorAmount::Percentage, 5.0)));
            editor.set_error_bars(0, true, Some((ErrorBarKind::Both, ErrorAmount::Fixed, 1.0)));
            let is_enough = to.series_count().is_none_or(|count| data.len() == count);
            assert_eq!(editor.set_kind(*to), is_enough, "{what}");
            assert_eq!(editor.kind(), Some(if is_enough { *to } else { *from }), "{what}");
            let read = check(&space, &what);
            assert_eq!(read.series().count(), data.len(), "{what}");
            for ((_, series), data) in read.series().zip(&data) {
                assert_eq!(series.values.formula.as_deref(), Some(&*data.values.formula), "{what}");
                let position = series.labels.as_ref().and_then(|labels| labels.format.position);
                let kind = if is_enough { to } else { from };
                assert!(position.is_none_or(|position| kind.label_positions().contains(&position)), "{what}");
            }
        }
    }
}

#[test]
fn combines_kinds() {
    let (mut space, _) = new_chart(ChartKind::Column(Stacking::None));
    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    let line = ChartKind::Line { stacking: Stacking::None, has_markers: false };
    editor.set_series_kind(2, line, true);
    assert_eq!(editor.group_kinds(), [Some(ChartKind::Column(Stacking::None)), Some(line)]);
    assert_eq!(editor.kind(), None);
    let read = check(&space, "a second axis");
    assert_eq!(read.chart.plot.axes.len(), 4);
    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    // The areas go behind the columns, on the first axes.
    editor.set_series_kind(0, ChartKind::Area(Stacking::None), false);
    assert_eq!(
        editor.group_kinds(),
        [Some(ChartKind::Area(Stacking::None)), Some(ChartKind::Column(Stacking::None)), Some(line)]
    );
    // And back: groups and axes without a series go.
    for index in 0..3 {
        let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
        let last = editor.all_series().count() - 1;
        editor.set_series_kind(if index == 0 { 0 } else { last }, ChartKind::Column(Stacking::None), false);
        check(&space, "on the way back");
    }
    let read = check(&space, "all columns");
    assert_eq!((read.chart.plot.groups.len(), read.chart.plot.axes.len()), (1, 2));
}

#[test]
fn follows_other_data() {
    let kind = ChartKind::Column(Stacking::None);
    let (mut workbook, _) = sample_workbook(kind);
    let id = workbook.sheet_at(0).unwrap().id;
    let environment = CalculationEnvironment::default();
    let (mut space, _) = new_chart(kind);
    let sheet = workbook.sheet_mut(id).unwrap();
    sheet.cells.set_value(CellRef::new(1, 1), &CellValue::Number(99.0));
    sheet.cells.set_value(CellRef::new(0, 4), &CellValue::text("New"));
    sheet.cells.set_value(CellRef::new(2, 4), &CellValue::Number(7.0));
    sheet.cells.set_value(CellRef::new(5, 0), &CellValue::text("Category 5"));
    let data = WorkbookData { workbook: &workbook, environment: &environment, sheet: id };
    assert!(data::refresh(&mut space, &data));
    assert!(!data::refresh(&mut space, &data));
    let read = check(&space, "refreshed");
    assert_eq!(read.series().next().unwrap().1.values.values[0], Some(99.0));

    let range = RangeRef::new(CellRef::new(0, 0), CellRef::new(5, 4));
    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    editor.set_data(&series_of_table(data, range, kind, SeriesIn::Columns));
    let read = check(&space, "more data");
    let series: Vec<_> = read.series().map(|(_, series)| series).collect();
    assert_eq!(series.len(), 4);
    assert_eq!(series[3].name().as_deref(), Some("New"));
    assert_eq!(series[3].values.values, [None, Some(7.0), None, None, None]);
    assert_eq!(series[0].categories.as_ref().unwrap().formula().map(|formula| &**formula), Some("Sheet1!$A$2:$A$6"));
    assert!(series[3].properties != series[0].properties, "the new series has its own color");

    // The rows as series: five of them, with the names of the columns as categories.
    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    editor.set_data(&series_of_table(data, range, kind, SeriesIn::Rows));
    let read = check(&space, "rows");
    assert_eq!(read.series().count(), 5);
    assert_eq!(read.series().next().unwrap().1.values.formula.as_deref(), Some("Sheet1!$B$2:$E$2"));
    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    editor.set_data(&series_of_table(data, RangeRef::new(CellRef::new(0, 0), CellRef::new(4, 1)), kind, SeriesIn::Columns));
    assert_eq!(check(&space, "less data").series().count(), 1);
}

#[test]
fn finds_names_and_categories() {
    let mut workbook = Workbook::default();
    let id = workbook.sheet_at(0).unwrap().id;
    let environment = CalculationEnvironment::default();
    let rows: [[&str; 4]; 4] =
        [["", "", "2023", "2024"], ["North", "A", "1", "2"], ["", "B", "3", "4"], ["South", "A", "5", "6"]];
    let sheet = workbook.sheet_mut(id).unwrap();
    for (row, cells) in rows.iter().enumerate() {
        for (column, text) in cells.iter().enumerate() {
            let value = match text.parse::<f64>() {
                Ok(number) => CellValue::Number(number),
                Err(_) if text.is_empty() => continue,
                Err(_) => CellValue::text(*text),
            };
            sheet.cells.set_value(CellRef::new(row as u32, column as u32), &value);
        }
    }
    let data = WorkbookData { workbook: &workbook, environment: &environment, sheet: id };
    let range = |first: (u32, u32), last: (u32, u32)| RangeRef::new(CellRef::new(first.0, first.1), CellRef::new(last.0, last.1));
    let kind = ChartKind::Column(Stacking::None);
    // Two levels of categories, and numbers as names beside an empty corner.
    let series = series_of_table(data, range((0, 0), (3, 3)), kind, SeriesIn::Columns);
    assert_eq!(series.len(), 2);
    assert_eq!(series[0].categories.as_ref().unwrap().formula, "Sheet1!$A$2:$B$4");
    assert_eq!(series[1].name.as_ref().unwrap().formula, "Sheet1!$D$1");
    let space = create(kind, &series, Place::Slide, DateSystem::Date1900);
    let read = check(&space, "levels");
    let Some(crate::model::Categories::Texts(texts)) = &read.series().next().unwrap().1.categories else { panic!("no texts") };
    assert_eq!(texts.levels.len(), 2);
    assert_eq!(texts.levels[0][1].as_deref(), Some("B"));
    assert_eq!(texts.levels[1], [Some("North".into()), None, Some("South".into())]);
    // Only numbers: no names and no categories, but the first column is horizontal in a scatter chart.
    let numbers = range((1, 2), (3, 3));
    let series = series_of_table(data, numbers, kind, SeriesIn::Columns);
    assert_eq!((series.len(), series[0].name.is_none(), series[0].categories.is_none()), (2, true, true));
    let scatter = ChartKind::Scatter { lines: ScatterLines::None, has_markers: true };
    let series = series_of_table(data, numbers, scatter, SeriesIn::Columns);
    assert_eq!((series.len(), series[0].categories.is_some()), (1, true));
}

#[test]
fn takes_a_table_with_gaps() {
    let mut workbook = Workbook::default();
    let id = workbook.sheet_at(0).unwrap().id;
    let environment = CalculationEnvironment::default();
    let sheet = workbook.sheet_mut(id).unwrap();
    for row in 0..4 {
        for column in 0..4 {
            let value = match (row, column) {
                (0, 0) => continue,
                (0, _) | (_, 0) => CellValue::text(format!("{row}/{column}")),
                _ => CellValue::Number(f64::from(row * 10 + column)),
            };
            sheet.cells.set_value(CellRef::new(row, column), &value);
        }
    }
    let data = WorkbookData { workbook: &workbook, environment: &environment, sheet: id };
    let areas = |list: &[&str]| -> Vec<RangeRef> { list.iter().map(|text| text.parse().unwrap()).collect() };
    let kind = ChartKind::Column(Stacking::None);
    // A column is left out.
    let series = series_of_areas(data, &areas(&["A1:A4", "C1:D4"]), kind, SeriesIn::Columns);
    let formulas: Vec<_> =
        series.iter().map(|series| (&*series.values.formula, &*series.name.as_ref().unwrap().formula)).collect();
    assert_eq!(formulas, [("Sheet1!$C$2:$C$4", "Sheet1!$C$1"), ("Sheet1!$D$2:$D$4", "Sheet1!$D$1")]);
    assert_eq!(series[1].categories.as_ref().unwrap().formula, "Sheet1!$A$2:$A$4");
    // A row is left out, too.
    let series = series_of_areas(data, &areas(&["A1:B2", "A4:B4"]), kind, SeriesIn::Columns);
    assert_eq!(series.len(), 1);
    assert_eq!(series[0].values.formula, "(Sheet1!$B$2,Sheet1!$B$4)");
    assert_eq!(series[0].values.cells.cells.len(), 2);
    // Areas that make no table are tables of their own.
    let series = series_of_areas(data, &areas(&["A1:B4", "C2:C3"]), kind, SeriesIn::Columns);
    assert_eq!(series.len(), 2);
    assert_eq!(series[1].values.formula, "Sheet1!$C$2:$C$3");
}

#[test]
fn shows_and_hides_elements() {
    let (mut space, _) = new_chart(ChartKind::Column(Stacking::None));
    let read = check(&space, "new");
    let (categories, values) = (read.chart.plot.axes[0].id, read.chart.plot.axes[1].id);
    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    assert!(editor.set_title(Part::Title, Some("Two\nlines")));
    assert!(editor.set_title(Part::AxisTitle(values), Some("Amount")));
    assert!(editor.set_grid(categories, true, true) && editor.set_grid(values, false, true));
    editor.set_legend(Some(LegendPosition::Right));
    editor.set_labels(Some(1), Some(LabelContent::default()), Some(LabelPosition::OutsideEnd));
    assert!(editor.set_data_table(Some(true)));
    let scale = AxisScale { minimum: Some(-1.0), maximum: Some(8.0), major_unit: Some(3.0), ..AxisScale::default() };
    assert!(editor.set_scale(values, &scale));
    assert!(editor.set_number_format(Part::Axis(values), Some("0.00")));
    assert!(editor.set_group_value(0, GroupSetting::GapWidth, 80.0));
    assert!(!editor.set_group_value(0, GroupSetting::HoleSize, 80.0));
    assert!(editor.add_trendline(0, TrendlineKind::Polynomial));
    let trendline = Part::Trendline { group: 0, series: 0, index: 0 };
    let options = TrendlineOptions {
        name: Some("Fit".into()),
        kind: TrendlineKind::Polynomial,
        order: 3,
        period: 2,
        forward: 1.0,
        backward: 0.0,
        intercept: None,
        shows_equation: true,
        shows_r_squared: false,
    };
    assert!(editor.set_trendline(trendline, &options));
    let point = Part::Point { group: 0, series: 1, point: 2 };
    let red = ferroui_drawingml::fill::Fill::Solid(ferroui_drawingml::color::DrawingColor::rgb(0xFF_0000));
    assert!(editor.format(point, |properties| ferroui_drawingml::properties::edit::set_fill(properties, Some(&red))));
    assert!(editor.format_text(Part::Title, |run| run.set_attr(Ns::NONE, "b", "1")));
    assert!(editor.format_text(Part::Legend, |run| run.set_attr(Ns::NONE, "sz", "2000")));
    assert!(editor.set_layout(Part::PlotArea, Some(ferroui_geometry::Rect::new(0.1, 0.2, 0.5, 0.6))));
    let label = Part::Label { group: 0, series: 1, point: 0 };
    assert!(editor.format_text(label, |run| run.set_attr(Ns::NONE, "b", "1")));
    let read = check(&space, "with everything");
    let crate::model::ChartText::Rich(title) = read.chart.title.as_ref().unwrap().text.clone().unwrap() else {
        panic!("no rich text")
    };
    assert_eq!(title.paragraphs.len(), 2);
    assert_eq!(read.chart.legend.as_ref().unwrap().position, LegendPosition::Right);
    let axis = read.axis(values).unwrap();
    assert_eq!((axis.minimum, axis.maximum, axis.major_unit), (Some(-1.0), Some(8.0), Some(3.0)));
    assert!(axis.minor_grid.is_some() && axis.number_format.as_deref() == Some("0.00") && !axis.is_format_linked);
    let series: Vec<_> = read.series().map(|(_, series)| series).collect();
    assert_eq!(TrendlineOptions::from(&series[0].trendlines[0]), options);
    assert_eq!(series[1].point(2).unwrap().properties.fill, Some(red));
    assert!(series[1].labels.as_ref().unwrap().points[0].format.shows_value == Some(true));
    assert!(read.chart.plot.table.is_some() && read.chart.plot.layout.is_some());

    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    for part in [
        Part::Title,
        Part::AxisTitle(values),
        Part::Legend,
        Part::MajorGrid(values),
        Part::MinorGrid(values),
        Part::MajorGrid(categories),
        Part::DataTable,
        label,
        trendline,
        Part::Axis(categories),
        Part::Series { group: 0, series: 2 },
    ] {
        assert!(editor.delete(part), "{part:?}");
    }
    assert!(editor.set_layout(Part::PlotArea, None));
    let read = check(&space, "without most");
    assert!(read.chart.title.is_none() && read.chart.has_no_automatic_title && read.chart.legend.is_none());
    assert!(read.axis(categories).unwrap().is_deleted);
    let series: Vec<_> = read.series().map(|(_, series)| series).collect();
    assert_eq!(series.len(), 2);
    assert!(series[0].trendlines.is_empty() && series[1].labels.as_ref().unwrap().points[0].format.is_deleted);
}

#[test]
fn colors_and_orders_series() {
    for kind in
        [ChartKind::Column(Stacking::None), ChartKind::Pie, ChartKind::Line { stacking: Stacking::None, has_markers: true }]
    {
        let (mut space, data) = new_chart(kind);
        for colors in ChartColors::ALL {
            let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
            editor.set_colors(colors);
            check(&space, kind.name());
        }
        let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
        if data.len() > 1 {
            assert!(!editor.move_series(0, false) && editor.move_series(0, true));
            let read = check(&space, "moved");
            let names: Vec<_> = read.series().filter_map(|(_, series)| series.name()).collect();
            assert_eq!(names, ["Series 2", "Series 1", "Series 3"]);
        } else {
            assert!(!editor.remove_series(0), "the last series stays");
        }
    }
}

/// What the editor does not know stays where it is.
#[test]
fn keeps_what_it_does_not_know() {
    let (mut space, _) = new_chart(ChartKind::Column(Stacking::None));
    let extension = Element::new(Ns::C, "extLst")
        .with_child(Element::new(Ns::C, "ext").with_attr("uri", "{test}").with_child(Element::new(Ns::A, "mystery")));
    let chart = space.child_mut(Ns::C, "chart").unwrap();
    let plot = chart.child_mut(Ns::C, "plotArea").unwrap();
    plot.elements_mut().find(|child| child.local == "barChart").unwrap().child_mut(Ns::C, "ser").unwrap().push(extension.clone());
    chart.push(extension);
    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    assert!(editor.set_kind(ChartKind::Bar(Stacking::Stacked)));
    editor.set_title(Part::Title, Some("New"));
    let mut found = 0;
    space.visit(&mut |element| found += usize::from(element.local == "mystery"));
    assert_eq!(found, 2);
}

#[test]
fn sets_the_options_of_axes() {
    let (mut space, _) = new_chart(ChartKind::Column(Stacking::None));
    let read = check(&space, "new");
    let (categories, values) = (read.chart.plot.axes[0].id, read.chart.plot.axes[1].id);
    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    let marks = AxisMarks { major: TickMark::Cross, minor: TickMark::Inside, labels: TickLabels::High };
    assert!(editor.set_marks(values, marks));
    assert!(editor.set_display_unit(values, Some(AxisUnit::Named("thousands")), true));
    assert!(!editor.set_display_unit(values, Some(AxisUnit::Named("dozens")), true));
    assert!(!editor.set_display_unit(categories, Some(AxisUnit::Custom(10.0)), true));
    assert!(editor.set_crossing(values, Crossing::At(2.5)) && editor.set_crossing(categories, Crossing::Maximum));
    assert!(!editor.set_crossing(7, Crossing::Minimum));
    assert!(editor.set_category_labels(categories, Some(2), 250.0));
    assert!(!editor.set_category_labels(values, Some(2), 250.0));
    let read = check(&space, "with options");
    let (first, second) = (read.axis(categories).unwrap(), read.axis(values).unwrap());
    assert_eq!((second.major_tick, second.minor_tick, second.tick_labels), (TickMark::Cross, TickMark::Inside, TickLabels::High));
    let unit = second.display_unit.as_ref().unwrap();
    assert!(unit.divisor == 1000.0 && unit.label.is_some());
    assert_eq!((first.crossing, second.crossing), (Crossing::At(2.5), Crossing::Maximum));
    assert_eq!((first.label_skip, first.label_offset), (Some(2), 250.0));

    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    assert!(editor.set_display_unit(values, Some(AxisUnit::Custom(12.0)), false));
    let read = check(&space, "with another unit");
    let unit = read.axis(values).unwrap().display_unit.as_ref().unwrap();
    assert!(unit.divisor == 12.0 && unit.label.is_none());
    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    assert!(editor.set_display_unit(values, None, true) && editor.set_crossing(values, Crossing::Automatic));
    let read = check(&space, "without a unit");
    assert!(read.axis(values).unwrap().display_unit.is_none());
    assert_eq!(read.axis(categories).unwrap().crossing, Crossing::Automatic);
}

#[test]
fn sets_markers_and_shapes() {
    let (mut space, _) = new_chart(ChartKind::Line { stacking: Stacking::None, has_markers: false });
    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    let series = Part::Series { group: 0, series: 1 };
    assert!(editor.set_marker(series, Some(MarkerSymbol::Diamond), Some(90.0)) && editor.set_smooth(1, true));
    let point = Part::Point { group: 0, series: 1, point: 0 };
    assert!(editor.set_marker(point, Some(MarkerSymbol::None), Some(5.0)));
    assert!(!editor.set_marker(Part::Title, None, None) && !editor.set_bar_shape(None, BarShape::Cone));
    assert!(!editor.format_labels(1, |_| {}));
    editor.set_labels(Some(1), Some(LabelContent::default()), None);
    assert!(editor.format_text(Part::Label { group: 0, series: 1, point: 2 }, |_| {}));
    assert!(editor.format_labels(1, |run| run.set_attr(Ns::NONE, "sz", "1800")));
    let read = check(&space, "with marks");
    let all: Vec<_> = read.series().map(|(_, series)| series.clone()).collect();
    let marker = all[1].marker.as_ref().unwrap();
    assert_eq!((marker.symbol, marker.size, all[1].is_smooth), (Some(MarkerSymbol::Diamond), Some(72.0), true));
    assert!(!all[0].is_smooth && all[0].marker.as_ref().unwrap().symbol == Some(MarkerSymbol::None));
    let marker = all[1].point(0).unwrap().marker.as_ref().unwrap();
    assert_eq!((marker.symbol, marker.size), (Some(MarkerSymbol::None), None));
    for point in [1, 2] {
        assert_eq!(read.characters_of(Part::Label { group: 0, series: 1, point }).size, Some(1800), "{point}");
    }

    let (mut space, _) = new_chart(ChartKind::Column3D(Stacking::None));
    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    assert!(editor.set_bar_shape(None, BarShape::Cylinder) && editor.set_bar_shape(Some(1), BarShape::PyramidToMax));
    let read = check(&space, "with shapes");
    let shapes: Vec<_> = read.series().map(|(_, series)| series.shape).collect();
    assert_eq!(shapes[..2], [Some(BarShape::Cylinder), Some(BarShape::PyramidToMax)]);

    let (mut space, _) = new_chart(ChartKind::Bubble);
    let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
    assert!(editor.set_bubble_depth(0, true) && !editor.set_smooth(0, true));
    check(&space, "with balls");
}
