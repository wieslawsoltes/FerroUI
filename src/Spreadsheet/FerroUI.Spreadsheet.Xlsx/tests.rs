use crate::{read, write, write_as, DrawingObject, EmbeddedPart, FileFormat, PartContent, RelatedPart, RelatedTarget, Source};
use ferroui_openxml::{ct, rel, schema, Element, Ns, Package};
use ferroui_spreadsheet_core::calc::AreaRef;
use ferroui_spreadsheet_core::conditional::{
    ConditionKind, ConditionalFormat, Icon, IconSet, IconSetKind, TextCondition, Threshold,
};
use ferroui_spreadsheet_core::drawing::{
    Anchor, Drawing, DrawingContent, Marker, Picture, Sparkline, SparklineGroup, SparklineKind,
};
use ferroui_spreadsheet_core::edit::{AdvancedFilter, SlicerTarget};
use ferroui_spreadsheet_core::filter::{
    AutoFilter, FilterColumn, FilterCondition, FilterCriteria, SortBy, SortKey, SortState, Table, TableColumn, TableStyleInfo,
    TotalsFunction,
};
use ferroui_spreadsheet_core::formula::{parse_formula, FormulaKind};
use ferroui_spreadsheet_core::pivot::{
    AxisField, BaseItem, DateUnit, PivotCache, PivotCondition, PivotFunction, PivotSort, PivotSource, PivotTable, ShowAs,
    Subtotals, TopUnit,
};
use ferroui_spreadsheet_core::problems::{IgnoredProblems, Problem, ProblemSet};
use ferroui_spreadsheet_core::slicer::CrossFilter;
use ferroui_spreadsheet_core::style::{Fill, StyleChange};
use ferroui_spreadsheet_core::validation::{ComparisonOperator, DataValidation, ValidationKind};
use ferroui_spreadsheet_core::workbook::FILTER_CRITERIA;
use ferroui_spreadsheet_core::worksheet::{Comment, Hyperlink, RichText, Split, TextRun, ThreadEntry};
use ferroui_spreadsheet_core::{
    CalculationEnvironment, Calculator, CellRef, CellValue, Color, DefinedName, Expression, Formula, RangeRef, SheetId,
    SheetKind, StructureChange, StyleId, Workbook, Worksheet,
};
use std::sync::Arc;

fn cell(text: &str) -> CellRef {
    text.parse().unwrap()
}

fn range(text: &str) -> RangeRef {
    text.parse().unwrap()
}

fn expression(text: &str) -> Arc<Expression> {
    Arc::new(parse_formula(text).unwrap())
}

fn set(sheet: &mut Worksheet, at: &str, text: &str) {
    let at = cell(at);
    match text.strip_prefix('=') {
        Some(formula) => sheet.cells.set_formula(at, Some(Arc::new(Formula::parse(formula, at).unwrap()))),
        None => sheet.cells.set_value(at, &text.parse().map_or_else(|_| CellValue::text(text), CellValue::Number)),
    }
}

/// All of a workbook as text, but for the numbers of worksheets and the order of names.
fn describe(workbook: &Workbook) -> String {
    let name_of = |id| workbook.sheet(id).map(|sheet| &sheet.name);
    let mut names: Vec<String> = workbook
        .names
        .iter()
        .map(|name| format!("{} {:?} {} {:?}", name.name, name.sheet.map(name_of), name.expression, name.comment))
        .collect();
    names.sort();
    let mut text = format!(
        "{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n",
        names, workbook.calculation, workbook.protection, workbook.palette, workbook.styles.named, workbook.slicer_caches
    );
    for sheet in workbook.sheets() {
        sheet.cells.for_each_by_row(RangeRef::ALL, |at, cell| {
            let formula = cell.formula.map(|formula| (formula.text(at), formula.kind));
            let style = workbook.styles.get(cell.style);
            text += &format!("{at} {:?} {formula:?} {:?} {style:?}\n", cell.value.to_value(), cell.runs);
        });
        let drawings: Vec<String> = sheet
            .drawings
            .iter()
            .map(|drawing| {
                let kind = match &drawing.content {
                    DrawingContent::Picture(picture) => format!("{picture:?}"),
                    DrawingContent::Slicer(slicer) => format!("{slicer:?}"),
                    DrawingContent::Control(control) => format!("{control:?}"),
                    DrawingContent::Other(_) => "other".to_owned(),
                };
                format!("{} {} {:?} {} {kind}", drawing.id, drawing.name, drawing.anchor, drawing.rotation)
            })
            .collect();
        let rest = Worksheet { id: SheetId(0), cells: Default::default(), drawings: Default::default(), ..sheet.clone() };
        text += &format!("{rest:?}\n{drawings:?}\n");
    }
    text
}

fn assert_same(a: &Workbook, b: &Workbook) {
    for (a, b) in describe(a).lines().zip(describe(b).lines()) {
        let same = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count().saturating_sub(40);
        let part = |text: &str| text.chars().skip(same).take(300).collect::<String>();
        assert!(a == b, "\n{}\n{}", part(a), part(b));
    }
}

/// Every part of the package has to be as the schema wants it, and has to be reachable.
fn assert_valid(file: &[u8]) {
    let package = Package::open(file.to_vec()).unwrap();
    for part in package.parts().iter().filter(|part| part.content_type().ends_with("xml")) {
        let issues = schema::validate(&part.element().unwrap(), 10);
        assert!(issues.is_empty(), "{}: {issues:?}", part.uri());
    }
    for part in package.parts() {
        for item in package.rels(part.uri()).iter().filter(|item| !item.external) {
            let target = package.resolve(part.uri(), &item.id);
            assert!(target.is_some_and(|target| package.part(&target).is_some()), "{} -> {}", part.uri(), item.target);
        }
    }
}

fn picture(data: &[u8]) -> Picture {
    Picture { data: data.into(), content_type: ct::PNG.into(), crop: [0, 1000, 0, 2500] }
}

fn drawing(id: u32, content: DrawingContent) -> Drawing {
    let marker = |row, column| Marker { cell: CellRef::new(row, column), column_offset: 100, row_offset: 200 };
    Drawing {
        id,
        name: format!("Drawing {id}").into(),
        description: "What it shows".into(),
        anchor: Anchor::TwoCells { from: marker(1, 1), to: marker(9, 5), behavior: Default::default() },
        rotation: 0,
        flip_horizontal: false,
        flip_vertical: false,
        is_hidden: false,
        is_locked: true,
        is_printed: true,
        content,
    }
}

