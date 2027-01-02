//! The PDF writer: the output is parsed back, its text extracted.

use super::pdf_reader::{number_after, reference_after, references, PdfFile};
use super::support::{ready, MemoryFile, PlainDocument};
use crate::pdf::sfnt::FontTables;
use crate::{
    print_to_pdf, write_pdf_document, IPrintProvider, ManagedPrintProvider, OutputColor, PageBrush, PageClip,
    PageCommand, PageFont, PageGlyph, PageGlyphRun, PageGradientStop, PageGroup, PageImageData, PagePen,
    PdfArea, PdfBookmark, PdfDocumentWriter, PdfElement, PdfLink, PdfNavigation, PdfNode, PdfOptions, PdfPlace, PdfRole,
    PdfStructure, PdfTarget, PreviewPageCountType, PrintDocument, PrintJob, PrintJobResult, PrintSettings, PrintTicket,
    RecordedPage,
};
use ferroui_base::media::fonts::testing::TestPlatformTypeface;
use ferroui_base::media::imaging::BitmapBlendingMode;
use ferroui_base::media::{
    Color, FillRule, FontSimulations, GeometryPath, GeometryPathSegment, GlyphTypeface, GradientSpreadMethod,
    IPlatformTypeface, PenLineCap, PenLineJoin,
};
use ferroui_base::{Matrix, Point, Rect, Size, Vector};
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Border, TextBlock};
use std::collections::BTreeSet;
use std::rc::Rc;

/// A TrueType font of 70 glyphs, from the test assets of the Skia backend.
const FONT: &[u8] = include_bytes!("../../Skia/FerroUI.Skia/test_assets/fonts/DF7segHMI.ttf");

pub(crate) fn typeface(simulations: FontSimulations) -> Rc<GlyphTypeface> {
    let platform: Rc<dyn IPlatformTypeface> =
        TestPlatformTypeface::from_bytes(FONT.to_vec(), FontSimulations::None).expect("the test font loads");
    GlyphTypeface::new(platform, simulations).expect("a glyph typeface")
}

fn rect_path(rect: Rect) -> GeometryPath {
    GeometryPath {
        fill_rule: FillRule::NonZero,
        segments: vec![
            GeometryPathSegment::MoveTo(Point::new(rect.x, rect.y)),
            GeometryPathSegment::LineTo(Point::new(rect.x + rect.width, rect.y)),
            GeometryPathSegment::QuadraticTo {
                control: Point::new(rect.x + rect.width, rect.y + rect.height),
                point: Point::new(rect.x, rect.y + rect.height),
            },
            GeometryPathSegment::Close,
        ],
    }
}

fn stops() -> Vec<PageGradientStop> {
    vec![
        PageGradientStop { offset: 0.2, color: Color::from_rgb(255, 0, 0) },
        PageGradientStop { offset: 0.5, color: Color::from_rgb(0, 255, 0) },
        PageGradientStop { offset: 0.9, color: Color::from_rgb(0, 0, 255) },
    ]
}

fn run(typeface: &Rc<GlyphTypeface>, glyphs: &[(u16, &str)], origin: Point) -> PageCommand {
    PageCommand::Glyphs(PageGlyphRun {
        font: PageFont { typeface: typeface.clone() },
        em_size: 24.0,
        origin,
        glyphs: glyphs
            .iter()
            .enumerate()
            .map(|(index, (id, text))| PageGlyph { id: *id, offset: Vector::new(index as f64 * 14.0, 0.0), text: text.to_string() })
            .collect(),
        brush: PageBrush::Solid(Color::from_rgb(0, 0, 0)),
    })
}

