//! Printing in the browser (#1892, feature `printing`): the print provider of the browser top
//! level, which prints with the browser's print dialog through a print-only document of SVG pages
//! (`window.print()`), and print to PDF as a download.
//!
//! The feature links `ferroui-printing`: an application that prints in the browser enables it,
//! and one that does not links none of printing.

mod browser_print_provider;
mod svg_page;

pub use browser_print_provider::{BrowserPrintProvider, BROWSER_PRINTER_ID};