/// A chart with the values of a range.
fn chart(formula: &str) -> DrawingContent {
    let c = |local: &str| Element::new(Ns::C, local);
    let values = c("val").with_child(c("numRef").with_child(c("f").with_text(formula)));
    let series =
        c("ser").with_child(c("idx").with_attr("val", "0")).with_child(c("order").with_attr("val", "0")).with_child(values);
    let bars = c("barChart")
        .with_child(c("barDir").with_attr("val", "col"))
        .with_child(series)
        .with_child(c("axId").with_attr("val", "1"))
        .with_child(c("axId").with_attr("val", "2"));
    let axis = |kind: &str, id: &str, other: &str, place: &str| {
        let scale = c("scaling").with_child(c("orientation").with_attr("val", "minMax"));
        let attribute = |local: &str, value: &str| c(local).with_attr("val", value);
        c(kind)
            .with_child(attribute("axId", id))
            .with_child(scale)
            .with_child(attribute("delete", "0"))
            .with_child(attribute("axPos", place))
            .with_child(attribute("crossAx", other))
    };
    let plot = c("plotArea")
        .with_child(c("layout"))
        .with_child(bars)
        .with_child(axis("catAx", "1", "2", "b"))
        .with_child(axis("valAx", "2", "1", "l"));
    let space = c("chartSpace").with_declaration(Ns::C).with_child(c("chart").with_child(plot));
    let part = EmbeddedPart {
        uri: "/xl/charts/chart1.xml".into(),
        content_type: ct::CHART.into(),
        content: PartContent::Markup(Arc::new(space)),
        related: Vec::new(),
    };
    let related =
        vec![RelatedPart { id: "rId1".into(), rel_type: rel::CHART.into(), target: RelatedTarget::Part(Arc::new(part)) }];
    let xdr = |local: &str| Element::new(Ns::XDR, local);
    let a = |local: &str| Element::new(Ns::A, local);
    let zero = |local: &str, x: &str, y: &str| a(local).with_attr(x, "0").with_attr(y, "0");
    let properties = xdr("cNvPr").with_attr("id", "1").with_attr("name", "");
    let data = a("graphicData")
        .with_attr("uri", "http://schemas.openxmlformats.org/drawingml/2006/chart")
        .with_child(c("chart").with_attr_ns(Ns::R, "id", "rId1"));
    let frame = xdr("graphicFrame")
        .with_attr("macro", "")
        .with_child(xdr("nvGraphicFramePr").with_child(properties).with_child(xdr("cNvGraphicFramePr")))
        .with_child(xdr("xfrm").with_child(zero("off", "x", "y")).with_child(zero("ext", "cx", "cy")))
        .with_child(a("graphic").with_child(data));
    DrawingContent::Other(Arc::new(DrawingObject::new(frame, related)))
}

fn chart_formulas(sheet: &Worksheet) -> Vec<String> {
    let mut formulas = Vec::new();
    for drawing in &*sheet.drawings {
        let DrawingContent::Other(payload) = &drawing.content else { continue };
        let object = payload.as_any().downcast_ref::<DrawingObject>().unwrap();
        object.chart().unwrap().markup().unwrap().visit(&mut |element| {
            if element.is(Ns::C, "f") {
                formulas.push(element.text());
            }
        });
    }
    formulas
}

