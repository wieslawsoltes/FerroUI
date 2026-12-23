//! `PrintDocument`: the document of WinUI's printing, with its `Paginate`, `GetPreviewPage` and
//! `AddPages` events.

use crate::page_root::{host_page_content, PrintPageRoot};
use crate::print_document_source::{IPrintDocumentSource, PageCount, PrintPage};
use crate::print_ticket::PrintTicket;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObject, FerroObjectImpl, IntoRef, Ref,
    WeakRef,
};
use ferroui_controls::Control;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::ControlFlow;
use std::rc::Rc;

/// Whether a page count given to [`PrintDocument::set_preview_page_count`] is final (WinUI's
/// `PreviewPageCountType`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PreviewPageCountType {
    /// The document has this many pages.
    #[default]
    Final,
    /// The document has at least this many pages; pagination goes on.
    Intermediate,
}

/// The arguments of [`PrintDocument::paginate`] (WinUI's `PaginateEventArgs`).
#[derive(Clone, Debug)]
pub struct PaginateEventArgs {
    current_preview_page_number: usize,
    print_ticket: PrintTicket,
}

impl PaginateEventArgs {
    /// The page the preview shows, 1-based.
    pub fn current_preview_page_number(&self) -> usize {
        self.current_preview_page_number
    }

    /// The ticket to paginate for (WinUI's `PrintTaskOptions`): the page size, the margins.
    pub fn print_ticket(&self) -> &PrintTicket {
        &self.print_ticket
    }
}

/// The arguments of [`PrintDocument::get_preview_page`] (WinUI's `GetPreviewPageEventArgs`).
#[derive(Clone, Debug)]
pub struct GetPreviewPageEventArgs {
    page_number: usize,
    print_ticket: PrintTicket,
}

impl GetPreviewPageEventArgs {
    /// The page asked for, 1-based.
    pub fn page_number(&self) -> usize {
        self.page_number
    }

    /// The ticket of the pagination.
    pub fn print_ticket(&self) -> &PrintTicket {
        &self.print_ticket
    }
}

/// The arguments of [`PrintDocument::add_pages`] (WinUI's `AddPagesEventArgs`).
#[derive(Clone, Debug)]
pub struct AddPagesEventArgs {
    print_ticket: PrintTicket,
}

impl AddPagesEventArgs {
    /// The ticket of the job (WinUI's `PrintTaskOptions`).
    pub fn print_ticket(&self) -> &PrintTicket {
        &self.print_ticket
    }
}

type PaginateHandler = dyn Fn(&PrintDocument, &PaginateEventArgs);
type GetPreviewPageHandler = dyn Fn(&PrintDocument, &GetPreviewPageEventArgs);
type AddPagesHandler = dyn Fn(&PrintDocument, &AddPagesEventArgs);

#[derive(Default)]
struct DocumentState {
    /// The ticket of the current pagination.
    ticket: Option<PrintTicket>,
    /// What the application said in `Paginate`.
    page_count: Option<PageCount>,
    /// The preview pages the application gave, laid out.
    preview_pages: HashMap<usize, Ref<PrintPageRoot>>,
    /// The pages the application adds in `AddPages`, while the event is raised.
    added_pages: Option<Vec<Ref<Control>>>,
    /// Whether `AddPagesComplete` was called.
    pages_complete: bool,
}

/// A document printed the way WinUI prints (WinUI's `PrintDocument`): the application handles
/// three events and gives pages as controls.
///
/// - [`paginate`](Self::paginate): the ticket changed; the application lays out its pages for
///   the ticket's page size and calls [`set_preview_page_count`](Self::set_preview_page_count).
/// - [`get_preview_page`](Self::get_preview_page): a preview needs a page; the application calls
///   [`set_preview_page`](Self::set_preview_page).
/// - [`add_pages`](Self::add_pages): a job prints; the application calls
///   [`add_page`](Self::add_page) for every page, then
///   [`add_pages_complete`](Self::add_pages_complete).
///
/// Pages are laid out off screen at the printable size of the ticket
/// ([`PrintPageRoot`]); a control that is shown in a window is printed as it is laid out there.
/// [`document_source`](Self::document_source) is what a print job and a preview take.
///
/// The handlers run synchronously, on the UI thread; WinUI's deferrals have no counterpart.
#[repr(C)]
pub struct PrintDocument {
    base: FerroObject,
    state: RefCell<DocumentState>,
    paginate_handlers: HandlerList<PaginateHandler>,
    get_preview_page_handlers: HandlerList<GetPreviewPageHandler>,
    add_pages_handlers: HandlerList<AddPagesHandler>,
    preview_invalidated_handlers: HandlerList<dyn Fn()>,
}

