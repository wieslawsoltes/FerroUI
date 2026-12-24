//! `IPrintDocumentSource`: what a print job prints (WinUI's `IPrintDocumentSource`).

use crate::print_ticket::PrintTicket;
use ferroui_base::{Rect, Ref, Size, Visual};
use std::ops::ControlFlow;

/// One page of a document: a FerroUI visual laid out at the printable size of the page, never
/// attached to a window.
#[derive(Clone)]
pub struct PrintPage {
    /// The content of the page, measured and arranged at the size of
    /// [`content_rect`](Self::content_rect).
    pub visual: Ref<Visual>,
    /// The size of the whole sheet side in the orientation of the content, in DIPs.
    pub page_size: Size,
    /// Where the content goes on the page, in DIPs: the printable area (the page without its
    /// margins), or the whole page for content that brings its own margins.
    pub content_rect: Rect,
}

impl PrintPage {
    /// A page whose content fills the printable area of `ticket`.
    pub fn for_ticket(visual: Ref<Visual>, ticket: &PrintTicket) -> Self {
        Self { visual, page_size: ticket.page_size(), content_rect: ticket.printable_area() }
    }
}

/// The result of [`IPrintDocumentSource::paginate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PageCount {
    /// The document has this many pages for the ticket.
    Final(usize),
    /// The document has at least this many pages; more come as pagination goes on (WinUI's
    /// `PreviewPageCountType.Intermediate`).
    Intermediate(usize),
}

impl PageCount {
    /// The number of pages known.
    pub fn count(self) -> usize {
        match self {
            PageCount::Final(count) | PageCount::Intermediate(count) => count,
        }
    }

    /// Whether the count is final.
    pub fn is_final(self) -> bool {
        matches!(self, PageCount::Final(_))
    }
}

/// A document a print job prints and a preview shows: paginated for a ticket, then asked for one
/// page at a time (a preview) or for every page in order (a job).
///
/// `PrintDocument` implements it with WinUI's events, a `DocumentPaginator` through
/// `PaginatorDocumentSource`; an application can implement it directly.
pub trait IPrintDocumentSource {
    /// Paginates the document for `ticket`: the pages get the ticket's page size and margins.
    /// Called again when the ticket changes.
    fn paginate(&self, ticket: &PrintTicket) -> PageCount;

    /// The page `page_number` (1-based) for a preview, after [`paginate`](Self::paginate);
    /// `None` past the end of the document.
    fn get_preview_page(&self, page_number: usize, ticket: &PrintTicket) -> Option<PrintPage>;

    /// Gives every page of the document for printing, in order, to `add_page`, which returns
    /// [`ControlFlow::Break`] to stop (a canceled job). Called after
    /// [`paginate`](Self::paginate) with the same ticket. A page is valid during the call that
    /// gives it: `add_page` renders or records it there.
    fn add_pages(&self, ticket: &PrintTicket, add_page: &mut dyn FnMut(PrintPage) -> ControlFlow<()>);
}