/// A workbook with something of everything.
fn sample() -> Workbook {
    let mut workbook = Workbook::default();
    let first = workbook.active_sheet;
    let second = workbook.push_sheet("Other data").unwrap();
    let bold = StyleChange { bold: Some(true), fill: Some(Fill::solid(Color::rgb(0xFF_E0_00))), ..Default::default() };
    let styles = Arc::make_mut(&mut workbook.styles);
    let header = styles.changed(StyleId(0), &bold);
    let date = styles.changed(StyleId(0), &StyleChange { number_format: Some("yyyy\\-mm\\-dd;@".into()), ..Default::default() });
    let font = styles.get(header).font.clone();

    let sheet = workbook.sheet_mut(first).unwrap();
    for (column, name) in ["Name", "Count", "Price", "Total"].into_iter().enumerate() {
        sheet.cells.set_value(CellRef::new(0, column as u32), &CellValue::text(name));
        sheet.cells.set_style(CellRef::new(0, column as u32), header);
    }
    for (row, (name, count, price)) in
        [("Apples", "3", "1.25"), ("Pears", "5", "0.5"), ("Plums", "8", "0.1")].into_iter().enumerate()
    {
        for (column, text) in [("A", name), ("B", count), ("C", price)] {
            set(sheet, &format!("{column}{}", row + 2), text);
        }
    }
    let total = Arc::new(Formula::parse("[@Count]*[@Price]", cell("D2")).unwrap());
    for row in 1..4 {
        sheet.cells.set_formula(CellRef::new(row, 3), Some(total.clone()));
    }
    let column = |id, name: &str| TableColumn { id, name: name.into(), ..Default::default() };
    let filter = AutoFilter {
        range: range("A1:D4"),
        columns: vec![FilterColumn {
            column: 1,
            criteria: Some(FilterCriteria::Custom {
                conditions: vec![FilterCondition { operator: ComparisonOperator::GreaterThan, value: "2".into() }],
                all: false,
            }),
            show_button: true,
        }],
        sort: Some(SortState {
            range: range("A2:D4"),
            keys: vec![SortKey { range: range("B2:B4"), by: SortBy::Value, is_descending: false, custom_list: None }],
            case_sensitive: false,
            by_columns: false,
        }),
    };
    sheet.tables = Arc::new(vec![Table {
        id: 1,
        name: "Fruit".into(),
        comment: None,
        range: range("A1:D5"),
        has_header: true,
        has_totals: true,
        columns: vec![
            TableColumn { totals_label: Some("Total".into()), ..column(1, "Name") },
            column(2, "Count"),
            column(3, "Price"),
            TableColumn {
                totals_function: TotalsFunction::Sum,
                formula: Some(expression("Fruit[[#This Row],[Count]]*Fruit[[#This Row],[Price]]")),
                ..column(4, "Total")
            },
        ],
        filter: Some(filter),
        style: TableStyleInfo { name: Some("TableStyleMedium2".into()), row_stripes: true, ..Default::default() },
    }]);
    set(sheet, "A5", "Total");
    set(sheet, "D5", "=SUBTOTAL(109,[Total])");
    for (at, text) in [
        ("F1", "=SORT(A2:A4)"),
        ("G1", "=LET( x, SUM(B2:B4),\n     x * 2 )"),
        ("H1", "=\"<&>\"&'Other data'!A1&_xlfn.NOT.YET.KNOWN(1)"),
        ("I1", "=IFERROR(1/0,\"none\")"),
        ("J1", "line\r\nbreak _x0041_ \u{1}"),
        ("K1", " spaces "),
        ("L1", "=F1#"),
    ] {
        set(sheet, at, text);
    }
    let sum = Formula::new(Expression::clone(&expression("SUM(B2:B4*C2:C4)")), cell("F6"), FormulaKind::Array(range("F6:F6")));
    sheet.cells.set_formula(cell("F6"), Some(Arc::new(sum)));
    sheet.cells.set_value(cell("M1"), &CellValue::Number(45_000.0));
    sheet.cells.set_style(cell("M1"), date);
    sheet.cells.set_value(cell("N1"), &CellValue::text("plain and bold"));
    let mut rich = sheet.cells.cell(cell("N1"));
    rich.runs = Some([TextRun { length: 10, font: None }, TextRun { length: 4, font: Some(Arc::new(font)) }].into());
    sheet.cells.set_cell(cell("N1"), rich);

    sheet.merges = Arc::new(vec![range("F8:H9")]);
    sheet.view.frozen = (1, 1);
    sheet.view.top_left = cell("B2");
    sheet.view.zoom = 125;
    sheet.view.zooms = [125, 80, 100];
    sheet.view.selection = vec![range("B3:C4")];
    sheet.view.active_cell = cell("B3");
    sheet.tab_color = Some(Color::theme(4, 0.4));
    Arc::make_mut(&mut sheet.columns).change(5, 7, |column| (column.size, column.is_custom_size) = (Some(14.5), true));
    Arc::make_mut(&mut sheet.rows).change(7, 7, |row| (row.size, row.is_custom_size) = (Some(30.0), true));
    sheet.hyperlinks = Arc::new(vec![
        Hyperlink {
            range: range("I1"),
            target: Some("https://example.com/?a=1&b=2".into()),
            location: None,
            tooltip: Some("Go \"there\"".into()),
            display: None,
        },
        Hyperlink { range: range("I2:I3"), target: None, location: Some("'Other data'!A1".into()), tooltip: None, display: None },
    ]);
    let format = |ranges: &str, kind, style: StyleChange| ConditionalFormat {
        ranges: vec![range(ranges)],
        kind,
        style,
        stop_if_true: false,
        is_pivot: false,
    };
    let red = StyleChange { font_color: Some(Color::rgb(0xC0_00_00)), ..Default::default() };
    let custom = IconSet {
        kind: IconSetKind::ThreeTrafficLights1,
        thresholds: vec![(Threshold::Percent(0.0), true), (Threshold::Percent(33.0), true), (Threshold::Percent(67.0), false)],
        show_value: false,
        is_reversed: false,
        custom: Some(vec![None, Some(Icon { set: IconSetKind::ThreeFlags, index: 1 }), None]),
    };
    sheet.conditional_formats = Arc::new(vec![
        format("B2:B4", ConditionKind::DataBar(Box::default()), Default::default()),
        format(
            "C2:C4",
            ConditionKind::ColorScale(vec![
                (Threshold::Minimum, Color::rgb(0xFF_FF_FF)),
                (Threshold::Percentile(50.0), Color::rgb(0xFF_EB_84)),
                (Threshold::Maximum, Color::rgb(0x63_BE_7B)),
            ]),
            Default::default(),
        ),
        format("D2:D4", ConditionKind::IconSet(Box::new(custom)), Default::default()),
        format(
            "A2:A4",
            ConditionKind::Text { condition: TextCondition::BeginsWith, text: "P\"".into(), formula: None },
            red.clone(),
        ),
        format("A2:D4", ConditionKind::Formula(expression("$B2>'Other data'!$A$1")), red.clone()),
        format("A2:D4", ConditionKind::Top { rank: 10, is_percent: true, is_bottom: false }, red),
    ]);
    let validation = |ranges: &str, formula: &str| DataValidation {
        ranges: vec![range(ranges)],
        kind: ValidationKind::List,
        formula1: Some(expression(formula)),
        allow_blank: true,
        prompt_title: "Fruit".into(),
        prompt: "Pick one\nof the list".into(),
        ..Default::default()
    };
    sheet.validations = Arc::new(vec![validation("A2:A4", "\"Apples,Pears\""), validation("B2:B4", "'Other data'!$A$1:$A$3")]);
    let problems = ProblemSet::from(Problem::NumberAsText) | Problem::OmittedCells.into();
    sheet.ignored_problems = Arc::new(vec![IgnoredProblems { ranges: vec![range("A1:A4"), range("C2")], problems }]);
    let group = Arc::new(SparklineGroup { kind: SparklineKind::Column, show_high: true, ..Default::default() });
    let source = |text: &str| match &*expression(text) {
        Expression::Reference(reference) => Some(reference.clone()),
        _ => None,
    };
    sheet.sparklines = Arc::new(vec![
        Sparkline { cell: cell("E2"), source: source("Sheet1!B2:D2"), group: group.clone() },
        Sparkline { cell: cell("E3"), source: source("Sheet1!B3:D3"), group },
    ]);
    let text = |text: &str| RichText { text: text.into(), runs: None };
    let entry = |id: u32, author: &str, text: &str| ThreadEntry {
        id: format!("{{00000000-0000-4000-8000-{id:012}}}").into(),
        author: author.into(),
        time: "2026-03-01T10:00:00.00".into(),
        text: text.into(),
    };
    let note = Comment {
        author: "Ann".into(),
        text: text("A note <1>"),
        is_visible: true,
        bounds: Some([60.0, 3.0, 120.0, 75.0]),
        thread: Vec::new(),
        is_resolved: false,
    };
    let thread = Comment {
        author: "Ann".into(),
        text: text("Is this right?"),
        is_visible: false,
        bounds: None,
        thread: vec![entry(1, "Ann", "Is this right?"), entry(2, "Ben", "Yes & no")],
        is_resolved: true,
    };
    sheet.comments = Arc::new([(cell("B2"), note), (cell("C3"), thread)].into());
    let picture = |id, data| drawing(id, DrawingContent::Picture(picture(data)));
    sheet.drawings =
        Arc::new(vec![picture(2, b"one"), picture(3, b"two"), picture(4, b"one"), drawing(5, chart("Sheet1!$B$2:$B$4"))]);

    let other = workbook.sheet_mut(second).unwrap();
    for (at, text) in [("A1", "4"), ("A2", "x"), ("A3", "=Sheet1!B2"), ("B1", "=Limit*2")] {
        set(other, at, text);
    }
    other.view.split = Some(Split { at: (120.0, 90.5), top_left: cell("A3") });
    other.view.top_left = cell("D40");
    other.drawings = Arc::new(vec![drawing(2, chart("Sheet1!$C$2:$C$4")), drawing(3, chart("'Other data'!$A$1:$A$3"))]);
    let name = |name: &str, sheet, text: &str| DefinedName {
        name: name.into(),
        sheet,
        expression: expression(text),
        comment: None,
        is_hidden: false,
    };
    workbook.set_name(name("Limit", None, "'Other data'!$A$1")).unwrap();
    workbook.set_name(name("_xlnm.Print_Area", Some(first), "Sheet1!$A$1:$H$20")).unwrap();
    Calculator::new().calculate_all(&mut workbook, &CalculationEnvironment::default());
    workbook
}

