use crate::flow::{Content, FragmentKind};
use crate::objects::{FloatContent, Inline};
use crate::{Arrangement, Layout, Options, Outlining, PagePainter, PaintOptions, Reach, Scene};
use ferroui_document_text::TextContext;
use ferroui_drawingml::drawing::{DrawCommand, Layer};
use ferroui_openxml::ink::{Ink, InkBrush, InkPoint, InkStroke};
use ferroui_openxml::{ct, rel, Package};
use ferroui_platform_core::FerroLocator;
use ferroui_render::Renderer;
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use ferroui_rendering_contracts::media::IBrush;
use ferroui_rendering_contracts::platform::{
    IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl,
};
use ferroui_rendering_contracts::Rect;
use ferroui_word_model::docx::read_bytes;
use ferroui_word_model::edit::Editor;
use ferroui_word_model::{
    Block, Document, FormCheck, FormKind, FormList, Paragraph, Path, Position, StoryId, TextRange,
};
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;

const HEAD: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" "#,
    r#"xmlns:v="urn:schemas-microsoft-com:vml" "#,
    r#"xmlns:o="urn:schemas-microsoft-com:office:office" "#,
    r#"xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml""#,
);

/// Lines of 20 pixels whatever the font, so that the tests know where everything is.
const STYLES: &str = concat!(
    r#"<w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="20"/></w:rPr></w:rPrDefault>"#,
    r#"<w:pPrDefault><w:pPr><w:spacing w:line="300" w:lineRule="exact"/></w:pPr></w:pPrDefault>"#,
    r#"</w:docDefaults>"#,
);

/// A page with room for ten lines of 400 pixels.
const PAGE: &str = concat!(
    r#"<w:pgSz w:w="9000" w:h="6000"/>"#,
    r#"<w:pgMar w:top="1500" w:right="1500" w:bottom="1500" w:left="1500" w:header="300" w:footer="300" w:gutter="0"/>"#,
);

fn document(body: &str) -> Document {
    with_parts(&format!("{body}<w:sectPr>{PAGE}</w:sectPr>"), "", &[])
}

fn with_parts(body: &str, settings: &str, parts: &[(&str, &str, &str, &str)]) -> Document {
    let mut package = Package::new();
    let main = format!("<w:document {HEAD}><w:body>{body}</w:body></w:document>");
    package.add_related(
        "/",
        rel::OFFICE_DOCUMENT,
        "/word/document.xml",
        ct::WORD_DOCUMENT,
        main.into_bytes(),
    );
    let styles = format!("<w:styles>{STYLES}</w:styles>");
    let settings = format!("<w:settings>{settings}</w:settings>");
    let own = [
        (
            rel::STYLE_DEFINITIONS,
            ct::STYLE_DEFINITIONS,
            "/word/styles.xml",
            &*styles,
        ),
        (
            rel::DOCUMENT_SETTINGS,
            ct::DOCUMENT_SETTINGS,
            "/word/settings.xml",
            &*settings,
        ),
    ];
    for (relationship, content_type, name, content) in own.iter().chain(parts) {
        let content = content.replacen('>', &format!(" {HEAD}>"), 1);
        package.add_related(
            "/word/document.xml",
            relationship,
            name,
            content_type,
            content.into_bytes(),
        );
    }
    read_bytes(package.save().unwrap()).unwrap()
}

fn platform() -> Renderer {
    let renderer = Renderer::new().unwrap();
    FerroLocator::current_mutable()
        .bind::<dyn IFontManagerImpl>()
        .to_constant(renderer.font_manager().clone())
        .bind::<dyn ITextShaperImpl>()
        .to_constant(renderer.text_shaper().unwrap().clone())
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(renderer.render_interface().clone());
    renderer
}

fn laid_out(document: &Document) -> Layout {
    platform();
    let mut layout = Layout::new(Rc::new(TextContext::new()), document, Options::default());
    layout.finish();
    layout
}

/// The blocks and floating objects of a page with their places, a line for each.
fn describe(layout: &Layout, page: usize) -> String {
    let mut text = String::new();
    for part in layout.parts(page) {
        write!(text, "{:?}", part.kind).unwrap();
        writeln!(text, " at {:.0},{:.0}", part.left, part.top).unwrap();
        describe_content(&mut text, layout, &part.content, 1);
    }
    text
}

fn describe_content(text: &mut String, layout: &Layout, content: &Content, depth: usize) {
    let indent = "  ".repeat(depth);
    for fragment in &content.blocks {
        match &fragment.kind {
            FragmentKind::Paragraph(paragraph) => {
                let boxes = paragraph.boxes();
                let shape = paragraph
                    .node
                    .shape(layout.context(), &crate::shape::Live::default());
                let units = shape.text.text();
                let (from, to) = (
                    boxes.first().map_or(0, |line| line.line.start as usize),
                    boxes.last().map_or(0, |line| line.line.end as usize),
                );
                let words: String = String::from_utf16_lossy(&units[from..to])
                    .chars()
                    .take(24)
                    .collect();
                let lefts: Vec<String> = boxes
                    .iter()
                    .take(3)
                    .map(|line| format!("{:.0}", paragraph.left + line.left))
                    .collect();
                writeln!(
                    text,
                    "{indent}{:.0}..{:.0} {} lines at {} {words:?}",
                    paragraph.top,
                    paragraph.bottom,
                    boxes.len(),
                    lefts.join(","),
                )
                .unwrap();
            }
            FragmentKind::Table(table) => {
                writeln!(
                    text,
                    "{indent}{:.0}..{:.0} table at {:.0} width {:.0}",
                    table.top,
                    table.top + table.height,
                    table.left,
                    table.width
                )
                .unwrap();
                for cell in &table.cells {
                    writeln!(
                        text,
                        "{indent}  cell {},{} at {:.0},{:.0} size {:.0},{:.0}",
                        cell.row, cell.cell, cell.left, cell.top, cell.width, cell.height
                    )
                    .unwrap();
                    describe_content(text, layout, &cell.content, depth + 2);
                }
            }
        }
    }
    for float in &content.floats {
        writeln!(
            text,
            "{indent}float at {:.0},{:.0} size {:.0},{:.0}{}",
            float.left,
            float.top,
            float.width,
            float.height,
            if float.behind { " behind" } else { "" }
        )
        .unwrap();
        if let FloatContent::Blocks(content) = &float.content {
            describe_content(text, layout, content, depth + 1);
        }
    }
}

/// Prints the layout of a file, for looking into a problem:
/// `FILE=some.docx PAGE=0 cargo test -p ferroui-word-layout -- --ignored --nocapture describe_file`.
#[test]
#[ignore = "needs a file"]
fn describe_file() {
    let Ok(file) = std::env::var("FILE") else {
        return;
    };
    let page = std::env::var("PAGE")
        .ok()
        .and_then(|page| page.parse().ok())
        .unwrap_or(0);
    let layout = laid_out(&read_bytes(std::fs::read(file).unwrap()).unwrap());
    println!("{} pages\n{}", layout.page_count(), describe(&layout, page));
}

