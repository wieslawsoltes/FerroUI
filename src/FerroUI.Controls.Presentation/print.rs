//! Presentations on paper, and as PDF documents.

use crate::session::PresentationSession;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{HorizontalAlignment, LayoutableImpl};
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{Color, DrawingContext, FontWeight, IPen, TextAlignment, TextWrapping};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Point, Rect, Ref, Size, StyledElementImpl,
    Thickness, VisualImpl,
};
use ferroui_controls::{Canvas, Control, ControlImpl, StackPanel, TextBlock};
use ferroui_controls_office::SceneTarget;
use ferroui_drawingml::drawing::{Scene, SceneRecorder};
use ferroui_presentation::model::SheetRef;
use ferroui_presentation::render::{LaidSheet, SheetColors};
use ferroui_printing::{
    print_to_pdf, IPrintDocumentSource, OutputColor, PageCount, PageMediaSize, PageOrientation, PageResolution,
    PrintError, PrintPage, PrintPageRoot, PrintTicket,
};
use std::cell::RefCell;
use std::ops::ControlFlow;
use std::rc::Rc;

/// What is on a page of paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintLayout {
    /// A slide, as large as the page lets it be.
    #[default]
    Slides,
    /// A slide with its notes under it.
    NotesPages,
    /// Several slides: 1, 2, 3, 4, 6 or 9. Three have lines beside them to write on.
    Handouts(u8),
    /// The texts of the slides.
    Outline,
}

/// How a presentation is printed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PresentationPrintOptions {
    pub layout: PrintLayout,
    /// The slides that are printed, from 0; all without any.
    pub slides: Option<Vec<usize>>,
    /// Whether slides that the show leaves out are printed too.
    pub with_hidden: bool,
    /// Whether slides have a line around them. Handouts always have one.
    pub with_frames: bool,
}

impl PresentationPrintOptions {
    pub fn new(layout: PrintLayout) -> Self {
        Self { layout, ..Self::default() }
    }

    /// A ticket that suits the pages: slides are printed on the long side of the paper.
    pub fn ticket(&self, session: &PresentationSession) -> PrintTicket {
        let (width, height) = session.read(|editor| editor.document().slide_size());
        let is_wide = self.layout == PrintLayout::Slides && width > height;
        let orientation = if is_wide { PageOrientation::Landscape } else { PageOrientation::Portrait };
        PrintTicket::new().with_page_orientation(orientation)
    }
}

/// Something that is drawn on a page.
struct Placed {
    /// A sheet with the scene that a printer can have of it.
    scene: Scene,
    size: Size,
    transform: Matrix,
    has_frame: bool,
}

/// A page with sheets and lines.
#[repr(C)]
struct PaperPage {
    base: Control,
    placed: RefCell<Vec<Placed>>,
    lines: RefCell<Vec<(Point, Point)>>,
}

ferro_class!(PaperPage: Control);
ferro_impl_classes!(
    PaperPage: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl
);

impl PaperPage {
    #[ferroui_base::constructor]
    fn construct() -> Self {
        Self { base: Control::construct(), placed: RefCell::default(), lines: RefCell::default() }
    }
}

fn pen(width: f64) -> Rc<dyn IPen> {
    let black = ImmutableSolidColorBrush::new(Color::from_rgb(0, 0, 0));
    Rc::new(ImmutablePen::with_brush(Some(Rc::new(black)), width))
}

impl VisualImpl for PaperPage {
    fn render(this: &Self, context: &mut DrawingContext) {
        for placed in this.placed.borrow().iter() {
            let state = context.push_transform(placed.transform);
            let clip = context.push_clip(Rect::from_size(placed.size));
            placed.scene.draw(&mut SceneTarget::new(context));
            context.pop(clip);
            context.pop(state);
            if placed.has_frame {
                let frame = Rect::from_size(placed.size).transform_to_aabb(placed.transform);
                context.draw_rectangle_outline(&pen(1.0), frame, 0.0);
            }
        }
        for (from, to) in this.lines.borrow().iter() {
            context.draw_line(&pen(0.75), *from, *to);
        }
    }
}

/// The space between the slides of a handout.
const GAP: f64 = 24.0;
/// The line under the slides of a handout with the number of the page.
const FOOTER: f64 = 28.0;
/// How much of a handout is for the header and for the footer of its master.
const MASTER_EDGE: f64 = 0.055;
/// The pictures of a PDF document are for the screen and for usual printers.
const PDF_RESOLUTION: PageResolution = PageResolution::uniform(200);

/// The most pixels for an inch that the pictures on a page get. More is not seen.
const MOST_PIXELS: f64 = 300.0;