#[test]
fn a_new_workbook_reads_as_it_was_written() {
    let workbook = sample();
    let file = write(&workbook, &Source::default()).unwrap();
    if let Some(path) = std::env::var_os("XLSX_SAMPLE") {
        std::fs::write(path, &file).unwrap();
    }
    assert_valid(&file);
    let (again, source) = read(file.clone()).unwrap();
    assert_eq!(source.format(), FileFormat::Workbook);
    let sheet = again.active().unwrap();
    assert_eq!(sheet.cells.formula(cell("F1")).unwrap().kind, FormulaKind::Dynamic);
    assert_eq!(sheet.spills.get(&cell("F1")), Some(&range("F1:F3")));
    assert_eq!(sheet.cells.formula(cell("G1")).unwrap().text(cell("G1")), "LET( x, SUM(B2:B4),\n     x * 2 )");
    assert_same(&workbook, &again);

    // One picture is in the file twice, and one chart for each drawing.
    let package = Package::open(file).unwrap();
    let count = |folder: &str| package.parts().iter().filter(|part| part.uri().starts_with(folder)).count();
    assert_eq!((count("/xl/media/"), count("/xl/charts/")), (2, 3));
}

#[test]
fn a_file_that_did_not_change_is_written_as_it_was() {
    let file = write(&sample(), &Source::default()).unwrap();
    let (workbook, source) = read(file.clone()).unwrap();
    let (before, after) = (Package::open(file).unwrap(), Package::open(write(&workbook, &source).unwrap()).unwrap());
    assert_eq!(before.parts().len(), after.parts().len());
    for part in before.parts() {
        assert_eq!(part.data().unwrap(), after.part(part.uri()).unwrap().data().unwrap(), "{}", part.uri());
    }
}

#[test]
fn only_the_changed_worksheet_is_written_again() {
    let (mut workbook, source) = read(write(&sample(), &Source::default()).unwrap()).unwrap();
    let second = workbook.sheet_named("Other data").unwrap().id;
    set(workbook.sheet_mut(second).unwrap(), "A2", "changed");
    let file = write(&workbook, &source).unwrap();
    assert_valid(&file);
    let after = Package::open(file.clone()).unwrap();
    let same = |uri: &str| source.package().part(uri).unwrap().data().unwrap() == after.part(uri).unwrap().data().unwrap();
    assert!(same("/xl/worksheets/sheet1.xml") && same("/xl/charts/chart1.xml") && !same("/xl/worksheets/sheet2.xml"));
    let (again, _) = read(file).unwrap();
    assert_same(&workbook, &again);
    // The text that is not in the workbook any more is not in its file either.
    let strings = after.part("/xl/sharedStrings.xml").unwrap().data().unwrap();
    let strings = String::from_utf8_lossy(&strings);
    assert!(strings.contains("<t>changed</t>") && !strings.contains("<t>x</t>"), "{strings}");
}

#[test]
fn an_advanced_filter_stays() {
    let mut workbook = Workbook::default();
    let sheet = workbook.active_sheet;
    for (at, text) in [("A1", "Name"), ("A2", "b"), ("A3", "a"), ("C1", "Name"), ("C2", "a")] {
        set(workbook.sheet_mut(sheet).unwrap(), at, text);
    }
    let area = |text: &str| AreaRef { sheet, range: range(text) };
    let filter = AdvancedFilter { list: area("A1:A3"), criteria: Some(area("C1:C2")), target: None, only_unique: false };
    workbook.advanced_filter(sheet, &filter, &CalculationEnvironment::default()).unwrap();
    let (read, _) = read(write(&workbook, &Source::default()).unwrap()).unwrap();
    let sheet = read.active().unwrap();
    assert_eq!(sheet.filtered_list, Some(range("A1:A3")));
    assert!(sheet.rows.get(1).is_hidden && !sheet.rows.get(2).is_hidden);
    assert_eq!(read.ranges_of_name(&CalculationEnvironment::default(), sheet.id, FILTER_CRITERIA), [range("C1:C2")]);
}

#[test]
fn worksheets_are_selected_together() {
    let mut workbook = sample();
    let all: Vec<SheetId> = workbook.sheets().map(|sheet| sheet.id).collect();
    workbook.group_sheets(&all[1..2]);
    let file = write(&workbook, &Source::default()).unwrap();
    let (read, source) = read(file.clone()).unwrap();
    assert_eq!(read.grouped_sheets(), all[..2]);
    assert_eq!(write(&read, &source).unwrap(), file);
    // Going to one that is not in the group leaves only that selected.
    let mut read = read;
    read.activate_sheet(all[1]);
    assert!(read.is_grouped() || all.len() == 2);
    read.group_sheets(&[]);
    let (again, _) = crate::read(write(&read, &source).unwrap()).unwrap();
    assert_eq!((again.active_sheet, again.is_grouped()), (all[1], false));
}