#[test]
fn paragraphs_fill_pages() {
    let layout = laid_out(&document(
        &"<w:p><w:r><w:t>Text</w:t></w:r></w:p>".repeat(25),
    ));
    assert_eq!(layout.page_count(), 3);
    let first = describe(&layout, 0);
    assert!(
        first.starts_with("Body at 0,0\n  100..120 1 lines at 100 \"Text\"\n"),
        "{first}"
    );
    assert_eq!(first.lines().count(), 11);
    assert_eq!(describe(&layout, 2).lines().count(), 6);
}

#[test]
fn a_page_is_painted() {
    let renderer = platform();
    let layout = laid_out(&document(
        r#"<w:p><w:pPr><w:shd w:val="clear" w:fill="FF0000"/></w:pPr><w:r><w:t>Text</w:t></w:r></w:p>"#,
    ));
    let painter = PagePainter::new(renderer.render_interface().clone());
    let scene = layout.paint(0, &painter, PaintOptions::default()).unwrap();
    assert!(!scene.is_empty());
    assert!(layout.paint(1, &painter, PaintOptions::default()).is_none());
}

/// Walks with the caret over the whole body: every place has a caret, and a click on the caret
/// finds the place again. Returns what went wrong and the count of the places.
fn walk(layout: &Layout, painter: &PagePainter, most: usize) -> (Vec<String>, usize) {
    let locator = layout.locator(painter);
    let mut wrong = Vec::new();
    let mut at = layout.context().document.start_of(StoryId::BODY);
    let mut page = 0;
    let mut count = 0;
    loop {
        count += 1;
        match locator.caret(&at, false, page) {
            None => wrong.push(format!("no caret at {at:?}")),
            Some(caret) => {
                page = caret.page;
                let place = caret.place.bounds();
                let middle = (place.x, place.y + place.height / 2.0);
                let found = locator.hit(page, middle, crate::Reach::Body);
                let back = found.as_ref().and_then(|hit| {
                    hit.object.is_none().then(|| {
                        locator
                            .caret(&hit.position, hit.trailing, page)
                            .map(|caret| {
                                let other = caret.place.bounds();
                                (other.x - place.x).abs() + (other.y - place.y).abs() * 0.1
                            })
                    })?
                });
                if back.is_some_and(|away| away > 1.5) {
                    let hit = found.unwrap();
                    let (to, trailing) = (&hit.position, hit.trailing);
                    wrong.push(format!(
                        "{at:?} at {middle:?} of {page} gives {to:?} {trailing}"
                    ));
                }
            }
        }
        match locator.next(&at) {
            Some(next) if count < most => {
                if next <= at {
                    wrong.push(format!("{next:?} follows {at:?}"));
                    break;
                }
                // In front of hidden text and behind it is the same place.
                let back = locator.previous(&next);
                let place = |at: &Position| locator.caret(at, false, page).map(|caret| caret.place);
                if back.as_ref() != Some(&at) && back.as_ref().and_then(place) != place(&at) {
                    wrong.push(format!("{back:?} precedes {next:?} and not {at:?}"));
                }
                at = next;
            }
            _ => break,
        }
    }
    (wrong, count)
}

/// Goes down line by line to the end and up again. Returns the count of the lines both ways.
fn down_and_up(layout: &Layout, painter: &PagePainter) -> (usize, usize) {
    let locator = layout.locator(painter);
    let mut at = (layout.context().document.start_of(StoryId::BODY), false);
    let mut page = 0;
    let x = locator
        .caret(&at.0, false, 0)
        .map_or(0.0, |caret| caret.place.bounds().x + 20.0);
    let mut counts = [0, 0];
    for (up, count) in [false, true].into_iter().zip(&mut counts) {
        while let Some(hit) = locator.beside_line(&at.0, at.1, x, up, page) {
            *count += 1;
            at = (hit.position, hit.trailing);
            page = locator.page_of(&at.0, page).unwrap_or(page);
            if *count > 100_000 {
                break;
            }
        }
    }
    (counts[0], counts[1])
}

fn paragraph(props: &str, text: &str) -> String {
    format!("<w:p><w:pPr>{props}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>")
}

/// The first words of the paragraphs of each page.
fn words(layout: &Layout) -> Vec<Vec<String>> {
    let quoted = |line: &str| Some(line.split('"').nth(1)?.to_owned());
    (0..layout.page_count())
        .map(|page| describe(layout, page).lines().filter_map(quoted).collect())
        .collect()
}

#[test]
fn a_heading_goes_with_its_text() {
    let mut body = paragraph("", "Text").repeat(9);
    body += &paragraph("<w:keepNext/>", "Heading");
    body += &paragraph("", "Below");
    let pages = words(&laid_out(&document(&body)));
    assert_eq!(pages[0].len(), 9);
    assert_eq!(pages[1], ["Heading", "Below"]);
}

