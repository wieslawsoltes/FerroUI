//! `DocumentPaginator`: a document built in code as a sequence of pages (WPF's
//! `System.Windows.Documents.DocumentPaginator`), and the document source that prints one.

use crate::print_document_source::{IPrintDocumentSource, PageCount, PrintPage};
use crate::print_ticket::PrintTicket;
use ferroui_base::{Rect, Ref, Size, Visual};
use std::ops::ControlFlow;
use std::rc::Rc;

/// One page of a [`DocumentPaginator`] (WPF's `DocumentPage`): a visual laid out at the page
/// size of the paginator.
#[derive(Clone)]
pub struct DocumentPage {
    /// The content of the page, laid out (usually the root of an off-screen page,
    /// [`PrintPageRoot`](crate::PrintPageRoot)).
    pub visual: Ref<Visual>,
    /// The size of the page, in DIPs: the page size of the paginator.
    pub size: Size,
    /// Where the content of the page is, in the coordinates of the page (WPF's `ContentBox`).
    pub content_box: Rect,
}

impl DocumentPage {
    /// A page whose content fills it.
    pub fn new(visual: Ref<Visual>, size: Size) -> Self {
        Self { visual, size, content_box: Rect::from_size(size) }
    }
}

/// A document as a sequence of pages laid out at one page size (WPF's `DocumentPaginator`).
///
/// The page size is the printable area of the ticket the document is printed with (the page
/// without its margins): printing places the pages inside the margins. Page numbers are 0-based,
/// as WPF's.
///
/// The members take `&self`: a paginator is shared as `Rc<dyn DocumentPaginator>` and keeps its
/// state in cells.
pub trait DocumentPaginator {
    /// Whether [`page_count`](Self::page_count) is final: the document has been paginated for
    /// the current page size.
    fn is_page_count_valid(&self) -> bool;

    /// The number of pages, as far as pagination has gone.
    fn page_count(&self) -> usize;

    /// The size the pages are laid out at, in DIPs.
    fn page_size(&self) -> Size;

    /// Sets the size the pages are laid out at; the document is paginated again.
    fn set_page_size(&self, size: Size);

    /// The page `page_number` (0-based); `None` past the end of the document.
    fn get_page(&self, page_number: usize) -> Option<DocumentPage>;

    /// Paginates the whole document, so that [`page_count`](Self::page_count) is final.
    fn compute_page_count(&self) {
        let mut number = self.page_count();
        while !self.is_page_count_valid() {
            if self.get_page(number).is_none() {
                break;
            }
            number += 1;
        }
    }
}

/// The document source of a [`DocumentPaginator`]: what a print job or a preview prints. The
/// paginator gets the printable size of the ticket as its page size.
pub struct PaginatorDocumentSource {
    paginator: Rc<dyn DocumentPaginator>,
}

impl PaginatorDocumentSource {
    /// The source of `paginator`.
    pub fn new(paginator: Rc<dyn DocumentPaginator>) -> Rc<Self> {
        Rc::new(Self { paginator })
    }

    /// The paginator.
    pub fn paginator(&self) -> &Rc<dyn DocumentPaginator> {
        &self.paginator
    }

    fn prepare(&self, ticket: &PrintTicket) {
        let size = ticket.printable_area().size();
        if self.paginator.page_size() != size {
            self.paginator.set_page_size(size);
        }
    }

    fn print_page(&self, page: DocumentPage, ticket: &PrintTicket) -> PrintPage {
        let area = ticket.printable_area();
        let content_rect = Rect::new(
            area.x + page.content_box.x,
            area.y + page.content_box.y,
            page.content_box.width,
            page.content_box.height,
        );
        PrintPage { visual: page.visual, page_size: ticket.page_size(), content_rect }
    }
}

impl IPrintDocumentSource for PaginatorDocumentSource {
    fn paginate(&self, ticket: &PrintTicket) -> PageCount {
        self.prepare(ticket);
        self.paginator.compute_page_count();
        if self.paginator.is_page_count_valid() {
            PageCount::Final(self.paginator.page_count())
        } else {
            PageCount::Intermediate(self.paginator.page_count())
        }
    }

    fn get_preview_page(&self, page_number: usize, ticket: &PrintTicket) -> Option<PrintPage> {
        self.prepare(ticket);
        let page = self.paginator.get_page(page_number.checked_sub(1)?)?;
        Some(self.print_page(page, ticket))
    }

    fn add_pages(&self, ticket: &PrintTicket, add_page: &mut dyn FnMut(PrintPage) -> ControlFlow<()>) {
        self.prepare(ticket);
        let mut number = 0;
        while let Some(page) = self.paginator.get_page(number) {
            if add_page(self.print_page(page, ticket)).is_break() {
                return;
            }
            number += 1;
        }
    }
}
