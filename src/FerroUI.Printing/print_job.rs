//! `PrintJob`: one document printed with one set of settings, with its progress, its cancellation
//! and its result (WinUI's `PrintTask` with its `Progressing` and `Completed` events).

use crate::print_document_source::{IPrintDocumentSource, PrintPage};
use crate::print_settings::PrintSettings;
use crate::print_ticket::PrintTicket;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::utilities::HandlerList;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::ops::ControlFlow;
use std::rc::{Rc, Weak};

/// Where a job is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PrintJobStatus {
    /// Created, not started.
    #[default]
    Created,
    /// The pages are being produced and spooled.
    Spooling,
    /// Done: see the result.
    Completed,
}

/// The progress of a job: pages spooled out of the pages to spool (WinUI's
/// `PrintTaskProgressingEventArgs.DocumentPageCount`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PrintJobProgress {
    /// The pages spooled so far.
    pub pages_spooled: usize,
    /// The pages the job prints, when known.
    pub page_count: Option<usize>,
}

/// Why a job failed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PrintError {
    /// The provider cannot print (no printer, no spooler).
    NotSupported(String),
    /// The printer was not found or cannot take the job.
    Printer(String),
    /// Writing the output (a file, a spool stream) failed.
    Io(String),
    /// The document produced no page or a page that cannot be printed.
    Document(String),
    /// A raster page needs a GPU and the host has no graphics device (a headless host) or lost
    /// it: pages are never rasterized on the CPU. A target that takes PDF prints without one.
    NoGpuDevice,
}

impl fmt::Display for PrintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrintError::NotSupported(message) => write!(f, "printing is not supported: {message}"),
            PrintError::Printer(message) => write!(f, "the printer cannot print the job: {message}"),
            PrintError::Io(message) => write!(f, "the output could not be written: {message}"),
            PrintError::Document(message) => write!(f, "the document could not be printed: {message}"),
            PrintError::NoGpuDevice => f.write_str(
                "no GPU device to render raster pages on (pages are not rasterized on the CPU; print to PDF needs none)",
            ),
        }
    }
}

impl std::error::Error for PrintError {}

impl From<std::io::Error> for PrintError {
    fn from(error: std::io::Error) -> Self {
        PrintError::Io(error.to_string())
    }
}

/// How a job ended (WinUI's `PrintTaskCompletion`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrintJobResult {
    /// Every page was handed to the printer or written.
    Submitted {
        /// The pages printed, one copy.
        page_count: usize,
    },
    /// The user or the application canceled the job.
    Canceled,
    /// The job was dropped before it printed anything: the user closed the dialog or picked no
    /// file.
    Abandoned,
    /// The job failed.
    Failed(PrintError),
}

impl PrintJobResult {
    /// Whether the job printed.
    pub fn is_submitted(&self) -> bool {
        matches!(self, PrintJobResult::Submitted { .. })
    }
}

struct PrintJobInner {
    name: String,
    document: Rc<dyn IPrintDocumentSource>,
    settings: RefCell<PrintSettings>,
    status: Cell<PrintJobStatus>,
    progress: Cell<PrintJobProgress>,
    cancellation_requested: Cell<bool>,
    result: RefCell<Option<PrintJobResult>>,
    progress_handlers: HandlerList<dyn Fn(&PrintJobProgress)>,
    completed_handlers: HandlerList<dyn Fn(&PrintJobResult)>,
}

/// A print job: a document, the settings it prints with, and its progress, cancellation and
/// result. A handle: clones are the same job.
///
/// An application creates the job and hands it to
/// [`IPrintProvider::print_async`](crate::IPrintProvider::print_async); the provider produces the
/// pages with [`spool_pages`](Self::spool_pages), which reports progress and stops at a
/// cancellation, and completes the job. Handlers of
/// [`progress_changed`](Self::progress_changed) and [`completed`](Self::completed) run on the UI
/// thread.
#[derive(Clone)]
pub struct PrintJob(Rc<PrintJobInner>);

impl fmt::Debug for PrintJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrintJob")
            .field("name", &self.0.name)
            .field("status", &self.0.status.get())
            .field("progress", &self.0.progress.get())
            .finish()
    }
}