ferro_class!(PrintDocument: FerroObject);
ferro_class_info!(PrintDocument { new: PrintDocument::new });
ferro_impl_classes!(PrintDocument: FerroObjectImpl);

/// Removes the handler `token` of the list `select` gives, once the document is alive.
fn subscription<F: ?Sized + 'static>(
    document: &PrintDocument,
    token: u64,
    select: fn(&PrintDocument) -> &HandlerList<F>,
) -> Subscription {
    let weak: WeakRef<PrintDocument> = document.to_ref().downgrade();
    Subscription::new(Disposable::create(move || {
        if let Some(document) = weak.upgrade() {
            select(&document).remove(token);
        }
    }))
}

impl PrintDocument {
    /// Field initialisation, for classes that derive from the document.
    pub fn construct() -> Self {
        Self {
            base: FerroObject::construct(),
            state: RefCell::new(DocumentState::default()),
            paginate_handlers: HandlerList::new(),
            get_preview_page_handlers: HandlerList::new(),
            add_pages_handlers: HandlerList::new(),
            preview_invalidated_handlers: HandlerList::new(),
        }
    }

    /// An empty document.
    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// The document as a print job and a preview take it (WinUI's `DocumentSource`).
    pub fn document_source(&self) -> Rc<dyn IPrintDocumentSource> {
        Rc::new(PrintDocumentSource { document: self.to_ref() })
    }

    /// Raised when the document is paginated for a ticket. Dropping the guard removes the
    /// handler.
    pub fn paginate(&self, handler: impl Fn(&PrintDocument, &PaginateEventArgs) + 'static) -> Subscription {
        let token = self.paginate_handlers.add(Rc::new(handler));
        subscription(self, token, |document| &document.paginate_handlers)
    }

    /// Raised when a preview needs a page. Dropping the guard removes the handler.
    pub fn get_preview_page(&self, handler: impl Fn(&PrintDocument, &GetPreviewPageEventArgs) + 'static) -> Subscription {
        let token = self.get_preview_page_handlers.add(Rc::new(handler));
        subscription(self, token, |document| &document.get_preview_page_handlers)
    }

    /// Raised when a job prints the document. Dropping the guard removes the handler.
    pub fn add_pages(&self, handler: impl Fn(&PrintDocument, &AddPagesEventArgs) + 'static) -> Subscription {
        let token = self.add_pages_handlers.add(Rc::new(handler));
        subscription(self, token, |document| &document.add_pages_handlers)
    }

    /// Raised by [`invalidate_preview`](Self::invalidate_preview): a preview paginates again.
    pub fn preview_invalidated(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.preview_invalidated_handlers.add(Rc::new(handler));
        subscription(self, token, |document| &document.preview_invalidated_handlers)
    }

    /// Says how many pages the document has for the ticket of [`paginate`](Self::paginate).
    pub fn set_preview_page_count(&self, count: usize, count_type: PreviewPageCountType) {
        self.state.borrow_mut().page_count = Some(match count_type {
            PreviewPageCountType::Final => PageCount::Final(count),
            PreviewPageCountType::Intermediate => PageCount::Intermediate(count),
        });
    }