/// How many slides are beside and below each other on a page that is so wide and so high.
fn grid_of(count: u8, page: Size) -> (usize, usize) {
    let (short, long) = match count {
        0 | 1 => (1, 1),
        2 => (1, 2),
        3 => (1, 3),
        4 => (2, 2),
        5 | 6 => (2, 3),
        _ => (3, 3),
    };
    // Three slides have their lines beside them, so they are always below each other.
    if page.width > page.height && count != 3 {
        (long, short)
    } else {
        (short, long)
    }
}

/// A line of the outline.
struct Line {
    /// The number of the slide, before its title.
    slide: Option<usize>,
    text: String,
    level: usize,
}

/// The pages of a presentation for a printer, a preview or a PDF document.
struct PresentationPages {
    session: Rc<PresentationSession>,
    options: PresentationPrintOptions,
    /// The slides of each page, or the lines of the outline from one to another.
    pages: RefCell<Vec<Vec<usize>>>,
    lines: RefCell<Vec<Line>>,
    /// The page that was made last: a preview asks for it several times.
    made: RefCell<Option<(usize, PrintTicket, Ref<PrintPageRoot>)>>,
}

impl PresentationPages {
    fn slides(&self) -> Vec<usize> {
        self.session.read(|editor| {
            let document = editor.document();
            let count = document.slide_count();
            let all = self.options.slides.clone().unwrap_or_else(|| (0..count).collect());
            let is_printed =
                |slide: &usize| *slide < count && (self.options.with_hidden || !document.slide(*slide).is_hidden());
            all.into_iter().filter(is_printed).collect()
        })
    }

    /// A sheet in an area of a page, as large as it can be there.
    fn place(&self, sheet: &LaidSheet, area: Rect, ticket: &PrintTicket, has_frame: bool) -> Placed {
        let size = sheet.size;
        let scale = (area.width / size.width).min(area.height / size.height).max(0.001);
        let (x, y) = (area.width - size.width * scale, area.height - size.height * scale);
        let transform =
            Matrix::create_scale(scale, scale) * Matrix::create_translation(area.x + x / 2.0, area.y + y / 2.0);
        let mut recorder = SceneRecorder::new();
        self.session.renderer().draw_final(sheet, &mut recorder);
        let pixels = f64::from(ticket.page_resolution.x).min(MOST_PIXELS) / 96.0;
        let render = ferroui_base::platform::render_interface();
        let scene = recorder.finish().for_print(Rect::from_size(size), pixels * scale, &*render);
        Placed { scene, size, transform, has_frame }
    }

    fn page(&self, page: usize, ticket: &PrintTicket) -> Option<Ref<PrintPageRoot>> {
        if let Some((number, known, root)) = &*self.made.borrow() {
            if *number == page && known == ticket {
                return Some(root.clone());
            }
        }
        let items = self.pages.borrow().get(page)?.clone();
        let area = ticket.printable_area().size();
        let content = match self.options.layout {
            PrintLayout::Outline => self.outline_page(&items),
            _ => self.sheet_page(page, &items, area, ticket),
        };
        let root = PrintPageRoot::with_content(content, area);
        *self.made.borrow_mut() = Some((page, ticket.clone(), root.clone()));
        Some(root)
    }