impl PartialEq for PrintJob {
    /// Jobs compare by identity.
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl PrintJob {
    /// A job that prints `document` with `settings`; `name` is what the print queue and print
    /// to PDF show.
    pub fn new(name: impl Into<String>, document: Rc<dyn IPrintDocumentSource>, settings: PrintSettings) -> Self {
        PrintJob(Rc::new(PrintJobInner {
            name: name.into(),
            document,
            settings: RefCell::new(settings),
            status: Cell::new(PrintJobStatus::Created),
            progress: Cell::new(PrintJobProgress::default()),
            cancellation_requested: Cell::new(false),
            result: RefCell::new(None),
            progress_handlers: HandlerList::new(),
            completed_handlers: HandlerList::new(),
        }))
    }

    /// The name of the job.
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// The document the job prints.
    pub fn document(&self) -> &Rc<dyn IPrintDocumentSource> {
        &self.0.document
    }

    /// The settings the job prints with.
    pub fn settings(&self) -> PrintSettings {
        self.0.settings.borrow().clone()
    }

    /// Replaces the settings: a provider stores the validated ticket and the chosen file.
    pub fn set_settings(&self, settings: PrintSettings) {
        *self.0.settings.borrow_mut() = settings;
    }

    /// Where the job is.
    pub fn status(&self) -> PrintJobStatus {
        self.0.status.get()
    }

    /// The progress so far.
    pub fn progress(&self) -> PrintJobProgress {
        self.0.progress.get()
    }

    /// The result, once the job has completed.
    pub fn result(&self) -> Option<PrintJobResult> {
        self.0.result.borrow().clone()
    }

    /// Asks the job to stop: the provider stops at the next page and completes it as canceled.
    /// A job that has completed is not changed.
    pub fn cancel(&self) {
        self.0.cancellation_requested.set(true);
    }

    /// Whether [`cancel`](Self::cancel) was called.
    pub fn is_cancellation_requested(&self) -> bool {
        self.0.cancellation_requested.get()
    }

    /// Raised when a page has been spooled. Dropping the guard removes the handler.
    pub fn progress_changed(&self, handler: impl Fn(&PrintJobProgress) + 'static) -> Subscription {
        let token = self.0.progress_handlers.add(Rc::new(handler));
        let weak: Weak<PrintJobInner> = Rc::downgrade(&self.0);
        Subscription::new(Disposable::create(move || {
            if let Some(inner) = weak.upgrade() {
                inner.progress_handlers.remove(token);
            }
        }))
    }

    /// Raised once, when the job completes. Dropping the guard removes the handler.
    pub fn completed(&self, handler: impl Fn(&PrintJobResult) + 'static) -> Subscription {
        let token = self.0.completed_handlers.add(Rc::new(handler));
        let weak: Weak<PrintJobInner> = Rc::downgrade(&self.0);
        Subscription::new(Disposable::create(move || {
            if let Some(inner) = weak.upgrade() {
                inner.completed_handlers.remove(token);
            }
        }))
    }

    /// Reports progress: for providers that spool pages themselves.
    pub fn report_progress(&self, progress: PrintJobProgress) {
        if self.status() == PrintJobStatus::Completed {
            return;
        }
        self.0.status.set(PrintJobStatus::Spooling);
        self.0.progress.set(progress);
        for (_, handler) in self.0.progress_handlers.snapshot().iter() {
            handler(&progress);
        }
    }

    /// Completes the job with `result` and returns it; a job completes once (a second result is
    /// ignored and the first one returned). A job asked to cancel that would complete as
    /// submitted completes as submitted: its pages were spooled.
    pub fn complete(&self, result: PrintJobResult) -> PrintJobResult {
        if let Some(result) = self.result() {
            return result;
        }
        *self.0.result.borrow_mut() = Some(result.clone());
        self.0.status.set(PrintJobStatus::Completed);
        for (_, handler) in self.0.completed_handlers.snapshot().iter() {
            handler(&result);
        }
        result
    }

    /// Produces the pages of the job for `ticket` and hands the selected ones (its page ranges)
    /// to `spool` with their page numbers, reporting progress after each page and stopping at a
    /// cancellation: the loop of a provider. The copies are left to the provider (a printer
    /// makes them, [`PrintTicket::output_sequence`] gives their order otherwise).
    ///
    /// Returns the number of pages spooled, or how the job ended early: canceled, or failed by
    /// `spool` or with a document that has no selected page. The job is not completed.
    pub fn spool_pages(
        &self,
        ticket: &PrintTicket,
        mut spool: impl FnMut(usize, &PrintPage) -> Result<(), PrintError>,
    ) -> Result<usize, PrintJobResult> {
        if self.is_cancellation_requested() {
            return Err(PrintJobResult::Canceled);
        }
        let count = self.0.document.paginate(ticket);
        let selected = if count.is_final() { Some(ticket.selected_pages(count.count()).len()) } else { None };
        self.report_progress(PrintJobProgress { pages_spooled: 0, page_count: selected });

        let mut page_number = 0usize;
        let mut spooled = 0usize;
        let mut failure: Option<PrintJobResult> = None;
        self.0.document.add_pages(ticket, &mut |page| {
            page_number += 1;
            if self.is_cancellation_requested() {
                failure = Some(PrintJobResult::Canceled);
                return ControlFlow::Break(());
            }
            if !ticket.includes_page(page_number) {
                return ControlFlow::Continue(());
            }
            if let Err(error) = spool(page_number, &page) {
                failure = Some(PrintJobResult::Failed(error));
                return ControlFlow::Break(());
            }
            spooled += 1;
            self.report_progress(PrintJobProgress { pages_spooled: spooled, page_count: selected });
            ControlFlow::Continue(())
        });

        if let Some(failure) = failure {
            return Err(failure);
        }
        if self.is_cancellation_requested() {
            return Err(PrintJobResult::Canceled);
        }
        if spooled == 0 {
            return Err(PrintJobResult::Failed(PrintError::Document("no page of the document was selected".to_string())));
        }
        Ok(spooled)
    }
}
