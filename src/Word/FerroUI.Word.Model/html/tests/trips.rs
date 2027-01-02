//! Documents that are written and read again.

use super::*;
use crate::files::FileFormat;
use crate::tests::{file, styled};
use crate::Depiction;
use ferroui_openxml::{ct, rel, Ns};

fn again(document: &Document) -> Document {
    of(&write(document, &Options::default()))
}

const STYLES: &str = concat!(
    r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="22"/></w:rPr></w:rPrDefault>"#,
    r#"<w:pPrDefault><w:pPr><w:spacing w:after="160"/></w:pPr></w:pPrDefault></w:docDefaults>"#,
    r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/>"#,
    r#"<w:pPr><w:keepNext/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Note"><w:name w:val="Side Note"/><w:basedOn w:val="Normal"/>"#,
    r#"<w:pPr><w:pBdr><w:left w:val="single" w:sz="12" w:space="4" w:color="00B050"/></w:pBdr><w:ind w:left="567"/></w:pPr><w:rPr><w:i/></w:rPr></w:style>"#,
    r#"<w:style w:type="character" w:styleId="Code"><w:name w:val="Code"/><w:rPr><w:rFonts w:ascii="Courier New" w:hAnsi="Courier New"/></w:rPr></w:style>"#,
    r#"<w:style w:type="table" w:styleId="Grid"><w:name w:val="Table Grid"/><w:tblPr><w:tblBorders>"#,
    r#"<w:top w:val="single" w:sz="4"/><w:insideV w:val="single" w:sz="4"/></w:tblBorders></w:tblPr>"#,
    r#"<w:tblStylePr w:type="firstRow"><w:rPr><w:b/></w:rPr></w:tblStylePr></w:style>"#,
);

#[test]
fn looks_styles_and_tables_come_back() {
    let body = concat!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title </w:t></w:r><w:r><w:rPr><w:b w:val="0"/></w:rPr><w:t>thin</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="Note"/></w:pPr><w:r><w:t>side </w:t></w:r><w:r><w:rPr><w:rStyle w:val="Code"/></w:rPr><w:t>code</w:t></w:r></w:p>"#,
        r#"<w:tbl><w:tblPr><w:tblStyle w:val="Grid"/><w:tblW w:w="5000" w:type="pct"/><w:tblLook w:val="0020" w:firstRow="1"/></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="6000"/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:p><w:r><w:t>head</w:t></w:r></w:p></w:tc><w:tc><w:p/></w:tc></w:tr>"#,
        r#"<w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>body</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        r#"<w:p><w:pPr><w:jc w:val="both"/><w:ind w:left="720" w:hanging="360"/></w:pPr><w:r><w:rPr><w:color w:val="FF0000"/><w:u w:val="wave" w:color="0000FF"/><w:highlight w:val="yellow"/></w:rPr><w:t>red</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:smallCaps/><w:dstrike/><w:spacing w:val="30"/><w:vertAlign w:val="superscript"/></w:rPr><w:t xml:space="preserve">  two  </w:t></w:r><w:r><w:tab/><w:t>x</w:t><w:br/><w:t>y</w:t></w:r></w:p>"#,
    );
    let before = styled(body, STYLES);
    let after = again(&before);
    assert_eq!(before.body().plain_text(), after.body().plain_text());
    assert_eq!(outline(&before), outline(&after));
    let all = paragraphs(&after);
    assert_eq!(all[0].props.keep_next, None);
    assert!(
        all[0].runs[0].props.is_empty(),
        "{:?}",
        all[0].runs[0].props
    );
    assert_eq!(all[0].runs[1].props.bold, Some(false));
    assert!(all[1].props.borders.is_none());
    assert_eq!(all[1].props.indent_start, None);
    let code = &all[1].runs[1].props;
    let style = after.styles.get(code.style.as_ref().unwrap()).unwrap();
    assert_eq!(&*style.name, "Code");
    assert_eq!(code.font_ascii, None);
    let note = after.styles.by_name("Side Note").unwrap();
    assert_eq!(note.props.run.italic, Some(true));
    let border = note
        .props
        .paragraph
        .borders
        .clone()
        .unwrap()
        .left
        .clone()
        .unwrap();
    assert_eq!(
        (border.size, border.space, border.color),
        (12, 4, Color::Rgb([0, 0xB0, 0x50]))
    );
    let last = all.last().unwrap();
    assert_eq!(last.props.justification, Some(Justification::Both));
    assert_eq!(
        (last.props.indent_start, last.props.first_line),
        (Some(720), Some(-360))
    );
    let red = look(&after, "red");
    assert_eq!(red.color, Some(Color::Rgb([255, 0, 0])));
    let line = red.underline.unwrap();
    assert_eq!(
        (line.kind, line.color),
        (UnderlineKind::Wave, Some(Color::Rgb([0, 0, 255])))
    );
    assert_eq!(red.highlight, Some(Highlight::Yellow));
    let two = look(&after, "two");
    assert_eq!(
        (two.small_caps, two.double_strike, two.spacing),
        (Some(true), Some(true), Some(30))
    );
    assert_eq!(two.vertical, Some(VerticalPosition::Superscript));
    let table = table(&after);
    // All the width there is.
    assert_eq!(table.grid, [3120, 6240]);
    assert_eq!(table.props.width, Some(Measure::Percent(5000)));
    assert_eq!(table.rows[1].cells[0].props.span(), 2);
}

