//! The tests of the report: the sample data, the split of the rows into pages, and the pages
//! the paginator lays out.

use crate::{
    describe, format_amount, sales_report, sample_sales, ReportPaginator, HEADER_ROW_HEIGHT, ROW_HEIGHT,
};
use ferroui_base::media::text_formatting::testing::TextTestScope;
use ferroui_base::{Ref, Size};
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Border, Control, DockPanel, Grid, StackPanel, TextBlock};
use ferroui_printing::{
    DocumentPaginator, IPrintDocumentSource, PageCount, PaginatorDocumentSource, PrintError, PrintJobResult, PrintTicket,
};

/// The text of a text block.
fn text_of(control: &Ref<Control>) -> String {
    control.cast::<TextBlock>().and_then(|text| text.text()).unwrap_or_default()
}

/// The parts of a composed page: the header, the footer and the table.
fn parts(page: &Ref<Control>) -> (Ref<Control>, Ref<Control>, Ref<StackPanel>) {
    let panel = page.cast::<DockPanel>().expect("a page composed by the template");
    let children = panel.children();
    let table = children.get(2).cast::<StackPanel>().expect("the table");
    (children.get(0), children.get(1), table)
}

/// The texts of a row of the table.
fn cells(row: &Ref<Control>) -> Vec<String> {
    let border = row.cast::<Border>().expect("a row");
    let grid = border.child().and_then(|child| child.cast::<Grid>()).expect("the cells");
    let children = grid.children();
    (0..children.count()).map(|index| text_of(&children.get(index))).collect()
}

#[test]
fn amounts_are_grouped_by_thousands() {
    assert_eq!("0.00", format_amount(0));
    assert_eq!("0.05", format_amount(5));
    assert_eq!("999.99", format_amount(99_999));
    assert_eq!("1,234.56", format_amount(123_456));
    assert_eq!("1,000,000.00", format_amount(100_000_000));
}

#[test]
fn the_sample_data_is_the_same_on_every_run() {
    let sales = sample_sales(50);
    assert_eq!(sales, sample_sales(50));
    assert!(sales.iter().all(|sale| (1..=4).contains(&sale.quarter) && sale.units >= 5));

    let report = sales_report(&sales);
    assert_eq!(50, report.rows.len());
    assert!(report.rows.iter().all(|row| row.len() == report.columns.len()));
    let totals = report.totals.expect("a totals row");
    assert_eq!(report.columns.len(), totals.len());
    let revenue: u64 = sales.iter().map(|sale| sale.revenue()).sum();
    assert_eq!(format_amount(revenue), totals[6]);
}

#[test]
fn rows_are_split_into_pages_with_the_totals_after_the_last_row() {
    assert_eq!(10, ReportPaginator::rows_per_page(HEADER_ROW_HEIGHT + 10.0 * ROW_HEIGHT + 5.0));
    // A body smaller than a row still takes one.
    assert_eq!(1, ReportPaginator::rows_per_page(10.0));

    assert_eq!(vec![0..4, 4..8, 8..11], ReportPaginator::page_rows(10, true, 4));
    assert_eq!(vec![0..4, 4..8], ReportPaginator::page_rows(8, false, 4));
    // An empty report is one page with the column headers.
    assert_eq!(vec![0..0], ReportPaginator::page_rows(0, false, 4));
}

#[test]
fn every_row_is_on_exactly_one_page_under_the_column_headers() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let _text = TextTestScope::new();
    let report = sales_report(&sample_sales(100));
    let paginator = ReportPaginator::new(report.clone());
    paginator.set_page_size(Size::new(500.0, 400.0));
    paginator.compute_page_count();

    assert!(paginator.is_page_count_valid());
    let count = paginator.page_count();
    assert!(count > 2, "100 rows need several pages, got {count}");

    let mut numbers = Vec::new();
    for page_number in 0..count {
        let page = paginator.composed_page(page_number).expect("a page");
        let (header, footer, table) = parts(&page);
        assert!(header.cast::<Border>().is_some(), "the header of page {page_number}");
        assert_eq!(format!("Page {} of {count}", page_number + 1), text_of(&footer));

        let rows = table.children();
        let headers: Vec<String> = report.columns.iter().map(|column| column.header.clone()).collect();
        assert_eq!(headers, cells(&rows.get(0)), "the column headers of page {page_number}");
        for index in 1..rows.count() {
            numbers.push(cells(&rows.get(index))[0].clone());
        }
    }
    // The rows in order, then the totals row, whose first cell is empty.
    let mut expected: Vec<String> = (1..=100).map(|number| number.to_string()).collect();
    expected.push(String::new());
    assert_eq!(expected, numbers);

    let last = parts(&paginator.composed_page(count - 1).expect("the last page")).2.children();
    assert_eq!("Total", cells(&last.get(last.count() - 1))[1]);
}

#[test]
fn the_pages_follow_the_printable_area_of_the_ticket() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let _text = TextTestScope::new();
    let paginator = ReportPaginator::new(sales_report(&sample_sales(100)));
    let source = PaginatorDocumentSource::new(paginator.clone());

    let ticket = PrintTicket::new();
    let PageCount::Final(count) = source.paginate(&ticket) else { panic!("the report paginates at once") };
    assert_eq!(count, paginator.page_count());
    assert_eq!(ticket.printable_area().size(), paginator.page_size());

    // A smaller page needs more pages.
    let page = source.get_preview_page(1, &ticket).expect("the first page");
    assert_eq!(ticket.page_size(), page.page_size);
    paginator.set_page_size(Size::new(ticket.printable_area().width, ticket.printable_area().height / 2.0));
    paginator.compute_page_count();
    assert!(paginator.page_count() > count);
}

#[test]
fn the_status_line_names_how_a_job_ended() {
    assert_eq!("Printed 1 page.", describe(&PrintJobResult::Submitted { page_count: 1 }));
    assert_eq!("Printed 4 pages.", describe(&PrintJobResult::Submitted { page_count: 4 }));
    assert_eq!("Nothing was printed.", describe(&PrintJobResult::Abandoned));
    assert!(describe(&PrintJobResult::Failed(PrintError::NoGpuDevice)).starts_with("The job failed: no GPU device"));
}
