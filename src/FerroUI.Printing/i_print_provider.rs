//! `IPrintProvider`: the print service of a top level, as `IStorageProvider` is its file service.

use crate::print_capabilities::PrintCapabilities;
use crate::print_job::{PrintJob, PrintJobResult};
use crate::print_settings::{PageSetupOptions, PrintDialogOptions, PrintSettings};
use crate::print_ticket::PrintTicket;
use crate::printer_info::PrinterInfo;
use ferroui_base::input::LocalBoxFuture;
use ferroui_base::Ref;
use ferroui_controls::TopLevel;
use std::rc::Rc;

/// The print service of a top level: its printers and their capabilities, the print and page
/// setup dialogs, and printing a job.
///
/// Each platform implements it with its print dialog and spooler; [`ManagedPrintProvider`] is the
/// cross-platform version and the fallback. An application gets the provider of a top level
/// with [`TopLevelPrintExtensions::print_provider`].
///
/// [`ManagedPrintProvider`]: crate::ManagedPrintProvider
/// [`TopLevelPrintExtensions::print_provider`]: crate::TopLevelPrintExtensions::print_provider
pub trait IPrintProvider {
    /// Whether the provider can print a job.
    fn can_print(&self) -> bool;

    /// Whether the provider can show a print dialog.
    fn can_show_print_dialog(&self) -> bool;

    /// Whether the provider can show a page setup dialog.
    fn can_show_page_setup(&self) -> bool {
        self.can_show_print_dialog()
    }

    /// The printers the provider can print to. A platform whose dialog chooses the printer
    /// without telling the application (iOS, Android, the browser) gives none.
    fn get_printers_async(&self) -> LocalBoxFuture<std::io::Result<Vec<PrinterInfo>>>;

    /// The capabilities of a printer; for `None`, of the default printer.
    fn get_capabilities_async(&self, printer: Option<&PrinterInfo>) -> LocalBoxFuture<std::io::Result<PrintCapabilities>>;

    /// Shows the print dialog. Resolves to the settings the user chose, or `None` when the user
    /// canceled it.
    fn show_print_dialog_async(&self, options: PrintDialogOptions) -> LocalBoxFuture<std::io::Result<Option<PrintSettings>>>;

    /// Shows the page setup dialog: media, orientation and margins. Resolves to the ticket the
    /// user chose, or `None` when the user canceled it.
    fn show_page_setup_async(&self, options: PageSetupOptions) -> LocalBoxFuture<std::io::Result<Option<PrintTicket>>>;

    /// Prints a job and resolves to how it ended; the job reports its progress meanwhile and
    /// completes with the same result.
    fn print_async(&self, job: PrintJob) -> LocalBoxFuture<PrintJobResult>;
}

/// The factory of the print providers of top levels: registered in the locator, it takes
/// precedence over the platform's provider (as `IStorageProviderFactory` for files).
pub trait IPrintProviderFactory {
    /// Creates the print provider of a top level.
    fn create_provider(&self, top_level: &Ref<TopLevel>) -> Rc<dyn IPrintProvider>;
}