#[test]
fn what_is_beside_the_text_comes_back() {
    let note = |text: &str| {
        format!(
            r#"<w:footnotes><w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:id="1"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> {text}</w:t></w:r></w:p></w:footnote></w:footnotes>"#
        )
    };
    let body = concat!(
        r#"<w:p><w:bookmarkStart w:id="0" w:name="here"/><w:r><w:t>a</w:t></w:r><w:bookmarkEnd w:id="0"/><w:r><w:footnoteReference w:id="1"/></w:r>"#,
        r#"<w:hyperlink w:anchor="here"><w:r><w:t>back</w:t></w:r></w:hyperlink></w:p>"#,
        r#"<w:p><w:ins w:id="1" w:author="Ada" w:date="2024-05-01T10:00:00Z"><w:r><w:t>new</w:t></w:r></w:ins>"#,
        r#"<w:del w:id="2" w:author="Bob"><w:r><w:delText>old</w:delText></w:r></w:del></w:p>"#,
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> DATE \@ "yyyy" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>2024</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:framePr w:w="2000" w:h="600" w:wrap="around" w:vAnchor="page" w:hAnchor="margin" w:x="100" w:y="2000"/></w:pPr><w:r><w:t>frame</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:br w:type="page"/><w:t>next</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="8000" w:h="9000"/><w:pgMar w:top="1000" w:right="900" w:bottom="800" w:left="700" w:header="400" w:footer="300" w:gutter="0"/><w:cols w:num="2" w:space="500"/></w:sectPr>"#,
    );
    let parts = [(
        rel::FOOTNOTES,
        ct::FOOTNOTES,
        "/word/footnotes.xml",
        &*note("below"),
    )];
    let before = docx::read_bytes(file(body, &parts)).unwrap();
    let after = again(&before);
    assert_eq!(outline(&before), outline(&after));
    let story = |document: &Document| {
        let note = document
            .footnotes
            .iter()
            .find(|note| note.separator.is_none())
            .unwrap();
        document.story(note.story).unwrap().plain_text()
    };
    assert_eq!(story(&before), story(&after));
    let revisions: Vec<_> = paragraphs(&after)[1]
        .runs
        .iter()
        .filter_map(|run| match &run.wrap.as_ref()?.kind {
            WrapKind::Revision(revision) => Some((revision.kind, revision.author.name.to_string())),
            _ => None,
        })
        .collect();
    assert_eq!(
        revisions,
        [
            (RevisionKind::Inserted, "Ada".to_owned()),
            (RevisionKind::Deleted, "Bob".to_owned())
        ]
    );
    let frame = paragraphs(&after)[3].props.frame.clone().unwrap();
    assert_eq!(
        (frame.width, frame.x, frame.y),
        (Some(2000), Some(100), Some(2000))
    );
    assert_eq!(frame.vertical_anchor, Some(VerticalAnchor::Page));
    let (size, margins) = (after.section.size(), after.section.page_margins());
    assert_eq!((size.width, size.height), (8000, 9000));
    assert_eq!(
        (margins.top, margins.right, margins.bottom, margins.left),
        (1000, 900, 800, 700)
    );
    assert_eq!(after.section.columns.as_ref().unwrap().count, 2);
}

