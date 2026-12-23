//! print-report
//!
//! The PrintReport sample of FerroUI: a sales report printed with `ferroui-printing`. The report
//! is a table of 120 sales laid out on pages by a `DocumentPaginator` ([`ReportPaginator`]): as
//! many rows on each page as its body takes, the column headers repeated at the top of every
//! page, a totals row after the last row, and a page template with the title above a rule and
//! "Page n of m" below the body. The window shows the report in a `PrintPreview` and has the
//! commands a reporting application has: print through the print dialog of the window's print
//! provider, page setup, and print to PDF with the managed provider.
//!
//! ```text
//! cargo run -p print-report
//! FERROUI_SMOKE_EXIT_MS=3000 cargo run -p print-report
//! ```
//!
//! The report and its paginator are also the multi-page report of the Printing page of the
//! control catalog, which depends on the library without its desktop entry point
//! (`default-features = false`). The guide is docs/printing.md.

mod report;
mod window;

pub use report::{
    format_amount, report_template, sales_report, sample_sales, Report, ReportColumn, ReportPaginator, Sale,
    HEADER_ROW_HEIGHT, ROW_HEIGHT,
};
pub use window::{describe, main_window, JOB_NAME, SALE_COUNT};

#[cfg(test)]
mod tests;