    fn sheet_page(&self, page: usize, slides: &[usize], area: Size, ticket: &PrintTicket) -> Ref<Control> {
        let paper = instantiate!(PaperPage::construct());
        paper.set_width(area.width);
        paper.set_height(area.height);
        let (mut placed, mut lines) = (Vec::new(), Vec::new());
        let whole = Rect::from_size(area);
        let colors = match ticket.output_color {
            OutputColor::Grayscale => SheetColors::Grayscale,
            OutputColor::Monochrome => SheetColors::BlackAndWhite,
            _ => SheetColors::Own,
        };
        let PrintLayout::Handouts(count) = self.options.layout else {
            let view = |slide| match self.options.layout {
                PrintLayout::NotesPages => SheetRef::Notes(slide),
                _ => SheetRef::Slide(slide),
            };
            for sheet in slides.iter().filter_map(|slide| self.session.laid_in(view(*slide), colors)) {
                placed.push(self.place(&sheet, whole, ticket, self.options.with_frames));
            }
            *paper.placed.borrow_mut() = placed;
            return paper.upcast();
        };
        let master = self.session.read(|editor| editor.handout_page(page as i32 + 1, colors));
        // What the master has is at the top and at the bottom of the page.
        let (top, bottom) = match &master {
            Some(_) => (area.height * MASTER_EDGE, area.height * MASTER_EDGE),
            None => (0.0, FOOTER),
        };
        if let Some(master) = &master {
            placed.push(self.place(master, whole, ticket, false));
        }
        let (columns, rows) = grid_of(count, area);
        let columns_drawn = if count == 3 { 2 } else { columns };
        let width = (area.width - GAP * (columns_drawn - 1) as f64) / columns_drawn as f64;
        let height = (area.height - top - bottom - GAP * (rows - 1) as f64) / rows as f64;
        for (index, slide) in slides.iter().enumerate() {
            let (column, row) = (index % columns, index / columns);
            let (x, y) = (column as f64 * (width + GAP), top + row as f64 * (height + GAP));
            if let Some(sheet) = self.session.laid_in(SheetRef::Slide(*slide), colors) {
                placed.push(self.place(&sheet, Rect::new(x, y, width, height), ticket, true));
            }
            if count == 3 {
                let (left, right) = (width + GAP, area.width);
                let count = (height / 30.0).floor() as usize;
                lines.extend((1..=count).map(|line| {
                    let y = y + line as f64 * 30.0;
                    (Point::new(left, y), Point::new(right, y))
                }));
            }
        }
        *paper.placed.borrow_mut() = placed;
        *paper.lines.borrow_mut() = lines;
        if master.is_some() {
            return paper.upcast();
        }
        let number = TextBlock::new();
        number.set_text(Some(&(page + 1).to_string()));
        number.set_font_size(12.0);
        number.set_width(area.width);
        number.set_text_alignment(TextAlignment::Right);
        Canvas::set_top(&number, area.height - 18.0);
        let canvas = Canvas::new();
        canvas.children().add(paper);
        canvas.children().add(number);
        canvas.upcast()
    }

    // The outline

    fn outline_lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        for slide in self.slides() {
            let texts = self.session.read(|editor| editor.outline(slide));
            let title = texts.iter().find(|text| text.is_title);
            let title = title.map(|text| text.text.replace(['\n', '\u{B}', '\t'], " ")).unwrap_or_default();
            lines.push(Line { slide: Some(slide), text: title, level: 0 });
            for line in texts.iter().filter(|text| !text.is_title).flat_map(|text| text.text.split('\n')) {
                let text = line.trim_start_matches('\t');
                if !text.trim().is_empty() {
                    let level = 1 + line.len() - text.len();
                    lines.push(Line { slide: None, text: text.replace('\u{B}', "\n"), level });
                }
            }
        }
        lines
    }

    fn outline_block(line: &Line) -> Ref<TextBlock> {
        let block = TextBlock::new();
        block.set_text_wrapping(TextWrapping::Wrap);
        block.set_horizontal_alignment(HorizontalAlignment::Left);
        match line.slide {
            Some(slide) => {
                block.set_text(Some(&format!("{}   {}", slide + 1, line.text)));
                block.set_font_size(16.0);
                block.set_font_weight(FontWeight::Bold);
                block.set_margin(Thickness::new(0.0, 14.0, 0.0, 3.0));
            }
            None => {
                block.set_text(Some(&format!("\u{2022} {}", line.text)));
                block.set_font_size(if line.level == 1 { 14.0 } else { 12.5 });
                block.set_margin(Thickness::new(12.0 + 18.0 * line.level as f64, 1.0, 0.0, 1.0));
            }
        }
        block
    }

    fn outline_page(&self, items: &[usize]) -> Ref<Control> {
        let panel = StackPanel::new();
        for line in items.iter().filter_map(|item| self.lines.borrow().get(*item).map(Self::outline_block)) {
            panel.children().add(line);
        }
        panel.upcast()
    }

    /// Divides the lines of the outline by the height of a page.
    fn divide_outline(&self, area: Size) -> Vec<Vec<usize>> {
        *self.lines.borrow_mut() = self.outline_lines();
        let count = self.lines.borrow().len();
        let all: Vec<usize> = (0..count).collect();
        let panel = self.outline_page(&all);
        let _root = PrintPageRoot::with_content(panel.clone(), Size::new(area.width, 1.0e6));
        let Some(panel) = panel.cast::<StackPanel>() else { return Vec::new() };
        let heights: Vec<f64> = panel.children().snapshot().iter().map(|line| line.desired_size().height).collect();
        let mut pages: Vec<Vec<usize>> = Vec::new();
        let mut used = f64::INFINITY;
        for (line, height) in heights.into_iter().enumerate() {
            // A title does not stay behind alone at the end of a page.
            let keeps = self.lines.borrow().get(line).is_some_and(|line| line.slide.is_some());
            let needed = if keeps { height + 24.0 } else { height };
            if used + needed > area.height {
                pages.push(Vec::new());
                used = 0.0;
            }
            used += height;
            if let Some(page) = pages.last_mut() {
                page.push(line);
            }
        }
        pages
    }
}

