//! Documents on paper, and as PDF documents.

use crate::session::WordSession;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::DrawingContext;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Rect, Ref, Size,
    StyledElementImpl, Thickness, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_controls_office::SceneTarget;
use ferroui_drawingml::drawing::Scene;
use ferroui_printing::{
    print_to_pdf, IPrintDocumentSource, PageCount, PageMediaSize, PageMediaSizeName,
    PageOrientation, PageResolution, PrintError, PrintPage, PrintPageRoot, PrintTicket,
};
use ferroui_word_layout::{Arrangement, Layout, Markup, PagePainter, PaintOptions};
use std::cell::RefCell;
use std::ops::ControlFlow;
use std::rc::Rc;

/// What is done with a page that has another size than the paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaperFit {
    /// A page that is larger than the paper is made smaller.
    #[default]
    Reduce,
    /// Every page is as large as the paper.
    Fit,
    /// The paper gets the size of the page, as in a PDF document.
    PageSize,
}

/// How a document is printed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WordPrintOptions {
    /// The pages that are printed, from 0; all without any.
    pub pages: Option<Vec<usize>>,
    /// How changes are shown that were tracked; as on the screen without one.
    pub markup: Option<Markup>,
    /// Whether the color of the pages is printed too.
    pub with_background: bool,
    pub fit: PaperFit,
}

impl WordPrintOptions {
    /// A ticket with the paper of the first page that is printed. The margins are those of the
    /// document, so the ticket has none.
    pub fn ticket(&self, session: &WordSession) -> PrintTicket {
        let first = self.pages.as_ref().and_then(|pages| pages.first());
        let first = first.copied().unwrap_or(0);
        let (width, height) = session.layout(|layout, _| {
            layout.ensure_page(first);
            layout.page_size(first)
        });
        let (short, long) = (width.min(height), width.max(height));
        let paper = match PageMediaSizeName::from_size(Size::new(short, long)) {
            Some(name) => PageMediaSize::new(name),
            None => PageMediaSize::custom(short, long),
        };
        let orientation = match width > height {
            true => PageOrientation::Landscape,
            false => PageOrientation::Portrait,
        };
        PrintTicket::new()
            .with_page_media_size(paper)
            .with_page_orientation(orientation)
            .with_page_margins(Thickness::uniform(0.0))
    }
}

/// A page with the scene that a printer can have of it.
#[repr(C)]
struct PrintedPage {
    base: Control,
    scene: RefCell<Option<(Scene, Matrix)>>,
}

ferro_class!(PrintedPage: Control);
ferro_impl_classes!(
    PrintedPage: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl
);

impl PrintedPage {
    #[ferroui_base::constructor]
    fn construct() -> Self {
        Self {
            base: Control::construct(),
            scene: RefCell::default(),
        }
    }
}

impl VisualImpl for PrintedPage {
    fn render(this: &Self, context: &mut DrawingContext) {
        if let Some((scene, transform)) = &*this.scene.borrow() {
            let state = context.push_transform(*transform);
            scene.draw(&mut SceneTarget::new(context));
            context.pop(state);
        }
    }
}

/// The pictures of a PDF document are for the screen and for usual printers.
const PDF_RESOLUTION: PageResolution = PageResolution::uniform(200);

/// The most pixels for an inch that the pictures on a page get. More is not seen.
const MOST_PIXELS: f64 = 300.0;

/// The page that was made last, with its number and its ticket.
type Made = (usize, PrintTicket, Ref<PrintPageRoot>, Size);

/// The pages of a document for a printer, a preview or a PDF document.
struct WordPages {
    session: Rc<WordSession>,
    options: WordPrintOptions,
    /// The pages with other changes shown than on the screen.
    own: Option<RefCell<Layout>>,
    pages: RefCell<Vec<usize>>,
    /// A preview asks for a page several times.
    made: RefCell<Option<Made>>,
}

/// The paper for a page, and how large the page is on it.
fn place(page: Size, paper: Size, fit: PaperFit) -> (Size, f64) {
    if fit == PaperFit::PageSize || paper.width <= 0.0 || paper.height <= 0.0 {
        return (page, 1.0);
    }
    let is_turned = (page.width > page.height) != (paper.width > paper.height);
    let paper = match is_turned && page.width != page.height {
        true => Size::new(paper.height, paper.width),
        false => paper,
    };
    let scale = (paper.width / page.width).min(paper.height / page.height);
    // Sizes are written in whole points or twentieths of them, so nearly the same is the same.
    let is_same = (scale - 1.0).abs() < 0.004;
    match fit {
        PaperFit::Reduce if scale > 1.0 || is_same => (paper, 1.0),
        _ if is_same => (paper, 1.0),
        _ => (paper, scale),
    }
}

