//! Documents as rich text, and rich text as documents.

use super::{run, settle, stage};
use crate::rich_text::{from_document, to_document};
use ferroui_base::media::{FontWeight, TextAlignment};
use ferroui_controls::documents::{
    DocumentSnapshot, InlineSnapshot, InlineSnapshotKind, MarkerStyle, MarkerType, RichTextDocument,
};
use ferroui_controls::RichEditBox;
use ferroui_word_model::edit::{Editor, Toggle};
use ferroui_word_model::{html, Content, Document, NumberFormat, Object, Wrap};
use std::rc::Rc;

/// A picture of one red pixel.
const DOT: &str =
    "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8Dw\
                   HwAFBQIAX8jx0gAAAABJRU5ErkJggg==";

fn page() -> Document {
    let picture = format!("<img src='{DOT}' width=40 height=20>");
    let text = "<h1>A title</h1>\
         <p align=center>Some <b>bold</b>, <i>slanted</i>, <u>lined</u> and \
         <span style='color:#102030;background:#ffff00'>colored</span> text<br>on two lines</p>\
         <ol><li>one<li>two<ul><li>below</ul><li>three</ol>\
         <p>Go to <a href='https://example.com/a#b'>a page</a>.</p>\
         <ol type=a start=3><li>c<li>d</ol>\
         <table><tr><td>a1<td>b1<tr><td>a2<td><p>b2<p>more</table>";
    html::read(&format!("{text}<p>{picture}</p>"), None)
}

fn all<'s>(inlines: &'s [InlineSnapshot], found: &mut Vec<&'s InlineSnapshot>) {
    for inline in inlines {
        found.push(inline);
        all(inline.children().unwrap_or_default(), found);
    }
}

/// The inline with a text.
fn inline<'s>(text: &'s DocumentSnapshot, part: &str) -> &'s InlineSnapshot {
    let mut found = Vec::new();
    for paragraph in &text.paragraphs {
        all(&paragraph.inlines, &mut found);
    }
    let is_it = |inline: &&InlineSnapshot| matches!(&inline.kind, InlineSnapshotKind::Run(text) if text == part);
    found
        .into_iter()
        .find(is_it)
        .unwrap_or_else(|| panic!("{part} in {}", text.text()))
}

fn check_rich(text: &DocumentSnapshot) {
    let lines: Vec<String> = text.paragraphs.iter().map(|line| line.text()).collect();
    assert_eq!(lines[0], "A title");
    assert_eq!(
        lines[1],
        "Some bold, slanted, lined and colored text\u{b}on two lines"
    );
    assert_eq!(lines[2..6], ["one", "two", "below", "three"]);
    assert_eq!(lines[6], "Go to a page.");
    assert_eq!(lines[7..9], ["c", "d"]);
    assert_eq!(lines[9], "a1\tb1");
    assert_eq!(lines[10], "a2\tb2\u{b}more");
    let center = text.paragraphs[1].format.text_alignment;
    assert_eq!(center, Some(TextAlignment::Center));
    let bold = &inline(text, "bold").format;
    assert_eq!(bold.font_weight, Some(FontWeight::Bold));
    let colored = &inline(text, "colored").format;
    let color = |brush: &Option<Option<Rc<dyn ferroui_base::media::IBrush>>>| {
        let brush = brush.as_ref().unwrap().as_ref().unwrap();
        let color = brush.as_solid_color_brush().unwrap().color();
        (color.r, color.g, color.b)
    };
    assert_eq!(color(&colored.foreground), (16, 32, 48));
    assert_eq!(color(&colored.background), (255, 255, 0));
    let lists: Vec<_> = text.paragraphs[2..9]
        .iter()
        .map(|line| {
            let format = &line.format;
            (format.list_type, format.list_level_index, format.list_start)
        })
        .collect();
    let (number, letter) = (MarkerType::Arabic, MarkerType::LowercaseEnglishLetter);
    assert_eq!(lists[0], (Some(number), Some(1), Some(1)));
    assert_eq!(lists[1], lists[0]);
    assert_eq!(
        (lists[2].0, lists[2].1),
        (Some(MarkerType::Bullet), Some(2))
    );
    assert_eq!(lists[3], lists[0]);
    assert!(matches!(lists[4].0, None | Some(MarkerType::None)));
    assert_eq!(lists[5], (Some(letter), Some(1), Some(3)));
    assert_eq!(lists[6], lists[5]);
    let style = text.paragraphs[2].format.list_style;
    assert_eq!(style, Some(MarkerStyle::Period));
    let link = text.paragraphs[6]
        .inlines
        .iter()
        .find_map(|inline| match &inline.kind {
            InlineSnapshotKind::Hyperlink { navigate_uri, .. } => navigate_uri.clone(),
            _ => None,
        });
    assert_eq!(link.as_deref(), Some("https://example.com/a#b"));
}

