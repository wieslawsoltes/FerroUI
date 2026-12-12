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
//! - [`IPrintDocumentSource`]: what a job prints, page by page, as FerroUI visuals:
//!   - [`PrintDocument`], WinUI's document with its `Paginate`, `GetPreviewPage` and `AddPages`
//!     events, usable in XAML as `<PrintDocument>` with no XML prefix;
//!   - a [`DocumentPaginator`] (WPF's) through [`PaginatorDocumentSource`]: [`PrintVisual`] scales
//!     one visual onto a page or tiles it across pages, [`RichTextPaginator`] flows the text of a
//!     `RichTextBlock` across pages through `RichTextBlockOverflow`, with the headers, footers and
//!     page numbers of a [`PrintPageTemplate`].
//!
//!   Pages are laid out off screen in a [`PrintPageRoot`] at the printable size of the ticket,
//!   with the application's styles and resources.
//! - Page output: [`record_page`] keeps the drawing of a page as backend-neutral commands
//!   ([`RecordedPage`]: paths, text runs with their fonts, images, gradients, clips, opacity), the
//!   input of the vector writers; [`PageRasterizer`] renders a page with the active backend at
//!   the printer's resolution, in bands of bounded size.
//! - Print to PDF: [`PdfDocumentWriter`] writes recorded pages as PDF (vector paths, gradients,
//!   images, transparency, text with embedded subset fonts and ToUnicode maps); the
//!   [`ManagedPrintProvider`] saves it through the storage provider, [`print_to_pdf`] gives the
//!   bytes.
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

// The markup of other crates names the types of this crate by the name of the crate.
extern crate self as ferroui_printing;

mod document_paginator;
mod i_print_provider;
mod managed_output;
mod managed_print_provider;
mod page_rasterizer;
mod page_recording;
mod page_root;
mod page_template;
mod pdf;
mod print_capabilities;
mod print_document;
mod print_document_source;
mod print_job;
mod print_provider_extensions;
mod print_settings;
mod print_ticket;
mod print_visual;
mod printer_info;
mod register_types;
mod rich_text_paginator;
mod rust_paths;

pub use document_paginator::{DocumentPage, DocumentPaginator, PaginatorDocumentSource};
pub use i_print_provider::{IPrintProvider, IPrintProviderFactory};
pub use managed_output::print_to_pdf;
pub use managed_print_provider::ManagedPrintProvider;
pub use page_rasterizer::{plan_bands, BandRect, PageBand, PageRasterizer, RasterLimits};
pub use page_recording::{
    ellipse_path, page_content_transform, record_page, rounded_rect_path, PageBrush, PageClip, PageCommand,
    PageFont, PageGlyph, PageGlyphRun, PageGradientStop, PageGroup, PageImageData, PagePen, PageRecorder,
    RecordedPage,
};
pub use page_root::PrintPageRoot;
pub use page_template::{PageDecorationFactory, PrintPageInfo, PrintPageTemplate};
pub use pdf::{write_pdf_document, PdfDocumentWriter, PdfOptions};
pub use print_capabilities::{ConflictStatus, PrintCapabilities, PrintTicketSetting, ValidationResult};
pub use print_document::{
    AddPagesEventArgs, GetPreviewPageEventArgs, PaginateEventArgs, PreviewPageCountType, PrintDocument,
};
pub use print_document_source::{IPrintDocumentSource, PageCount, PrintPage};
pub use print_job::{PrintError, PrintJob, PrintJobProgress, PrintJobResult, PrintJobStatus};
pub use print_provider_extensions::{PrintingAppBuilderExtensions, TopLevelPrintExtensions};
pub use print_settings::{PageSetupOptions, PrintDialogOptions, PrintSettings, PrintTaskOption};
pub use print_ticket::{
    inches_to_dips, millimeters_to_dips, Collation, Duplexing, OutputColor, PageMediaSize, PageMediaSizeName,
    PageOrientation, PageRange, PageRangeParseError, PageResolution, PageScaling, PrintTicket, DEFAULT_PAGE_MARGIN,
    DIPS_PER_INCH, DIPS_PER_MILLIMETER,
};
pub use print_visual::{PrintVisual, PrintVisualMode, PrintVisualPresenter};
pub use printer_info::{PrinterInfo, PrinterStatus, SAVE_AS_PDF_PRINTER_ID};
pub use register_types::{register_types, ASSEMBLY};
pub use rich_text_paginator::{RichTextPaginator, MAX_RICH_TEXT_PAGES};

#[cfg(test)]
mod tests;
