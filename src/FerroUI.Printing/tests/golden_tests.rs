//! Golden page tests (#1900): reference documents (a visual, rich text across pages with page
//! numbers, a table document of WinUI's `PrintDocument`) are paginated, recorded and compared with
//! the recordings kept under `tests/golden/`, and printed to PDF, whose text is extracted and
//! compared with the text of the documents.
//!
//! The recordings are backend-neutral (the commands the vector writers and the GPU rasterizer
//! get), drawn with the deterministic text harness, so they are the same on every host. A golden
//! file that is missing is written and the test fails, so that it is reviewed and committed;
//! `FERROUI_PRINTING_GOLDEN=update` writes every golden file again (after a deliberate change of
//! the output). The GPU rasterization of pages is compared with the reference backend where a
//! device exists, in the comparison harness of the render backends (`printing_tests.rs` of
//! `ferroui-render-backends-comparison`).

use super::pdf_reader::PdfFile;
use crate::{
    print_to_pdf, record_page, IPrintDocumentSource, PageBrush, PageClip, PageCommand, PageGroup, PageMediaSize,
    PageMediaSizeName, PageOrientation, PaginatorDocumentSource, PreviewPageCountType, PrintDocument,
    PrintPageTemplate, PrintTicket, PrintVisual, PrintVisualMode, RecordedPage, RichTextPaginator,
};
use ferroui_base::layout::Orientation;
use ferroui_base::media::imaging::BitmapBlendingMode;
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::text_formatting::testing::TextTestScope;
use ferroui_base::media::{Color, GeometryPath, GeometryPathSegment, IBrush};
use ferroui_base::{CornerRadius, Matrix, Point, Ref, Thickness};
use ferroui_controls::documents::Paragraph;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Border, RichTextBlock, StackPanel, TextBlock};
use std::fmt::Write as _;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::rc::Rc;

/// The environment variable that writes the golden files again.
const UPDATE: &str = "FERROUI_PRINTING_GOLDEN";

fn brush(color: Color) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(color))
}

fn text(value: &str) -> Ref<TextBlock> {
    let block = TextBlock::new();
    block.set_text(Some(value));
    block
}

fn words(from: usize, count: usize) -> String {
    (from..from + count).map(|n| format!("word{n}")).collect::<Vec<_>>().join(" ")
}

// The reference documents.

/// A card printed through `PrintVisual`, scaled to fit an A5 page.
fn visual_document() -> (Rc<dyn IPrintDocumentSource>, PrintTicket) {
    let panel = StackPanel::new();
    panel.set_orientation(Orientation::Vertical);
    panel.set_spacing(6.0);
    panel.children().add(text("Quarterly revenue"));
    for (width, color) in [(120.0, Color::from_rgb(0x00, 0x63, 0xB1)), (180.0, Color::from_rgb(0x10, 0x7C, 0x10))] {
        let bar = Border::new();
        bar.set_width(width);
        bar.set_height(12.0);
        bar.set_background(Some(brush(color)));
        panel.children().add(bar);
    }
    let card = Border::new();
    card.set_width(240.0);
    card.set_height(120.0);
    card.set_padding(Thickness::uniform(10.0));
    card.set_background(Some(brush(Color::from_rgb(0xF3, 0xF3, 0xF3))));
    card.set_border_brush(Some(brush(Color::from_rgb(0x8A, 0x8A, 0x8A))));
    card.set_border_thickness(Thickness::uniform(1.0));
    card.set_corner_radius(CornerRadius::uniform(6.0));
    card.set_child(panel);
    let document = PaginatorDocumentSource::new(PrintVisual::with_mode(card.upcast(), PrintVisualMode::ScaleToFit));
    (document, PrintTicket::new().with_page_media_size(PageMediaSize::new(PageMediaSizeName::IsoA5)))
}

/// The words of the rich text document.
const RICH_WORDS: usize = 240;