#[test]
fn rich_text_shows_what_a_document_has() {
    run(|| {
        let text = from_document(&page());
        check_rich(&text);
        // A control takes it, and says the same.
        let document = RichTextDocument::new();
        document.restore(&text).expect("it is valid");
        check_rich(&document.snapshot());
        let pictures = text.paragraphs.last().expect("a paragraph");
        assert!(matches!(
            pictures.inlines[..],
            [InlineSnapshot {
                kind: InlineSnapshotKind::Embedded(Some(_)),
                ..
            }]
        ));
    });
}

#[test]
fn a_document_has_what_rich_text_shows() {
    run(|| {
        let document = to_document(&from_document(&page()));
        check_rich(&from_document(&document));
        let (mut links, mut pictures, mut lists) = (Vec::new(), Vec::new(), Vec::new());
        document.body().visit_paragraphs(&mut |paragraph| {
            for (_, run) in paragraph.spans() {
                links.extend(
                    Wrap::hyperlink(run.wrap.as_ref()).and_then(|link| link.target.clone()),
                );
                if let Content::Object(object) = &run.content {
                    if let Object::Drawing(drawing) = &**object {
                        pictures.push((drawing.width, drawing.height));
                    }
                }
            }
            let list = paragraph
                .props
                .list
                .and_then(|list| Some((list.list?, list.level?)));
            lists.extend(list.map(|(list, level)| {
                let styles = &document.styles;
                let (level, start) = document
                    .numbering
                    .level(list, level, styles)
                    .expect("a level");
                (list, level.format, start)
            }));
        });
        assert_eq!(links.len(), 1);
        assert_eq!(&*links[0], "https://example.com/a");
        assert_eq!(pictures, [(40 * 9525, 20 * 9525)]);
        let formats: Vec<_> = lists
            .iter()
            .map(|(_, format, start)| (*format, *start))
            .collect();
        let (number, letter) = ((NumberFormat::Decimal, 1), (NumberFormat::LowerLetter, 3));
        let bullet = (NumberFormat::Bullet, 1);
        assert_eq!(formats, [number, number, bullet, number, letter, letter]);
        // Each list counts on its own.
        assert_eq!(lists[0].0, lists[3].0);
        assert_ne!(lists[0].0, lists[4].0);
    });
}

#[test]
fn numbers_that_rich_text_does_not_know_are_text() {
    run(|| {
        let mut editor = Editor::new(Document::blank());
        editor.insert_text("first");
        let mut document = editor.into_document();
        let mut level = ferroui_word_model::Level::new(0, NumberFormat::Decimal, "Part %1:");
        level.start = 4;
        let numbering = std::sync::Arc::make_mut(&mut document.numbering);
        let list = numbering.add(ferroui_word_model::AbstractList {
            id: 0,
            kind: None,
            name: None,
            number_id: None,
            template: None,
            style_link: None,
            number_style_link: None,
            restart_after_break: None,
            levels: vec![level],
            extra: Vec::new(),
        });
        let mut editor = Editor::new(document);
        editor.format_paragraphs(&ferroui_word_model::ParagraphProps {
            list: Some(ferroui_word_model::ListRef {
                list: Some(list),
                level: Some(0),
            }),
            ..Default::default()
        });
        let text = from_document(editor.document());
        assert_eq!(text.paragraphs[0].text(), "Part 4:\tfirst");
        assert_eq!(text.paragraphs[0].format.list_type, None);
    });
}

#[test]
fn the_controls_for_rich_text_and_documents_share_the_clipboard() {
    run(|| {
        let stage = stage();
        stage.session.edit(|editor| {
            editor.insert_text("From ");
            editor.toggle(Toggle::Bold);
            editor.insert_text("Word");
        });
        let word = Rc::new(stage.editor.clone());
        let edit = RichEditBox::new();
        stage.keys("Ctrl+A");
        stage.keys("Ctrl+C");
        settle();
        stage.window.set_content(Some(Rc::new(edit.clone())));
        settle();
        edit.focus();
        stage.keys("Ctrl+V");
        settle();
        let text = edit.rich_document().snapshot();
        assert_eq!(text.text().trim_end(), "From Word");
        assert_eq!(
            inline(&text, "Word").format.font_weight,
            Some(FontWeight::Bold)
        );
        // And back.
        stage.keys("Ctrl+A");
        stage.keys("Ctrl+C");
        settle();
        stage.window.set_content(Some(word));
        settle();
        stage.editor.canvas().focus();
        stage.keys("Ctrl+End");
        stage.keys("Ctrl+V");
        settle();
        let document = stage.session.document();
        let text = document.body().plain_text();
        assert_eq!(text.matches("From Word").count(), 2, "{text}");
        let mut bold = 0;
        document.body().visit_paragraphs(&mut |paragraph| {
            let runs = paragraph
                .spans()
                .filter(|(_, run)| run.props.bold == Some(true));
            bold += runs.map(|(_, run)| run.length).sum::<u32>();
        });
        assert_eq!(bold, 8);
    });
}
