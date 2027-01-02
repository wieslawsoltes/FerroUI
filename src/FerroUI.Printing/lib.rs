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
//! - [`ManagedPrintDialog`]: the print and page setup dialogs FerroUI draws, over a
//!   [`PrintDialogModel`] that edits a ticket against the capabilities of the chosen printer,
//!   with a preview; the managed provider shows them in a window, or over the content of a top
//!   level that has no windows.
//! - Managed spooling ([`IPrintSpooler`]): the managed provider prints to the printers of the
//!   system; on Windows through the print spooler as XPS documents ([`XpsDocumentWriter`], with
//!   the ticket in the Print Schema, [`to_print_schema`]) or, for drivers that do not take XPS,
//!   through a printer device context with the pages drawn on the GPU; on macOS and Linux over
//!   IPP to the local CUPS server and the printers it has, driverless IPP Everywhere printers
//!   among them, as PDF or PWG raster drawn on the GPU.
//! - Silent printing and saved settings: a job prints without a dialog on the default printer
//!   or on a printer named in its settings ([`PrintSettings::for_printer_named`]); tickets and
//!   settings save to and load from the Print Schema ([`PrintTicket::to_print_schema`],
//!   [`PrintSettings::to_print_schema`]); the file printers (PDF, XPS, PNG images) and
//!   [`print_to_file`] work on every platform.
//! - [`PrintPreview`]: a document as it prints with a ticket, with zoom, page navigation, one
//!   or two pages or a grid, and thumbnails; [`render_page_image`] prints a page to an image.
//!
//! The control themes of [`PrintPreview`] are not part of the base themes: an application that
//! uses the control includes the styles of the crate for its theme,
//! `<StyleInclude Source="ferres://FerroUI.Printing/Themes/WinUI/WinUI.xaml" />`, or in code
//! `styles.add(PrintPreviewWinUITheme::new().as_style())` (Fluent and Simple alike).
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

// The compiled markup names the types of the crate by the name of the crate.
extern crate self as ferroui_printing;

// `compiled_xaml` (the compiled markup of the theme documents) and `compiled_markup` (the loader
// table of the crate and `register()`), which the build script generates.
ferroui_markup_xaml::include_compiled_xaml!();

#[cfg(any(test, feature = "document-assets"))]
mod assets;

mod dialog_host;
mod document_paginator;
mod i_print_provider;
mod ipp;
mod managed_output;
mod managed_print_dialog;
mod managed_print_provider;
mod markup;
mod page_rasterizer;
mod page_recording;
mod page_root;
mod page_template;
mod pdf;
mod print_capabilities;
mod print_document;
mod print_dialog_model;
mod print_document_source;
mod print_job;
mod print_preview;
mod print_schema;
mod print_provider_extensions;
mod print_settings;
mod print_ticket;
mod print_visual;
mod printer_info;
mod register_types;
mod rich_text_paginator;
mod rust_paths;
mod spooler;
mod themes;
mod windows_mapping;
#[cfg(windows)]
mod windows_spooler;
mod xps;

pub use document_paginator::{DocumentPage, DocumentPaginator, PaginatorDocumentSource};
pub use i_print_provider::{IPrintProvider, IPrintProviderFactory};
pub use managed_output::{page_png, print_to_file, print_to_pdf, print_to_pdf_with, PrintFileFormat};
pub use managed_print_dialog::{ManagedPrintDialog, MANAGED_PRINT_DIALOG_STRINGS};
pub use managed_print_provider::ManagedPrintProvider;
pub use page_rasterizer::{plan_bands, render_page_image, BandRect, PageBand, PageRasterizer, RasterLimits};
pub use page_recording::{
    ellipse_path, page_content_transform, record_page, rounded_rect_path, PageBrush, PageClip, PageCommand,
    PageFont, PageGlyph, PageGlyphRun, PageGradientStop, PageGroup, PageImageData, PagePen, PageRecorder,
    RecordedPage,
};
pub use page_root::PrintPageRoot;
pub use page_template::{PageDecorationFactory, PrintPageInfo, PrintPageTemplate};
pub use pdf::navigation::{PdfBookmark, PdfLink, PdfNavigation, PdfPlace, PdfTarget};
pub use pdf::structure::{PdfArea, PdfElement, PdfNode, PdfRole, PdfStructure};
pub use pdf::{write_pdf_document, PdfDocumentWriter, PdfOptions};
pub use print_capabilities::{ConflictStatus, PrintCapabilities, PrintTicketSetting, ValidationResult};
pub use print_document::{
    AddPagesEventArgs, GetPreviewPageEventArgs, PaginateEventArgs, PreviewPageCountType, PrintDocument,
};
pub use print_dialog_model::{PrintDialogError, PrintDialogModel, PrintPageRangeMode};
pub use print_document_source::{IPrintDocumentSource, PageCount, PrintPage};
pub use print_job::{PrintError, PrintJob, PrintJobProgress, PrintJobResult, PrintJobStatus};
pub use print_schema::{from_print_schema, to_print_schema, PrintTicketParseError};
pub use print_preview::{PrintPreview, PrintPreviewLayout, PrintPreviewPage, PrintPreviewZoomMode};
pub use print_provider_extensions::{PrintingAppBuilderExtensions, TopLevelPrintExtensions};
pub use print_settings::{PageSetupOptions, PrintDialogOptions, PrintSettings, PrintTaskOption};
pub use print_ticket::{
    inches_to_dips, millimeters_to_dips, Collation, Duplexing, OutputColor, PageMediaSize, PageMediaSizeName,
    PageOrientation, PageRange, PageRangeParseError, PageResolution, PageScaling, PrintTicket, DEFAULT_PAGE_MARGIN,
    DIPS_PER_INCH, DIPS_PER_MILLIMETER,
};
pub use print_visual::{PrintVisual, PrintVisualMode, PrintVisualPresenter};
pub use printer_info::{PrinterInfo, PrinterStatus, SAVE_AS_PDF_PRINTER_ID, SAVE_AS_PNG_PRINTER_ID, SAVE_AS_XPS_PRINTER_ID};
pub use register_types::{register_types, ASSEMBLY};
pub use rich_text_paginator::{RichTextPaginator, MAX_RICH_TEXT_PAGES};
pub use spooler::IPrintSpooler;
pub use themes::{PrintPreviewFluentTheme, PrintPreviewSimpleTheme, PrintPreviewWinUITheme};

pub use xps::{write_xps_document, XpsDocumentWriter, XpsOptions};

/// The `DEVMODE` fields of a print ticket, shared by the Windows spooler of the managed provider
/// and the native print provider of the Win32 platform crate (`ferroui-win32` with its feature
/// `printing`, docs/porting/printing.md, section 5.8), which reads the `DEVMODE` its dialogs
/// return back into a ticket. Plumbing for platform crates, not application API.
#[doc(hidden)]
pub mod devmode {
    pub use crate::windows_mapping::{
        devmode_settings, media_of_paper, DevModeSettings, DM_COLLATE, DM_COLOR, DM_COPIES, DM_DUPLEX, DM_ORIENTATION,
        DM_PAPERLENGTH, DM_PAPERSIZE, DM_PAPERWIDTH, DM_PRINTQUALITY, DM_YRESOLUTION,
    };
}

#[cfg(test)]
mod tests;