/// A page with every kind of command.
pub(crate) fn rich_page(typeface: &Rc<GlyphTypeface>) -> RecordedPage {
    let image = PageImageData {
        width: 2,
        height: 2,
        rgba: Rc::from(vec![255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 255, 255, 255, 0]),
    };
    RecordedPage {
        page_size: Size::new(400.0, 300.0),
        commands: vec![
            PageCommand::Fill { path: rect_path(Rect::new(10.0, 10.0, 100.0, 50.0)), brush: PageBrush::Solid(Color::from_argb(128, 10, 20, 30)) },
            PageCommand::Stroke {
                path: rect_path(Rect::new(10.0, 70.0, 100.0, 50.0)),
                pen: PagePen {
                    brush: PageBrush::Solid(Color::from_rgb(0, 0, 0)),
                    thickness: 2.0,
                    line_cap: PenLineCap::Round,
                    line_join: PenLineJoin::Bevel,
                    miter_limit: 10.0,
                    dashes: Some(vec![2.0, 1.0]),
                    dash_offset: 0.5,
                },
            },
            PageCommand::Fill {
                path: rect_path(Rect::new(120.0, 10.0, 100.0, 50.0)),
                brush: PageBrush::LinearGradient {
                    start: Point::new(120.0, 10.0),
                    end: Point::new(220.0, 10.0),
                    stops: stops(),
                    spread: GradientSpreadMethod::Pad,
                },
            },
            PageCommand::Fill {
                path: rect_path(Rect::new(120.0, 70.0, 100.0, 50.0)),
                brush: PageBrush::RadialGradient {
                    center: Point::new(170.0, 95.0),
                    origin: Point::new(170.0, 95.0),
                    radius_x: 50.0,
                    radius_y: 25.0,
                    stops: stops(),
                    spread: GradientSpreadMethod::Pad,
                },
            },
            PageCommand::Group(PageGroup {
                transform: Matrix::create_translation(0.0, 150.0),
                clip: Some(PageClip { path: rect_path(Rect::new(0.0, 0.0, 400.0, 150.0)) }),
                opacity: 0.5,
                blend: BitmapBlendingMode::SourceOver,
                opacity_mask: None,
                children: vec![
                    PageCommand::Image {
                        image,
                        opacity: 1.0,
                        source_rect: Rect::new(0.0, 0.0, 2.0, 2.0),
                        dest_rect: Rect::new(10.0, 10.0, 40.0, 40.0),
                    },
                    run(typeface, &[(17, "4"), (18, "2")], Point::new(60.0, 40.0)),
                ],
            }),
            run(typeface, &[(20, "P"), (21, "r"), (22, "i"), (23, "n"), (24, "t")], Point::new(10.0, 280.0)),
        ],
        unsupported: Vec::new(),
    }
}

#[test]
fn the_output_is_a_pdf_whose_objects_the_table_finds() {
    let typeface = typeface(FontSimulations::None);
    let bytes = write_pdf_document(
        &[rich_page(&typeface), rich_page(&typeface)],
        PdfOptions { title: Some("Rapport \u{e9}t\u{e9}".to_string()), ..PdfOptions::default() },
    );
    let pdf = PdfFile::parse(bytes.clone());
    let pages = pdf.pages();
    assert_eq!(2, pages.len());

    let page = pdf.dict(pages[0]);
    assert!(page.contains("/MediaBox [0 0 300 225]"), "{page}");
    let content = pdf.content(pages[0]);
    assert!(content.starts_with("0.75 0 0 -0.75 0 225 cm\n"), "{content}");
    for operator in [" rg\n", " RG\n", " sh\n", "/Fm0 Do\n", " gs\n", " d\n", "W n\n", " c\n", "f\n", "S\n", "BT\n", "ET\n"] {
        assert!(content.contains(operator), "{operator:?} in {content}");
    }
    assert!(content.contains("2 w 1 J 2 j 10 M\n[4 2] 1 d"), "the pen of the stroke");

    let resources = pdf.dict(reference_after(&page, "/Resources ").unwrap());
    assert!(resources.contains("/ShadingType 2") && resources.contains("/ShadingType 3"), "{resources}");
    assert!(resources.contains("/FunctionType 3"), "stitched stops");
    assert!(resources.contains("/ca 0.502"), "the alpha of the fill");
    assert!(resources.contains("/Im0") && resources.contains("/Fm0"), "{resources}");
    let image = pdf.dict(reference_after(&resources, "/Im0 ").unwrap());
    assert!(image.contains("/Width 2 /Height 2 /ColorSpace /DeviceRGB"), "{image}");
    assert!(image.contains("/SMask"), "the image has transparent pixels");
    let form_id = reference_after(&resources, "/Fm0 ").unwrap();
    let form = pdf.dict(form_id);
    assert!(form.contains("/Subtype /Form") && form.contains("/S /Transparency"), "{form}");
    // The group at half opacity holds the image, clipped to its rectangle, and the first run.
    let group = String::from_utf8(pdf.stream(form_id)).unwrap();
    assert!(group.contains(" re W n\n") && group.contains("/Im0 Do\n") && group.contains("BT\n"), "{group}");
    assert!(content.contains("/GS1 gs\n/Fm0 Do") || content.contains(" gs\n/Fm0 Do"), "{content}");

    let info = pdf.dict(reference_after(&pdf.trailer(), "/Info ").unwrap());
    let title: String = "Rapport \u{e9}t\u{e9}".encode_utf16().map(|unit| format!("{unit:04X}")).collect();
    assert!(info.contains(&format!("/Title <FEFF{title}>")), "{info}");
    assert!(info.contains("/Producer (FerroUI)"));

    // The same document gives the same bytes.
    assert_eq!(
        bytes,
        write_pdf_document(
            &[rich_page(&typeface), rich_page(&typeface)],
            PdfOptions { title: Some("Rapport \u{e9}t\u{e9}".to_string()), ..PdfOptions::default() }
        )
    );
}