impl WordPages {
    fn layout<T>(&self, read: impl FnOnce(&mut Layout, &PagePainter) -> T) -> T {
        self.session.layout(|layout, painter| match &self.own {
            Some(own) => read(&mut own.borrow_mut(), painter),
            None => read(layout, painter),
        })
    }

    fn page(&self, page: usize, ticket: &PrintTicket) -> Option<PrintPage> {
        let made = self.made.borrow();
        if let Some((number, known, root, paper)) = &*made {
            if *number == page && known == ticket {
                return Some(printed(root, *paper));
            }
        }
        drop(made);
        let number = self.pages.borrow().get(page).copied()?;
        let options = PaintOptions {
            scale: 0.0,
            background: self.options.with_background,
            ..PaintOptions::default()
        };
        let (scene, size) = self.layout(|layout, painter| {
            if !layout.ensure_page(number) {
                return None;
            }
            let (width, height) = layout.page_size(number);
            let scene = layout.paint(number, painter, options)?;
            Some((scene, Size::new(width, height)))
        })?;
        let (paper, scale) = place(size, ticket.page_size(), self.options.fit);
        let pixels = f64::from(ticket.page_resolution.x).min(MOST_PIXELS) / 96.0;
        let render = ferroui_base::platform::render_interface();
        let scene = scene.for_print(Rect::from_size(size), pixels * scale, &*render);
        // A page that is smaller than the paper is in the middle of it, as in a preview.
        let (x, y) = (
            (paper.width - size.width * scale) / 2.0,
            (paper.height - size.height * scale) / 2.0,
        );
        let content = instantiate!(PrintedPage::construct());
        content.set_width(paper.width);
        content.set_height(paper.height);
        let transform = Matrix::create_scale(scale, scale) * Matrix::create_translation(x, y);
        *content.scene.borrow_mut() = Some((scene, transform));
        let root = PrintPageRoot::with_content(content, paper);
        *self.made.borrow_mut() = Some((page, ticket.clone(), root.clone(), paper));
        Some(printed(&root, paper))
    }
}

fn printed(root: &Ref<PrintPageRoot>, paper: Size) -> PrintPage {
    PrintPage {
        visual: root.clone().upcast(),
        page_size: paper,
        content_rect: Rect::from_size(paper),
    }
}

impl IPrintDocumentSource for WordPages {
    fn paginate(&self, _: &PrintTicket) -> PageCount {
        let count = self.layout(|layout, _| {
            layout.finish();
            layout.page_count()
        });
        let pages: Vec<usize> = match &self.options.pages {
            Some(pages) => pages.iter().copied().filter(|page| *page < count).collect(),
            None => (0..count).collect(),
        };
        let count = pages.len();
        *self.pages.borrow_mut() = pages;
        *self.made.borrow_mut() = None;
        PageCount::Final(count)
    }

    fn get_preview_page(&self, page_number: usize, ticket: &PrintTicket) -> Option<PrintPage> {
        self.page(page_number.checked_sub(1)?, ticket)
    }

    fn add_pages(
        &self,
        ticket: &PrintTicket,
        add_page: &mut dyn FnMut(PrintPage) -> ControlFlow<()>,
    ) {
        let count = self.pages.borrow().len();
        for page in (0..count).filter_map(|page| self.page(page, ticket)) {
            if add_page(page).is_break() {
                break;
            }
        }
    }
}

impl WordSession {
    /// The pages of the document for a [print job](ferroui_printing::PrintJob) or a
    /// [preview](ferroui_printing::PrintPreview).
    pub fn print_pages(self: &Rc<Self>, options: WordPrintOptions) -> Rc<dyn IPrintDocumentSource> {
        let shown = self.view_options().layout;
        let wanted = ferroui_word_layout::Options {
            markup: options.markup.unwrap_or(shown.markup),
            hidden_text: false,
            field_codes: false,
            arrangement: Arrangement::Print,
            outline: None,
            ..shown
        };
        let own = (wanted != shown)
            .then(|| RefCell::new(Layout::new(self.text(), &self.document(), wanted)));
        Rc::new(WordPages {
            session: Rc::clone(self),
            options,
            own,
            pages: RefCell::default(),
            made: RefCell::default(),
        })
    }

    /// The document as a PDF document. Text stays text, and every page has its own size.
    pub fn pdf(self: &Rc<Self>, options: &WordPrintOptions) -> Result<Vec<u8>, PrintError> {
        let options = WordPrintOptions {
            fit: PaperFit::PageSize,
            ..options.clone()
        };
        let mut ticket = options.ticket(self);
        ticket.page_resolution = PDF_RESOLUTION;
        let title = self.read(|editor| editor.document().core.title.clone());
        print_to_pdf(self.print_pages(options), &ticket, title.as_deref())
    }
}
