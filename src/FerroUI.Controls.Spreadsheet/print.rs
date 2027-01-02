//! Workbooks on paper, and as PDF documents.

use crate::session::SpreadsheetSession;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::DrawingContext;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Rect, Ref, Size, StyledElementImpl, Thickness,
    VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_controls_office::SceneTarget;
use ferroui_drawingml::drawing::Scene;
use ferroui_printing::{
    print_to_pdf, IPrintDocumentSource, PageCount, PageMediaSize, PageMediaSizeName, PageOrientation, PageResolution, PrintError,
    PrintPage, PrintPageRoot, PrintTicket,
};
use ferroui_spreadsheet_core::Visibility;
use ferroui_spreadsheet_rendering::{DrawingLayer, PageOptions, Pages, PrintedSheet, SceneCanvas};
use std::cell::RefCell;
use std::ops::{ControlFlow, Range};
use std::rc::Rc;

/// What is printed of a workbook.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintedCells {
    /// The worksheet that is shown, and those that are selected with it.
    #[default]
    ActiveSheet,
    /// All worksheets that are not hidden.
    Workbook,
    /// The selected cells.
    Selection,
}

/// How a workbook is printed. All else is said by the worksheets themselves: their paper, margins,
/// scale and titles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpreadsheetPrintOptions {
    pub cells: PrintedCells,
    pub ignores_print_area: bool,
    /// The pages that are printed, from 0; all without any.
    pub pages: Vec<Range<usize>>,
    /// Every page is as large as its worksheet says, whatever paper the printer has.
    pub keeps_paper: bool,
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
        Self { base: Control::construct(), scene: RefCell::default() }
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

/// The pages of a workbook for a printer, a preview or a PDF document. They show the workbook as it
/// was when they were made.
struct SpreadsheetPages {
    pages: Pages,
    options: SpreadsheetPrintOptions,
    /// A preview asks for a page several times.
    made: RefCell<Option<Made>>,
}

/// The paper for a page, and how large the page is on it: never larger than it is.
fn place(page: Size, paper: Size, keeps_paper: bool) -> (Size, f64) {
    if keeps_paper || paper.width <= 0.0 || paper.height <= 0.0 {
        return (page, 1.0);
    }
    let is_turned = (page.width > page.height) != (paper.width > paper.height);
    let paper = if is_turned { Size::new(paper.height, paper.width) } else { paper };
    let scale = (paper.width / page.width).min(paper.height / page.height);
    // Sizes are written in whole points or twentieths of them, so nearly the same is the same.
    (paper, if scale > 0.996 { 1.0 } else { scale })
}

fn printed(root: &Ref<PrintPageRoot>, paper: Size) -> PrintPage {
    PrintPage { visual: root.clone().upcast(), page_size: paper, content_rect: Rect::from_size(paper) }
}

impl SpreadsheetPages {
    /// The pages that are printed, as they are numbered in all of them.
    fn chosen(&self) -> impl Iterator<Item = usize> + '_ {
        let chosen = &self.options.pages;
        (0..self.pages.count()).filter(move |page| chosen.is_empty() || chosen.iter().any(|range| range.contains(page)))
    }

    fn page(&self, page: usize, ticket: &PrintTicket) -> Option<PrintPage> {
        if let Some((number, known, root, paper)) = &*self.made.borrow() {
            if *number == page && known == ticket {
                return Some(printed(root, *paper));
            }
        }
        let number = self.chosen().nth(page)?;
        let size = self.pages.page(number)?.size;
        let (paper, scale) = place(size, ticket.page_size(), self.options.keeps_paper);
        let render = ferroui_base::platform::render_interface();
        let mut canvas = SceneCanvas::new(&*render);
        self.pages.draw(number, &mut canvas);
        let pixels = f64::from(ticket.page_resolution.x).min(MOST_PIXELS) / 96.0;
        let scene = canvas.finish().for_print(Rect::from_size(size), pixels * scale, &*render);
        // A page that is smaller than the paper is in the middle of it, as in a preview.
        let (x, y) = ((paper.width - size.width * scale) / 2.0, (paper.height - size.height * scale) / 2.0);
        let content = instantiate!(PrintedPage::construct());
        content.set_width(paper.width);
        content.set_height(paper.height);
        *content.scene.borrow_mut() = Some((scene, Matrix::create_scale(scale, scale) * Matrix::create_translation(x, y)));
        let root = PrintPageRoot::with_content(content, paper);
        *self.made.borrow_mut() = Some((page, ticket.clone(), root.clone(), paper));
        Some(printed(&root, paper))
    }
}