impl IPrintDocumentSource for PresentationPages {
    fn paginate(&self, ticket: &PrintTicket) -> PageCount {
        let size = match self.options.layout {
            PrintLayout::Outline => 0,
            PrintLayout::Handouts(count) => usize::from(count.clamp(1, 9)),
            _ => 1,
        };
        let pages = match size {
            0 => self.divide_outline(ticket.printable_area().size()),
            size => self.slides().chunks(size).map(<[usize]>::to_vec).collect(),
        };
        let count = pages.len();
        *self.pages.borrow_mut() = pages;
        *self.made.borrow_mut() = None;
        PageCount::Final(count)
    }

    fn get_preview_page(&self, page_number: usize, ticket: &PrintTicket) -> Option<PrintPage> {
        let page = self.page(page_number.checked_sub(1)?, ticket)?;
        Some(PrintPage::for_ticket(page.upcast(), ticket))
    }

    fn add_pages(&self, ticket: &PrintTicket, add_page: &mut dyn FnMut(PrintPage) -> ControlFlow<()>) {
        let count = self.pages.borrow().len();
        for page in (0..count).filter_map(|page| self.page(page, ticket)) {
            if add_page(PrintPage::for_ticket(page.upcast(), ticket)).is_break() {
                break;
            }
        }
    }
}

impl PresentationSession {
    /// The pages of the presentation for a [print job](ferroui_printing::PrintJob) or a
    /// [preview](ferroui_printing::PrintPreview).
    pub fn print_pages(self: &Rc<Self>, options: PresentationPrintOptions) -> Rc<dyn IPrintDocumentSource> {
        Rc::new(PresentationPages {
            session: Rc::clone(self),
            options,
            pages: RefCell::default(),
            lines: RefCell::default(),
            made: RefCell::default(),
        })
    }