#[test]
fn lists_come_back_exactly() {
    let page = |mark: &str| {
        let mut document = Document::blank();
        let numbering = Arc::make_mut(&mut document.numbering);
        let list = numbering.add(AbstractList {
            id: 0,
            kind: None,
            name: None,
            number_id: None,
            template: None,
            style_link: None,
            number_style_link: None,
            restart_after_break: None,
            levels: vec![
                Level::new(0, NumberFormat::UpperRoman, mark),
                Level::new(1, NumberFormat::LowerLetter, "%1-%2)"),
                Level::new(2, NumberFormat::Bullet, "–"),
            ],
            extra: Vec::new(),
        });
        let blocks = [(0, "a"), (1, "b"), (1, "c"), (2, "d"), (0, "e"), (1, "f")]
            .into_iter()
            .map(|(level, text)| {
                let props = ParagraphProps {
                    list: Some(ListRef {
                        list: Some(list),
                        level: Some(level),
                    }),
                    ..ParagraphProps::default()
                };
                Arc::new(Block::Paragraph(Paragraph {
                    props: Arc::new(props),
                    ..Paragraph::new(text)
                }))
            })
            .collect();
        let kind = StoryKind::Body;
        document.set_story(StoryId::BODY, Arc::new(Story { kind, blocks }));
        document
    };
    let document = page("%1.");
    let after = again(&document);
    assert_eq!(
        outline(&after),
        [
            "I. a",
            "  I-a) b",
            "  I-b) c",
            "    – d",
            "II. e",
            "  II-a) f"
        ]
    );
    assert_eq!(outline(&document), outline(&after));
    // In the page they are lists that every program knows.
    let text = write(&document, &Options::default());
    assert!(text.contains("<ol type=\"I\""), "{text}");
    assert_eq!(text.matches("<li").count(), 6);
    let plain = Options {
        plain: true,
        ..Options::default()
    };
    let after = of(&write(&document, &plain));
    let text: Vec<_> = outline(&after)
        .iter()
        .map(|line| line.trim_start_matches("[List Paragraph] ").to_owned())
        .collect();
    assert_eq!(text[0], "I. a");
    assert_eq!(text[4], "II. e");
}

/// A document with a picture, at a place on the page or in the text.
fn with_picture(anchor: Option<Anchor>) -> Document {
    let mut document = Document::blank();
    let (data, kind) = data::from_address(DOT).unwrap();
    let resource = document.add_picture(&kind, data);
    let mut drawing = Drawing::picture(&edit::Picture {
        resource,
        svg: None,
        width: 914_400,
        height: 457_200,
        name: "a".into(),
        description: "A \"dot\"".into(),
    });
    drawing.set_anchor(anchor.as_ref());
    let mut paragraph = Paragraph::new("text");
    paragraph.push_object(Object::Drawing(drawing), &Arc::default(), None);
    document.set_story(
        StoryId::BODY,
        Arc::new(Story {
            kind: StoryKind::Body,
            blocks: vec![Arc::new(Block::Paragraph(paragraph))],
        }),
    );
    document
}

#[test]
fn pictures_come_back_with_their_places() {
    let document = with_picture(None);
    let text = write(&document, &Options::default());
    assert!(
        text.contains("width=\"96\" height=\"48\" alt=\"A &quot;dot&quot;\""),
        "{text}"
    );
    let after = of(&text);
    let drawing = drawings(&after)[0];
    assert_eq!((drawing.width, drawing.height), (914_400, 457_200));
    assert_eq!(drawing.description, "A \"dot\"");
    assert!(drawing.anchor.is_none());

    // Somebody else can keep the pictures.
    let names = |_: u32, kind: &str, data: &[u8]| {
        assert_eq!((kind, &data[1..4]), ("image/png", &b"PNG"[..]));
        "files/1.png".to_owned()
    };
    let options = Options {
        pictures: Some(&names),
        body_only: true,
        plain: true,
    };
    let text = write(&document, &options);
    assert!(
        text.starts_with("<p") && text.contains("src=\"files/1.png\""),
        "{text}"
    );
    assert!(!text.contains("mso-") && !text.contains("data:"), "{text}");

    for (wrap, behind_text) in [
        (TextWrap::None, true),
        (TextWrap::Square(WrapSide::Both), false),
        (TextWrap::TopBottom, false),
    ] {
        let anchor = Anchor {
            behind_text,
            order: 1,
            locked: false,
            in_cell: true,
            allow_overlap: true,
            horizontal: (HorizontalBase::Column, Place::Offset(635_000)),
            vertical: (VerticalBase::Paragraph, Place::Offset(-63_500)),
            wrap,
            distance: [114_300, 0, 114_300, 0],
            relative_width: None,
            relative_height: None,
        };
        let after = again(&with_picture(Some(anchor.clone())));
        let found = drawings(&after)[0].anchor.clone().unwrap();
        assert_eq!(found.wrap, anchor.wrap);
        assert_eq!(found.behind_text, behind_text);
        assert_eq!(
            (found.horizontal, found.vertical),
            (anchor.horizontal, anchor.vertical)
        );
    }
}

