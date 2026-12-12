//! ferroui-printing
//!
//! Printing for FerroUI, with one contract like the storage provider: an application prints
//! through the print provider of a top level ([`TopLevelPrintExtensions::print_provider`]) as it
//! opens files through its storage provider.
//!
//! - [`IPrintProvider`]: the printers and their [`PrintCapabilities`], the print and page setup
//!   dialogs, and printing a [`PrintJob`]. Each platform implements it with its print dialog and
//!   spooler; [`ManagedPrintProvider`] is the cross-platform version and the fallback, chosen for
//!   every top level by `use_managed_system_dialogs` (`ferroui-dialogs`) or
//!   [`PrintingAppBuilderExtensions::use_managed_print_provider`].
//! - [`PrintTicket`]: the settings of a job, shaped like WPF's: media size (ISO, JIS and North
//!   American names with their PWG names, or custom), orientation, margins, copies, collation,
//!   duplexing, color, resolution, page ranges, scaling and pages per sheet, validated against
//!   [`PrintCapabilities`].
//! - [`IPrintDocumentSource`]: what a job prints, page by page, as FerroUI visuals.
//!
//! Nothing of the framework depends on this crate: an application that does not print links
//! none of it, and the provider of a top level is created on first use.
//!
//! ```ignore
//! use ferroui_printing::{PrintJob, PrintSettings, TopLevelPrintExtensions};
//!
//! let provider = window.print_provider();
//! let job = PrintJob::new("Report", document, PrintSettings::default());
//! let result = provider.print_async(job).await;
//! ```
//!
//! The plan is docs/porting/printing.md.

mod i_print_provider;
mod managed_output;
mod managed_print_provider;
mod print_capabilities;
mod print_document_source;
mod print_job;
mod print_provider_extensions;
mod print_settings;
mod print_ticket;
mod printer_info;

pub use i_print_provider::{IPrintProvider, IPrintProviderFactory};
pub use managed_print_provider::ManagedPrintProvider;
pub use print_capabilities::{ConflictStatus, PrintCapabilities, PrintTicketSetting, ValidationResult};
pub use print_document_source::{IPrintDocumentSource, PageCount, PrintPage};
pub use print_job::{PrintError, PrintJob, PrintJobProgress, PrintJobResult, PrintJobStatus};
pub use print_provider_extensions::{PrintingAppBuilderExtensions, TopLevelPrintExtensions};
pub use print_settings::{PageSetupOptions, PrintDialogOptions, PrintSettings, PrintTaskOption};
pub use print_ticket::{
    inches_to_dips, millimeters_to_dips, Collation, Duplexing, OutputColor, PageMediaSize, PageMediaSizeName,
    PageOrientation, PageRange, PageRangeParseError, PageResolution, PageScaling, PrintTicket, DEFAULT_PAGE_MARGIN,
    DIPS_PER_INCH, DIPS_PER_MILLIMETER,
};
pub use printer_info::{PrinterInfo, PrinterStatus, SAVE_AS_PDF_PRINTER_ID};

#[cfg(test)]
mod tests;