#[test]
fn a_group_is_mixed_with_what_is_below() {
    let group = |blend, opacity| {
        PageCommand::Group(PageGroup {
            transform: Matrix::IDENTITY,
            clip: None,
            opacity,
            blend,
            opacity_mask: None,
            children: vec![PageCommand::Fill {
                path: rect_path(Rect::new(10.0, 10.0, 100.0, 50.0)),
                brush: PageBrush::Solid(Color::from_rgb(255, 255, 0)),
            }],
        })
    };
    let page = RecordedPage {
        page_size: Size::new(400.0, 300.0),
        commands: vec![
            group(BitmapBlendingMode::SourceOver, 1.0),
            group(BitmapBlendingMode::Multiply, 1.0),
            group(BitmapBlendingMode::ColorBurn, 0.5),
        ],
        unsupported: Vec::new(),
    };
    let pdf = PdfFile::parse(write_pdf_document(&[page], PdfOptions::default()));
    let content = pdf.content(pdf.pages()[0]);
    assert!(content.contains("/GS0 gs\n/Fm0 Do") && content.contains("/GS1 gs\n/Fm1 Do"), "{content}");
    assert!(!content.contains("/Fm2"), "the first group needs no form: {content}");
    let page = pdf.dict(pdf.pages()[0]);
    let resources = pdf.dict(reference_after(&page, "/Resources ").unwrap());
    assert!(resources.contains("/ca 1 /CA 1 /BM /Multiply >>"), "{resources}");
    assert!(resources.contains("/ca 0.5 /CA 0.5 /BM /ColorBurn >>"), "{resources}");
}

#[test]
fn text_is_embedded_as_a_subset_and_can_be_extracted() {
    let typeface = typeface(FontSimulations::None);
    let pdf = PdfFile::parse(write_pdf_document(&[rich_page(&typeface)], PdfOptions::default()));
    let page = pdf.pages()[0];
    assert_eq!("42Print", pdf.text(page));

    let fonts = pdf.fonts(page);
    assert_eq!(1, fonts.len(), "one font for both runs");
    let font = pdf.dict(fonts["F0"]);
    assert!(font.contains("/Subtype /Type0") && font.contains("/Encoding /Identity-H"), "{font}");
    let descendant = pdf.dict(reference_after(&font, "/DescendantFonts [").unwrap());
    assert!(descendant.contains("/Subtype /CIDFontType2") && descendant.contains("/CIDToGIDMap /Identity"), "{descendant}");
    assert!(descendant.contains("/W [17 ["), "widths of the glyphs used: {descendant}");
    let descriptor = pdf.dict(reference_after(&descendant, "/FontDescriptor ").unwrap());
    assert!(descriptor.contains("/FontName /AAAAAA+"), "{descriptor}");

    // The embedded program is the font with the outlines of the glyphs used alone.
    let program_id = reference_after(&descriptor, "/FontFile2 ").expect("a TrueType program");
    let program = pdf.stream(program_id);
    assert_eq!(number_after(&pdf.dict(program_id), "/Length1 ").unwrap() as usize, program.len());
    let original = &FontTables::faces(FONT)[0];
    let subset = &FontTables::faces(&program)[0];
    assert_eq!(original.glyph_count(), subset.glyph_count());
    assert!(subset.get(b"glyf").unwrap().len() < original.get(b"glyf").unwrap().len());
}

