//! `PrintSettings` (a printer and a ticket) and the options of the print and page setup dialogs.

use crate::print_ticket::PrintTicket;
use crate::printer_info::PrinterInfo;
use ferroui_base::platform::storage::{IStorageFile, IStorageFolder};
use std::fmt;
use std::rc::Rc;

/// What a print dialog returns and a print job prints with: the printer and the ticket.
#[derive(Clone, Default)]
pub struct PrintSettings {
    /// The printer; `None` for the default printer of the provider.
    pub printer: Option<PrinterInfo>,
    /// The settings of the job.
    pub ticket: PrintTicket,
    /// The file a virtual printer writes; `None` to ask for one with the storage provider of the
    /// top level when the job starts.
    pub output_file: Option<Rc<dyn IStorageFile>>,
    /// The folder the image printer writes its pages to; `None` to ask for one.
    pub output_folder: Option<Rc<dyn IStorageFolder>>,
}

impl fmt::Debug for PrintSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrintSettings")
            .field("printer", &self.printer)
            .field("ticket", &self.ticket)
            .field("output_file", &self.output_file.as_ref().map(|file| file.name()))
            .field("output_folder", &self.output_folder.as_ref().map(|folder| folder.name()))
            .finish()
    }
}

impl PrintSettings {
    /// Settings with a printer and a ticket.
    pub fn new(printer: Option<PrinterInfo>, ticket: PrintTicket) -> Self {
        Self { printer, ticket, output_file: None, output_folder: None }
    }

    /// The settings with the file a virtual printer writes.
    pub fn with_output_file(mut self, file: Rc<dyn IStorageFile>) -> Self {
        self.output_file = Some(file);
        self
    }

    /// The settings with the folder the image printer writes its pages to.
    pub fn with_output_folder(mut self, folder: Rc<dyn IStorageFolder>) -> Self {
        self.output_folder = Some(folder);
        self
    }

    /// Settings for the printer named `name` (its identifier or the name a dialog shows): what
    /// an application saves to print again without a dialog.
    pub fn for_printer_named(name: impl Into<String>, ticket: PrintTicket) -> Self {
        let name = name.into();
        Self::new(Some(PrinterInfo::new(name.clone(), name)), ticket)
    }

    /// The settings to save: the ticket in the Print Schema with the printer. The output file
    /// and folder are not saved.
    pub fn to_print_schema(&self) -> String {
        crate::print_schema::settings_to_print_schema(self)
    }

    /// Settings saved with [`to_print_schema`](Self::to_print_schema).
    pub fn from_print_schema(xml: &str) -> Result<Self, crate::PrintTicketParseError> {
        crate::print_schema::settings_from_print_schema(xml)
    }
}

/// An option a print dialog shows (WinUI's `StandardPrintTaskOptions`, as values).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PrintTaskOption {
    Copies,
    Collation,
    Orientation,
    MediaSize,
    Margins,
    Duplex,
    ColorMode,
    PrintQuality,
    CustomPageRanges,
    Scaling,
    PagesPerSheet,
}

impl PrintTaskOption {
    /// The options a dialog shows by default.
    pub fn defaults() -> Vec<PrintTaskOption> {
        vec![
            PrintTaskOption::Copies,
            PrintTaskOption::Orientation,
            PrintTaskOption::MediaSize,
            PrintTaskOption::CustomPageRanges,
            PrintTaskOption::ColorMode,
            PrintTaskOption::Duplex,
        ]
    }
}

/// The options of [`IPrintProvider::show_print_dialog_async`](crate::IPrintProvider::show_print_dialog_async).
#[derive(Clone)]
pub struct PrintDialogOptions {
    /// The title of the dialog; the provider's default when `None`.
    pub title: Option<String>,
    /// The name of the job, which a dialog shows and print to PDF suggests as the file name.
    pub job_name: String,
    /// The settings the dialog starts with.
    pub initial_settings: PrintSettings,
    /// The options the dialog shows (WinUI's `DisplayedOptions`); a platform dialog shows what
    /// it can of them.
    pub displayed_options: Vec<PrintTaskOption>,
    /// The number of pages of the document, when known: the dialog validates ranges against it.
    pub page_count: Option<usize>,
    /// The page the user is at, for a "current page" choice.
    pub current_page: Option<usize>,
    /// The document, which a dialog with a preview shows with the edited ticket.
    pub document: Option<Rc<dyn crate::IPrintDocumentSource>>,
}

impl fmt::Debug for PrintDialogOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrintDialogOptions")
            .field("title", &self.title)
            .field("job_name", &self.job_name)
            .field("initial_settings", &self.initial_settings)
            .field("displayed_options", &self.displayed_options)
            .field("page_count", &self.page_count)
            .field("current_page", &self.current_page)
            .field("has_document", &self.document.is_some())
            .finish()
    }
}

impl Default for PrintDialogOptions {
    fn default() -> Self {
        Self {
            title: None,
            job_name: String::new(),
            initial_settings: PrintSettings::default(),
            displayed_options: PrintTaskOption::defaults(),
            page_count: None,
            current_page: None,
            document: None,
        }
    }
}

impl PrintDialogOptions {
    /// Options with the defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The options with a job name.
    pub fn with_job_name(mut self, value: impl Into<String>) -> Self {
        self.job_name = value.into();
        self
    }

    /// The options with the settings the dialog starts with.
    pub fn with_initial_settings(mut self, value: PrintSettings) -> Self {
        self.initial_settings = value;
        self
    }

    /// The options with the document a dialog previews.
    pub fn with_document(mut self, value: Rc<dyn crate::IPrintDocumentSource>) -> Self {
        self.document = Some(value);
        self
    }
}

/// The options of [`IPrintProvider::show_page_setup_async`](crate::IPrintProvider::show_page_setup_async):
/// the media, the orientation and the margins.
#[derive(Clone, Debug, Default)]
pub struct PageSetupOptions {
    /// The title of the dialog; the provider's default when `None`.
    pub title: Option<String>,
    /// The printer the page is set up for; `None` for the default printer.
    pub printer: Option<PrinterInfo>,
    /// The ticket the dialog starts with.
    pub initial_ticket: PrintTicket,
}