#[test]
fn pictures_over_text_count_from_the_start_of_the_paragraph() {
    let anchor = Anchor {
        behind_text: false,
        order: 1,
        locked: false,
        in_cell: true,
        allow_overlap: true,
        horizontal: (HorizontalBase::Column, Place::Offset(635_000)),
        vertical: (VerticalBase::Paragraph, Place::Offset(0)),
        wrap: TextWrap::None,
        distance: [0; 4],
        relative_width: None,
        relative_height: None,
    };
    let order = |anchor: Option<Anchor>| {
        let text = write(&with_picture(anchor), &Options::default());
        let body = text.split_once("<body>").unwrap().1;
        let [picture, words] = ["<img", ">text"].map(|part| body.find(part).unwrap());
        picture < words
    };
    assert!(order(Some(anchor)));
    assert!(!order(None));
}

#[test]
fn a_shape_without_text_becomes_a_picture() {
    let size = (1_270_000, 635_000);
    let shape = Drawing::shape("ellipse", size, "Oval", &edit::ShapeLook::default());
    let mut document = with_picture(None);
    let mut paragraph = Paragraph::new("text");
    let object = Object::Drawing(shape);
    paragraph.push_object(object, &Arc::default(), None);
    let mut story = (**document.body()).clone();
    story.blocks.push(Arc::new(Block::Paragraph(paragraph)));
    document.set_story(StoryId::BODY, Arc::new(story));

    assert!(document.drawings_without_words(FileFormat::Rtf).is_empty());
    let found = document.drawings_without_words(FileFormat::Html);
    assert_eq!(found.len(), 1);
    let (png, _) = data::from_address(DOT).unwrap();
    let area = [-9_525, -9_525, size.0 + 19_050, size.1 + 19_050];
    let depiction = Depiction { png, area };
    document.depict(&[(found[0].clone(), depiction)]);
    assert!(document.drawings_without_words(FileFormat::Html).is_empty());
    let after = again(&document);
    let [_, picture] = drawings(&after)[..] else {
        panic!("two pictures");
    };
    assert_eq!((picture.width, picture.height), (area[2], area[3]));
}