#[test]
fn a_subset_keeps_the_used_outlines_and_the_glyph_ids() {
    let original = &FontTables::faces(FONT)[0];
    let used: BTreeSet<u16> = [17, 18].into_iter().collect();
    let subset_bytes = original.subset_truetype(&used).expect("a subset");
    let subset = &FontTables::faces(&subset_bytes)[0];

    let loca = |tables: &FontTables, long: bool, glyph: usize| -> usize {
        let loca = tables.get(b"loca").unwrap();
        if long {
            u32::from_be_bytes(loca[glyph * 4..glyph * 4 + 4].try_into().unwrap()) as usize
        } else {
            u16::from_be_bytes(loca[glyph * 2..glyph * 2 + 2].try_into().unwrap()) as usize * 2
        }
    };
    let original_long = i16::from_be_bytes(original.get(b"head").unwrap()[50..52].try_into().unwrap()) != 0;
    assert_eq!(1, i16::from_be_bytes(subset.get(b"head").unwrap()[50..52].try_into().unwrap()), "long offsets");
    let glyph = |tables: &FontTables, long: bool, id: usize| -> Vec<u8> {
        let (start, end) = (loca(tables, long, id), loca(tables, long, id + 1));
        tables.get(b"glyf").unwrap()[start..end].to_vec()
    };
    // Glyph 18 is a composite of glyph 44, which is kept with it.
    for id in [0usize, 17, 18, 44] {
        let kept = glyph(subset, true, id);
        let source = glyph(original, original_long, id);
        assert_eq!(&source[..], &kept[..source.len()], "glyph {id} is kept");
    }
    for id in [5usize, 30, 69] {
        assert!(glyph(subset, true, id).is_empty(), "glyph {id} is emptied");
    }

    // The checksum of the whole font is the magic number of the `head` adjustment.
    let sum = subset_bytes.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    });
    assert_eq!(0xB1B0_AFBA, sum);
}

#[test]
fn simulated_styles_are_a_stroke_and_a_slant() {
    let typeface = typeface(FontSimulations::Bold | FontSimulations::Oblique);
    let page = RecordedPage {
        page_size: Size::new(200.0, 100.0),
        commands: vec![run(&typeface, &[(17, "4")], Point::new(10.0, 50.0))],
        unsupported: Vec::new(),
    };
    let pdf = PdfFile::parse(write_pdf_document(&[page], PdfOptions::default()));
    let content = pdf.content(pdf.pages()[0]);
    assert!(content.contains("2 Tr"), "{content}");
    assert!(content.contains("1 0 0.2 -1 10 50 Tm <0011> Tj"), "{content}");
    assert_eq!("4", pdf.text(pdf.pages()[0]));
}

#[test]
fn grayscale_output_is_written_in_device_gray() {
    let typeface = typeface(FontSimulations::None);
    let options = PdfOptions { output_color: OutputColor::Grayscale, ..PdfOptions::default() };
    let pdf = PdfFile::parse(write_pdf_document(&[rich_page(&typeface)], options));
    let page = pdf.pages()[0];
    let content = pdf.content(page);
    assert!(!content.contains(" rg\n") && !content.contains(" RG\n"), "{content}");
    assert!(content.contains(" g\n"));
    let resources = pdf.dict(reference_after(&pdf.dict(page), "/Resources ").unwrap());
    assert!(!resources.contains("/DeviceRGB"), "{resources}");
    let image = pdf.dict(reference_after(&resources, "/Im0 ").unwrap());
    assert!(image.contains("/ColorSpace /DeviceGray"), "{image}");
}