    /// The presentation as a PDF document. Text stays text. A page with one slide has the size of the
    /// slide, any other page that of `paper`, or of the usual paper.
    pub fn pdf(
        self: &Rc<Self>,
        options: &PresentationPrintOptions,
        paper: Option<&PrintTicket>,
    ) -> Result<Vec<u8>, PrintError> {
        let mut ticket = paper.cloned().unwrap_or_else(|| options.ticket(self));
        ticket.page_resolution = PDF_RESOLUTION;
        if options.layout == PrintLayout::Slides && paper.is_none() {
            let size = self.read(|editor| editor.laid_at(SheetRef::Slide(0)).map(|sheet| sheet.size));
            if let Some(size) = size {
                ticket.page_media_size = PageMediaSize::custom(size.width, size.height);
                ticket.page_orientation = PageOrientation::Portrait;
                ticket.page_margins = Thickness::uniform(0.0);
            }
        }
        let title = self.read(|editor| editor.document().properties.title.clone());
        print_to_pdf(self.print_pages(options.clone()), &ticket, title.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{run, session};
    use ferroui_base::media::Color;
    use ferroui_printing::{PageBrush, PageCommand};

    fn page_count(session: &Rc<PresentationSession>, options: PresentationPrintOptions) -> usize {
        session.print_pages(options.clone()).paginate(&options.ticket(session)).count()
    }

    #[test]
    fn slides_are_divided_into_pages() {
        run(|| {
            let session = session();
            session.edit(|editor| {
                (0..6).for_each(|_| assert!(editor.new_slide(Some((0, 1)))));
                editor.select_slides(&[6], 6);
                editor.toggle_slides_hidden()
            });
            let pages = |layout| page_count(&session, PresentationPrintOptions::new(layout));
            assert_eq!(pages(PrintLayout::Slides), 6);
            assert_eq!(pages(PrintLayout::NotesPages), 6);
            assert_eq!(pages(PrintLayout::Handouts(4)), 2);
            assert_eq!(pages(PrintLayout::Handouts(9)), 1);
            let slides = PresentationPrintOptions { with_hidden: true, ..Default::default() };
            assert_eq!(page_count(&session, slides.clone()), 7);
            let slides = PresentationPrintOptions { slides: Some(vec![1, 3, 6, 40]), ..slides };
            assert_eq!(page_count(&session, slides), 3);
        });
    }

    #[test]
    fn a_handout_has_what_its_master_has() {
        run(|| {
            let session = session();
            let options = PresentationPrintOptions::new(PrintLayout::Handouts(4));
            let ticket = options.ticket(&session);
            let words = |count: usize| {
                let footers = ferroui_presentation::edit::PaperFooters {
                    header: Some("Course ".repeat(count)),
                    ..Default::default()
                };
                session.edit(|editor| editor.set_paper_footers(&footers));
                let pages = session.print_pages(options.clone());
                pages.paginate(&ticket);
                let page = pages.get_preview_page(1, &ticket).unwrap();
                let recorded = ferroui_printing::record_page(&page, &ticket);
                assert!(recorded.unsupported.is_empty(), "{:?}", recorded.unsupported);
                format!("{:?}", recorded.commands).len()
            };
            assert!(words(3) > words(1), "the header is on the page");
        });
    }

    #[test]
    fn a_long_outline_goes_on_on_the_next_page() {
        run(|| {
            let session = session();
            session.edit(|editor| {
                (0..30).for_each(|_| assert!(editor.new_slide(Some((0, 1)))));
                let shape = editor.outline(30)[1].shape;
                editor.set_outline_text(30, shape, &["A line"; 30].join("\n"))
            });
            let pages = page_count(&session, PresentationPrintOptions::new(PrintLayout::Outline));
            assert!((2..=3).contains(&pages), "{pages}");
        });
    }

    #[test]
    fn a_printer_without_colors_gets_grays() {
        run(|| {
            let session = session();
            let shape = ferroui_drawingml::geometry::PresetShape::from_name("rect").unwrap();
            session.edit(|editor| {
                let bounds = ferroui_drawingml::transform::EmuRect::new(914_400, 914_400, 3_000_000, 1_500_000);
                let geometry = ferroui_drawingml::properties::Geometry::preset(shape);
                let drawn = ferroui_presentation::model::Shape::drawn(geometry, bounds);
                editor.insert_shape("Insert Shape", drawn, "Rectangle")
            });
            fn colors(commands: &[PageCommand], out: &mut Vec<Color>) {
                for command in commands {
                    let brush = match command {
                        PageCommand::Fill { brush, .. } => brush,
                        PageCommand::Stroke { pen, .. } => &pen.brush,
                        PageCommand::Group(group) => {
                            colors(&group.children, out);
                            continue;
                        }
                        _ => continue,
                    };
                    if let PageBrush::Solid(color) = brush {
                        out.push(*color);
                    }
                }
            }
            let options = PresentationPrintOptions::default();
            let of = |color: OutputColor| {
                let ticket = PrintTicket { output_color: color, ..options.ticket(&session) };
                let pages = session.print_pages(options.clone());
                pages.paginate(&ticket);
                let page = pages.get_preview_page(1, &ticket).unwrap();
                let mut found = Vec::new();
                colors(&ferroui_printing::record_page(&page, &ticket).commands, &mut found);
                assert!(!found.is_empty());
                found
            };
            let is_gray = |color: &Color| color.r == color.g && color.g == color.b;
            assert!(!of(OutputColor::Color).iter().all(is_gray));
            let gray = of(OutputColor::Grayscale);
            assert!(gray.iter().all(is_gray) && gray.iter().any(|color| !matches!(color.r, 0 | 255)), "{gray:?}");
            assert!(of(OutputColor::Monochrome).iter().all(|color| is_gray(color) && matches!(color.r, 0 | 255)));
        });
    }

    #[test]
    fn a_page_has_every_part_of_a_slide_as_the_printer_knows_it() {
        run(|| {
            let session = session();
            let shape = ferroui_drawingml::geometry::PresetShape::from_name("rect").unwrap();
            session.edit(|editor| {
                let bounds = ferroui_drawingml::transform::EmuRect::new(914_400, 914_400, 3_000_000, 1_500_000);
                let geometry = ferroui_drawingml::properties::Geometry::preset(shape);
                let drawn = ferroui_presentation::model::Shape::drawn(geometry, bounds);
                let id = editor.insert_shape("Insert Shape", drawn, "Rectangle").unwrap();
                editor.select(ferroui_presentation::edit::Selection::shape(id));
                editor.insert_text("Words")
            });
            let options = PresentationPrintOptions::default();
            let ticket = options.ticket(&session);
            let pages = session.print_pages(options.clone());
            pages.paginate(&ticket);
            let page = pages.get_preview_page(1, &ticket).unwrap();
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
            let document = session.pdf(&options, None).unwrap();
            assert!(document.starts_with(b"%PDF"));
            let size = session.laid_at(SheetRef::Slide(0)).unwrap().size;
            let media = format!("{} {}]", size.width * 0.75, size.height * 0.75);
            assert!(String::from_utf8_lossy(&document).contains(&media), "the page is as large as the slide");
        });
    }
}
