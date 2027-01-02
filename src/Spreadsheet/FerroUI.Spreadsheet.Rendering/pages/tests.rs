use super::*;
use crate::canvas::SceneCanvas;
use crate::testing::history::Host;
use ferroui_platform_core::threading::Dispatcher;
use ferroui_spreadsheet_core::workbook::{PRINT_AREA, PRINT_TITLES};
use ferroui_spreadsheet_core::worksheet::Comment;
use ferroui_spreadsheet_core::CellValue;

fn range(text: &str) -> RangeRef {
    text.parse().unwrap()
}

fn numbers(rows: u32, columns: u32) -> Workbook {
    let mut workbook = Workbook::default();
    let sheet = workbook.active_sheet;
    let cells = &mut workbook.sheet_mut(sheet).unwrap().cells;
    for cell in RangeRef::new(CellRef::new(0, 0), CellRef::new(rows - 1, columns - 1)).cells() {
        cells.set_value(cell, &CellValue::Number(f64::from(cell.row)));
    }
    workbook
}

fn pages(host: &Host, workbook: &Workbook, ranges: &[&str]) -> Pages {
    let printed = PrintedSheet { sheet: workbook.active_sheet, ranges: ranges.iter().map(|text| range(text)).collect() };
    let (render, context) = (host.renderer.render_interface().clone(), TextContext::new().into());
    let (drawings, options) = (DrawingLayer::default(), PageOptions::default());
    Pages::new(render, context, drawings, workbook.clone(), CalculationEnvironment::default(), &[printed], options)
}

fn cells(pages: &Pages) -> Vec<String> {
    let text = |page: &SheetPage| match &page.content {
        PageContent::Cells(range) => range.to_string(),
        other => format!("{other:?}"),
    };
    pages.pages.iter().map(text).collect()
}

#[test]
fn a_worksheet_is_split_into_pages() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let host = Host::new();
    let mut workbook = numbers(60, 12);
    let sheet = workbook.active_sheet;
    host.even_columns(&mut workbook, sheet);
    // Letter with the usual margins has room for 45 rows of 20 pixels and 10 columns of 64.
    assert_eq!(cells(&pages(&host, &workbook, &[])), ["A1:J45", "A46:J60", "K1:L45", "K46:L60"]);
    workbook.change_page(sheet, |page| (page.over_then_down, page.row_breaks) = (true, vec![10])).unwrap();
    assert_eq!(cells(&pages(&host, &workbook, &[])), ["A1:J10", "K1:L10", "A11:J55", "K11:L55", "A56:J60", "K56:L60"]);
    workbook.change_page(sheet, |page| page.fit_to = Some((1, 0))).unwrap();
    let fitted = pages(&host, &workbook, &[]);
    assert_eq!((cells(&fitted), fitted.scale_of(0)), (vec!["A1:L51".to_owned(), "A52:L60".to_owned()], Some(0.88)));
    workbook.set_sheet_name(sheet, PRINT_AREA, &[range("B2:C3"), range("A5")]).unwrap();
    assert_eq!(cells(&pages(&host, &workbook, &[])), ["B2:C3", "A5"]);
    assert_eq!(cells(&pages(&host, &workbook, &["A:B"])), ["A1:B45", "A46:B60"]);
    assert!(cells(&pages(&host, &Workbook::default(), &[])).is_empty());
}

#[test]
fn titles_are_on_every_page() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let host = Host::new();
    let mut workbook = numbers(60, 3);
    let sheet = workbook.active_sheet;
    workbook.set_sheet_name(sheet, PRINT_TITLES, &[RangeRef::rows(0, 4)]).unwrap();
    workbook.change_page(sheet, |page| page.header_footer.odd_footer = "Page &P of &N".into()).unwrap();
    let pages = pages(&host, &workbook, &[]);
    assert_eq!(cells(&pages), ["A1:C45", "A46:C60"]);
    let bounds = |page: usize| {
        let render = host.renderer.render_interface();
        let mut canvas = SceneCanvas::new(&**render);
        pages.draw(page, &mut canvas);
        canvas.finish().bounds()
    };
    // 45 rows from the margin of 72, and the footer at the lower edge.
    assert!((bounds(0).y - 72.0).abs() < 8.0 && bounds(0).bottom() > 1000.0);
    assert!((bounds(1).y - 72.0).abs() < 8.0);
}