#[test]
fn an_image_is_known_by_its_pixels() {
    let page = |shade: u8| RecordedPage {
        page_size: Size::new(100.0, 100.0),
        commands: vec![PageCommand::Image {
            image: PageImageData { width: 16, height: 16, rgba: Rc::from(vec![shade; 16 * 16 * 4]) },
            opacity: 1.0,
            source_rect: Rect::new(0.0, 0.0, 16.0, 16.0),
            dest_rect: Rect::new(0.0, 0.0, 50.0, 50.0),
        }],
        unsupported: Vec::new(),
    };
    let mut writer = PdfDocumentWriter::new(PdfOptions::default());
    // Each page is gone when the next one is made, which then mostly gets the same memory.
    for shade in [10, 20, 30, 10] {
        writer.add_page(&page(shade));
    }
    let pdf = PdfFile::parse(writer.finish());
    let used: Vec<String> = pdf
        .pages()
        .into_iter()
        .map(|page| {
            let content = pdf.content(page);
            let start = content.find("/Im").expect("the page has an image");
            content[start..].split_whitespace().next().unwrap().to_owned()
        })
        .collect();
    assert_eq!(["/Im0", "/Im1", "/Im2", "/Im0"], used[..]);
}

#[test]
fn the_writer_lists_what_it_approximates() {
    let mut writer = PdfDocumentWriter::new(PdfOptions::default());
    let page = RecordedPage {
        page_size: Size::new(100.0, 100.0),
        commands: vec![PageCommand::Stroke {
            path: rect_path(Rect::new(0.0, 0.0, 10.0, 10.0)),
            pen: PagePen {
                brush: PageBrush::LinearGradient {
                    start: Point::new(0.0, 0.0),
                    end: Point::new(10.0, 0.0),
                    stops: stops(),
                    spread: GradientSpreadMethod::Reflect,
                },
                thickness: 1.0,
                line_cap: PenLineCap::Flat,
                line_join: PenLineJoin::Miter,
                miter_limit: 10.0,
                dashes: None,
                dash_offset: 0.0,
            },
        }],
        unsupported: vec!["effect"],
    };
    writer.add_page(&page);
    assert_eq!(1, writer.page_count());
    assert_eq!(&["effect", "gradient stroke"], writer.unsupported());
    PdfFile::parse(writer.finish());
}

#[test]
fn links_and_bookmarks_lead_to_their_places() {
    let typeface = typeface(FontSimulations::None);
    let mut writer = PdfDocumentWriter::new(PdfOptions {
        author: Some("A. Author".into()),
        language: Some("en-US".into()),
        ..PdfOptions::default()
    });
    writer.add_page(&rich_page(&typeface));
    writer.add_page(&rich_page(&typeface));
    let link = |page, target| PdfLink { page, area: Rect::new(20.0, 40.0, 100.0, 20.0), target, description: None };
    let mark = |title: &str, level, page, top| PdfBookmark { title: title.into(), level, place: PdfPlace { page, top } };
    writer.set_navigation(PdfNavigation {
        links: vec![
            PdfLink {
                description: Some("Reeds (wet)".into()),
                ..link(0, PdfTarget::Uri("https://example.com/a b?q=\u{e9}".into()))
            },
            link(0, PdfTarget::Place(PdfPlace { page: 1, top: 100.0 })),
            // Pages that were not printed.
            link(0, PdfTarget::Place(PdfPlace { page: 7, top: 0.0 })),
            link(5, PdfTarget::Uri("https://example.com".into())),
        ],
        bookmarks: vec![
            mark("One", 1, 0, 0.0),
            mark("Deep", 3, 0, 40.0),
            mark("Less deep", 2, 1, 20.0),
            mark("Lost", 2, 9, 0.0),
            mark("Two", 1, 1, 1_000.0),
        ],
        structure: None,
    });
    let pdf = PdfFile::parse(writer.finish());
    let pages = pdf.pages();

    let first = pdf.dict(pages[0]);
    let links = references(&first[first.find("/Annots [").expect("links")..]);
    assert_eq!(2, links.len(), "{first}");
    assert!(!pdf.dict(pages[1]).contains("/Annots"));
    let out = pdf.dict(links[0]);
    assert!(out.contains("/Subtype /Link /Rect [15 180 90 195]"), "{out}");
    assert!(out.contains("/URI (https://example.com/a%20b?q=%C3%A9)"), "{out}");
    assert!(out.contains("/Contents (Reeds \\(wet\\))"), "{out}");
    let inside = pdf.dict(links[1]);
    assert!(inside.contains(&format!("/Dest [{} 0 R /XYZ null 150 null]", pages[1])), "{inside}");

    let root = pdf.dict(pdf.root());
    assert!(root.contains("/Lang (en-US)"), "{root}");
    let outline = pdf.dict(reference_after(&root, "/Outlines ").unwrap());
    assert!(outline.contains("/Count 2"), "{outline}");
    let one = pdf.dict(reference_after(&outline, "/First ").unwrap());
    let two = pdf.dict(reference_after(&outline, "/Last ").unwrap());
    assert!(one.contains("/Title (One)") && one.contains("/Count -2"), "{one}");
    assert_eq!(reference_after(&one, "/Next "), reference_after(&outline, "/Last "));
    assert!(two.contains("/Title (Two)") && two.contains("/XYZ null 0 null") && !two.contains("/First"), "{two}");
    let deep = pdf.dict(reference_after(&one, "/First ").unwrap());
    let less = pdf.dict(reference_after(&one, "/Last ").unwrap());
    assert!(deep.contains("/Title (Deep)") && less.contains("/Title (Less deep)"), "{deep} {less}");
    assert_eq!(reference_after(&less, "/Prev "), reference_after(&one, "/First "));
    assert!(pdf.dict(reference_after(&pdf.trailer(), "/Info ").unwrap()).contains("/Author (A. Author)"));
}