#[test]
fn worksheets_come_go_and_get_other_names() {
    let (mut workbook, source) = read(write(&sample(), &Source::default()).unwrap()).unwrap();
    let (first, second) = (workbook.active_sheet, workbook.sheet_named("Other data").unwrap().id);
    workbook.rename_sheet(first, "Fruit's").unwrap();
    let copy = workbook.copy_sheet(second, 0).unwrap();
    workbook.change_structure(first, StructureChange::InsertRows { at: 0, count: 2 }).unwrap();
    assert_eq!(chart_formulas(workbook.sheet(second).unwrap()), ["'Fruit''s'!$C$4:$C$6", "'Other data'!$A$1:$A$3"]);
    let file = write(&workbook, &source).unwrap();
    assert_valid(&file);
    let (again, source) = read(file).unwrap();
    assert_same(&workbook, &again);
    let position = |workbook: &Workbook, id: SheetId| workbook.sheet_position(id).unwrap();
    assert_eq!(again.active().unwrap().name, workbook.active().unwrap().name);
    assert_eq!(chart_formulas(again.sheet_at(position(&workbook, copy)).unwrap()).len(), 2);

    let mut workbook = again;
    let gone = workbook.sheet_named("Fruit's").unwrap().id;
    workbook.remove_sheet(gone).unwrap();
    let file = write(&workbook, &source).unwrap();
    assert_valid(&file);
    let package = Package::open(file.clone()).unwrap();
    let left: Vec<&str> = package.parts().iter().map(|part| part.uri()).collect();
    assert!(
        !left.iter().any(|uri| ["table", "media", "comments", "vml", "threaded"].iter().any(|part| uri.contains(part))),
        "{left:?}"
    );
    assert_eq!(left.iter().filter(|uri| uri.contains("/charts/")).count(), 4);
    assert_same(&workbook, &read(file).unwrap().0);
}

#[test]
fn a_chart_gets_a_sheet_of_its_own() {
    let mut book = sample();
    let sheet = book.sheet_at(0).unwrap().id;
    let id = book.add_drawing(sheet, drawing(0, chart("Data!$B$2:$B$4"))).unwrap();
    let chart = book.move_to_chart_sheet(sheet, id, "My Chart").unwrap();
    let file = write(&book, &Source::default()).unwrap();
    assert_valid(&file);
    let (read, source) = read(file).unwrap();
    let sheet = read.sheet_at(0).unwrap();
    assert_eq!((sheet.kind, &*sheet.name, read.active_sheet), (SheetKind::Chart, "My Chart", sheet.id));
    assert!(sheet.page.is_landscape && sheet.view.fits_window);
    assert_eq!((sheet.drawings.len(), chart_formulas(sheet)), (1, vec!["Data!$B$2:$B$4".to_owned()]));
    assert_eq!(sheet.drawings[0].anchor, book.sheet(chart).unwrap().drawings[0].anchor);
    assert_same(&book, &read);
    // Another zoom, and the page upright.
    let mut read = read;
    let id = read.active_sheet;
    let sheet = read.sheet_mut(id).unwrap();
    (sheet.view.fits_window, sheet.view.zoom) = (false, 75);
    Arc::make_mut(&mut sheet.page).is_landscape = false;
    let file = write(&read, &source).unwrap();
    assert_valid(&file);
    let (again, _) = super::read(file).unwrap();
    let sheet = again.sheet(again.active_sheet).unwrap();
    assert_eq!((sheet.view.fits_window, sheet.view.zoom, sheet.page.is_landscape), (false, 75, false));
}

/// A chart of a kind that came with Office 2016.
fn newer_chart(layout: &str, formula: &str) -> Element {
    let text = format!(
        "<cx:chartSpace xmlns:cx=\"http://schemas.microsoft.com/office/drawing/2014/chartex\"><cx:chartData>\
         <cx:data id=\"0\"><cx:numDim type=\"val\"><cx:f>{formula}</cx:f></cx:numDim></cx:data></cx:chartData>\
         <cx:chart><cx:plotArea><cx:plotAreaRegion><cx:series layoutId=\"{layout}\"><cx:dataId val=\"0\"/></cx:series>\
         </cx:plotAreaRegion><cx:axis id=\"0\"><cx:valScaling/></cx:axis></cx:plotArea></cx:chart></cx:chartSpace>"
    );
    Element::parse(&text).unwrap()
}

#[test]
fn newer_charts_have_parts_of_their_own() {
    let mut book = sample();
    let sheet = book.sheet_at(0).unwrap().id;
    let before = book.sheet_at(0).unwrap().drawings.len();
    let object = DrawingObject::of_chart(newer_chart("waterfall", "Data!$B$2:$B$4"));
    let id = book.add_drawing(sheet, drawing(0, DrawingContent::Other(Arc::new(object)))).unwrap();
    book.change_drawings(sheet, &[id], |drawing| drawing.name = "Steps".into()).unwrap();
    let file = write(&book, &Source::default()).unwrap();
    assert_valid(&file);
    let parts = |file: &[u8]| {
        let package = Package::open(file.to_vec()).unwrap();
        let uris = package.parts().iter().filter(|part| part.uri().contains("/charts/"));
        let mut uris: Vec<(String, String)> = uris.map(|part| (part.uri().to_owned(), part.content_type().to_string())).collect();
        uris.sort();
        uris
    };
    let newer = ("/xl/charts/chartEx1.xml".to_owned(), ct::EXTENDED_CHART.to_owned());
    assert!(parts(&file).contains(&newer));
    let (read_book, _) = read(file).unwrap();
    let object_of = |book: &Workbook| {
        let drawing = book.sheet_at(0).unwrap().drawings.iter().find(|drawing| drawing.id == id).cloned().unwrap();
        let DrawingContent::Other(payload) = &drawing.content else { panic!("another content") };
        (payload.as_any().downcast_ref::<DrawingObject>().unwrap().clone(), drawing)
    };
    let (object, drawing) = object_of(&read_book);
    assert_eq!(&*drawing.name, "Steps");
    assert_eq!(**object.chart().unwrap().markup().unwrap(), newer_chart("waterfall", "Data!$B$2:$B$4"));
    // Older programs get a shape with the same name that says what is missing.
    let element = &object.element;
    let (choice, fallback) = (element.child(Ns::MC, "Choice").unwrap(), element.child(Ns::MC, "Fallback").unwrap());
    assert_eq!(choice.attr("Requires"), Some("cx1"));
    for part in [choice, fallback] {
        assert_eq!(part.descendant(Ns::XDR, "cNvPr").unwrap().attr("name"), Some("Steps"));
    }
    assert!(fallback.child(Ns::XDR, "sp").is_some());

    // As another kind it is an ordinary chart, with the same name and place.
    let DrawingContent::Other(columns) = chart("Data!$B$2:$B$4") else { unreachable!() };
    let columns = columns.as_any().downcast_ref::<DrawingObject>().unwrap().chart().unwrap().markup().unwrap().clone();
    let mut changed = read_book.clone();
    let put = |book: &mut Workbook, space: Element| {
        let object = object_of(book).0.with_chart(space);
        let change = |drawing: &mut Drawing| drawing.content = DrawingContent::Other(Arc::new(object.clone()));
        book.change_drawings(sheet, &[id], change).unwrap();
    };
    put(&mut changed, Element::clone(&columns));
    let file = write(&changed, &Source::default()).unwrap();
    assert_valid(&file);
    assert!(!parts(&file).contains(&newer));
    let (mut changed, _) = read(file).unwrap();
    let (object, drawing) = object_of(&changed);
    assert!(object.element.is(Ns::XDR, "graphicFrame"));
    assert_eq!((&*drawing.name, drawing.anchor), ("Steps", object_of(&read_book).1.anchor));
    // And back.
    put(&mut changed, newer_chart("funnel", "Data!$C$2:$C$4"));
    let file = write(&changed, &Source::default()).unwrap();
    assert_valid(&file);
    assert!(parts(&file).contains(&newer));
    let (again, _) = read(file).unwrap();
    assert_eq!(object_of(&again).0.element.child(Ns::MC, "Choice").unwrap().attr("Requires"), Some("cx2"));
    assert_eq!(again.sheet_at(0).unwrap().drawings.len(), before + 1);
}

