//! The report of the sample: a table of sales laid out on pages, with a header and a footer on
//! each page and the column headers repeated on every page.

use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, FontWeight, IBrush, TextAlignment};
use ferroui_base::{Ref, Size, Thickness};
use ferroui_controls::{Border, ColumnDefinitions, Control, Dock, DockPanel, Grid, StackPanel, TextBlock};
use ferroui_printing::{
    DocumentPage, DocumentPaginator, PaginatorDocumentSource, PrintPageInfo, PrintPageRoot, PrintPageTemplate,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The height of a row of the table, in DIPs.
pub const ROW_HEIGHT: f64 = 22.0;

/// The height of the column headers of the table, in DIPs.
pub const HEADER_ROW_HEIGHT: f64 = 28.0;

/// A column of a [`Report`].
#[derive(Clone, Debug, PartialEq)]
pub struct ReportColumn {
    /// The text of the column header.
    pub header: String,
    /// The width of the column as a grid length: `"2*"`, `"*"`, `"80"`.
    pub width: String,
    /// The alignment of the cells.
    pub alignment: TextAlignment,
}

impl ReportColumn {
    /// A column.
    pub fn new(header: impl Into<String>, width: impl Into<String>, alignment: TextAlignment) -> Self {
        Self { header: header.into(), width: width.into(), alignment }
    }
}

/// A table report: a title, the columns, the rows and an optional totals row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// The title, in the header of every page.
    pub title: String,
    /// The line beside the title (a period, a date).
    pub subtitle: String,
    /// The columns.
    pub columns: Vec<ReportColumn>,
    /// The rows, one text per column.
    pub rows: Vec<Vec<String>>,
    /// The totals row, after the last row.
    pub totals: Option<Vec<String>>,
}

/// One sale of the sample data.
#[derive(Clone, Debug, PartialEq)]
pub struct Sale {
    pub region: &'static str,
    pub product: &'static str,
    pub quarter: u32,
    pub units: u32,
    /// The price of one unit, in cents.
    pub unit_price: u64,
}

impl Sale {
    /// The revenue of the sale, in cents.
    pub fn revenue(&self) -> u64 {
        u64::from(self.units) * self.unit_price
    }
}

const REGIONS: &[&str] = &["North", "South", "East", "West"];
const PRODUCTS: &[(&str, u64)] = &[
    ("Desk lamp", 3_450),
    ("Office chair", 18_900),
    ("Standing desk", 42_000),
    ("Monitor arm", 7_990),
    ("Keyboard", 5_490),
    ("Notebook pack", 1_299),
];

/// `count` sales of the sample data, the same on every run.
pub fn sample_sales(count: usize) -> Vec<Sale> {
    (0..count)
        .map(|index| {
            let (product, unit_price) = PRODUCTS[(index * 5 + index / 7) % PRODUCTS.len()];
            Sale {
                region: REGIONS[index % REGIONS.len()],
                product,
                quarter: (index / 3 % 4) as u32 + 1,
                units: ((index * 37 + 11) % 90) as u32 + 5,
                unit_price,
            }
        })
        .collect()
}

/// An amount in cents as text: `1,234.50`.
pub fn format_amount(cents: u64) -> String {
    let whole = (cents / 100).to_string();
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{grouped}.{:02}", cents % 100)
}

/// The sales report of `sales`.
pub fn sales_report(sales: &[Sale]) -> Report {
    let columns = vec![
        ReportColumn::new("#", "40", TextAlignment::Right),
        ReportColumn::new("Region", "*", TextAlignment::Left),
        ReportColumn::new("Product", "2*", TextAlignment::Left),
        ReportColumn::new("Quarter", "70", TextAlignment::Center),
        ReportColumn::new("Units", "70", TextAlignment::Right),
        ReportColumn::new("Unit price", "90", TextAlignment::Right),
        ReportColumn::new("Revenue", "110", TextAlignment::Right),
    ];
    let rows = sales
        .iter()
        .enumerate()
        .map(|(index, sale)| {
            vec![
                (index + 1).to_string(),
                sale.region.to_string(),
                sale.product.to_string(),
                format!("Q{}", sale.quarter),
                sale.units.to_string(),
                format_amount(sale.unit_price),
                format_amount(sale.revenue()),
            ]
        })
        .collect();
    let units: u64 = sales.iter().map(|sale| u64::from(sale.units)).sum();
    let revenue: u64 = sales.iter().map(Sale::revenue).sum();
    Report {
        title: "Sales report".to_string(),
        subtitle: "Fiscal year, all regions".to_string(),
        columns,
        rows,
        totals: Some(vec![
            String::new(),
            "Total".to_string(),
            String::new(),
            String::new(),
            units.to_string(),
            String::new(),
            format_amount(revenue),
        ]),
    }
}

