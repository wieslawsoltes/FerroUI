//! What the tests share: a document of plain pages, a fake print provider and a poll of futures
//! that complete at once.

use crate::{
    IPrintDocumentSource, IPrintProvider, PageCount, PageSetupOptions, PrintCapabilities, PrintDialogOptions,
    PrintJob, PrintJobResult, PrintPage, PrintSettings, PrintTicket, PrinterInfo,
};
use ferroui_base::input::LocalBoxFuture;
use ferroui_controls::Border;
use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// The value of a future that completes when it is first polled.
pub(crate) fn ready<T>(mut future: LocalBoxFuture<T>) -> T {
    let mut cx = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut cx) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the future is expected to be complete"),
    }
}

/// A document of `pages` empty pages that counts how it is asked.
pub(crate) struct PlainDocument {
    pub pages: usize,
    pub paginations: Cell<usize>,
    pub produced: Cell<usize>,
    /// Cancels this job after the page with this number has been produced.
    pub cancel_after: RefCell<Option<(PrintJob, usize)>>,
}

impl PlainDocument {
    pub(crate) fn new(pages: usize) -> Rc<Self> {
        Rc::new(Self { pages, paginations: Cell::new(0), produced: Cell::new(0), cancel_after: RefCell::new(None) })
    }

    fn page(&self, ticket: &PrintTicket) -> PrintPage {
        PrintPage::for_ticket(Border::new().upcast(), ticket)
    }
}

impl IPrintDocumentSource for PlainDocument {
    fn paginate(&self, _ticket: &PrintTicket) -> PageCount {
        self.paginations.set(self.paginations.get() + 1);
        PageCount::Final(self.pages)
    }

    fn get_preview_page(&self, page_number: usize, ticket: &PrintTicket) -> Option<PrintPage> {
        (page_number >= 1 && page_number <= self.pages).then(|| self.page(ticket))
    }

    fn add_pages(&self, ticket: &PrintTicket, add_page: &mut dyn FnMut(PrintPage) -> ControlFlow<()>) {
        for number in 1..=self.pages {
            self.produced.set(self.produced.get() + 1);
            if add_page(self.page(ticket)).is_break() {
                return;
            }
            if let Some((job, after)) = self.cancel_after.borrow().as_ref() {
                if *after == number {
                    job.cancel();
                }
            }
        }
    }
}

/// A print provider that prints by counting the pages.
pub(crate) struct FakePrintProvider {
    pub printed: RefCell<Vec<usize>>,
}

impl FakePrintProvider {
    pub(crate) fn new() -> Rc<Self> {
        Rc::new(Self { printed: RefCell::new(Vec::new()) })
    }
}

impl IPrintProvider for FakePrintProvider {
    fn can_print(&self) -> bool {
        true
    }

    fn can_show_print_dialog(&self) -> bool {
        true
    }

    fn get_printers_async(&self) -> LocalBoxFuture<std::io::Result<Vec<PrinterInfo>>> {
        Box::pin(std::future::ready(Ok(vec![PrinterInfo::new("fake", "Fake printer")])))
    }

    fn get_capabilities_async(&self, _printer: Option<&PrinterInfo>) -> LocalBoxFuture<std::io::Result<PrintCapabilities>> {
        Box::pin(std::future::ready(Ok(PrintCapabilities::default())))
    }

    fn show_print_dialog_async(&self, options: PrintDialogOptions) -> LocalBoxFuture<std::io::Result<Option<PrintSettings>>> {
        Box::pin(std::future::ready(Ok(Some(options.initial_settings))))
    }

    fn show_page_setup_async(&self, options: PageSetupOptions) -> LocalBoxFuture<std::io::Result<Option<PrintTicket>>> {
        Box::pin(std::future::ready(Ok(Some(options.initial_ticket))))
    }

    fn print_async(&self, job: PrintJob) -> LocalBoxFuture<PrintJobResult> {
        let ticket = job.settings().ticket;
        let mut printed = Vec::new();
        let result = match job.spool_pages(&ticket, |number, _| {
            printed.push(number);
            Ok(())
        }) {
            Ok(page_count) => PrintJobResult::Submitted { page_count },
            Err(result) => result,
        };
        *self.printed.borrow_mut() = printed;
        Box::pin(std::future::ready(job.complete(result)))
    }
}
