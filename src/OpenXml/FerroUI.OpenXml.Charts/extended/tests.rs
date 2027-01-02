use super::*;
use crate::data::WorkbookData;
use crate::edit::{create, series_of_table, ChartEditor, LabelContent, SeriesData, SeriesIn};
use crate::model::{BinLimit, Bins, BinsBy, Categories, GroupKind, ParentLabels, SeriesLayout};
use crate::{sample_workbook, ChartSpace, Defaults, Part, Place};
use ferroui_openxml::schema;
use ferroui_spreadsheet_core::{CalculationEnvironment, CellRef, CellValue, DateSystem};

/// A waterfall as Office writes it, with something in it that nothing here knows.
const WATERFALL: &str = r#"<cx:chartSpace xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chartData><cx:externalData r:id="rId3" cx:autoUpdate="0"/><cx:data id="0"><cx:strDim type="cat"><cx:f>Sheet1!$A$2:$A$5</cx:f><cx:lvl ptCount="4"><cx:pt idx="0">A</cx:pt><cx:pt idx="1">B</cx:pt><cx:pt idx="2">C</cx:pt><cx:pt idx="3">D</cx:pt></cx:lvl></cx:strDim><cx:numDim type="val"><cx:f>Sheet1!$B$2:$B$5</cx:f><cx:lvl ptCount="4" formatCode="General"><cx:pt idx="0">100</cx:pt><cx:pt idx="1">-20</cx:pt><cx:pt idx="2">30</cx:pt><cx:pt idx="3">110</cx:pt></cx:lvl></cx:numDim></cx:data></cx:chartData><cx:chart><cx:title pos="t" align="ctr" overlay="0"/><cx:plotArea><cx:plotAreaRegion><cx:series layoutId="waterfall" uniqueId="{A8C7AF2F-9B2C-4AA8-9A6A-2F0F0D2F2C11}"><cx:tx><cx:txData><cx:f>Sheet1!$B$1</cx:f><cx:v>Series1</cx:v></cx:txData></cx:tx><cx:dataPt idx="1"><cx:spPr><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></cx:spPr></cx:dataPt><cx:dataLabels pos="outEnd"><cx:visibility seriesName="0" categoryName="0" value="1"/></cx:dataLabels><cx:dataId val="0"/><cx:layoutPr><cx:subtotals><cx:idx val="3"/></cx:subtotals></cx:layoutPr></cx:series></cx:plotAreaRegion><cx:axis id="0"><cx:catScaling gapWidth="0.5"/><cx:tickLabels/></cx:axis><cx:axis id="1"><cx:valScaling/><cx:majorGridlines/><cx:tickLabels/></cx:axis></cx:plotArea><cx:legend pos="t" align="ctr" overlay="0"/></cx:chart><cx:fmtOvrs><cx:fmtOvr idx="7"/></cx:fmtOvrs></cx:chartSpace>"#;

fn new_chart(kind: ChartKind) -> (Element, Vec<SeriesData>) {
    let (workbook, range) = sample_workbook(kind);
    let environment = CalculationEnvironment::default();
    let data = WorkbookData { workbook: &workbook, environment: &environment, sheet: workbook.sheet_at(0).unwrap().id };
    let series = series_of_table(data, range, kind, SeriesIn::Columns);
    (create(kind, &series, Place::Worksheet, DateSystem::Date1900), series)
}

fn read(space: &Element, what: &str) -> ChartSpace {
    let again = Element::parse_bytes(&space.to_part()).unwrap();
    assert!(again == *space, "{what}: changed by writing\n{}", space.to_xml());
    let mut issues = schema::validate(space, 50);
    // Office writes these three with an attribute and refuses what the schema says, which is a text.
    issues.retain(|issue| !["cx:axisId[1]", "cx:binSize[1]", "cx:binCount[1]"].iter().any(|name| issue.path.ends_with(name)));
    assert!(issues.is_empty(), "{what}: {issues:?}\n{}", space.to_xml());
    ChartSpace::read(space, Defaults::Later).unwrap()
}