    /// Gives the page `page_number` (1-based) of a preview, in a handler of
    /// [`get_preview_page`](Self::get_preview_page). The page is laid out at the printable size
    /// of the ticket.
    pub fn set_preview_page(&self, page_number: usize, page: impl IntoRef<Control>) {
        let page = page.into_ref();
        let ticket = self.state.borrow().ticket.clone().unwrap_or_default();
        let root = host_page_content(page, ticket.printable_area().size());
        self.state.borrow_mut().preview_pages.insert(page_number, root);
    }

    /// Adds the next page of a job, in a handler of [`add_pages`](Self::add_pages). Ignored
    /// outside one.
    pub fn add_page(&self, page: impl IntoRef<Control>) {
        let page = page.into_ref();
        if let Some(pages) = self.state.borrow_mut().added_pages.as_mut() {
            pages.push(page);
        }
    }

    /// Says that every page of the job has been added.
    pub fn add_pages_complete(&self) {
        self.state.borrow_mut().pages_complete = true;
    }

    /// Drops the preview pages and asks the previews to paginate again: the content changed.
    pub fn invalidate_preview(&self) {
        self.state.borrow_mut().preview_pages.clear();
        for (_, handler) in self.preview_invalidated_handlers.snapshot().iter() {
            handler();
        }
    }

    fn raise_paginate(&self, ticket: &PrintTicket) -> PageCount {
        {
            let mut state = self.state.borrow_mut();
            state.ticket = Some(ticket.clone());
            state.page_count = None;
            state.preview_pages.clear();
        }
        let args = PaginateEventArgs { current_preview_page_number: 1, print_ticket: ticket.clone() };
        for (_, handler) in self.paginate_handlers.snapshot().iter() {
            handler(self, &args);
        }
        self.state.borrow().page_count.unwrap_or(PageCount::Final(0))
    }

    fn preview_page(&self, page_number: usize, ticket: &PrintTicket) -> Option<PrintPage> {
        if self.state.borrow().ticket.as_ref() != Some(ticket) {
            self.raise_paginate(ticket);
        }
        let cached = self.state.borrow().preview_pages.get(&page_number).cloned();
        let root = match cached {
            Some(root) => root,
            None => {
                let args = GetPreviewPageEventArgs { page_number, print_ticket: ticket.clone() };
                for (_, handler) in self.get_preview_page_handlers.snapshot().iter() {
                    handler(self, &args);
                }
                self.state.borrow().preview_pages.get(&page_number).cloned()?
            }
        };
        Some(PrintPage::for_ticket(root.upcast(), ticket))
    }

    fn print_pages(&self, ticket: &PrintTicket, add_page: &mut dyn FnMut(PrintPage) -> ControlFlow<()>) {
        if self.state.borrow().ticket.as_ref() != Some(ticket) {
            self.raise_paginate(ticket);
        }
        {
            let mut state = self.state.borrow_mut();
            state.added_pages = Some(Vec::new());
            state.pages_complete = false;
        }
        let args = AddPagesEventArgs { print_ticket: ticket.clone() };
        for (_, handler) in self.add_pages_handlers.snapshot().iter() {
            handler(self, &args);
        }
        let pages = self.state.borrow_mut().added_pages.take().unwrap_or_default();
        let size = ticket.printable_area().size();
        for page in pages {
            let root = host_page_content(page, size);
            let flow = add_page(PrintPage::for_ticket(root.clone().upcast(), ticket));
            // The page is printed: the content leaves the root, so that it can be added again.
            root.set_child(None::<Ref<Control>>);
            if flow.is_break() {
                return;
            }
        }
    }
}

/// The document source of a [`PrintDocument`].
struct PrintDocumentSource {
    document: Ref<PrintDocument>,
}

impl IPrintDocumentSource for PrintDocumentSource {
    fn paginate(&self, ticket: &PrintTicket) -> PageCount {
        self.document.raise_paginate(ticket)
    }

    fn get_preview_page(&self, page_number: usize, ticket: &PrintTicket) -> Option<PrintPage> {
        self.document.preview_page(page_number, ticket)
    }

    fn add_pages(&self, ticket: &PrintTicket, add_page: &mut dyn FnMut(PrintPage) -> ControlFlow<()>) {
        self.document.print_pages(ticket, add_page)
    }
}