#[test]
fn comments_are_listed_at_the_end() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let host = Host::new();
    let mut workbook = numbers(3, 3);
    let sheet = workbook.active_sheet;
    host.even_columns(&mut workbook, sheet);
    let comments = Arc::make_mut(&mut workbook.sheet_mut(sheet).unwrap().comments);
    for row in 0..30 {
        let text = "a comment with some words\nin two lines".into();
        comments.insert(CellRef::new(row % 3, row), Comment { text, ..Comment::default() });
    }
    workbook.change_page(sheet, |page| page.comments = PrintComments::AtEnd).unwrap();
    assert_eq!(cells(&pages(&host, &workbook, &[])), ["A1:C3", "Comments(0..3)"]);
    assert_eq!(cells(&pages(&host, &workbook, &["A1:AD3"])).len(), 3 + 3);
}

fn planner(host: &Host) -> PagePlanner {
    PagePlanner::new(host.renderer.render_interface().clone(), TextContext::new().into())
}

#[test]
fn breaks_are_moved_by_hand() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let host = Host::new();
    let (planner, environment) = (planner(&host), CalculationEnvironment::default());
    let mut workbook = numbers(60, 12);
    let sheet = workbook.active_sheet;
    let rows = |workbook: &Workbook| {
        let breaks = planner.breaks(workbook, &environment, sheet);
        let rows: Vec<_> = breaks.areas[0].rows.iter().map(|band| (band.lines.clone(), band.is_manual)).collect();
        (rows, (breaks.scale * 100.0).round() as u32)
    };
    assert_eq!(rows(&workbook), (vec![(0..45, false), (45..60, false)], 100));
    let mut move_row = |line, to| {
        let edge = PageEdge::Break { is_rows: true, line };
        planner.move_edge(&mut workbook, &environment, sheet, edge, to).unwrap();
        rows(&workbook)
    };
    assert_eq!(move_row(45, 30), (vec![(0..30, false), (30..60, true)], 100));
    // The first page gets more rows than fit at 100 %.
    let (bands, scale) = move_row(30, 50);
    assert_eq!(bands, [(0..50, false), (50..60, true)]);
    assert!((88..=91).contains(&scale), "{scale}");
    // A break that is moved away is gone, and one that is not by hand only with a smaller scale.
    assert_eq!(move_row(50, 60), (vec![(0..50, false), (50..60, false)], scale));
    let (bands, smaller) = move_row(50, 99);
    assert_eq!(bands, [(0..60, false)]);
    assert!(smaller < scale);
    let side = PageEdge::Side { is_rows: false, is_end: true, area: 0 };
    planner.move_edge(&mut workbook, &environment, sheet, side, 3).unwrap();
    assert_eq!(workbook.print_areas(&environment, sheet), [range("A1:C60")]);
}

#[test]
fn pages_lie_beside_each_other() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let host = Host::new();
    let mut workbook = numbers(60, 12);
    let sheet = workbook.active_sheet;
    host.even_columns(&mut workbook, sheet);
    let sheet = workbook.sheet(sheet).unwrap();
    let grid = planner(&host).grid(&workbook, &CalculationEnvironment::default(), sheet.id).unwrap();
    assert_eq!((grid.used, &grid.rows[..3], &grid.columns[..3]), ((2, 2), &[0, 45, 90][..], &[0, 10, 20][..]));
    let plain = SheetLayout::new(sheet, host.cache.scale(&workbook, 1.0, 1.0));
    let layout = grid.place(&sheet.page, &plain);
    let (top, left) = ((sheet.page.margins[2] * INCH) as i64, (sheet.page.margins[0] * INCH) as i64);
    assert_eq!((layout.columns.start(0), layout.rows.start(0)), (24 + left, 24 + top));
    assert_eq!((layout.columns.start(10), layout.rows.start(45)), (24 * 2 + 816 + left, 24 * 2 + 1056 + top));
    assert_eq!(layout.columns.start(9), 24 + left + 9 * 64);
}