#[test]
fn creates_every_kind() {
    for kind in ChartKind::EXTENDED {
        let (mut space, data) = new_chart(*kind);
        assert!(is_extended(&space), "{kind:?}");
        let chart = read(&space, kind.name());
        assert_eq!(chart.series().count(), data.len(), "{kind:?}");
        let (_, first) = chart.series().next().unwrap();
        assert!(!first.values.values.is_empty() && first.values.values.iter().all(Option::is_some), "{kind:?}");
        assert_eq!(first.values.formula.as_deref(), Some(&*data[0].values.formula), "{kind:?}");
        assert!(first.name().is_some_and(|name| !name.is_empty()), "{kind:?}");
        // What is read is what was written, and opening the chart again changes nothing.
        let before = space.clone();
        let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
        assert_eq!(editor.kind(), Some(*kind));
        let (left, right) = (space.to_xml(), before.to_xml());
        assert_eq!(left, right, "{kind:?}");
        editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
        assert!(editor.set_kind(*kind));
        assert_eq!(space.to_xml(), before.to_xml(), "{kind:?}");
    }
}

/// The kinds become each other and the ones that are older, with their data.
#[test]
fn changes_every_kind_into_every_other() {
    let all: Vec<ChartKind> = ChartKind::ALL.iter().chain(ChartKind::EXTENDED).copied().collect();
    for from in &all {
        for to in all.iter().filter(|to| from.is_extended() || to.is_extended()) {
            let what = format!("{} to {}", from.name(), to.name());
            let (mut space, data) = new_chart(*from);
            let mut editor = ChartEditor::new(&mut space, Place::Worksheet).unwrap();
            editor.set_labels(None, Some(LabelContent::default()), from.label_positions().last().copied());
            let is_enough = to.series_count().is_none_or(|count| data.len() == count);
            assert_eq!(editor.set_kind(*to), is_enough, "{what}");
            let kind = if is_enough { *to } else { *from };
            assert_eq!(editor.kind(), Some(kind), "{what}");
            assert_eq!(is_extended(&space), kind.is_extended(), "{what}");
            let chart = read(&space, &what);
            let shown = if kind.is_extended() { kind.most_series().unwrap_or(data.len()) } else { data.len() };
            assert_eq!(chart.series().count(), data.len().min(shown.max(data.len())), "{what}");
            for ((_, series), data) in chart.series().zip(&data) {
                assert_eq!(series.values.formula.as_deref(), Some(&*data.values.formula), "{what}");
            }
            assert_eq!(ChartEditor::new(&mut space, Place::Worksheet).unwrap().kind(), Some(kind), "{what}");
        }
    }
}

/// A treemap shows one of its series, and the others are hidden in the file.
#[test]
fn keeps_the_series_that_a_kind_does_not_show() {
    let (mut space, data) = new_chart(ChartKind::ALL[0]);
    let set_kind = |space: &mut Element, kind: ChartKind| {
        assert!(with_all_series(space, |space| ChartEditor::new(space, Place::Slide).unwrap().set_kind(kind)));
    };
    let hidden = |space: &Element| {
        let region = space.path(Ns::CX, &["chart", "plotArea", "plotAreaRegion"]).unwrap();
        let all = region.children_named(Ns::CX, "series");
        all.map(|series| series.attr("hidden") == Some("1")).collect::<Vec<bool>>()
    };
    for (kind, expected) in [
        (ChartKind::Treemap, &[false, true, true][..]),
        (ChartKind::Pareto, &[false, true, true, false]),
        (ChartKind::BoxWhisker, &[false; 3]),
        (ChartKind::Funnel, &[false, true, true]),
    ] {
        set_kind(&mut space, kind);
        assert_eq!(hidden(&space), *expected, "{kind:?}");
        let before = space.clone();
        with_all_series(&mut space, |space| ChartEditor::new(space, Place::Slide).map(drop)).unwrap();
        assert_eq!(space.to_xml(), before.to_xml(), "{kind:?}");
    }
    set_kind(&mut space, ChartKind::ALL[0]);
    assert_eq!(read(&space, "again").series().count(), data.len());
}