#[test]
fn a_structure_has_what_the_pages_draw_in_its_areas() {
    let typeface = typeface(FontSimulations::None);
    let area = |page, x, y, width, height| PdfArea { page, area: Rect::new(x, y, width, height) };
    let part = |role, children| PdfElement { children, ..PdfElement::new(role) };
    let mut writer = PdfDocumentWriter::new(PdfOptions { compress: false, ..PdfOptions::default() });
    writer.set_navigation(PdfNavigation {
        links: vec![PdfLink {
            page: 0,
            area: Rect::new(38.0, 260.0, 42.0, 24.0),
            target: PdfTarget::Uri("https://example.com".into()),
            description: None,
        }],
        structure: Some(PdfStructure {
            parts: vec![
                PdfElement {
                    language: Some("pl".into()),
                    // The three last letters of the word are a link, and the paragraph goes on on the next page.
                    ..part(
                        PdfRole::Heading(2),
                        vec![
                            PdfNode::Content(vec![area(0, 10.0, 260.0, 28.0, 24.0)]),
                            PdfNode::Element(PdfElement {
                                links: vec![0],
                                ..part(PdfRole::Link, vec![PdfNode::Content(vec![area(0, 38.0, 260.0, 42.0, 24.0)])])
                            }),
                            PdfNode::Content(vec![area(1, 10.0, 260.0, 70.0, 24.0)]),
                        ],
                    )
                },
                PdfElement {
                    description: Some("Four (squares)".into()),
                    ..part(PdfRole::Figure, vec![PdfNode::Content(vec![area(0, 10.0, 160.0, 90.0, 40.0)])])
                },
                // Nothing is drawn there.
                part(PdfRole::Paragraph, vec![PdfNode::Content(vec![area(0, 300.0, 10.0, 50.0, 20.0)])]),
            ],
            edges: vec![area(1, 60.0, 170.0, 60.0, 24.0)],
        }),
        ..PdfNavigation::default()
    });
    writer.add_page(&rich_page(&typeface));
    writer.add_page(&rich_page(&typeface));
    let pdf = PdfFile::parse(writer.finish());
    let pages = pdf.pages();

    let root = pdf.dict(pdf.root());
    assert!(root.contains("/MarkInfo << /Marked true >>"), "{root}");
    let tree = pdf.dict(reference_after(&root, "/StructTreeRoot ").unwrap());
    let document = pdf.dict(reference_after(&tree, "/K ").unwrap());
    let parts = references(&document[document.find("/K [").unwrap()..]);
    assert_eq!(2, parts.len(), "{document}");
    let (heading, figure) = (pdf.dict(parts[0]), pdf.dict(parts[1]));
    assert!(heading.contains("/S /H2") && heading.contains("/Lang (pl)"), "{heading}");
    assert!(heading.contains(&format!("/Type /MCR /Pg {} 0 R", pages[1])), "{heading}");
    assert!(figure.contains("/Alt (Four \\(squares\\))"), "{figure}");
    assert!(figure.contains("/BBox [7.5 75 75 105]"), "{figure}");
    let link = pdf.dict(references(&heading[heading.find("/K [").unwrap()..])[0]);
    assert!(link.contains("/S /Link") && link.contains("/Type /OBJR"), "{link}");

    // Everything is marked, and the letters are divided where the link begins.
    let content = pdf.content(pages[0]);
    let marked = |from: &str| {
        let start = content.find(from).unwrap_or_else(|| panic!("{from} is not in {content}"));
        content[start..start + content[start..].find("EMC").unwrap()].to_owned()
    };
    assert_eq!(2, marked("/H2 << /MCID").matches(" Tj").count());
    assert_eq!(3, marked("/Link << /MCID").matches(" Tj").count());
    assert!(marked("/Figure << /MCID").contains(" Do"));
    assert_eq!(content.matches("BDC").count() + content.matches("BMC").count(), content.matches("EMC").count());
    assert!(!content.contains("/P <<"), "{content}");
    // The same picture is no part of the structure on the other page, and the word is one piece there.
    let other = pdf.content(pages[1]);
    assert!(!other.contains("/Figure") && other.contains("/H2 << /MCID 0 >> BDC"), "{other}");

    // From the marks back to the parts.
    let numbers = pdf.dict(reference_after(&tree, "/ParentTree ").unwrap());
    let first = pdf.dict(pages[0]);
    assert!(first.contains("/StructParents 0"), "{first}");
    let annotation = pdf.dict(references(&first[first.find("/Annots [").unwrap()..])[0]);
    assert!(annotation.contains("/StructParent 2") && numbers.contains(" 2 "), "{annotation} {numbers}");
}