#[test]
fn a_style_of_a_changed_sheet_keeps_the_others() {
    let (mut workbook, source) = read(write(&sample(), &Source::default()).unwrap()).unwrap();
    let italic = StyleChange { italic: Some(true), ..Default::default() };
    let style = Arc::make_mut(&mut workbook.styles).changed(StyleId(0), &italic);
    let second = workbook.sheet_named("Other data").unwrap().id;
    let sheet = workbook.sheet_mut(second).unwrap();
    sheet.cells.set_style(cell("A1"), style);
    // A cell without a format in a row that has one.
    Arc::make_mut(&mut sheet.rows).change(0, 0, |row| row.style = Some(style));
    let (again, source) = read(write(&workbook, &source).unwrap()).unwrap();
    let sheet = again.sheet_named("Other data").unwrap();
    let is_italic = |at: &str| again.styles.get(sheet.style(cell(at))).font.italic;
    assert!(is_italic("A1") && is_italic("C1") && !is_italic("B1") && !is_italic("A2"));
    let mut workbook = again.clone();
    set(workbook.sheet_mut(second).unwrap(), "A2", "y");
    let (again, _) = read(write(&workbook, &source).unwrap()).unwrap();
    assert_same(&workbook, &again);
}

#[test]
fn another_format_is_another_type_of_the_main_part() {
    let (workbook, source) = read(write(&sample(), &Source::default()).unwrap()).unwrap();
    for format in [FileFormat::MacroWorkbook, FileFormat::Template, FileFormat::MacroTemplate, FileFormat::AddIn] {
        let (_, source) = read(write_as(&workbook, &source, format).unwrap()).unwrap();
        assert_eq!(source.format(), format);
        assert_eq!(FileFormat::from_extension(format.extension()), Some(format));
    }
}

#[test]
fn macros_go_into_files_that_can_have_them() {
    let mut workbook = sample();
    let sheet = workbook.active_sheet;
    workbook.code_name = Some("ThisWorkbook".into());
    workbook.sheet_mut(sheet).unwrap().code_name = Some("Sheet1".into());
    let mut source = Source::default();
    source.set_macros(Some(b"project".as_slice().into()));
    let (again, source) = read(write_as(&workbook, &source, FileFormat::MacroWorkbook).unwrap()).unwrap();
    assert_eq!(source.macros().as_deref(), Some(&b"project"[..]));
    assert_eq!(again.code_name.as_deref(), Some("ThisWorkbook"));
    assert_eq!(again.sheet(again.active_sheet).unwrap().code_name.as_deref(), Some("Sheet1"));

    // Others take their place, or none, and a file without macros has none.
    let mut other = source.clone();
    other.set_macros(Some(b"other".as_slice().into()));
    let written = |source: &Source, format| read(write_as(&again, source, format).unwrap()).unwrap().1.macros();
    assert_eq!(written(&source, FileFormat::MacroTemplate).as_deref(), Some(&b"project"[..]));
    assert_eq!(written(&other, FileFormat::MacroWorkbook).as_deref(), Some(&b"other"[..]));
    assert_eq!(written(&other, FileFormat::Workbook), None);
    other.set_macros(None);
    assert_eq!(written(&other, FileFormat::MacroWorkbook), None);

    // A new name alone is written, too.
    let mut renamed = again.clone();
    let sheet = renamed.active_sheet;
    renamed.sheet_mut(sheet).unwrap().code_name = Some("Data".into());
    renamed.code_name = Some("Book".into());
    let (renamed, _) = read(write(&renamed, &source).unwrap()).unwrap();
    assert_eq!(renamed.code_name.as_deref(), Some("Book"));
    assert_eq!(renamed.sheet(renamed.active_sheet).unwrap().code_name.as_deref(), Some("Data"));
}

#[test]
fn damaged_files_are_errors() {
    let file = write(&sample(), &Source::default()).unwrap();
    let package = Package::open(file.clone()).unwrap();
    for part in package.parts() {
        for data in [&b""[..], b"<", b"<a", b"<x:y/>", b"<worksheet/>", &part.data().unwrap()[..part.size() as usize / 2]] {
            let mut package = package.clone();
            package.part_mut(part.uri()).unwrap().set_data(data.to_vec());
            // It may be read without that part, but must not stop the program.
            let _ = read(package.save().unwrap());
        }
        let mut package = package.clone();
        package.remove_part(part.uri());
        let _ = read(package.save().unwrap());
    }
    assert!(read(b"no file".to_vec()).is_err());
}

