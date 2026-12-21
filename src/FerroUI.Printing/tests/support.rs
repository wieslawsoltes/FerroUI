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

/// A file in memory that a print job writes to.
pub(crate) struct MemoryFile {
    pub name: String,
    pub bytes: Rc<RefCell<Vec<u8>>>,
}

impl MemoryFile {
    pub(crate) fn new(name: &str) -> Rc<Self> {
        Rc::new(Self { name: name.to_string(), bytes: Rc::new(RefCell::new(Vec::new())) })
    }
}

/// Writes into the bytes of a [`MemoryFile`], replacing them.
struct MemoryWriter(Rc<RefCell<Vec<u8>>>);

impl std::io::Write for MemoryWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl ferroui_base::reactive::IDisposable for MemoryFile {
    fn dispose(&self) {}
}

impl ferroui_base::platform::storage::IStorageItem for MemoryFile {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn path(&self) -> ferroui_base::utilities::UriRef {
        ferroui_base::utilities::UriRef::parse(&format!("file:///{}", self.name)).expect("a file URI")
    }

    fn get_basic_properties_async(&self) -> LocalBoxFuture<ferroui_base::platform::storage::StorageItemProperties> {
        Box::pin(std::future::ready(ferroui_base::platform::storage::StorageItemProperties::default()))
    }

    fn can_bookmark(&self) -> bool {
        false
    }

    fn save_bookmark_async(&self) -> LocalBoxFuture<Option<String>> {
        Box::pin(std::future::ready(None))
    }

    fn get_parent_async(&self) -> LocalBoxFuture<Option<Rc<dyn ferroui_base::platform::storage::IStorageFolder>>> {
        Box::pin(std::future::ready(None))
    }

    fn delete_async(&self) -> LocalBoxFuture<std::io::Result<()>> {
        Box::pin(std::future::ready(Ok(())))
    }

    fn move_async(
        &self,
        _destination: Rc<dyn ferroui_base::platform::storage::IStorageFolder>,
    ) -> LocalBoxFuture<std::io::Result<Option<Rc<dyn ferroui_base::platform::storage::IStorageItem>>>> {
        Box::pin(std::future::ready(Ok(None)))
    }
}

impl ferroui_base::platform::storage::IStorageFile for MemoryFile {
    fn open_read_async(&self) -> LocalBoxFuture<std::io::Result<Box<dyn std::io::Read>>> {
        let bytes = self.bytes.borrow().clone();
        Box::pin(std::future::ready(Ok(Box::new(std::io::Cursor::new(bytes)) as Box<dyn std::io::Read>)))
    }

    fn open_write_async(&self) -> LocalBoxFuture<std::io::Result<Box<dyn std::io::Write>>> {
        self.bytes.borrow_mut().clear();
        let writer: Box<dyn std::io::Write> = Box::new(MemoryWriter(self.bytes.clone()));
        Box::pin(std::future::ready(Ok(writer)))
    }
}

/// A folder in memory that a print job writes images to.
pub(crate) struct MemoryFolder {
    pub files: RefCell<Vec<Rc<MemoryFile>>>,
}

impl MemoryFolder {
    pub(crate) fn new() -> Rc<Self> {
        Rc::new(Self { files: RefCell::new(Vec::new()) })
    }
}

impl ferroui_base::reactive::IDisposable for MemoryFolder {
    fn dispose(&self) {}
}

impl ferroui_base::platform::storage::IStorageItem for MemoryFolder {
    fn name(&self) -> String {
        "Pages".to_string()
    }

    fn path(&self) -> ferroui_base::utilities::UriRef {
        ferroui_base::utilities::UriRef::parse("file:///Pages/").expect("a folder URI")
    }

    fn get_basic_properties_async(&self) -> LocalBoxFuture<ferroui_base::platform::storage::StorageItemProperties> {
        Box::pin(std::future::ready(ferroui_base::platform::storage::StorageItemProperties::default()))
    }

    fn can_bookmark(&self) -> bool {
        false
    }

    fn save_bookmark_async(&self) -> LocalBoxFuture<Option<String>> {
        Box::pin(std::future::ready(None))
    }

    fn get_parent_async(&self) -> LocalBoxFuture<Option<Rc<dyn ferroui_base::platform::storage::IStorageFolder>>> {
        Box::pin(std::future::ready(None))
    }

    fn delete_async(&self) -> LocalBoxFuture<std::io::Result<()>> {
        Box::pin(std::future::ready(Ok(())))
    }

    fn move_async(
        &self,
        _destination: Rc<dyn ferroui_base::platform::storage::IStorageFolder>,
    ) -> LocalBoxFuture<std::io::Result<Option<Rc<dyn ferroui_base::platform::storage::IStorageItem>>>> {
        Box::pin(std::future::ready(Ok(None)))
    }
}

impl ferroui_base::platform::storage::IStorageFolder for MemoryFolder {
    fn get_items_async(&self) -> LocalBoxFuture<std::io::Result<Vec<Rc<dyn ferroui_base::platform::storage::IStorageItem>>>> {
        let items: Vec<Rc<dyn ferroui_base::platform::storage::IStorageItem>> =
            self.files.borrow().iter().map(|file| file.clone() as Rc<dyn ferroui_base::platform::storage::IStorageItem>).collect();
        Box::pin(std::future::ready(Ok(items)))
    }

    fn get_folder_async(&self, _name: &str) -> LocalBoxFuture<Option<Rc<dyn ferroui_base::platform::storage::IStorageFolder>>> {
        Box::pin(std::future::ready(None))
    }

    fn get_file_async(&self, name: &str) -> LocalBoxFuture<Option<Rc<dyn ferroui_base::platform::storage::IStorageFile>>> {
        let file = self
            .files
            .borrow()
            .iter()
            .find(|file| file.name == name)
            .map(|file| file.clone() as Rc<dyn ferroui_base::platform::storage::IStorageFile>);
        Box::pin(std::future::ready(file))
    }

    fn create_file_async(&self, name: &str) -> LocalBoxFuture<std::io::Result<Option<Rc<dyn ferroui_base::platform::storage::IStorageFile>>>> {
        let file = MemoryFile::new(name);
        self.files.borrow_mut().push(file.clone());
        Box::pin(std::future::ready(Ok(Some(file as Rc<dyn ferroui_base::platform::storage::IStorageFile>))))
    }

    fn create_folder_async(&self, _name: &str) -> LocalBoxFuture<std::io::Result<Option<Rc<dyn ferroui_base::platform::storage::IStorageFolder>>>> {
        Box::pin(std::future::ready(Ok(None)))
    }
}