#[test]
fn drawings_in_a_page_are_vectors() {
    let text = concat!(
        "<p>a<svg width=40 height=\"20\" viewBox='0 0 80 40' aria-label='Box'>",
        "<svg/><SVG x='1'><path d='M0 0h9'/></SVG><text>1&nbsp;<2</text></svg>b</p>",
        "<p>c<svg style='display:none'><path/></svg>d<svg>e"
    );
    let document = of(text);
    let [drawing] = drawings(&document)[..] else {
        panic!("one drawing");
    };
    assert_eq!((drawing.width, drawing.height), (381_000, 190_500));
    assert_eq!(drawing.description, "Box");
    let blip = drawing.part("blipFill").unwrap().child(Ns::A, "blip");
    let id = blip.unwrap().attr_ns(Ns::R, "embed").unwrap();
    let (data, kind) = document.resource_data(id.parse().unwrap()).unwrap();
    assert_eq!(kind, "image/svg+xml");
    let data = String::from_utf8(data.to_vec()).unwrap();
    assert!(data.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(data.ends_with("1&#160;<2</text></svg>"), "{data}");
    assert!(data.contains("viewBox='0 0 80 40'"));
}

#[test]
fn boxes_with_text_come_back() {
    let shape = concat!(
        r#"<w:p><w:r><w:t>a</w:t></w:r><w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><wp:extent cx="1270000" cy="635000"/><wp:docPr id="1" name="Box"/>"#,
        r#"<a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">"#,
        r#"<wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FFEE00"/></a:solidFill></wps:spPr>"#,
        r#"<wps:txbx><w:txbxContent><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>inside</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
    );
    let before = document(shape);
    assert_eq!(outline(&before), ["a{drawing}"]);
    let after = again(&before);
    assert_eq!(outline(&after), ["a{drawing}"]);
    let text = |document: &Document| {
        let boxes = document
            .stories
            .iter()
            .filter(|story| story.kind == StoryKind::TextBox);
        boxes.map(|story| story.plain_text()).collect::<Vec<_>>()
    };
    assert_eq!(text(&after), ["inside\n"]);
    assert_eq!(text(&before), text(&after));
}

#[test]
fn old_pictures_become_ones_that_word_knows() {
    // Two by two points: red, green, blue and one that is not there.
    let gif = [
        b"GIF89a\x02\0\x02\0\x91\0\0".as_slice(),
        &[255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0],
        b"!\xF9\x04\x01\0\0\x03\0,\0\0\0\0\x02\0\x02\0\0\x02",
        &[0x03, 0x44, 0x34, 0x05, 0x00, b';'],
    ]
    .concat();
    let png = crate::exchange::gif_to_png(&gif).unwrap();
    let info = crate::exchange::picture_info(&png).unwrap();
    assert_eq!(info.content_type, "image/png");
    assert_eq!((info.width, info.height), (2 * 9525, 2 * 9525));
    for end in 0..gif.len() {
        let _ = crate::exchange::gif_to_png(&gif[..end]);
    }
}

#[test]
fn a_page_in_one_file_has_its_pictures() {
    let mut document = with_picture(None);
    let line = "Zażółć = ".repeat(30);
    let mut blocks = document.body().blocks.clone();
    blocks.push(Arc::new(Block::Paragraph(Paragraph::new(line.trim_end()))));
    let kind = StoryKind::Body;
    document.set_story(StoryId::BODY, Arc::new(Story { kind, blocks }));
    let format = FileFormat::WebArchive;
    let data = format.write(&document).unwrap();
    let text = std::str::from_utf8(&data).unwrap();
    assert!(text.is_ascii() && text.lines().all(|line| line.len() <= 76));
    assert!(text.contains("document_files/image001.png"));
    // By its name, and by what is in it.
    for name in [Some("a.mht"), Some("a.doc"), None] {
        let again = crate::files::read(&data, name.map(std::path::Path::new)).unwrap();
        assert_eq!(again.body().plain_text(), document.body().plain_text());
        let data = |document: &Document| {
            let picture = drawings(document)[0].picture_resource().unwrap();
            document.resource_data(picture).unwrap().0
        };
        assert_eq!(data(&again), data(&document));
    }
    assert_eq!(FileFormat::of_path("a.MHTML".as_ref()), Some(format));
}

#[test]
fn mails_have_text_styles_and_pictures_in_parts() {
    let dot = DOT.split_once(',').unwrap().1;
    let mail = format!(
        "Subject: a\nMIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=one\n\n\
         --one\nContent-Type: multipart/related; boundary=\"two\"\n\n\
         --two\nContent-Type: text/html\nContent-Location: http://a.org/b/c.htm\n\n\
         <link rel=stylesheet href=\"d.css\"><p class=e>f<img src='cid:g%40h' width=9>\n\
         <img src=../i.png width=7>\n\
         --two\nContent-Type: text/css\nContent-Location: http://a.org/b/d.css\n\n\
         .e {{ font-weight: bold }}\n\
         --two\nContent-Type: image/png\nContent-ID: <g@h>\n\
         Content-Transfer-Encoding: base64\n\n{dot}\n\
         --two\nContent-Type: image/png\nContent-Location: http://a.org/i.png\n\
         Content-Transfer-Encoding: base64\n\n{dot}\n--two--\n--one--\n"
    );
    let document = read_archive(mail.as_bytes()).unwrap();
    assert_eq!(look(&document, "f").bold, Some(true));
    assert_eq!(drawings(&document).len(), 2);
    let plain = b"Mime-Version: 1.0\n\nonly\ntext";
    let document = read_archive(plain).unwrap();
    assert_eq!(document.body().plain_text().trim_end(), "only\ntext");
    assert!(read_archive(b"Content-Type: image/png\n\n").is_none());
}