/// A report of sales with something of everything that a pivot table can have.
fn sample_with_pivots() -> Workbook {
    let environment = CalculationEnvironment::default();
    let mut workbook = Workbook::default();
    let data = workbook.active_sheet;
    let day = |month, day| workbook.dates.day(2026, month, day).unwrap() as f64;
    let days = [day(1, 5), day(1, 20), day(2, 3), day(5, 9)];
    let sheet = workbook.sheet_mut(data).unwrap();
    for (at, name) in [("A1", "Region"), ("B1", "Product"), ("C1", "Day"), ("D1", "Units"), ("E1", "Price"), ("F1", "Paid")] {
        set(sheet, at, name);
    }
    for row in 1..40u32 {
        let index = row as usize;
        let mut add = |column: u32, value: CellValue| sheet.cells.set_value(CellRef::new(row, column), &value);
        add(0, CellValue::text(["West", "East", "North"][index * 7 % 3]));
        add(1, CellValue::text(["Pears", "Apples", "Plums", "Kiwis"][(index * index + index / 3) % 4]));
        add(2, days[index % 4].into());
        add(3, f64::from(row * 31 % 17).into());
        add(4, (f64::from(row * 13 % 29) * 1.5).into());
        add(5, if row % 5 == 0 { CellValue::Empty } else { CellValue::Boolean(row % 2 == 0) });
    }
    let source = PivotSource::Range { sheet: workbook.sheet(data).unwrap().name.clone(), range: range("A1:F40") };
    let first = workbook.push_sheet("Report").unwrap();
    let second = workbook.push_sheet("Another").unwrap();
    let mut make = |sheet, at: &str, change: &dyn Fn(&mut PivotTable, &PivotCache)| {
        let name = workbook.create_pivot(source.clone(), sheet, cell(at)).unwrap();
        let change = |table: &mut PivotTable, cache: &PivotCache| {
            change(table, cache);
            Ok(())
        };
        workbook.change_pivot(sheet, &name, false, &environment, change).unwrap();
        name
    };
    make(first, "A3", &|table, cache| {
        table.add_to_axis(cache, AxisField::Field(0), true, 0);
        table.add_to_axis(cache, AxisField::Field(1), true, 1);
        table.add_to_axis(cache, AxisField::Field(5), false, 0);
        table.add_to_pages(cache, 2, 0);
        table.add_value(cache, 3, 0);
        table.add_value(cache, 4, 1);
        table.set_function(cache, 1, PivotFunction::Average);
        table.values[1].format = Some("#,##0.0".into());
        table.fields[0].items[1].is_collapsed = true;
        table.fields[1].items[0].is_hidden = true;
        table.fields[1].sort = PivotSort::Descending;
        table.fields[1].sort_by = Some(0);
        table.style.row_stripes = true;
    });
    let tabular = make(second, "B2", &|table, cache| {
        table.add_to_axis(cache, AxisField::Field(1), true, 0);
        table.add_to_axis(cache, AxisField::Field(0), true, 1);
        table.add_to_axis(cache, AxisField::Field(2), false, 0);
        table.add_value(cache, 3, 0);
        table.set_form(false, false);
        table.set_show_as(0, ShowAs::Difference, (0, BaseItem::Previous));
        table.fields[1].subtotals = Subtotals::Functions(vec![PivotFunction::Maximum, PivotFunction::Count]);
        table.fields[1].repeats_labels = true;
        table.fields[1].has_blank_rows = true;
        table.fields[1].caption = Some("Fruit".into());
        table.fields[1].items[2].caption = Some("Plum".into());
        let condition = PivotCondition::Top { value: 0, count: 3.0, unit: TopUnit::Items, is_bottom: false };
        table.set_filter(1, Some(condition));
        table.options.empty_text = Some("-".into());
        table.options.total_caption = Some("All of it".into());
        table.style.name = Some("PivotStyleMedium9".into());
    });
    workbook
        .group_pivot_dates(second, &tabular, 2, (&[DateUnit::Months, DateUnit::Quarters], 1.0), (None, None), &environment)
        .unwrap();
    workbook.group_pivot_items(second, &tabular, 1, &[0, 1], &environment).unwrap();
    workbook.add_calculated_field(second, &tabular, ("Ratio", "=Price/Units"), false, &environment).unwrap();
    workbook
}

#[test]
fn pivot_tables_read_as_they_were_written() {
    let workbook = sample_with_pivots();
    assert_eq!(workbook.pivot_caches.len(), 1);
    let file = write(&workbook, &Source::default()).unwrap();
    if let Some(path) = std::env::var_os("XLSX_PIVOTS") {
        std::fs::write(path, &file).unwrap();
    }
    assert_valid(&file);
    let (again, source) = read(file.clone()).unwrap();
    assert_same(&workbook, &again);
    assert_eq!(format!("{:?}", workbook.pivot_caches), format!("{:?}", again.pivot_caches));
    // Nothing changes when the tables are written anew from what was read.
    let mut refreshed = again.clone();
    refreshed.refresh_pivots(false, &CalculationEnvironment::default()).unwrap();
    assert_same(&again, &refreshed);

    // A table and the records go with the last that needs them.
    let mut workbook = again;
    let report = workbook.sheet_named("Report").unwrap().id;
    workbook.remove_pivot(report, "PivotTable1").unwrap();
    let file = write(&workbook, &source).unwrap();
    assert_valid(&file);
    let (again, source) = read(file).unwrap();
    assert_same(&workbook, &again);
    assert_eq!(again.pivot_caches.len(), 1);
    let mut workbook = again;
    let other = workbook.sheet_named("Another").unwrap().id;
    workbook.remove_sheet(other).unwrap();
    let file = write(&workbook, &source).unwrap();
    assert_valid(&file);
    let package = Package::open(file.clone()).unwrap();
    assert!(!package.parts().iter().any(|part| part.uri().contains("pivot")));
    assert!(read(file).unwrap().0.pivot_caches.is_empty());
}

