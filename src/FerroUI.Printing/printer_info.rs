//! `PrinterInfo`: a printer a print provider found (WPF's `PrintQueue`, as a description).

/// The state of a printer, as far as the platform reports it (WPF's `PrintQueueStatus`, reduced
/// to what every platform can tell).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PrinterStatus {
    /// The platform does not report the state.
    #[default]
    Unknown,
    /// Ready for a job.
    Idle,
    /// Printing a job.
    Printing,
    /// Paused by its owner.
    Paused,
    /// Not reachable.
    Offline,
    /// Needs attention (out of paper, a jam, an open cover).
    Error,
}

/// A printer: what a print provider tells about it, and the identifier it knows it by again.
///
/// A virtual printer writes a file rather than paper (print to PDF, the platform's PDF or XPS
/// writers).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PrinterInfo {
    /// The identifier the provider finds the printer by: a queue name, a CUPS destination, an
    /// IPP URI.
    pub id: String,
    /// The name a print dialog shows.
    pub display_name: String,
    /// The make and model, if known.
    pub model: Option<String>,
    /// Where the printer is, as its owner described it.
    pub location: Option<String>,
    /// A description its owner gave it.
    pub comment: Option<String>,
    /// Whether it is the default printer of the system or the user.
    pub is_default: bool,
    /// Whether it writes a file rather than paper.
    pub is_virtual: bool,
    /// Its state.
    pub status: PrinterStatus,
}

/// The identifier of the printer that saves PDF files through the storage provider.
pub const SAVE_AS_PDF_PRINTER_ID: &str = "ferroui:save-as-pdf";

/// The identifier of the printer that saves XPS documents through the storage provider.
pub const SAVE_AS_XPS_PRINTER_ID: &str = "ferroui:save-as-xps";

/// The identifier of the printer that saves the pages as PNG images through the storage
/// provider.
pub const SAVE_AS_PNG_PRINTER_ID: &str = "ferroui:save-as-png";

impl PrinterInfo {
    /// A printer with an identifier and the name a dialog shows.
    pub fn new(id: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self { id: id.into(), display_name: display_name.into(), ..Self::default() }
    }

    /// The virtual printer that saves the document as a PDF file through the storage provider
    /// of the top level.
    pub fn save_as_pdf() -> Self {
        Self {
            id: SAVE_AS_PDF_PRINTER_ID.to_string(),
            display_name: "Save as PDF".to_string(),
            model: None,
            location: None,
            comment: None,
            is_default: false,
            is_virtual: true,
            status: PrinterStatus::Idle,
        }
    }

    /// Whether the printer is the one that saves PDF files through the storage provider.
    pub fn is_save_as_pdf(&self) -> bool {
        self.id == SAVE_AS_PDF_PRINTER_ID
    }

    /// The virtual printer that saves the document as an XPS document.
    pub fn save_as_xps() -> Self {
        Self { id: SAVE_AS_XPS_PRINTER_ID.to_string(), display_name: "Save as XPS".to_string(), ..Self::save_as_pdf() }
    }

    /// The virtual printer that saves the pages as PNG images, one file a page, in a folder.
    pub fn save_as_png() -> Self {
        Self { id: SAVE_AS_PNG_PRINTER_ID.to_string(), display_name: "Save as images".to_string(), ..Self::save_as_pdf() }
    }

    /// Whether the printer is one of the file printers of FerroUI (PDF, XPS, PNG images).
    pub fn is_file_printer(&self) -> bool {
        matches!(self.id.as_str(), SAVE_AS_PDF_PRINTER_ID | SAVE_AS_XPS_PRINTER_ID | SAVE_AS_PNG_PRINTER_ID)
    }
}