/// The first glyph of a font is the sign for a letter that it does not have: archives must not have it as text.
#[test]
fn letters_that_a_font_does_not_have_are_drawn() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let typeface = typeface(FontSimulations::None);
    let glyphs = [(36, "A"), (0, "\u{4E2D}"), (37, "B")];
    let page = RecordedPage {
        page_size: Size::new(200.0, 100.0),
        commands: vec![run(&typeface, &glyphs, Point::new(10.0, 50.0))],
        unsupported: Vec::new(),
    };
    let pdf = PdfFile::parse(write_pdf_document(&[page], PdfOptions::default()));
    let page = pdf.pages()[0];
    let content = pdf.content(page);
    let drawn = content.find("/Span << /ActualText <FEFF4E2D> >> BDC").expect("the letter has its text");
    let end = drawn + content[drawn..].find("EMC").expect("the letter ends");
    assert!(content[drawn..end].contains(" Do"), "{content}");
    assert!(!content.contains("<0000> Tj"), "{content}");
    assert!(pdf.text(page).contains('A') && pdf.text(page).contains('B'));
}

#[test]
fn a_document_for_archives_says_what_it_is() {
    let typeface = typeface(FontSimulations::None);
    let options = PdfOptions {
        title: Some("Fish & <chips>".into()),
        author: Some("A. Author".into()),
        language: Some("en-GB".into()),
        is_archival: true,
        ..PdfOptions::default()
    };
    let write = |is_tagged: bool| {
        let mut writer = PdfDocumentWriter::new(options.clone());
        let structure = is_tagged.then(PdfStructure::default);
        writer.set_navigation(PdfNavigation { structure, ..PdfNavigation::default() });
        writer.add_page(&rich_page(&typeface));
        writer.finish()
    };
    let bytes = write(true);
    assert!(bytes == write(true), "the same document gives the same bytes");
    let pdf = PdfFile::parse(bytes.clone());
    assert!(pdf.trailer().contains("/ID [<"), "{}", pdf.trailer());
    let root = pdf.dict(pdf.root());
    let description = pdf.stream(reference_after(&root, "/Metadata ").unwrap());
    let description = String::from_utf8(description).unwrap();
    for part in [
        "<rdf:li xml:lang=\"x-default\">Fish &amp; &lt;chips&gt;</rdf:li>",
        "<dc:creator><rdf:Seq><rdf:li>A. Author</rdf:li></rdf:Seq></dc:creator>",
        "<pdfaid:part>2</pdfaid:part>",
        "<pdfaid:conformance>A</pdfaid:conformance>",
    ] {
        assert!(description.contains(part), "{part} is not in {description}");
    }
    assert!(root.contains("/S /GTS_PDFA1"), "{root}");
    let profile = pdf.stream(reference_after(&root, "/DestOutputProfile ").unwrap());
    let number = |at: usize| u32::from_be_bytes(profile[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(profile.len(), number(0));
    assert_eq!(b"mntrRGB XYZ ", &profile[12..24]);
    assert_eq!(b"acsp", &profile[36..40]);
    assert_eq!(9, number(128));
    for part in 0..9 {
        let (from, length) = (number(132 + part * 12 + 4), number(132 + part * 12 + 8));
        assert!(from % 4 == 0 && from + length <= profile.len());
    }
    // Without a structure it keeps the look only.
    assert!(String::from_utf8_lossy(&write(false)).contains("<pdfaid:conformance>B</pdfaid:conformance>"));
}

#[test]
fn print_to_pdf_writes_the_pages_of_a_document() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let document = PrintDocument::new();
    document.paginate(|document, _| document.set_preview_page_count(3, PreviewPageCountType::Final)).detach();
    document
        .add_pages(|document, _| {
            for number in 1..=3 {
                let text = TextBlock::new();
                text.set_text(Some(&format!("Page {number}")));
                document.add_page(text);
            }
            document.add_pages_complete();
        })
        .detach();
    let ticket = PrintTicket::new().with_page_ranges(vec![crate::PageRange::new(2, 3)]);
    let pdf = PdfFile::parse(print_to_pdf(document.document_source(), &ticket, Some("Report")).unwrap());
    assert_eq!(2, pdf.pages().len());
    // A4 in points.
    assert!(pdf.dict(pdf.pages()[0]).contains("/MediaBox [0 0 595.2756 841.8898]"), "{}", pdf.dict(pdf.pages()[0]));

    let empty = PrintTicket::new().with_page_ranges(vec![crate::PageRange::from_page(9)]);
    assert!(print_to_pdf(document.document_source(), &empty, None).is_err());
}

#[test]
fn the_managed_provider_saves_the_pdf_to_the_file_of_the_job() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let file = MemoryFile::new("report.pdf");
    let provider = ManagedPrintProvider::with_spooler(None, None);
    let settings = PrintSettings::new(None, PrintTicket::new()).with_output_file(file.clone());
    let job = PrintJob::new("Report", PlainDocument::new(2), settings);
    let result = ready(provider.print_async(job));
    assert_eq!(PrintJobResult::Submitted { page_count: 2 }, result);
    let pdf = PdfFile::parse(file.bytes.borrow().clone());
    assert_eq!(2, pdf.pages().len());
}

#[test]
fn borders_are_recorded_and_written_as_paths() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let red: Rc<dyn ferroui_base::media::IBrush> = ferroui_base::media::Brushes::red();
    let border = Border::new();
    border.set_background(Some(red));
    let document = crate::PaginatorDocumentSource::new(crate::PrintVisual::with_mode(
        {
            border.set_width(100.0);
            border.set_height(50.0);
            border.upcast()
        },
        crate::PrintVisualMode::ActualSize,
    ));
    let pdf = PdfFile::parse(print_to_pdf(document, &PrintTicket::new(), None).unwrap());
    let content = pdf.content(pdf.pages()[0]);
    assert!(content.contains("1 0 0 rg"), "the red background: {content}");
}