#[test]
fn slicers_read_as_they_were_written() {
    let environment = CalculationEnvironment::default();
    let mut workbook = sample_with_pivots();
    let data = workbook.active_sheet;
    let (report, other) = (workbook.sheet_named("Report").unwrap().id, workbook.sheet_named("Another").unwrap().id);
    let place = Anchor::OneCell { from: Marker { cell: cell("J4"), ..Default::default() }, width: 1_828_800, height: 2_524_125 };
    let pivot = |field| SlicerTarget::Pivot { sheet: report, name: "PivotTable1".into(), field };
    let region = workbook.insert_slicer(report, &pivot(0), place).unwrap();
    // A field that is on no axis.
    workbook.insert_slicer(report, &pivot(4), place).unwrap();
    workbook.slice("Slicer_Region", &[2], false, &environment).unwrap();
    workbook.slice("Slicer_Price", &[0, 1, 2, 3, 4, 5, 6, 7], false, &environment).unwrap();
    let both = [(report, "PivotTable1".into()), (other, "PivotTable2".into())];
    workbook.connect_slicer("Slicer_Region", &both, true, &environment).unwrap();
    workbook
        .change_drawings(report, &[region], |drawing| {
            if let DrawingContent::Slicer(slicer) = &mut drawing.content {
                let slicer = Arc::make_mut(slicer);
                (slicer.columns, slicer.style, slicer.caption) = (2, Some("SlicerStyleDark3".into()), "Where & \"how\"".into());
            }
        })
        .unwrap();
    let small = workbook.push_sheet("Small").unwrap();
    for (at, text) in
        [("A1", "Name"), ("B1", "Count"), ("A2", "a"), ("B2", "1"), ("A3", "b"), ("B3", "2"), ("A4", "a"), ("B4", "3")]
    {
        set(workbook.sheet_mut(small).unwrap(), at, text);
    }
    let table = workbook.create_table(small, range("A1:B4"), true, None).unwrap();
    for column in [0, 1] {
        workbook.insert_slicer(data, &SlicerTarget::Table { sheet: small, table, column }, place).unwrap();
    }
    workbook.slice("Slicer_Name", &[0], false, &environment).unwrap();
    workbook
        .change_slicer_cache("Slicer_Count", |cache| {
            (cache.is_descending, cache.cross_filter, cache.hides_items_without_data) = (true, CrossFilter::InPlace, true);
        })
        .unwrap();
    let file = write(&workbook, &Source::default()).unwrap();
    if let Some(path) = std::env::var_os("XLSX_SLICERS") {
        std::fs::write(path, &file).unwrap();
    }
    assert_valid(&file);
    let items = |workbook: &Workbook| -> Vec<_> {
        workbook.slicer_caches.iter().map(|cache| workbook.slicer_items(cache, &environment)).collect()
    };
    let (again, source) = read(file.clone()).unwrap();
    assert_eq!(again.slicer_caches.len(), 4);
    assert_same(&workbook, &again);
    assert_eq!(items(&workbook), items(&again));
    assert_eq!(write(&again, &source).unwrap(), file);

    // A choice changes the parts of the filter and of its tables, and those alone.
    let mut workbook = again;
    workbook.slice("Slicer_Region", &[0, 1], true, &environment).unwrap();
    let changed = write(&workbook, &source).unwrap();
    assert_valid(&changed);
    let (before, after) = (Package::open(file).unwrap(), Package::open(changed.clone()).unwrap());
    let is_same = |uri: &str| before.part(uri).unwrap().data().unwrap() == after.part(uri).unwrap().data().unwrap();
    assert!(!is_same("/xl/slicerCaches/slicerCache1.xml") && is_same("/xl/slicerCaches/slicerCache3.xml"));
    assert!(is_same("/xl/slicers/slicer1.xml") && is_same("/xl/drawings/drawing1.xml"));
    let (again, source) = read(changed).unwrap();
    assert_same(&workbook, &again);
    assert_eq!(items(&workbook), items(&again));

    // What is gone leaves nothing behind.
    let mut workbook = again;
    workbook.remove_drawings(report, &[region]).unwrap();
    workbook.remove_sheet(small).unwrap();
    let file = write(&workbook, &source).unwrap();
    assert_valid(&file);
    let (again, source) = read(file).unwrap();
    assert_eq!(again.slicer_caches.iter().map(|cache| &*cache.name).collect::<Vec<_>>(), ["Slicer_Price"]);
    let ids: Vec<u32> = again.sheet(report).unwrap().drawings.iter().map(|drawing| drawing.id).collect();
    let mut workbook = again;
    workbook.remove_drawings(report, &ids).unwrap();
    let file = write(&workbook, &source).unwrap();
    assert_valid(&file);
    let package = Package::open(file).unwrap();
    assert!(!package.parts().iter().any(|part| part.uri().contains("slicer")));
    let text = String::from_utf8(package.part("/xl/workbook.xml").unwrap().data().unwrap().to_vec()).unwrap();
    assert!(!text.to_lowercase().contains("slicer"), "{text}");
}

#[test]
fn links_to_other_workbooks_are_written() {
    use ferroui_spreadsheet_core::edit::Entry;
    let mut other = Workbook::default();
    let (first, cell) = (other.active_sheet, CellRef::new(1, 1));
    other.enter(first, &[RangeRef::cell(cell)], cell, Entry { text: "five & six", now: 0.0 }).unwrap();
    let mut book = Workbook::default();
    let sheet = book.active_sheet;
    for (row, text) in [(0, "=[My Data.xlsx]Sheet1!B2"), (1, "='C:\\Data\\[Plan.xlsx]2027'!A1")] {
        let cell = CellRef::new(row, 0);
        book.enter(sheet, &[RangeRef::cell(cell)], cell, Entry { text, now: 0.0 }).unwrap();
    }
    book.update_link(0, &other).unwrap();
    let bytes = write(&book, &Source::default()).unwrap();
    let (mut again, source) = read(bytes).unwrap();
    let texts = |book: &Workbook| {
        let sheet = book.sheet_at(0).unwrap().id;
        [0, 1].map(|row| book.input_text(sheet, CellRef::new(row, 0)))
    };
    assert_eq!(texts(&again), ["='[My Data.xlsx]Sheet1'!B2", "='C:\\Data\\[Plan.xlsx]2027'!A1"]);
    assert_eq!(&*again.external[1].target, "file:///C:\\Data\\Plan.xlsx");
    assert_eq!(again.external[0].sheets[0].1.value(cell).to_string(), "five & six");
    // What is not changed stays as it is, and a broken link leaves the file.
    let parts = |bytes: Vec<u8>| {
        let package = Package::open(bytes).unwrap();
        let uris = package.parts().iter().map(|part| part.uri().to_owned()).filter(|uri| uri.contains("external"));
        uris.collect::<Vec<_>>()
    };
    assert_eq!(parts(write(&again, &source).unwrap()).len(), 2);
    again.break_link(0).unwrap();
    let bytes = write(&again, &source).unwrap();
    assert_eq!(parts(bytes.clone()), ["/xl/externalLinks/externalLink2.xml"]);
    let (last, _) = read(bytes).unwrap();
    assert_eq!(last.input_text(last.sheet_at(0).unwrap().id, CellRef::new(1, 0)), "='C:\\Data\\[Plan.xlsx]2027'!A1");
    assert!(read(write(&Workbook::default(), &source).unwrap()).unwrap().0.external.is_empty());
}