#[test]
fn keeps_what_did_not_change() {
    let file = Element::parse(WATERFALL).unwrap();
    let mut space = file.clone();
    Opened::new(&mut space).finish();
    assert_eq!(space.to_xml(), file.to_xml());
    // A title changes only the title.
    assert!(ChartEditor::new(&mut space, Place::Worksheet).unwrap().set_title_text(Part::Title, "Cash"));
    let text = space.to_xml();
    assert!(text.contains("Cash") && text.contains(r#"<cx:fmtOvrs><cx:fmtOvr idx="7"/></cx:fmtOvrs>"#), "{text}");
    let series = |element: &Element| element.descendant(Ns::CX, "plotArea").unwrap().to_xml();
    assert_eq!(series(&space), series(&file));
    assert!(format!("{:?}", read(&space, "a title").chart.title.unwrap().text).contains("Cash"));
}

#[test]
fn reads_what_a_waterfall_says() {
    let chart = ChartSpace::read(&Element::parse(WATERFALL).unwrap(), Defaults::Later).unwrap();
    let group = &chart.chart.plot.groups[0];
    assert_eq!((&group.kind, group.gap_width), (&GroupKind::Waterfall, 50.0));
    let series = &group.series[0];
    assert_eq!(series.layout().totals, [3]);
    assert_eq!(series.values.values, [Some(100.0), Some(-20.0), Some(30.0), Some(110.0)]);
    assert!(matches!(&series.categories, Some(Categories::Texts(texts)) if texts.levels[0].len() == 4));
    assert!(series.point(1).is_some() && series.labels.is_some());
}

/// PowerPoint in German writes the general format with its German name.
#[test]
fn knows_the_general_format_in_other_languages() {
    let file = Element::parse(&WATERFALL.replace(r#"formatCode="General""#, r#"formatCode="Standard""#)).unwrap();
    let chart = ChartSpace::read(&file, Defaults::Later).unwrap();
    assert_eq!(chart.series().next().unwrap().1.values.format.as_deref(), Some("General"));
    let mut space = file.clone();
    Opened::new(&mut space).finish();
    assert_eq!(space.to_xml(), file.to_xml());
}

#[test]
fn follows_other_cells() {
    let (mut space, _) = new_chart(ChartKind::Sunburst);
    let (mut workbook, _) = sample_workbook(ChartKind::Sunburst);
    let environment = CalculationEnvironment::default();
    let sheet = workbook.sheet_at(0).unwrap().id;
    let refresh = |space: &mut Element, workbook: &_| {
        crate::data::refresh(space, &WorkbookData { workbook, environment: &environment, sheet })
    };
    assert!(!refresh(&mut space, &workbook), "{}", space.to_xml());
    workbook.sheet_mut(sheet).unwrap().cells.set_value(CellRef::new(1, 3), &CellValue::Number(50.0));
    workbook.sheet_mut(sheet).unwrap().cells.set_value(CellRef::new(1, 0), &CellValue::text("Trunk"));
    assert!(refresh(&mut space, &workbook));
    let chart = read(&space, "other cells");
    let (_, series) = chart.series().next().unwrap();
    assert_eq!(series.values.values[0], Some(50.0));
    let Some(Categories::Texts(texts)) = &series.categories else { panic!("no texts") };
    assert_eq!(texts.levels.last().unwrap()[0].as_deref(), Some("Trunk"));
}

#[test]
fn changes_the_form() {
    let change = |kind: ChartKind, change: &dyn Fn(&mut SeriesLayout)| {
        let (mut space, _) = new_chart(kind);
        assert!(ChartEditor::new(&mut space, Place::Worksheet).unwrap().change_layout(0, change));
        let chart = read(&space, kind.name());
        let layout = chart.series().next().unwrap().1.layout();
        layout
    };
    assert_eq!(change(ChartKind::Waterfall, &|layout| layout.totals = vec![0, 7]).totals, [0, 7]);
    assert_eq!(
        change(ChartKind::Treemap, &|layout| layout.parent_labels = ParentLabels::Banner).parent_labels,
        ParentLabels::Banner
    );
    let bins = Bins {
        by: BinsBy::Width(2.5),
        underflow: Some(BinLimit::At(3.0)),
        overflow: Some(BinLimit::Automatic),
        is_left_closed: true,
    };
    assert_eq!(change(ChartKind::Histogram, &|layout| layout.bins = bins).bins, bins);
    let bins = Bins { by: BinsBy::Count(4), ..Bins::default() };
    assert_eq!(change(ChartKind::Pareto, &|layout| layout.bins = bins).bins, bins);
    let layout = change(ChartKind::BoxWhisker, &|layout| {
        layout.is_inclusive = true;
        layout.has_mean_line = true;
        layout.has_outliers = false;
    });
    assert!(layout.is_inclusive && layout.has_mean_line && layout.has_mean_markers && !layout.has_outliers);
    let (mut column, _) = new_chart(ChartKind::Column(Default::default()));
    assert!(!ChartEditor::new(&mut column, Place::Worksheet).unwrap().change_layout(0, |_| {}));
}