impl IPrintDocumentSource for SpreadsheetPages {
    fn paginate(&self, _: &PrintTicket) -> PageCount {
        PageCount::Final(self.chosen().count())
    }

    fn get_preview_page(&self, page_number: usize, ticket: &PrintTicket) -> Option<PrintPage> {
        self.page(page_number.checked_sub(1)?, ticket)
    }

    fn add_pages(&self, ticket: &PrintTicket, add_page: &mut dyn FnMut(PrintPage) -> ControlFlow<()>) {
        for page in (0..self.chosen().count()).filter_map(|page| self.page(page, ticket)) {
            if add_page(page).is_break() {
                break;
            }
        }
    }
}

impl SpreadsheetSession {
    /// The name of the file, or the one that a new workbook has.
    pub(crate) fn title(&self) -> String {
        let name = self.path().and_then(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()));
        name.unwrap_or_else(|| "Book1".to_owned())
    }

    /// The pages of worksheets, for everybody who shows or prints them.
    pub fn pages(&self, options: &SpreadsheetPrintOptions) -> Pages {
        let active = self.active_sheet();
        let printed = match options.cells {
            PrintedCells::ActiveSheet => self.grouped_sheets().into_iter().map(PrintedSheet::new).collect(),
            PrintedCells::Selection => vec![PrintedSheet { sheet: active, ranges: self.selection() }],
            PrintedCells::Workbook => self.read_workbook(|workbook| {
                let shown = workbook.sheets().filter(|sheet| sheet.visibility == Visibility::Visible);
                shown.map(|sheet| PrintedSheet::new(sheet.id)).collect()
            }),
        };
        let mut environment = self.environment();
        environment.now = crate::session::now();
        Pages::new(
            ferroui_base::platform::render_interface(),
            Rc::clone(self.text_context()),
            DrawingLayer::new(&self.source()),
            self.workbook(),
            environment,
            &printed,
            PageOptions { ignores_print_area: options.ignores_print_area, title: self.title() },
        )
        .with_vector_reader(ferroui_controls_office::svg_reader)
    }

    /// The pages of the workbook as it is now, for a [print job](ferroui_printing::PrintJob) or a
    /// [preview](ferroui_printing::PrintPreview).
    pub fn print_pages(&self, options: SpreadsheetPrintOptions) -> Rc<dyn IPrintDocumentSource> {
        Rc::new(SpreadsheetPages { pages: self.pages(&options), options, made: RefCell::default() })
    }

    /// A ticket with the paper of the worksheet that is shown. The margins are those of the
    /// worksheet, so the ticket has none.
    pub fn print_ticket(&self) -> PrintTicket {
        let page = self.read_sheet(|_, sheet| sheet.page.clone()).unwrap_or_default();
        let (width, height) = ferroui_spreadsheet_core::page::paper_dimensions(page.paper_size);
        let (width, height) = (width * 96.0, height * 96.0);
        let paper = PageMediaSizeName::from_size(Size::new(width, height));
        let paper = paper.map_or_else(|| PageMediaSize::custom(width, height), PageMediaSize::new);
        let orientation = if page.is_landscape { PageOrientation::Landscape } else { PageOrientation::Portrait };
        PrintTicket::new()
            .with_page_media_size(paper)
            .with_page_orientation(orientation)
            .with_page_margins(Thickness::uniform(0.0))
    }

    /// The workbook as a PDF document. Text stays text, and every page has its own size.
    pub fn pdf(&self, options: &SpreadsheetPrintOptions) -> Result<Vec<u8>, PrintError> {
        let mut ticket = self.print_ticket();
        ticket.page_resolution = PDF_RESOLUTION;
        let title = self.properties().title;
        let options = SpreadsheetPrintOptions { keeps_paper: true, ..options.clone() };
        print_to_pdf(self.print_pages(options), &ticket, title.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::run;
    use ferroui_printing::PageCommand;
    use ferroui_spreadsheet_core::{CellRef, CellValue, RangeRef};

    fn filled(rows: u32) -> Rc<SpreadsheetSession> {
        let session = SpreadsheetSession::new();
        let sheet = session.active_sheet();
        session.edit("Fill", None, |workbook| {
            let cells = &mut workbook.sheet_mut(sheet).expect("the sheet").cells;
            (0..rows).for_each(|row| cells.set_value(CellRef::new(row, 0), &CellValue::from("words")));
            Ok(())
        });
        session
    }

    fn count(session: &SpreadsheetSession, options: SpreadsheetPrintOptions) -> usize {
        session.print_pages(options).paginate(&session.print_ticket()).count()
    }

    #[test]
    fn a_choice_of_pages_is_printed() {
        run(|| {
            let session = filled(100);
            assert_eq!(count(&session, SpreadsheetPrintOptions::default()), 3);
            let pages =
                |pages: &[std::ops::Range<usize>]| SpreadsheetPrintOptions { pages: pages.to_vec(), ..Default::default() };
            assert_eq!(count(&session, pages(std::slice::from_ref(&(1..9)))), 2);
            assert_eq!(count(&session, pages(&[0..1, 2..3])), 2);
            session.select(&[RangeRef::rows(0, 4)], CellRef::new(0, 0));
            assert_eq!(count(&session, SpreadsheetPrintOptions { cells: PrintedCells::Selection, ..Default::default() }), 1);
        });
    }

    #[test]
    fn a_printer_knows_every_part_of_a_page() {
        run(|| {
            let session = filled(3);
            let ticket = session.print_ticket();
            let page = session.print_pages(SpreadsheetPrintOptions::default()).get_preview_page(1, &ticket).expect("a page");
            let recorded = ferroui_printing::record_page(&page, &ticket);
            assert!(recorded.unsupported.is_empty(), "{:?}", recorded.unsupported);
            fn has_text(command: &PageCommand) -> bool {
                match command {
                    PageCommand::Glyphs(_) => true,
                    PageCommand::Group(group) => group.children.iter().any(has_text),
                    _ => false,
                }
            }
            assert!(recorded.commands.iter().any(has_text));
            let document = session.pdf(&SpreadsheetPrintOptions::default()).expect("a document");
            assert!(document.starts_with(b"%PDF"));
            assert!(String::from_utf8_lossy(&document).contains("612 792]"), "the page is as large as the paper");
        });
    }

    #[test]
    fn a_file_keeps_its_title() {
        run(|| {
            let session = filled(1);
            session.saved_to(None);
            let mut properties = session.properties();
            properties.title = Some("Plan".to_owned());
            session.set_properties(&properties);
            assert!(session.read(|document| document.is_modified()));
            let bytes = session.to_bytes(ferroui_spreadsheet_xlsx::FileFormat::Workbook).expect("a file");
            let other = SpreadsheetSession::new();
            other.open_bytes(bytes, None).expect("the same");
            let known = other.properties();
            assert_eq!(known.title.as_deref(), Some("Plan"));
            assert!(known.created.is_some() && known.modified.is_some());
        });
    }

    #[test]
    fn a_page_is_made_smaller_for_smaller_paper() {
        let (letter, a4) = (Size::new(816.0, 1056.0), Size::new(794.0, 1123.0));
        assert_eq!(place(letter, a4, true), (letter, 1.0));
        assert_eq!(place(letter, a4, false), (a4, 794.0 / 816.0));
        assert_eq!(place(Size::new(1056.0, 816.0), letter, false), (Size::new(1056.0, 816.0), 1.0));
        assert_eq!(place(Size::new(100.0, 200.0), a4, false), (a4, 1.0));
    }
}