fn brush(color: Color) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(color))
}

fn text(value: &str) -> Ref<TextBlock> {
    let block = TextBlock::new();
    block.set_text(Some(value));
    block
}

/// The page template of a report: the title and the subtitle above a rule, the page number
/// below the body.
pub fn report_template(report: &Report) -> PrintPageTemplate {
    let (title, subtitle) = (report.title.clone(), report.subtitle.clone());
    PrintPageTemplate::new()
        .with_spacing(10.0)
        .with_header(move |_| {
            let panel = DockPanel::new();
            let right = text(&subtitle);
            right.set_vertical_alignment(VerticalAlignment::Bottom);
            DockPanel::set_dock(&right, Dock::Right);
            panel.children().add(right);
            let left = text(&title);
            left.set_font_size(18.0);
            left.set_font_weight(FontWeight::SemiBold);
            panel.children().add(left);
            let rule = Border::new();
            rule.set_border_brush(Some(brush(Color::from_rgb(0x60, 0x60, 0x60))));
            rule.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));
            rule.set_padding(Thickness::new(0.0, 0.0, 0.0, 4.0));
            rule.set_child(panel);
            rule.upcast()
        })
        .with_footer(|info| {
            let footer = text(&PrintPageTemplate::page_number_text(info));
            footer.set_horizontal_alignment(HorizontalAlignment::Center);
            footer.set_font_size(10.0);
            footer.upcast()
        })
}

/// One laid out page: its root and the page composed by the template.
struct ReportPage {
    root: Ref<PrintPageRoot>,
    /// Read by the tests.
    #[cfg_attr(not(test), allow(dead_code))]
    page: Ref<Control>,
}

/// The pages of a [`Report`] (WPF's `DocumentPaginator`): as many rows on each page as its body
/// takes, the column headers at the top of every page, the totals row after the last row, and
/// the header and the footer of the template, with "Page n of m" once the count is known.
pub struct ReportPaginator {
    report: Report,
    template: PrintPageTemplate,
    page_size: Cell<Size>,
    pages: RefCell<Vec<ReportPage>>,
    complete: Cell<bool>,
}

impl ReportPaginator {
    /// The paginator of `report` with [`report_template`].
    pub fn new(report: Report) -> Rc<Self> {
        let template = report_template(&report);
        Self::with_template(report, template)
    }

    /// The paginator of `report` with the header and the footer of `template`.
    pub fn with_template(report: Report, template: PrintPageTemplate) -> Rc<Self> {
        Rc::new(Self {
            report,
            template,
            page_size: Cell::new(Size::new(0.0, 0.0)),
            pages: RefCell::new(Vec::new()),
            complete: Cell::new(false),
        })
    }

    /// The document source of `report`: what a preview shows and a job prints.
    pub fn document(report: Report) -> Rc<PaginatorDocumentSource> {
        PaginatorDocumentSource::new(Self::new(report))
    }

    /// The report.
    pub fn report(&self) -> &Report {
        &self.report
    }

    /// The rows on each page for a body of `body_height` DIPs: at least one.
    pub fn rows_per_page(body_height: f64) -> usize {
        (((body_height - HEADER_ROW_HEIGHT) / ROW_HEIGHT).floor().max(1.0)) as usize
    }

    /// The rows of each page (indices into the rows, with the totals row as the index after the
    /// last row), `per_page` rows to a page.
    pub fn page_rows(row_count: usize, has_totals: bool, per_page: usize) -> Vec<std::ops::Range<usize>> {
        let total = row_count + usize::from(has_totals);
        let per_page = per_page.max(1);
        (0..total.div_ceil(per_page).max(1)).map(|page| page * per_page..((page + 1) * per_page).min(total)).collect()
    }

    fn reset(&self) {
        let pages = std::mem::take(&mut *self.pages.borrow_mut());
        for page in &pages {
            page.root.set_child(None::<Ref<Control>>);
        }
        self.complete.set(false);
    }

    /// The height the template leaves for the body on a page of `size`.
    fn body_height(&self, size: Size) -> f64 {
        if !self.template.has_decorations() {
            return size.height;
        }
        let body = Border::new();
        let page = self.template.compose(body.clone().upcast(), &PrintPageInfo { page_number: 1, page_count: None });
        let root = PrintPageRoot::with_content(page, size);
        let height = body.bounds().height;
        root.set_child(None::<Ref<Control>>);
        height
    }