/// Rich text across small pages, with page numbers.
fn rich_text_document() -> (Rc<dyn IPrintDocumentSource>, PrintTicket) {
    let block = RichTextBlock::new();
    for paragraph in 0..4 {
        block.blocks().add(Paragraph::with_text(&words(paragraph * RICH_WORDS / 4 + 1, RICH_WORDS / 4)));
    }
    let document =
        PaginatorDocumentSource::new(RichTextPaginator::with_template(block, PrintPageTemplate::page_numbers()));
    let ticket = PrintTicket::new()
        .with_page_media_size(PageMediaSize::custom(300.0, 240.0))
        .with_page_margins(Thickness::uniform(20.0));
    (document, ticket)
}

/// The rows of the table document.
const TABLE_ROWS: usize = 12;

/// WinUI's `PrintDocument`: two pages of table rows added in `AddPages`, in landscape.
fn table_document() -> (Rc<dyn IPrintDocumentSource>, PrintTicket) {
    let document = PrintDocument::new();
    document.paginate(|document, _| document.set_preview_page_count(2, PreviewPageCountType::Final)).detach();
    document
        .add_pages(|document, _| {
            for page in 0..2 {
                let rows = StackPanel::new();
                rows.set_orientation(Orientation::Vertical);
                rows.children().add(text(&format!("Table page {}", page + 1)));
                for row in 0..TABLE_ROWS / 2 {
                    let number = page * TABLE_ROWS / 2 + row + 1;
                    let line = Border::new();
                    line.set_border_brush(Some(brush(Color::from_rgb(0xC0, 0xC0, 0xC0))));
                    line.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));
                    line.set_child(text(&format!("Row{number} Item{number} Amount{}", number * 25)));
                    rows.children().add(line);
                }
                document.add_page(rows);
            }
            document.add_pages_complete();
        })
        .detach();
    let ticket = PrintTicket::new().with_page_orientation(PageOrientation::Landscape);
    (document.document_source(), ticket)
}

/// The pages of `document` for `ticket`, recorded as a job records them: each in the call that
/// gives it, as a page is only valid there (a `PrintDocument` takes the content of a page out of
/// its root once the call returns, so that it can be added again).
fn recorded_pages(document: &Rc<dyn IPrintDocumentSource>, ticket: &PrintTicket) -> Vec<RecordedPage> {
    document.paginate(ticket);
    let mut pages = Vec::new();
    document.add_pages(ticket, &mut |page| {
        pages.push(record_page(&page, ticket));
        ControlFlow::Continue(())
    });
    pages
}

// The text form of a recording.

/// A number rounded to hundredths, without a sign on zero.
fn n(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == 0.0 {
        "0".to_string()
    } else {
        format!("{rounded}")
    }
}

fn point(p: Point) -> String {
    format!("{},{}", n(p.x), n(p.y))
}

fn color(c: Color) -> String {
    format!("#{:02X}{:02X}{:02X}{:02X}", c.a, c.r, c.g, c.b)
}

fn matrix(m: &Matrix) -> String {
    format!("[{} {} {} {} {} {}]", n(m.m11), n(m.m12), n(m.m21), n(m.m22), n(m.m31), n(m.m32))
}

fn path(path: &GeometryPath) -> String {
    let mut out = format!("{:?}", path.fill_rule);
    for segment in &path.segments {
        match segment {
            GeometryPathSegment::MoveTo(p) => write!(out, " M{}", point(*p)),
            GeometryPathSegment::LineTo(p) => write!(out, " L{}", point(*p)),
            GeometryPathSegment::QuadraticTo { control, point: p } => write!(out, " Q{} {}", point(*control), point(*p)),
            GeometryPathSegment::CubicTo { control1, control2, point: p } => {
                write!(out, " C{} {} {}", point(*control1), point(*control2), point(*p))
            }
            GeometryPathSegment::Close => write!(out, " Z"),
        }
        .expect("a string takes the text");
    }
    out
}