#[test]
fn two_lines_stay_together_at_the_end_of_a_page() {
    let long = "word ".repeat(40);
    let body = paragraph("", "Text").repeat(9) + &paragraph("<w:widowControl/>", &long);
    let layout = laid_out(&document(&body));
    assert_eq!(words(&layout)[0].len(), 9);
    let body =
        paragraph("", "Text").repeat(9) + &paragraph(r#"<w:widowControl w:val="0"/>"#, &long);
    let layout = laid_out(&document(&body));
    assert_eq!(words(&layout)[0].len(), 10);
}

#[test]
fn the_head_of_a_table_repeats() {
    let row = |props: &str, text: &str| {
        format!(
            r#"<w:tr><w:trPr>{props}</w:trPr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>{}</w:tc></w:tr>"#,
            paragraph("", text)
        )
    };
    let body = format!(
        r#"<w:tbl><w:tblGrid><w:gridCol w:w="3000"/></w:tblGrid>{}{}</w:tbl><w:p/>"#,
        row("<w:tblHeader/>", "Head"),
        row("", "Row").repeat(15)
    );
    let pages = words(&laid_out(&document(&body)));
    assert_eq!(pages[0].len(), 10);
    assert_eq!(pages[1][0], "Head");
    assert_eq!(pages[1].iter().filter(|word| *word == "Row").count(), 6);
}

#[test]
fn notes_stand_at_the_foot_of_their_page() {
    let note = concat!(
        r#"<w:footnotes><w:footnote w:id="1">"#,
        r#"<w:p><w:r><w:t>A note</w:t></w:r></w:p></w:footnote></w:footnotes>"#,
    );
    let parts = [(rel::FOOTNOTES, ct::FOOTNOTES, "/word/footnotes.xml", note)];
    let mark = r#"<w:p><w:r><w:t>Text</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r></w:p>"#;
    let body = mark.to_owned() + &paragraph("", "Text").repeat(9);
    let body = format!("{body}<w:sectPr>{PAGE}</w:sectPr>");
    let layout = laid_out(&with_parts(&body, "", &parts));
    let first = describe(&layout, 0);
    assert!(first.contains("Footnote at 100,280"), "{first}");
    // The note and the line over it take the room of two lines.
    assert_eq!(layout.page_count(), 2);
}

#[test]
fn an_edit_makes_few_pages_again() {
    let mut document = document(&paragraph("", "Text").repeat(200));
    let mut layout = laid_out(&document);
    let pages = layout.page_count();
    assert_eq!(pages, 20);
    let kept: Vec<usize> = layout.places();
    let mut story = document.body().as_ref().clone();
    story.blocks[95] = std::sync::Arc::new(Block::Paragraph(Paragraph::new("Other")));
    document.set_story(StoryId::BODY, std::sync::Arc::new(story));
    layout.update(&document, Options::default());
    layout.finish();
    assert_eq!(layout.page_count(), pages);
    let same = layout
        .places()
        .iter()
        .zip(&kept)
        .filter(|(one, other)| one == other)
        .count();
    assert!(same >= pages - 2, "{same} of {pages} pages were kept");
    assert_eq!(words(&layout)[9][5], "Other");
}

/// Everything a caret can stand in: text in both directions, a table with a cell over two rows, a
/// field, and a text box.
const EVERYTHING: &str = concat!(
    r#"<w:p><w:r><w:t>One two </w:t></w:r><w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple>"#,
    r#"<w:r><w:t xml:space="preserve"> three. </w:t><w:tab/><w:t>End</w:t></w:r></w:p>"#,
    r#"<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t>&#x5E9;&#x5DC;&#x5D5;&#x5DD; 123</w:t></w:r></w:p>"#,
    r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
    r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>Left</w:t></w:r></w:p></w:tc>"#,
    r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Top</w:t></w:r></w:p></w:tc></w:tr>"#,
    r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:vMerge/></w:tcPr><w:p/></w:tc>"#,
    r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Bottom</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
    r#"<w:p><w:r><w:pict><v:rect style="position:absolute;margin-left:200pt;margin-top:0;width:80pt;height:40pt;z-index:5">"#,
    r#"<v:textbox><w:txbxContent><w:p><w:r><w:t>Boxed</w:t></w:r></w:p></w:txbxContent></v:textbox></v:rect></w:pict></w:r>"#,
    r#"<w:r><w:t>Last</w:t></w:r></w:p>"#,
);

#[test]
fn every_place_has_a_caret() {
    let renderer = platform();
    let layout = laid_out(&document(EVERYTHING));
    let painter = PagePainter::new(renderer.render_interface().clone());
    let (wrong, count) = walk(&layout, &painter, 1_000);
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(count, 51);
}

#[test]
fn the_caret_goes_down_through_a_table() {
    let renderer = platform();
    let layout = laid_out(&document(EVERYTHING));
    let painter = PagePainter::new(renderer.render_interface().clone());
    let locator = layout.locator(&painter);
    let start = Position::new(StoryId::BODY, Path::top(2).inside(0, 1, 0), 1);
    let x = locator.caret(&start, false, 0).unwrap().place.bounds().x;
    let down = locator.beside_line(&start, false, x, false, 0).unwrap();
    assert_eq!(down.position.path, Path::top(2).inside(1, 1, 0));
    let up = locator.beside_line(&start, false, x, true, 0).unwrap();
    assert_eq!(up.position.path, Path::top(1));
    let out = locator
        .beside_line(&down.position, false, x, false, 0)
        .unwrap();
    assert_eq!(out.position.path, Path::top(3));
}

#[test]
fn lines_go_from_top_to_bottom() {
    let renderer = platform();
    let drawing = concat!(
        r#"<w:r><w:pict><v:rect style="position:absolute;margin-left:30pt;margin-top:60pt;"#,
        r#"width:60pt;height:30pt;z-index:5;mso-position-horizontal-relative:page;"#,
        r#"mso-position-vertical-relative:page"/></w:pict></w:r>"#,
    );
    let text = "word ".repeat(30);
    let body = format!("<w:p>{drawing}<w:r><w:t>{text}</w:t></w:r></w:p>");
    let section = format!(r#"<w:sectPr>{PAGE}<w:textDirection w:val="tbRl"/></w:sectPr>"#);
    let layout = laid_out(&with_parts(&format!("{body}{section}"), "", &[]));
    let painter = PagePainter::new(renderer.render_interface().clone());
    let locator = layout.locator(&painter);
    // The page is 600 by 400 with margins of 100: the first line is at the right side.
    let start = Position::new(StoryId::BODY, Path::top(0), 1);
    let first = locator.caret(&start, false, 0).unwrap();
    assert_eq!(first.place.turns(), 1);
    let bounds = first.place.bounds();
    assert!((first.along() - 100.0).abs() < 1.0, "{bounds:?}");
    assert!(bounds.x >= 480.0 && bounds.right() <= 500.5, "{bounds:?}");
    // One character on is further down, and the next line is further left.
    let next = locator
        .caret(&start.with_offset(2), false, 0)
        .unwrap()
        .place
        .bounds();
    assert!(next.y > bounds.y && (next.x - bounds.x).abs() < 0.1);
    let below = locator
        .beside_line(&start, false, first.along(), false, 0)
        .unwrap();
    let below = locator.caret(&below.position, below.trailing, 0).unwrap();
    let under = below.place.bounds();
    assert!((bounds.x - under.x - 20.0).abs() < 1.0, "{under:?}");
    assert!((below.along() - first.along()).abs() < 1.0);
    // A click finds the place again, and the shape stands upright where the page has it.
    let point = (under.center().x, under.y + 0.5);
    let hit = locator.hit(0, point, crate::Reach::Body).unwrap();
    let again = locator.caret(&hit.position, hit.trailing, 0).unwrap();
    assert_eq!(again.place.bounds(), under);
    let object = Position::new(StoryId::BODY, Path::top(0), 0);
    let place = locator.object(&object, 0).unwrap().place.bounds();
    assert_eq!(
        (place.x, place.y, place.width, place.height),
        (40.0, 80.0, 80.0, 40.0)
    );
    let (wrong, count) = walk(&layout, &painter, 1_000);
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(count, 150);
    let options = PaintOptions::default();
    assert!(layout.paint(0, &painter, options).is_some());
}

#[test]
fn east_asian_text_can_fit_and_stand_in_two_lines() {
    let renderer = platform();
    let body = concat!(
        r#"<w:p><w:r><w:rPr><w:fitText w:val="3000" w:id="1"/></w:rPr><w:t>abcd</w:t></w:r>"#,
        r#"<w:r><w:t>x</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:eastAsianLayout w:id="2" w:combine="1"/></w:rPr>"#,
        r#"<w:t xml:space="preserve">wide wide </w:t></w:r><w:r><w:rPr><w:b/><w:eastAsianLayout w:id="2" w:combine="1"/>"#,
        r#"</w:rPr><w:t>wide wide</w:t></w:r><w:r><w:t>x</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>wide wide wide wide</w:t></w:r></w:p>"#,
    );
    let layout = laid_out(&document(body));
    let painter = PagePainter::new(renderer.render_interface().clone());
    let locator = layout.locator(&painter);
    let x = |paragraph: usize, offset: usize| {
        let at = Position::new(StoryId::BODY, Path::top(paragraph), offset);
        locator.caret(&at, false, 0).unwrap().place.bounds().x
    };
    // 3000 twips are 200 pixels.
    assert!((x(0, 4) - x(0, 0) - 200.0).abs() < 0.5);
    // Half the size and half the length.
    let (small, large) = (x(1, 19) - x(1, 0), x(2, 19) - x(2, 0));
    assert!(
        small > large * 0.2 && small < large * 0.35,
        "{small} {large}"
    );
    let (wrong, _) = walk(&layout, &painter, 1_000);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The text of each line in the small texts of a paragraph with where they are, and how many lines
/// are drawn.
fn small_texts(layout: &Layout, paragraph: usize) -> (Vec<(String, f64, f64)>, usize) {
    let parts = layout.parts(0);
    let blocks = parts.iter().flat_map(|part| &part.content.blocks);
    let fragment = blocks
        .filter_map(|fragment| match &fragment.kind {
            FragmentKind::Paragraph(paragraph) => Some(paragraph),
            FragmentKind::Table(_) => None,
        })
        .nth(paragraph)
        .expect("a paragraph");
    let live = crate::shape::Live::default();
    let shape = fragment.node.shape(layout.context(), &live);
    let (mut texts, mut strokes) = (Vec::new(), 0);
    for run in &shape.runs {
        let Some((_, Inline::Small(small))) = &run.object else {
            continue;
        };
        strokes += small.strokes.len();
        for (piece, place) in &small.pieces {
            let units = piece.shape.text();
            let units = &units[piece.line.start as usize..piece.line.end as usize];
            let (x, y) = (place.m31, place.m32);
            texts.push((String::from_utf16_lossy(units), x, y));
        }
    }
    (texts, strokes)
}

#[test]
fn two_lines_in_one_end_between_words() {
    let _renderer = platform();
    let run = |text: &str| {
        let props = r#"<w:eastAsianLayout w:id="2" w:combine="1"/>"#;
        let text = format!(r#"<w:t xml:space="preserve">{text}</w:t>"#);
        format!("<w:p><w:r><w:rPr>{props}</w:rPr>{text}</w:r></w:p>")
    };
    let body = run("a longer one") + &run("unbroken");
    let layout = laid_out(&document(&body));
    let lines = |paragraph: usize| -> Vec<String> {
        let (texts, _) = small_texts(&layout, paragraph);
        texts.into_iter().map(|(text, ..)| text).collect()
    };
    assert_eq!(lines(0), ["a longer ", "one"]);
    // One word has no other place than one between two letters.
    assert_eq!(lines(1).len(), 2);
    assert_eq!(lines(1).concat(), "unbroken");
}

#[test]
fn fields_draw_formulas_from_text() {
    let renderer = platform();
    let paragraph = |code: &str| {
        format!(
            concat!(
                r#"<w:p><w:r><w:t>x</w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                r#"<w:r><w:instrText xml:space="preserve"> {code} </w:instrText></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t>y</w:t></w:r></w:p>"#,
            ),
            code = code
        )
    };
    let codes = [
        r"EQ \f(1,23)",
        r"eq \o\ac(○,5)",
        r"EQ \r(3,x)",
        r"EQ \b\bc\[(\a\al\co2(a,b,c,d))",
        r"PAGE \f(1,2)",
    ];
    let body: String = codes.iter().map(|code| paragraph(code)).collect();
    let layout = laid_out(&document(&body));
    let of = |paragraph: usize| small_texts(&layout, paragraph);
    // A fraction has one line, and both parts have the same middle.
    let (texts, strokes) = of(0);
    let [(above, left, up), (below, other, down)] = &texts[..] else {
        panic!("{texts:?}")
    };
    assert_eq!((&**above, &**below, strokes), ("1", "23", 1));
    assert!(up < down && left > other, "{texts:?}");
    // The circle is drawn, whatever the font has for it.
    let (texts, strokes) = of(1);
    assert_eq!((texts.len(), &*texts[0].0, strokes), (1, "5", 1));
    let (texts, strokes) = of(2);
    // The sign of a root has a thin, a thick and a long line.
    assert_eq!((texts.len(), strokes), (2, 3));
    let (texts, strokes) = of(3);
    let all: String = texts.iter().map(|(text, ..)| &**text).collect();
    assert_eq!((&*all, strokes), ("abcd", 2));
    assert_eq!(texts[0].2, texts[1].2);
    assert_eq!(texts[0].1, texts[2].1);
    // Another kind of field has nothing to do with it.
    assert_eq!(of(4).0.len(), 0);
    let painter = PagePainter::new(renderer.render_interface().clone());
    let locator = layout.locator(&painter);
    let reading = locator.reading(StoryId::BODY);
    let text = String::from_utf16_lossy(reading.text());
    assert!(text.starts_with("x1/23y\n"), "{text}");
    let (wrong, _) = walk(&layout, &painter, 1_000);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn words_are_found() {
    let renderer = platform();
    let layout = laid_out(&document(&paragraph("", "It's a small, old house.")));
    let painter = PagePainter::new(renderer.render_interface().clone());
    let locator = layout.locator(&painter);
    let mut at = layout.context().document.start_of(StoryId::BODY);
    let mut starts = Vec::new();
    while let Some(next) = locator.next_word(&at) {
        starts.push(next.offset);
        at = next;
    }
    assert_eq!(starts, [5, 7, 12, 14, 18, 23, 24]);
    let back = locator.previous_word(&at).unwrap();
    assert_eq!(back.offset, 23);
    let (word, end) = locator.word(&at.with_offset(8)).unwrap();
    assert_eq!(
        (word.start.offset, word.end.offset, end.offset),
        (7, 12, 12)
    );
}

#[test]
fn a_click_finds_the_text_of_a_shape() {
    let renderer = platform();
    let layout = laid_out(&document(EVERYTHING));
    let painter = PagePainter::new(renderer.render_interface().clone());
    let locator = layout.locator(&painter);
    let object = Position::new(StoryId::BODY, Path::top(3), 0);
    let place = locator.object(&object, 0).unwrap();
    assert!(place.floating);
    let area = place.place.bounds();
    let hit = locator
        .hit(0, (area.x + 20.0, area.y + 12.0), crate::Reach::Body)
        .unwrap();
    assert_ne!(hit.position.story, StoryId::BODY);
    assert!(hit
        .object
        .is_some_and(|object| object.position == place.position));
    let caret = locator.caret(&hit.position, hit.trailing, 0).unwrap();
    assert!(area.contains(caret.place.bounds().center()));
    let range = TextRange {
        start: hit.position.with_offset(0),
        end: hit.position.with_offset(5),
    };
    let patches = locator.selection(0, &range);
    assert_eq!(patches.len(), 1);
    assert!(area.contains(patches[0].bounds().center()));
}

#[test]
#[ignore = "reads the files of the folder in the variable DIR"]
fn walk_files() {
    let renderer = platform();
    let text = Rc::new(TextContext::new());
    let folder = std::env::var("DIR").unwrap();
    let mut files: Vec<_> = std::fs::read_dir(folder).unwrap().flatten().collect();
    files.sort_by_key(|file| file.path());
    let (mut places, mut time) = (0, std::time::Duration::ZERO);
    for file in files {
        let Ok(document) = read_bytes(std::fs::read(file.path()).unwrap()) else {
            continue;
        };
        let mut layout = Layout::new(text.clone(), &document, Options::default());
        layout.finish();
        let painter = PagePainter::new(renderer.render_interface().clone());
        let start = std::time::Instant::now();
        let (wrong, count) = walk(&layout, &painter, 3_000);
        places += count;
        let (down, up) = down_and_up(&layout, &painter);
        time += start.elapsed();
        if !wrong.is_empty() || down != up {
            println!(
                "{}: {} of {count}, {down} {up}",
                file.path().display(),
                wrong.len()
            );
            wrong.iter().take(2).for_each(|line| println!("    {line}"));
        }
    }
    println!("{places} places in {time:?}");
}

/// A fraction of `a` and `b` in `m:oMath`.
fn fraction() -> String {
    let run = |letter: &str| format!("<m:r><m:t>{letter}</m:t></m:r>");
    format!(
        "<m:oMath><m:f><m:num>{}</m:num><m:den>{}</m:den></m:f></m:oMath>",
        run("a"),
        run("b")
    )
}

fn with_math(content: &str) -> Document {
    const MATH: &str = r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#;
    document(&format!("<w:p {MATH}>{content}</w:p>"))
}

#[test]
fn an_equation_stands_in_the_text() {
    let renderer = platform();
    let layout = laid_out(&with_math(&format!(
        "<w:r><w:t>to</w:t></w:r>{}<w:r><w:t>go</w:t></w:r>",
        fraction()
    )));
    let painter = PagePainter::new(renderer.render_interface().clone());
    let (wrong, count) = walk(&layout, &painter, usize::MAX);
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(count, 6, "the equation is one letter");

    let locator = layout.locator(&painter);
    let at = Position::new(StoryId::BODY, Path::top(0), 2);
    let place = locator.equation(&at, 0).expect("its place");
    let [part] = place.parts.as_slice() else {
        panic!("one part");
    };
    let math = crate::equations::Position::new(0, 0);
    let (above, below) = (math.inside(0, 0), math.inside(1, 0));
    let caret = |at| place.caret(at).expect("a caret").place.bounds();
    assert!(caret(&above).bottom() <= caret(&below).y + 2.0);
    let under = place.beside(&above, caret(&above).x, false);
    assert_eq!(under.map(|under| under.path), Some(below.path.clone()));
    assert_eq!(place.beside(&below, caret(&below).x, false), None);

    // A click on the letter below the line finds it from the page.
    let center = caret(&below).center();
    let hit = locator
        .hit(part.page, (center.x, center.y), crate::Reach::Body)
        .and_then(|hit| hit.equation)
        .expect("the equation");
    assert_eq!((hit.position, hit.at), (at, below));
    let whole = crate::equations::Selection {
        anchor: math.clone(),
        focus: math.at(1),
    };
    assert_eq!(place.selection(&whole).len(), 1);
}

#[test]
fn an_equation_alone_is_in_the_middle() {
    let renderer = platform();
    let layout = laid_out(&with_math(&format!(
        "<m:oMathPara>{}</m:oMathPara>",
        fraction()
    )));
    let painter = PagePainter::new(renderer.render_interface().clone());
    let locator = layout.locator(&painter);
    let at = Position::new(StoryId::BODY, Path::top(0), 0);
    let place = locator.equation(&at, 0).expect("its place");
    let whole = crate::equations::Selection {
        anchor: crate::equations::Position::new(0, 0),
        focus: crate::equations::Position::new(0, 1),
    };
    let (_, patch) = place.selection(&whole)[0];
    // The text is from 100 to 500.
    let middle = patch.bounds().center().x;
    assert!((middle - 300.0).abs() < 1.0, "{middle}");
}

/// How many lines of the first page end with a hyphen.
#[cfg(feature = "hyphenation")]
fn hyphens(layout: &Layout) -> Vec<bool> {
    let parts = layout.parts(0);
    let fragments = parts.iter().flat_map(|part| &part.content.blocks);
    let lines = fragments.flat_map(|fragment| match &fragment.kind {
        FragmentKind::Paragraph(paragraph) => {
            &paragraph.lines.lines[paragraph.first..paragraph.last]
        }
        FragmentKind::Table(_) => &[],
    });
    let is_divided =
        |line: &crate::lines::LineBox| line.line.ends == ferroui_document_text::LineEnd::Hyphen;
    lines.map(is_divided).collect()
}

#[test]
#[cfg(feature = "hyphenation")]
fn words_are_divided_when_the_document_says_so() {
    let text = "international characterization ".repeat(40);
    let body = paragraph(r#"<w:ind w:end="6400"/>"#, &text);
    let count = |settings: &str| {
        let layout = laid_out(&with_parts(&body, settings, &[]));
        hyphens(&layout)
    };
    assert!(!count("").contains(&true));
    let on = r#"<w:autoHyphenation/><w:hyphenationZone w:val="100"/>"#;
    let divided = count(on);
    assert!(divided.contains(&true));
    assert!(divided.windows(2).any(|lines| lines == [true, true]));
    let limited = count(&format!(r#"{on}<w:consecutiveHyphenLimit w:val="1"/>"#));
    assert!(limited.contains(&true));
    assert!(!limited.windows(2).any(|lines| lines == [true, true]));
    let not_here = paragraph(r#"<w:suppressAutoHyphens/><w:ind w:end="6400"/>"#, &text);
    let layout = laid_out(&with_parts(&not_here, on, &[]));
    assert!(!hyphens(&layout).contains(&true));
}

#[test]
fn diagrams_are_laid_out_and_keep_their_shapes() {
    use crate::{read_diagram, write_diagram};
    use ferroui_openxml::Relationships;
    use ferroui_openxml_diagram::{Diagram, LayoutKind, NodePlace};
    use ferroui_word_model::edit::{DiagramParts, Editor};

    let renderer = platform();
    let painter = PagePainter::new(renderer.render_interface().clone());
    let empty = laid_out(&document("<w:p/>"));
    let size = (3_000_000, 2_000_000);
    let write = |diagram: &Diagram| {
        let layout = painter.lay_out_diagram(&empty, diagram, size);
        write_diagram(diagram, Some(&layout.shapes), Relationships::default())
    };
    let mut diagram = Diagram::create(LayoutKind::BasicProcess, &[(0, "One"), (0, "Two")]);
    let mut editor = Editor::new(Document::blank());
    assert!(editor.insert_diagram(&write(&diagram), size, "Process"));
    let at = editor.selected_object().expect("it is selected");
    let shapes = |parts: &DiagramParts| {
        let drawing = parts.shapes.as_ref().expect("the shapes");
        ferroui_openxml_diagram::drawing::read(drawing).len()
    };
    let first = editor.document().diagram_at(&at).unwrap();
    assert_eq!(shapes(&first), 3, "two boxes and an arrow");

    // A change has parts of its own, so the one before comes back.
    diagram.add_node(None, NodePlace::After, "Three");
    assert!(editor.set_diagram(&at, &write(&diagram)));
    assert_eq!(shapes(&editor.document().diagram_at(&at).unwrap()), 5);
    assert!(editor.undo());
    assert_eq!(editor.document().diagram_at(&at).unwrap(), first);
    assert!(editor.redo());

    // The file has the shapes too, and only the parts that are used.
    let data = ferroui_word_model::docx::write_bytes(editor.document(), Default::default());
    let document = read_bytes(data.unwrap()).unwrap();
    let mut parts = document.diagram_at(&at).unwrap();
    assert_eq!(shapes(&parts), 5);
    let count = |kind: &str| {
        let parts = document.package().parts().iter();
        parts.filter(|part| part.uri().contains(kind)).count()
    };
    assert_eq!((count("diagrams/data"), count("diagrams/layout")), (1, 1));
    let known = read_diagram(&parts).unwrap().outline();
    let texts: Vec<&str> = known.iter().map(|entry| &*entry.text).collect();
    assert_eq!(texts, ["One", "Two", "Three"]);

    // Without the saved shapes, those of the layout are drawn.
    let drawn = |document: &Document| {
        let scene = laid_out(document).paint(0, &painter, PaintOptions::default());
        let scene = scene.unwrap();
        (scene.count(), scene.bounds())
    };
    let with = drawn(editor.document());
    assert!(with.0 > 5, "{with:?}");
    parts.shapes = None;
    assert!(editor.set_diagram(&at, &parts));
    assert_eq!(drawn(editor.document()), with);
}

#[test]
fn text_is_read_as_it_is_seen() {
    let list = concat!(
        r#"<w:numbering><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/>"#,
        r#"<w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl></w:abstractNum>"#,
        r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#,
    );
    let field = concat!(
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>REF a</w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>result</w:t></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
    );
    let body = format!(
        concat!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>"#,
            r#"<w:r><w:t xml:space="preserve">See </w:t></w:r>{field}<w:r><w:rPr><w:b/></w:rPr>"#,
            r#"<w:t>, yes</w:t></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>hidden</w:t></w:r></w:p>"#,
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid><w:tr>"#,
            r#"<w:tc><w:p><w:r><w:t>one</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>two</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            r#"<w:p><w:r><w:br/><w:t>last</w:t></w:r></w:p><w:sectPr>{page}</w:sectPr>"#,
        ),
        field = field,
        page = PAGE,
    );
    let part = (
        rel::NUMBERING_DEFINITIONS,
        ct::NUMBERING_DEFINITIONS,
        "/word/numbering.xml",
        list,
    );
    let document = with_parts(&body, "", &[part]);
    let layout = laid_out(&document);
    let painter = PagePainter::new(platform().render_interface().clone());
    let locator = layout.locator(&painter);
    let reading = locator.reading(StoryId::BODY);
    let text = String::from_utf16_lossy(reading.text());
    assert_eq!(text, "1. See result, yes\none\ntwo\n\u{B}last\n");
    // Every place leads to the document and back.
    for offset in 3..text.len() {
        let position = reading.position(offset, false).unwrap();
        assert_eq!(reading.offset(&position), offset, "{offset} {position:?}");
        let position = reading.position(offset, true).unwrap();
        assert_eq!(reading.offset(&position), offset, "{offset} {position:?}");
    }
    let of = |word: &str| {
        let start = text.find(word).unwrap();
        reading.range(start..start + word.len()).unwrap()
    };
    assert_eq!(document.text_of(&of("result")), "result");
    assert_eq!(document.text_of(&of("two")), "two");
    let [(table, place)] = reading.tables() else {
        panic!("one table expected")
    };
    assert_eq!((table.block, &text[place.clone()]), (1, "one\ntwo\n"));
    let (look, same) = locator.look(&of(", yes").start).unwrap();
    assert_eq!((look.props.bold, look.size), (Some(true), 10.0));
    assert_eq!(same.len(), 5);
    assert_eq!(
        locator.page_start(0),
        Some(reading.position(0, false).unwrap())
    );
}

fn arranged(document: &Document, arrangement: Arrangement) -> Layout {
    platform();
    let options = Options {
        arrangement,
        ..Options::default()
    };
    let mut layout = Layout::new(Rc::new(TextContext::new()), document, options);
    layout.finish();
    layout
}

/// The blocks of the body on each page.
fn blocks(layout: &Layout) -> Vec<Vec<usize>> {
    let of_page = |page: usize| {
        let parts = layout.parts(page).iter();
        let body = parts.filter(|part| part.story == StoryId::BODY);
        let moved = layout.pages[page].moved;
        body.flat_map(|part| &part.content.blocks)
            .map(|fragment| fragment.block.saturating_add_signed(moved))
            .collect()
    };
    (0..layout.page_count()).map(of_page).collect()
}

/// A hundred and fifty lines with a page break and an object that floats on the page.
fn long() -> String {
    let mut body = String::new();
    for index in 0..150 {
        let break_ = if index == 20 {
            r#"<w:r><w:br w:type="page"/></w:r>"#
        } else {
            ""
        };
        let _ = write!(
            body,
            "<w:p><w:r><w:t>Line {index}</w:t></w:r>{break_}</w:p>"
        );
    }
    body
}

#[test]
fn a_web_page_has_no_end() {
    let document = document(&long());
    let web = Arrangement::Web { width: 500.0 };
    let mut layout = arranged(&document, web);
    // The page break at the end of a line makes no other one.
    let height: f64 = (0..layout.page_count())
        .map(|page| layout.page_size(page).1)
        .sum();
    assert_eq!(height, 24.0 + 150.0 * 20.0 + 24.0);
    assert_eq!(layout.page_size(0).0, 500.0);
    let whole: Vec<usize> = blocks(&layout).concat();
    assert_eq!(whole, (0..150).collect::<Vec<_>>());
    assert_eq!(layout.page_count(), 3);

    // An edit at the start leaves the parts behind it as they are.
    let before = layout.places();
    let mut story = (**document.body()).clone();
    story.blocks.insert(3, story.blocks[2].clone());
    let mut longer = document.clone();
    longer.set_story(StoryId::BODY, std::sync::Arc::new(story));
    let options = layout.options();
    layout.update(&longer, options);
    layout.finish();
    let after = layout.places();
    assert_eq!(before[1..], after[1..]);
    assert_ne!(before[0], after[0]);
    assert_eq!(blocks(&layout).concat(), (0..151).collect::<Vec<_>>());

    // Another width, and then the printed pages.
    let options = Options {
        arrangement: Arrangement::Web { width: 300.0 },
        ..options
    };
    layout.update(&longer, options);
    layout.finish();
    assert_eq!(layout.page_size(0).0, 300.0);
    layout.update(&longer, Options::default());
    layout.finish();
    assert_eq!(blocks(&layout), blocks(&laid_out(&longer)));
}

#[test]
fn the_draft_has_the_printed_pages_without_their_edges() {
    let document = document(&long());
    let print = laid_out(&document);
    let draft = arranged(&document, Arrangement::Draft);
    assert_eq!(blocks(&print), blocks(&draft));
    // Ten lines and the room for the ends of two pages.
    assert_eq!(draft.page_size(1), (448.0, 200.0 + 3.0 * 9.0));
    assert!(draft.page_edge(1, false).is_none());
    let names = |page: usize| -> Vec<&str> {
        let page = &draft.pages[page].page;
        page.breaks.iter().map(|(_, name)| *name).collect()
    };
    assert_eq!(names(0), [""]);
    assert_eq!(names(2), ["Page Break"]);
    assert_eq!(names(draft.page_count() - 1), [""; 0]);
}

#[test]
fn notes_are_shown_in_every_view() {
    let body = format!(
        r#"{}<w:p><w:r><w:t>With a note</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r></w:p>{}"#,
        paragraph("", "First"),
        long()
    );
    let notes = r#"<w:footnotes><w:footnote w:id="2"><w:p><w:r><w:t>The note</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
    let document = with_parts(
        &format!("{body}<w:sectPr>{PAGE}</w:sectPr>"),
        "",
        &[(
            ferroui_openxml::rel::FOOTNOTES,
            ferroui_openxml::ct::FOOTNOTES,
            "/word/footnotes.xml",
            notes,
        )],
    );
    let (width, height) = (300.0, 400.0);
    for (view, on) in [
        (Arrangement::Print, 0),
        (Arrangement::Draft, 0),
        (Arrangement::Read { width, height }, 0),
        (Arrangement::Web { width }, 2),
    ] {
        let layout = arranged(&document, view);
        let pages = 0..layout.page_count();
        let is_note = |page: &usize| {
            let parts = layout.parts(*page).iter();
            parts
                .clone()
                .any(|part| part.story != StoryId::BODY && !part.content.blocks.is_empty())
        };
        assert_eq!(pages.filter(is_note).collect::<Vec<_>>(), [on], "{view:?}");
    }
}

/// Two headings with text, and one of the second level under the first.
fn outlined() -> Document {
    let heading = |level: u8, text: &str| {
        let props = format!("<w:outlineLvl w:val=\"{}\"/>", level - 1);
        paragraph(&props, text)
    };
    let long = "word ".repeat(60);
    let body = [
        heading(1, "One"),
        paragraph("", &long),
        heading(2, "Two"),
        paragraph("", "b"),
        "<w:tbl><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>".to_owned(),
        heading(1, "Three"),
        paragraph("", "c"),
    ];
    document(&body.concat())
}

fn shown(layout: &Layout) -> Vec<usize> {
    (0..7).filter(|block| layout.is_shown(*block)).collect()
}

/// The document with a heading folded or unfolded.
fn folded(document: &Document, block: usize, is_folded: bool) -> Document {
    let mut editor = ferroui_word_model::edit::Editor::new(document.clone());
    assert!(editor.fold(block, is_folded));
    editor.document().clone()
}

#[test]
fn folded_headings_hide_their_text_on_paper() {
    let document = outlined();
    let mut layout = laid_out(&document);
    assert_eq!(blocks(&layout).concat(), [0, 1, 2, 3, 4, 5, 6]);
    layout.update(&folded(&document, 2, true), Options::default());
    layout.finish();
    assert_eq!(shown(&layout), [0, 1, 2, 5, 6]);
    layout.update(&folded(&document, 0, true), Options::default());
    layout.finish();
    assert_eq!(shown(&layout), [0, 5, 6]);
    let painter = PagePainter::new(platform().render_interface().clone());
    let places = layout.locator(&painter).headings(0);
    let places: Vec<_> = places
        .iter()
        .map(|place| (place.block, place.level, place.has_text, place.is_folded))
        .collect();
    assert_eq!(
        places,
        [(0, Some(1), true, true), (5, Some(1), true, false)]
    );
    layout.update(&document, Options::default());
    layout.finish();
    assert_eq!(blocks(&layout), blocks(&laid_out(&document)));
}

#[test]
fn an_outline_shows_the_levels_that_are_wanted() {
    let document = outlined();
    let options = |level: Option<u8>, first_lines: bool| Options {
        arrangement: Arrangement::Web { width: 400.0 },
        outline: Some(Outlining {
            level,
            first_lines,
            plain: false,
        }),
        ..Options::default()
    };
    let painter = PagePainter::new(platform().render_interface().clone());
    let text = Rc::new(TextContext::new());
    let mut layout = Layout::new(text, &document, options(None, false));
    layout.finish();
    let lefts = |layout: &Layout| {
        let places = layout.locator(&painter).headings(0);
        let lefts = places.iter().map(|place| place.line.bounds().x);
        lefts.collect::<Vec<_>>()
    };
    // Text is a step behind its heading.
    let left = lefts(&layout);
    let step = left[1] - left[0];
    assert!(step > 10.0);
    let steps: Vec<f64> = left.iter().map(|at| (at - left[0]) / step).collect();
    assert_eq!(steps, [0.0, 1.0, 1.0, 2.0, 0.0, 1.0]);

    layout.update(&document, options(Some(1), false));
    layout.finish();
    assert_eq!(shown(&layout), [0, 5]);
    layout.update(&document, options(Some(2), false));
    layout.finish();
    assert_eq!(shown(&layout), [0, 2, 5]);
    // What is right under an unfolded heading is shown with it.
    layout.update(&folded(&document, 0, false), options(Some(1), false));
    layout.finish();
    assert_eq!(shown(&layout), [0, 1, 2, 5]);
    layout.update(&folded(&document, 0, true), options(Some(2), false));
    layout.finish();
    assert_eq!(shown(&layout), [0, 5]);

    // Only the first line of long text, and the caret at its end is in that line.
    layout.update(&document, options(None, true));
    layout.finish();
    let locator = layout.locator(&painter);
    let places = locator.headings(0);
    assert!(places[1].is_cut && !places[3].is_cut);
    let end = Position::new(StoryId::BODY, Path::top(1), 300);
    let caret = locator.caret(&end, false, 0).expect("a caret");
    let line = places[1].line.bounds();
    assert!(caret.place.bounds().y >= line.y && caret.place.bounds().y < line.bottom());
    assert_eq!(walk(&layout, &painter, 2000).0, Vec::<String>::new());
}

/// The numbers of the footnotes on a page: those in the text, and those of the notes at its foot.
fn note_numbers(layout: &Layout, page: usize) -> (Vec<String>, Vec<String>) {
    let (mut marks, mut notes) = (Vec::new(), Vec::new());
    for part in layout.parts(page) {
        for fragment in &part.content.blocks {
            let FragmentKind::Paragraph(paragraph) = &fragment.kind else {
                continue;
            };
            let live = crate::shape::Live::default();
            let shape = paragraph.node.shape(layout.context(), &live);
            let boxes = paragraph.boxes();
            let range = boxes[0].line.start..boxes[boxes.len() - 1].line.end;
            if part.kind == ferroui_word_model::StoryKind::Footnote {
                notes.extend(
                    paragraph
                        .node
                        .notes
                        .borrow()
                        .iter()
                        .map(|it| it.to_string()),
                );
            } else {
                let here = shape.notes.iter().filter(|note| range.contains(&note.at));
                marks.extend(here.map(|note| note.number.to_string()));
            }
        }
    }
    (marks, notes)
}

#[test]
fn footnotes_begin_again_on_every_page() {
    use ferroui_word_model::edit::{Editor, SectionScope};
    use ferroui_word_model::{NoteProps, NoteRestart, SectionProps};
    let mut editor = Editor::new(Document::blank());
    let words = "Some words fill the lines of the page until there is no more room. ".repeat(6);
    for index in 0..24 {
        if index > 0 {
            editor.new_paragraph();
        }
        editor.insert_text(&words);
        let here = editor.selection().focus.clone();
        editor.insert_note(false, None).unwrap();
        editor.insert_text("A note");
        editor.set_caret(here.with_offset(here.offset as usize + 1));
    }
    let section = SectionProps {
        footnotes: Some(NoteProps {
            restart: Some(NoteRestart::EachPage),
            ..NoteProps::default()
        }),
        ..SectionProps::default()
    };
    editor.format_sections(&section, SectionScope::Document);
    let mut layout = laid_out(editor.document());
    let all = |layout: &Layout| -> Vec<usize> {
        let counts = (0..layout.page_count()).map(|page| {
            let (marks, notes) = note_numbers(layout, page);
            let wanted: Vec<String> = (1..=marks.len()).map(|it| it.to_string()).collect();
            assert_eq!(marks, wanted, "page {page}");
            assert_eq!(notes, wanted, "page {page}");
            marks.len()
        });
        counts.collect()
    };
    let counts = all(&layout);
    assert!(
        counts.len() > 2 && counts.iter().sum::<usize>() == 24,
        "{counts:?}"
    );

    // With more text at the start the notes go to other pages.
    editor.set_caret(editor.document().start_of(StoryId::BODY));
    editor.insert_text(&words.repeat(4));
    layout.update(editor.document(), Options::default());
    layout.finish();
    let moved = all(&layout);
    assert_ne!(moved, counts);
    assert!(editor.undo());
    layout.update(editor.document(), Options::default());
    layout.finish();
    assert_eq!(all(&layout), counts);
}

/// Where a scene draws layers that are multiplied with what is below them.
fn multiplied(scene: &Scene, found: &mut Vec<Rect>) {
    for command in scene.commands() {
        if let DrawCommand::Group(group) = command {
            let is_multiplied = |layer: Layer| layer.blend == BitmapBlendingMode::Multiply;
            match group.layer.is_some_and(is_multiplied) {
                true => found.push(group.content.bounds()),
                false => multiplied(&group.content, found),
            }
        }
    }
}

#[test]
fn ink_is_painted_and_found_near_its_strokes() {
    let renderer = platform();
    let mut editor = Editor::new(document(r#"<w:p><w:r><w:t>Text</w:t></w:r></w:p>"#));
    let brush = Arc::new(InkBrush::highlighter([255, 255, 0], 400.0));
    let points = [(0, 0), (5_080, 0), (5_080, 2_540)];
    let points = points.map(|(x, y)| InkPoint::new(x, y)).into();
    let ink = Ink {
        strokes: vec![InkStroke { brush, points }],
    };
    let start = Position::new(StoryId::BODY, Path::top(0), 0);
    let at = editor.insert_ink(&start, (0, 0), &ink).unwrap();
    let layout = laid_out(editor.document());
    let painter = PagePainter::new(renderer.render_interface().clone());
    let scene = layout.paint(0, &painter, PaintOptions::default()).unwrap();
    let mut layers = Vec::new();
    multiplied(&scene, &mut layers);
    // The strokes of a text marker are as high as the tip around their points, in pixels.
    let tip = 400.0 * 96.0 / 2_540.0;
    assert_eq!(layers.len(), 1);
    assert!((layers[0].height - 96.0 - tip).abs() < 1.5, "{layers:?}");

    let locator = layout.locator(&painter);
    let frame = locator.object(&at, 0).unwrap().place.bounds();
    assert!((frame.width - 192.0).abs() < 0.1 && (frame.height - 96.0).abs() < 0.1);
    let touched = |x: f64, y: f64| locator.inks_at(0, (frame.x + x, frame.y + y), 100.0);
    assert!(touched(60.0, 60.0).is_empty());
    let (found, middle) = touched(192.0, 48.0).pop().unwrap();
    assert_eq!(found, at);
    assert!((middle.0 - 5_080.0).abs() < 1.0 && (middle.1 - 1_270.0).abs() < 1.0);
}

/// How many gray grounds of forms a scene has.
fn form_grounds(scene: &Scene) -> usize {
    let gray = |brush: &Rc<dyn IBrush>| {
        let solid = brush.as_solid_color_brush();
        solid.is_some_and(|brush| brush.color().to_uint32() == 0xFFD9_D9D9)
    };
    let counts = scene.commands().iter().map(|command| match command {
        DrawCommand::Geometry {
            brush: Some(brush), ..
        } => usize::from(gray(brush)),
        DrawCommand::Group(group) => form_grounds(&group.content),
        _ => 0,
    });
    counts.sum()
}

#[test]
fn fields_of_forms_show_their_state() {
    let renderer = platform();
    let mut editor = Editor::new(document("<w:p/>"));
    let list = FormList {
        items: vec!["Red".into(), "Blue and long".into()],
        chosen: Some(1),
        ..FormList::default()
    };
    editor.insert_form(FormKind::List(list));
    editor.insert_text(" ");
    let check = FormCheck {
        size: Some(60),
        ..FormCheck::default()
    };
    editor.insert_form(FormKind::Check(check));
    let layout = laid_out(editor.document());
    let painter = PagePainter::new(renderer.render_interface().clone());
    let locator = layout.locator(&painter);
    let forms = editor.document().forms(StoryId::BODY);
    let area = |index: usize| {
        let patches = locator.selection(0, &forms[index].field.range());
        patches[0].bounds()
    };
    let (list, check) = (area(0), area(1));
    assert!(list.width > 50.0, "{list:?}");
    // The box is four fifths of 30 points high, with a little room beside it.
    let side = 40.0 * 0.8 + 2.0 * 40.0 * 0.06;
    assert!((check.width - side).abs() < 0.1, "{check:?}");
    // A point on either half of the box is on the field, and one behind it is not.
    let on = |x: f64| {
        let point = (x, check.center().y);
        let hit = locator.hit(0, point, Reach::Body).unwrap();
        hit.character
            .and_then(|at| editor.document().form_at(&at))
            .is_some_and(|form| form.field == forms[1].field)
    };
    assert!(on(check.x + 2.0) && on(check.right() - 2.0));
    assert!(!on(check.right() + 2.0) && !on(check.x - 1.0));

    let grounds = |form_shading: bool| {
        let options = PaintOptions {
            form_shading,
            ..PaintOptions::default()
        };
        form_grounds(&layout.paint(0, &painter, options).unwrap())
    };
    assert_eq!((grounds(false), grounds(true)), (0, 2));
}