    /// Lays out every page, once per page size.
    fn paginate(&self) {
        if self.complete.get() {
            return;
        }
        let size = self.page_size.get();
        if !(size.width > 0.0 && size.height > 0.0 && size.width.is_finite() && size.height.is_finite()) {
            self.complete.set(true);
            return;
        }
        let per_page = Self::rows_per_page(self.body_height(size));
        let ranges = Self::page_rows(self.report.rows.len(), self.report.totals.is_some(), per_page);
        let page_count = Some(ranges.len());
        let mut pages = Vec::with_capacity(ranges.len());
        for (index, range) in ranges.into_iter().enumerate() {
            let info = PrintPageInfo { page_number: index + 1, page_count };
            let page = self.template.compose(self.table(range).upcast(), &info);
            let root = PrintPageRoot::with_content(page.clone(), size);
            pages.push(ReportPage { root, page });
        }
        *self.pages.borrow_mut() = pages;
        self.complete.set(true);
    }

    /// The table of the rows in `range`: the column headers, then the rows.
    fn table(&self, range: std::ops::Range<usize>) -> Ref<StackPanel> {
        let table = StackPanel::new();
        let headers: Vec<String> = self.report.columns.iter().map(|column| column.header.clone()).collect();
        table.children().add(self.row(&headers, HEADER_ROW_HEIGHT, Some(Color::from_rgb(0xE6, 0xE6, 0xE6)), true));
        for index in range {
            let (cells, background, bold) = match self.report.rows.get(index) {
                Some(cells) => (cells, (index % 2 == 1).then(|| Color::from_rgb(0xF5, 0xF5, 0xF5)), false),
                None => match &self.report.totals {
                    Some(totals) => (totals, None, true),
                    None => continue,
                },
            };
            let row = self.row(cells, ROW_HEIGHT, background, bold);
            if bold {
                row.set_border_brush(Some(brush(Color::from_rgb(0x60, 0x60, 0x60))));
                row.set_border_thickness(Thickness::new(0.0, 1.0, 0.0, 0.0));
            }
            table.children().add(row);
        }
        table
    }

    /// One row of the table: a cell for each column.
    fn row(&self, cells: &[String], height: f64, background: Option<Color>, bold: bool) -> Ref<Border> {
        let grid = Grid::new();
        let widths: Vec<&str> = self.report.columns.iter().map(|column| column.width.as_str()).collect();
        grid.set_column_definitions(ColumnDefinitions::parse(&widths.join(",")).expect("the widths of the columns"));
        for (index, column) in self.report.columns.iter().enumerate() {
            let cell = text(cells.get(index).map_or("", String::as_str));
            cell.set_text_alignment(column.alignment);
            cell.set_vertical_alignment(VerticalAlignment::Center);
            cell.set_margin(Thickness::new(4.0, 0.0, 4.0, 0.0));
            cell.set_font_size(11.0);
            if bold {
                cell.set_font_weight(FontWeight::SemiBold);
            }
            Grid::set_column(&cell, index as i32);
            grid.children().add(cell);
        }
        let row = Border::new();
        row.set_height(height);
        if let Some(color) = background {
            row.set_background(Some(brush(color)));
        }
        row.set_child(grid);
        row
    }
}

impl DocumentPaginator for ReportPaginator {
    fn is_page_count_valid(&self) -> bool {
        self.complete.get()
    }

    fn page_count(&self) -> usize {
        self.pages.borrow().len()
    }

    fn page_size(&self) -> Size {
        self.page_size.get()
    }

    fn set_page_size(&self, size: Size) {
        if self.page_size.get() != size {
            self.reset();
            self.page_size.set(size);
        }
    }

    fn get_page(&self, page_number: usize) -> Option<DocumentPage> {
        self.paginate();
        let size = self.page_size.get();
        self.pages.borrow().get(page_number).map(|page| DocumentPage::new(page.root.clone().upcast(), size))
    }

    fn compute_page_count(&self) {
        self.paginate();
    }
}

impl Drop for ReportPaginator {
    fn drop(&mut self) {
        self.reset();
    }
}

/// The composed page of a laid out page, for the tests.
#[cfg(test)]
impl ReportPaginator {
    pub(crate) fn composed_page(&self, page_number: usize) -> Option<Ref<Control>> {
        self.pages.borrow().get(page_number).map(|page| page.page.clone())
    }
}