fn page_brush(brush: &PageBrush) -> String {
    match brush {
        PageBrush::Solid(c) => color(*c),
        PageBrush::LinearGradient { start, end, stops, spread } => format!(
            "linear {} {} {:?} [{}]",
            point(*start),
            point(*end),
            spread,
            stops.iter().map(|stop| format!("{} {}", n(stop.offset), color(stop.color))).collect::<Vec<_>>().join(", ")
        ),
        PageBrush::RadialGradient { center, origin, radius_x, radius_y, stops, spread } => format!(
            "radial {} {} {} {} {:?} [{}]",
            point(*center),
            point(*origin),
            n(*radius_x),
            n(*radius_y),
            spread,
            stops.iter().map(|stop| format!("{} {}", n(stop.offset), color(stop.color))).collect::<Vec<_>>().join(", ")
        ),
    }
}

fn group(out: &mut String, group: &PageGroup, depth: usize) {
    let indent = "  ".repeat(depth);
    let clip = group.clip.as_ref().map_or_else(String::new, |PageClip { path: clip }| format!(" clip {}", path(clip)));
    let mask = if group.opacity_mask.is_some() { " mask" } else { "" };
    let blend = match group.blend {
        BitmapBlendingMode::SourceOver => String::new(),
        blend => format!(" blend {blend:?}"),
    };
    writeln!(out, "{indent}group {} opacity {}{clip}{mask}{blend}", matrix(&group.transform), n(group.opacity)).expect("text");
    commands(out, &group.children, depth + 1);
}

fn commands(out: &mut String, list: &[PageCommand], depth: usize) {
    let indent = "  ".repeat(depth);
    for command in list {
        match command {
            PageCommand::Group(inner) => group(out, inner, depth),
            PageCommand::Fill { path: fill, brush } => {
                writeln!(out, "{indent}fill {} {}", page_brush(brush), path(fill)).expect("text")
            }
            PageCommand::Stroke { path: stroke, pen } => writeln!(
                out,
                "{indent}stroke {} {} {:?} {:?} {}",
                page_brush(&pen.brush),
                n(pen.thickness),
                pen.line_cap,
                pen.line_join,
                path(stroke)
            )
            .expect("text"),
            PageCommand::Glyphs(run) => {
                let characters: String = run.glyphs.iter().map(|glyph| glyph.text.as_str()).collect();
                let last = run.glyphs.last().map_or_else(String::new, |glyph| format!("{},{}", n(glyph.offset.x), n(glyph.offset.y)));
                writeln!(
                    out,
                    "{indent}glyphs {:?} {} at {} {} {} glyphs, last at {last}: {characters:?}",
                    run.font.typeface.family_name(),
                    n(run.em_size),
                    point(run.origin),
                    page_brush(&run.brush),
                    run.glyphs.len()
                )
                .expect("text")
            }
            PageCommand::Image { image, opacity, source_rect, dest_rect } => writeln!(
                out,
                "{indent}image {}x{} opacity {} from {},{} {}x{} into {},{} {}x{}",
                image.width,
                image.height,
                n(*opacity),
                n(source_rect.x),
                n(source_rect.y),
                n(source_rect.width),
                n(source_rect.height),
                n(dest_rect.x),
                n(dest_rect.y),
                n(dest_rect.width),
                n(dest_rect.height)
            )
            .expect("text"),
        }
    }
}

/// The text form of the recorded pages of a document.
fn describe(name: &str, ticket: &PrintTicket, recorded: &[RecordedPage]) -> String {
    let mut out = String::new();
    let margins = ticket.page_margins;
    writeln!(
        out,
        "document {name}: {} {:?}, margins {} {} {} {}, {} page(s)",
        ticket.page_media_size.display_name(),
        ticket.page_orientation,
        n(margins.left),
        n(margins.top),
        n(margins.right),
        n(margins.bottom),
        recorded.len()
    )
    .expect("text");
    for (index, page) in recorded.iter().enumerate() {
        let missing = if page.is_complete() { String::new() } else { format!(", not recorded: {}", page.unsupported.join(", ")) };
        writeln!(out, "page {} {}x{}{missing}", index + 1, n(page.page_size.width), n(page.page_size.height)).expect("text");
        commands(&mut out, &page.commands, 1);
    }
    out
}

