//! `RichTextPaginator`: flowing rich text across pages, through `RichTextBlock` and a chain of
//! `RichTextBlockOverflow` (WinUI's way of flowing text into further containers).

use crate::document_paginator::{DocumentPage, DocumentPaginator};
use crate::page_root::PrintPageRoot;
use crate::page_template::{PrintPageInfo, PrintPageTemplate};
use ferroui_base::{Ref, Size};
use ferroui_controls::{Control, RichTextBlock, RichTextBlockOverflow};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The most pages a rich text is paginated into: a guard against text that never ends.
pub const MAX_RICH_TEXT_PAGES: usize = 10_000;

struct RichTextPage {
    root: Ref<PrintPageRoot>,
    /// The page as composed by the template: the body alone, or the body with its decorations.
    page: Ref<Control>,
    /// The body: the master block on the first page, an overflow on the others.
    block: Ref<RichTextBlock>,
}

/// Paginates the text of a `RichTextBlock`: the block is the body of the first page, and each
/// further page has a `RichTextBlockOverflow` linked to the body of the page before, until the
/// text ends. Headers, footers and page numbers come from a [`PrintPageTemplate`].
///
/// The block is made for printing: it must not be shown elsewhere (a control has one parent).
/// Pages are laid out on demand, one after the other, so a preview of the first pages does not
/// wait for the whole document.
pub struct RichTextPaginator {
    master: Ref<RichTextBlock>,
    template: PrintPageTemplate,
    page_size: Cell<Size>,
    pages: RefCell<Vec<RichTextPage>>,
    complete: Cell<bool>,
    truncated: Cell<bool>,
    refreshed: Cell<bool>,
}

impl RichTextPaginator {
    /// Paginates `block`, with no header or footer.
    pub fn new(block: Ref<RichTextBlock>) -> Rc<Self> {
        Self::with_template(block, PrintPageTemplate::new())
    }

    /// Paginates `block` with the headers and footers of `template`.
    pub fn with_template(block: Ref<RichTextBlock>, template: PrintPageTemplate) -> Rc<Self> {
        Rc::new(Self {
            master: block,
            template,
            page_size: Cell::new(Size::new(0.0, 0.0)),
            pages: RefCell::new(Vec::new()),
            complete: Cell::new(false),
            truncated: Cell::new(false),
            refreshed: Cell::new(false),
        })
    }

    /// The block whose text is paginated.
    pub fn block(&self) -> &Ref<RichTextBlock> {
        &self.master
    }

    /// The template of the pages.
    pub fn template(&self) -> &PrintPageTemplate {
        &self.template
    }

    /// Whether pagination stopped before the end of the text: a page whose body fits nothing (an
    /// element taller than the page), more than [`MAX_RICH_TEXT_PAGES`] pages, an empty page size,
    /// or a block that is shown elsewhere.
    pub fn is_truncated(&self) -> bool {
        self.truncated.get()
    }

    /// The body of page `page_number` (0-based), once it has been laid out: the master block or an
    /// overflow.
    pub fn page_block(&self, page_number: usize) -> Option<Ref<RichTextBlock>> {
        self.pages.borrow().get(page_number).map(|page| page.block.clone())
    }

    /// Paginates again from the first page: after the text or the template changed.
    pub fn invalidate(&self) {
        self.reset();
    }

    /// Takes the pages apart: the overflow chain is unlinked and the master block leaves its page.
    fn reset(&self) {
        let pages = std::mem::take(&mut *self.pages.borrow_mut());
        for page in pages.iter().rev() {
            page.block.set_overflow_content_target(None);
        }
        for page in &pages {
            page.root.set_child(None::<Ref<Control>>);
            if self.template.has_decorations() {
                if let Some(panel) = page.page.cast::<ferroui_controls::DockPanel>() {
                    panel.children().clear();
                }
            }
        }
        drop(pages);
        self.complete.set(false);
        self.truncated.set(false);
        self.refreshed.set(false);
    }