/// Compares `actual` with the golden file of `name`; see the module.
fn check_golden(name: &str, actual: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden").join(format!("{name}.txt"));
    let update = std::env::var(UPDATE).is_ok_and(|value| value == "update");
    let expected = std::fs::read_to_string(&path).ok().map(|text| text.replace("\r\n", "\n"));
    match expected {
        Some(expected) if !update => {
            if expected != actual {
                let line = expected
                    .lines()
                    .zip(actual.lines())
                    .position(|(a, b)| a != b)
                    .unwrap_or_else(|| expected.lines().count().min(actual.lines().count()));
                panic!(
                    "the recorded pages of {name} differ from tests/golden/{name}.txt at line {}:\n  golden: {}\n  actual: {}\n(after a deliberate change of the output: {UPDATE}=update)",
                    line + 1,
                    expected.lines().nth(line).unwrap_or("<end>"),
                    actual.lines().nth(line).unwrap_or("<end>")
                );
            }
        }
        _ => {
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("the golden folder is created");
            std::fs::write(&path, actual).expect("the golden file is written");
            assert!(update, "tests/golden/{name}.txt was written: review it and commit it");
        }
    }
}

/// Records the pages of a reference document and compares them with its golden file.
fn golden(name: &str, (document, ticket): (Rc<dyn IPrintDocumentSource>, PrintTicket)) -> usize {
    let recorded = recorded_pages(&document, &ticket);
    assert!(!recorded.is_empty(), "{name} has pages");
    check_golden(name, &describe(name, &ticket, &recorded));
    recorded.len()
}

/// The text of each page of the PDF of a document, without white space.
fn pdf_text(document: Rc<dyn IPrintDocumentSource>, ticket: &PrintTicket) -> Vec<String> {
    let pdf = PdfFile::parse(print_to_pdf(document, ticket, Some("Golden")).expect("the document prints to PDF"));
    pdf.pages().into_iter().map(|page| pdf.text(page).split_whitespace().collect()).collect()
}

fn squeeze(value: &str) -> String {
    value.split_whitespace().collect()
}

#[test]
fn a_visual_scaled_to_fit_a_page_records_as_its_golden() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let _text = TextTestScope::new();
    assert_eq!(1, golden("visual", visual_document()));

    let (document, ticket) = visual_document();
    assert_eq!(vec![squeeze("Quarterly revenue")], pdf_text(document, &ticket));
}

#[test]
fn rich_text_across_pages_records_as_its_golden_and_keeps_every_word_in_the_pdf() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let _text = TextTestScope::new();
    let count = golden("rich_text", rich_text_document());
    assert!(count > 2, "the text takes several pages, got {count}");

    // Each page has its number and goes on where the page before ended; no word is lost or
    // printed twice.
    let (document, ticket) = rich_text_document();
    let pages = pdf_text(document, &ticket);
    assert_eq!(count, pages.len());
    let mut body = String::new();
    for (index, page) in pages.iter().enumerate() {
        let number = format!("Page{}of{count}", index + 1);
        assert!(page.contains(&number), "page {} has its number: {page}", index + 1);
        body.push_str(&page.replacen(&number, "", 1));
    }
    assert_eq!(squeeze(&words(1, RICH_WORDS)), body);
}

#[test]
fn a_print_document_of_table_pages_records_as_its_golden_and_its_rows_are_in_the_pdf() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let _text = TextTestScope::new();
    assert_eq!(2, golden("table", table_document()));

    let (document, ticket) = table_document();
    let pages = pdf_text(document, &ticket);
    assert_eq!(2, pages.len());
    for (index, page) in pages.iter().enumerate() {
        let mut expected = format!("Tablepage{}", index + 1);
        for row in 0..TABLE_ROWS / 2 {
            let number = index * TABLE_ROWS / 2 + row + 1;
            write!(expected, "Row{number}Item{number}Amount{}", number * 25).expect("text");
        }
        assert_eq!(&expected, page);
    }
}

#[test]
fn golden_numbers_are_rounded_to_hundredths_without_a_signed_zero() {
    assert_eq!("0", n(-0.001));
    assert_eq!("0", n(0.0));
    assert_eq!("1.5", n(1.499_9));
    assert_eq!("-2.25", n(-2.25));
    assert_eq!("12", n(12.0));
}