    fn stop(&self, truncated: bool) {
        self.complete.set(true);
        if truncated {
            self.truncated.set(true);
        }
    }

    /// Lays out the next page. Returns `false` once the text has ended (or pagination stopped).
    fn paginate_next(&self) -> bool {
        if self.complete.get() {
            return false;
        }
        let size = self.page_size.get();
        if !(size.width > 0.0 && size.height > 0.0 && size.width.is_finite() && size.height.is_finite()) {
            self.stop(true);
            return false;
        }

        let count = self.pages.borrow().len();
        let block: Ref<RichTextBlock> = if count == 0 {
            if self.master.parent().is_some() {
                // Shown elsewhere: a control has one parent.
                self.stop(true);
                return false;
            }
            self.master.clone()
        } else {
            let (previous, previous_root) = {
                let pages = self.pages.borrow();
                let last = pages.last().expect("a page before");
                (last.block.clone(), last.root.clone())
            };
            if !previous.has_overflow_content() {
                self.finish();
                return false;
            }
            if count >= MAX_RICH_TEXT_PAGES {
                self.stop(true);
                return false;
            }
            let overflow = RichTextBlockOverflow::new();
            previous.set_overflow_content_target(Some(overflow.clone()));
            // The link may invalidate the layout of the page before.
            previous_root.update_layout();
            overflow.upcast()
        };

        let info = PrintPageInfo { page_number: count + 1, page_count: None };
        let page = self.template.compose(block.clone().upcast(), &info);
        let root = PrintPageRoot::with_content(page.clone(), size);
        self.pages.borrow_mut().push(RichTextPage { root, page, block: block.clone() });

        let start = if count == 0 { 0 } else { block.content_start() };
        if block.has_overflow_content() && block.content_end() <= start {
            // The body fits nothing of what is left: no later page would.
            self.stop(true);
            self.refresh_decorations();
            return false;
        }
        if !block.has_overflow_content() {
            self.finish();
        }
        true
    }

    /// The text has ended: the decorations get the final page count. Decorations whose height
    /// changed with the count can push text to a further page, which pagination then adds.
    fn finish(&self) {
        self.complete.set(true);
        if self.refreshed.get() {
            return;
        }
        self.refresh_decorations();
        let last = self.pages.borrow().last().map(|page| page.block.clone());
        if last.is_some_and(|block| block.has_overflow_content()) {
            self.complete.set(false);
        }
    }

    fn refresh_decorations(&self) {
        self.refreshed.set(true);
        if !self.template.has_decorations() {
            return;
        }
        let pages: Vec<(Ref<PrintPageRoot>, Ref<Control>)> =
            self.pages.borrow().iter().map(|page| (page.root.clone(), page.page.clone())).collect();
        let page_count = Some(pages.len());
        for (index, (root, page)) in pages.iter().enumerate() {
            self.template.refresh(page, &PrintPageInfo { page_number: index + 1, page_count });
            root.update_layout();
        }
    }
}

impl DocumentPaginator for RichTextPaginator {
    fn is_page_count_valid(&self) -> bool {
        self.complete.get()
    }

    fn page_count(&self) -> usize {
        self.pages.borrow().len()
    }

    fn page_size(&self) -> Size {
        self.page_size.get()
    }

    fn set_page_size(&self, size: Size) {
        if self.page_size.get() != size || self.pages.borrow().is_empty() {
            self.reset();
            self.page_size.set(size);
        }
    }

    fn get_page(&self, page_number: usize) -> Option<DocumentPage> {
        while self.pages.borrow().len() <= page_number && self.paginate_next() {}
        let size = self.page_size.get();
        self.pages.borrow().get(page_number).map(|page| DocumentPage::new(page.root.clone().upcast(), size))
    }

    fn compute_page_count(&self) {
        while self.paginate_next() {}
    }
}
