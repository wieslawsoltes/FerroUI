use crate::docx::{read_bytes, write_bytes, SaveOptions};
use crate::resolve::{CellPlace, ListCounters, Resolver};
use crate::*;
use ferroui_openxml::{ct, rel, Ns, Package};
use std::sync::Arc;

const HEAD: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
    r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
    r#"xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" "#,
    r#"xmlns:v="urn:schemas-microsoft-com:vml" "#,
    r#"xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml""#,
);

/// A file with a body and other parts of the main part: type, content type, name, content.
pub(crate) fn file(body: &str, parts: &[(&str, &str, &str, &str)]) -> Vec<u8> {
    let mut package = Package::new();
    let main = format!("<w:document {HEAD}><w:body>{body}</w:body></w:document>");
    package.add_related(
        "/",
        rel::OFFICE_DOCUMENT,
        "/word/document.xml",
        ct::WORD_DOCUMENT,
        main.into_bytes(),
    );
    for (relationship, content_type, name, content) in parts {
        let content = content.replacen('>', &format!(" {HEAD}>"), 1);
        package.add_related(
            "/word/document.xml",
            relationship,
            name,
            content_type,
            content.into_bytes(),
        );
    }
    package.save().unwrap()
}

pub(crate) fn document(body: &str) -> Document {
    read_bytes(file(body, &[])).unwrap()
}

pub(crate) fn styled(body: &str, styles: &str) -> Document {
    let styles = format!("<w:styles>{styles}</w:styles>");
    read_bytes(file(
        body,
        &[(
            rel::STYLE_DEFINITIONS,
            ct::STYLE_DEFINITIONS,
            "/word/styles.xml",
            &styles,
        )],
    ))
    .unwrap()
}

pub(crate) fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let mut all = Vec::new();
    document
        .body()
        .visit_paragraphs(&mut |paragraph| all.push(paragraph));
    all
}

/// The main part of a document written anew.
fn rewritten(document: &Document) -> String {
    let bytes = write_bytes(
        document,
        SaveOptions {
            rewrite: true,
            ..SaveOptions::default()
        },
    )
    .unwrap();
    let package = Package::open(bytes).unwrap();
    String::from_utf8(package.required("/word/document.xml").unwrap().to_vec()).unwrap()
}

#[test]
fn text_runs_and_special_characters_are_read_and_written() {
    let body = concat!(
        r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Hello </w:t></w:r>"#,
        r#"<w:r><w:rPr><w:b/></w:rPr><w:t>big</w:t><w:tab/><w:t>world</w:t><w:br/></w:r>"#,
        r#"<w:r><w:t> trimmed </w:t><w:noBreakHyphen/><w:softHyphen/><w:br w:type="page"/></w:r></w:p>"#,
    );
    let document = document(body);
    let paragraph = paragraphs(&document)[0];
    assert_eq!(paragraph.runs.len(), 2);
    assert_eq!(paragraph.plain_text(), "Hello big\tworld\ntrimmed-\u{C}");
    assert_eq!(paragraph.runs[0].props.bold, Some(true));
    let text = rewritten(&document);
    let expected = concat!(
        r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Hello big</w:t><w:tab/><w:t>world</w:t><w:br/></w:r>"#,
        r#"<w:r><w:t>trimmed</w:t><w:noBreakHyphen/><w:softHyphen/><w:br w:type="page"/></w:r></w:p>"#,
    );
    assert!(text.contains(expected), "{text}");
}

#[test]
fn fields_keep_their_code_apart_from_the_result() {
    let body = concat!(
        r#"<w:p><w:r><w:t>Page </w:t></w:r><w:fldSimple w:instr=" PAGE "><w:r><w:t>7</w:t></w:r></w:fldSimple>"#,
        r#"<w:r><w:fldChar w:fldCharType="begin" w:dirty="1"/></w:r><w:r><w:instrText>REF x</w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>y</w:t></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
    );
    let document = document(body);
    let paragraph = paragraphs(&document)[0];
    assert_eq!(paragraph.plain_text(), "Page7y");
    let codes = paragraph
        .spans()
        .filter(|(_, run)| matches!(run.content, Content::Code));
    let codes: Vec<String> = codes
        .map(|(start, run)| {
            String::from_utf16_lossy(&paragraph.text[start..start + run.length as usize])
        })
        .collect();
    assert_eq!(codes, [" PAGE ", "REF x"]);
    let marks = paragraph.runs.iter().filter_map(|run| run.content.object());
    assert!(marks
        .into_iter()
        .any(|object| matches!(&**object, Object::FieldBegin(mark) if mark.dirty)));
    let again = read_bytes(
        write_bytes(
            &document,
            SaveOptions {
                rewrite: true,
                ..SaveOptions::default()
            },
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(paragraphs(&again)[0].text, paragraph.text);
}

#[test]
fn points_and_elements_around_text_come_back_in_their_places() {
    let body = concat!(
        r#"<w:bookmarkStart w:id="3" w:name="all"/><w:p><w:r><w:t>ab</w:t></w:r>"#,
        r#"<w:hyperlink w:anchor="all"><w:r><w:t>cd</w:t></w:r><w:bookmarkEnd w:id="3"/><w:r><w:t>ef</w:t></w:r></w:hyperlink>"#,
        r#"<w:ins w:id="9" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:t>gh</w:t></w:r></w:ins>"#,
        r#"<w:del w:id="10" w:author="A"><w:r><w:delText>ij</w:delText></w:r></w:del>"#,
        r#"<w:sdt><w:sdtPr><w:alias w:val="T"/><w:id w:val="5"/><w:text/></w:sdtPr><w:sdtContent><w:r><w:t>k</w:t></w:r></w:sdtContent></w:sdt></w:p>"#,
    );
    let document = document(body);
    let paragraph = paragraphs(&document)[0];
    assert_eq!(
        paragraph
            .points
            .iter()
            .map(|point| point.offset)
            .collect::<Vec<_>>(),
        [0, 4]
    );
    let text = rewritten(&document);
    for part in [
        r#"<w:p><w:bookmarkStart w:id="3" w:name="all"/><w:r><w:t>ab</w:t></w:r><w:hyperlink w:anchor="all"><w:r><w:t>cd</w:t></w:r><w:bookmarkEnd w:id="3"/><w:r><w:t>ef</w:t></w:r></w:hyperlink>"#,
        r#"<w:ins w:id="4" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:t>gh</w:t></w:r></w:ins><w:del w:id="5" w:author="A"><w:r><w:delText>ij</w:delText></w:r></w:del>"#,
        r#"<w:sdt><w:sdtPr><w:alias w:val="T"/><w:id w:val="5"/><w:text/></w:sdtPr><w:sdtContent><w:r><w:t>k</w:t></w:r></w:sdtContent></w:sdt></w:p>"#,
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
}

#[test]
fn a_document_nobody_changed_is_written_back_as_it_was() {
    let body = r#"<w:p w:rsidR="00AB"><w:r w:rsidR="00CD"><w:t>x</w:t></w:r></w:p><w:sectPr/>"#;
    let bytes = file(body, &[]);
    let mut document = read_bytes(bytes.clone()).unwrap();
    let part = |bytes: Vec<u8>| {
        Package::open(bytes)
            .unwrap()
            .required("/word/document.xml")
            .unwrap()
    };
    assert_eq!(
        part(write_bytes(&document, SaveOptions::default()).unwrap()),
        part(bytes)
    );
    let mut story = Story::clone(document.body());
    story
        .blocks
        .push(Arc::new(Block::Paragraph(Paragraph::new("more"))));
    document.set_story(StoryId::BODY, Arc::new(story));
    let changed = part(write_bytes(&document, SaveOptions::default()).unwrap());
    assert!(String::from_utf8(changed.to_vec())
        .unwrap()
        .contains("<w:t>more</w:t>"));
}

#[test]
fn text_boxes_are_stories_and_their_form_for_older_programs_follows() {
    let text = |text: &str| {
        format!("<w:txbxContent><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:txbxContent>")
    };
    let body = format!(
        concat!(
            r#"<w:p><w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:anchor behindDoc="0" relativeHeight="7">"#,
            r#"<wp:positionH relativeFrom="page"><wp:posOffset>914400</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="paragraph"><wp:align>top</wp:align></wp:positionV>"#,
            r#"<wp:extent cx="100" cy="200"/><wp:wrapSquare wrapText="left"/><wp:docPr id="1" name="Box"/>"#,
            r#"<wps:wsp><wps:txbx>{0}</wps:txbx></wps:wsp></wp:anchor></w:drawing></mc:Choice>"#,
            r#"<mc:Fallback><w:pict><v:shape><v:textbox>{0}</v:textbox></v:shape></w:pict></mc:Fallback>"#,
            r#"</mc:AlternateContent></w:r></w:p>"#,
        ),
        text("in the box")
    );
    let mut document = document(&body);
    let paragraph = paragraphs(&document)[0];
    let Some(Object::Drawing(drawing)) = paragraph.runs[0].content.object().map(|object| &**object)
    else {
        panic!("no drawing");
    };
    assert_eq!(
        (drawing.width, drawing.height, &*drawing.name),
        (100, 200, "Box")
    );
    let anchor = drawing.anchor.as_deref().unwrap();
    assert_eq!(
        anchor.horizontal,
        (HorizontalBase::Page, Place::Offset(914_400))
    );
    assert_eq!(
        anchor.vertical,
        (VerticalBase::Paragraph, Place::Align(AnchorAlign::Top))
    );
    assert_eq!(anchor.wrap, TextWrap::Square(WrapSide::Left));
    let [story] = drawing.stories[..] else {
        panic!("one story expected")
    };
    assert_eq!(document.story(story).unwrap().plain_text(), "in the box\n");
    let changed = Story {
        kind: StoryKind::TextBox,
        blocks: vec![Arc::new(Block::Paragraph(Paragraph::new("new")))],
    };
    document.set_story(story, Arc::new(changed));
    let bytes = write_bytes(&document, SaveOptions::default()).unwrap();
    let text = Package::open(bytes)
        .unwrap()
        .required("/word/document.xml")
        .unwrap();
    assert_eq!(
        String::from_utf8(text.to_vec())
            .unwrap()
            .matches("<w:t>new</w:t>")
            .count(),
        2
    );
}

#[test]
fn a_place_can_be_a_share_of_the_page() {
    let position = |local: &str, share: &str, value: &str| {
        format!(
            concat!(
                r#"<mc:AlternateContent><mc:Choice Requires="wp14"><wp:{0} relativeFrom="page">"#,
                r#"<wp14:{1}>{2}</wp14:{1}></wp:{0}></mc:Choice><mc:Fallback>"#,
                r#"<wp:{0} relativeFrom="page"><wp:posOffset>5</wp:posOffset></wp:{0}>"#,
                r#"</mc:Fallback></mc:AlternateContent>"#,
            ),
            local, share, value
        )
    };
    let namespace =
        r#"xmlns:wp14="http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing""#;
    let body = format!(
        concat!(
            r#"<w:p><w:r><w:drawing><wp:anchor {} behindDoc="0" relativeHeight="7">{}{}"#,
            r#"<wp:extent cx="100" cy="200"/><wp:wrapNone/></wp:anchor></w:drawing></w:r></w:p>"#,
        ),
        namespace,
        position("positionH", "pctPosHOffset", "45500"),
        position("positionV", "pctPosVOffset", "2.5%"),
    );
    let document = document(&body);
    let run = &paragraphs(&document)[0].runs[0];
    let Some(Object::Drawing(drawing)) = run.content.object().map(|object| &**object) else {
        panic!("no drawing");
    };
    let anchor = drawing.anchor.as_deref().unwrap();
    assert_eq!(
        anchor.horizontal,
        (HorizontalBase::Page, Place::Percent(45_500))
    );
    assert_eq!(anchor.vertical, (VerticalBase::Page, Place::Percent(2_500)));
    // The same when it is written anew.
    let (mut copy, anchor) = (drawing.clone(), anchor.clone());
    assert!(copy.set_anchor(None) && copy.anchor.is_none());
    assert!(copy.set_anchor(Some(&anchor)));
    let read = Drawing::from_element((*copy.element).clone(), Vec::new());
    let read = read.anchor.as_deref().unwrap();
    assert_eq!(
        (read.horizontal, read.vertical),
        (anchor.horizontal, anchor.vertical)
    );
    let xml = copy.element.to_xml();
    assert!(
        xml.contains("<wp:posOffset>3536442</wp:posOffset>"),
        "{xml}"
    );
}

#[test]
fn headers_notes_and_pictures_keep_their_parts() {
    let body = concat!(
        r#"<w:p><w:r><w:t>x</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r></w:p>"#,
        r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/><w:pgSz w:w="1000" w:h="2000"/></w:sectPr>"#,
    );
    let bytes = file(
        body,
        &[
            (
                rel::HEADER,
                ct::HEADER,
                "/word/header1.xml",
                "<w:hdr><w:p><w:r><w:t>Head</w:t></w:r></w:p></w:hdr>",
            ),
            (
                rel::FOOTNOTES,
                ct::FOOTNOTES,
                "/word/footnotes.xml",
                concat!(
                    r#"<w:footnotes><w:footnote w:type="separator" w:id="0"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>"#,
                    r#"<w:footnote w:id="2"><w:p><w:r><w:t>Note</w:t></w:r></w:p></w:footnote></w:footnotes>"#,
                ),
            ),
        ],
    );
    let mut document = read_bytes(bytes).unwrap();
    let header = document.section.header(false, PageKind::Default).unwrap();
    assert_eq!(document.story(header).unwrap().plain_text(), "Head\n");
    assert_eq!(document.footnotes.len(), 2);

    // A new header and a picture in the body.
    let footer = document.add_story(Story::empty(StoryKind::Footer));
    let mut section = SectionProps::clone(&document.section);
    section
        .headers
        .get_or_insert_with(Vec::new)
        .push(HeaderRef {
            footer: true,
            kind: PageKind::First,
            story: footer,
        });
    document.section = Arc::new(section);
    let picture = document.add_picture("image/png", vec![1, 2, 3]);
    assert_eq!(document.add_picture("image/png", vec![1, 2, 3]), picture);
    let blip = ferroui_openxml::Element::new(Ns::A, "blip").with_attr_ns(
        Ns::R,
        "embed",
        picture.to_string(),
    );
    let element = ferroui_openxml::Element::new(Ns::W, "drawing").with_child(blip);
    let mut story = Story::clone(document.body());
    let mut paragraph = Paragraph::default();
    paragraph.push_object(
        Object::Drawing(Drawing::from_element(element, Vec::new())),
        &Arc::default(),
        None,
    );
    story.blocks.push(Arc::new(Block::Paragraph(paragraph)));
    document.set_story(StoryId::BODY, Arc::new(story));

    let package = Package::open(write_bytes(&document, SaveOptions::default()).unwrap()).unwrap();
    let names: Vec<&str> = package.parts().iter().map(|part| part.uri()).collect();
    assert!(
        names.contains(&"/word/media/image1.png") && names.contains(&"/word/footer1.xml"),
        "{names:?}"
    );
    let again = crate::docx::read(package).unwrap();
    assert!(again.section.header(true, PageKind::First).is_some());
    let image = again
        .resources
        .iter()
        .position(|resource| &*resource.target == "/word/media/image1.png")
        .unwrap();
    assert_eq!(&*again.resource_data(image as u32).unwrap().0, [1, 2, 3]);
}

#[test]
fn styles_toggle_and_lists_indent() {
    let styles = concat!(
        r#"<w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults>"#,
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="N"><w:name w:val="Normal"/><w:pPr><w:spacing w:after="160"/></w:pPr></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="H"><w:name w:val="heading 1"/><w:basedOn w:val="N"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style>"#,
        r#"<w:style w:type="character" w:styleId="S"><w:name w:val="Strong"/><w:rPr><w:b/></w:rPr></w:style>"#,
    );
    let body = concat!(
        r#"<w:p><w:pPr><w:pStyle w:val="H"/></w:pPr><w:r><w:t>a</w:t></w:r><w:r><w:rPr><w:rStyle w:val="S"/></w:rPr><w:t>b</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:rStyle w:val="S"/><w:b/></w:rPr><w:t>c</w:t></w:r></w:p>"#,
    );
    let document = styled(body, styles);
    let resolver = Resolver::new(&document);
    let paragraph = paragraphs(&document)[0];
    let format = resolver.paragraph(&paragraph.props, None);
    assert_eq!(
        (format.props.after, format.props.outline_level),
        (Some(160), Some(0))
    );
    let bold: Vec<_> = paragraph
        .runs
        .iter()
        .map(|run| resolver.run(&run.props, &format))
        .collect();
    assert_eq!(bold[0].size, Some(32));
    assert_eq!(
        bold.iter().map(|run| run.bold).collect::<Vec<_>>(),
        [Some(true), Some(false), Some(true)]
    );
    assert!(Arc::ptr_eq(
        &bold[0],
        &resolver.run(&paragraph.runs[0].props, &format)
    ));
    assert_eq!(
        document
            .styles
            .by_name("Heading 1")
            .unwrap()
            .heading_level(),
        Some(1)
    );
}

#[test]
fn lists_count_their_levels() {
    let mut document = Document::default();
    let numbering = Arc::make_mut(&mut document.numbering);
    let mut levels = vec![
        Level::new(0, NumberFormat::UpperRoman, "%1."),
        Level::new(1, NumberFormat::LowerLetter, "%1.%2)"),
        Level::new(2, NumberFormat::Decimal, "%1.%2.%3"),
    ];
    levels[2].legal = true;
    let list = numbering.add(AbstractList {
        id: 0,
        kind: None,
        name: None,
        number_id: None,
        template: None,
        style_link: None,
        number_style_link: None,
        restart_after_break: None,
        levels,
        extra: Vec::new(),
    });
    let again = numbering.add_list(0);
    numbering.set_list(List {
        id: again,
        definition: 0,
        overrides: vec![LevelOverride {
            level: 0,
            start: Some(5),
            definition: None,
        }],
    });
    let resolver = Resolver::new(&document);
    let mut counters = ListCounters::default();
    let labels: Vec<String> = [
        (list, 0),
        (list, 1),
        (list, 1),
        (list, 2),
        (list, 0),
        (list, 1),
        (again, 0),
        (again, 0),
        (list, 2),
    ]
    .into_iter()
    .map(|(list, level)| counters.label(&resolver, list, level).unwrap())
    .collect();
    assert_eq!(
        labels,
        ["I.", "I.a)", "I.b)", "1.2.1", "II.", "II.a)", "V.", "VI.", "6.1.1"]
    );
}

#[test]
fn numbers_have_many_forms() {
    use NumberFormat::*;
    let text = |number, format| numbers::format(number, format, Option::None, Option::None);
    assert_eq!(text(1994, UpperRoman), "MCMXCIV");
    assert_eq!(
        [
            text(26, LowerLetter),
            text(27, LowerLetter),
            text(53, UpperLetter)
        ],
        ["z", "aa", "AAA"]
    );
    assert_eq!(
        [text(1, Ordinal), text(12, Ordinal), text(23, Ordinal)],
        ["1st", "12th", "23rd"]
    );
    assert_eq!(
        text(1342, CardinalText),
        "one thousand three hundred forty-two"
    );
    assert_eq!(
        [text(20, OrdinalText), text(21, OrdinalText)],
        ["twentieth", "twenty-first"]
    );
    assert_eq!([text(5, Chicago), text(2, Chicago)], ["**", "†"]);
    assert_eq!(
        [
            text(10, ChineseCounting),
            text(21, ChineseCounting),
            text(105, ChineseCounting)
        ],
        ["十", "二十一", "一百〇五"]
    );
    assert_eq!(
        [
            text(15, Hebrew1),
            text(7, DecimalZero),
            text(3, DecimalEnclosedCircle)
        ],
        ["טו", "07", "③"]
    );
    assert_eq!(
        numbers::format(12, Custom, Some("0001, 0002, ..."), Option::None),
        "0012"
    );
    for format in NumberFormat::ALL {
        for number in [-1, 0, 1, 9, 10, 99, 1000, 123_456_789, i32::MAX] {
            text(number, *format);
        }
    }
}

#[test]
fn a_table_style_formats_the_parts_of_a_table() {
    let styles = concat!(
        r#"<w:style w:type="table" w:styleId="T"><w:name w:val="T"/><w:tblPr><w:tblBorders><w:insideH w:val="single" w:sz="4"/></w:tblBorders></w:tblPr>"#,
        r#"<w:tblStylePr w:type="firstRow"><w:rPr><w:b/></w:rPr><w:tcPr><w:tcBorders><w:bottom w:val="double" w:sz="6"/></w:tcBorders></w:tcPr></w:tblStylePr>"#,
        r#"<w:tblStylePr w:type="band1Horz"><w:tcPr><w:shd w:val="clear" w:fill="FF0000"/></w:tcPr></w:tblStylePr></w:style>"#,
    );
    let document = styled("<w:p/>", styles);
    let resolver = Resolver::new(&document);
    let table = resolver.table(&TableProps {
        style: Some("T".into()),
        look: Some(TableLook::default()),
        ..TableProps::default()
    });
    assert!(table.borders.as_ref().unwrap().inside_h.is_some());
    let cell = |row, column| {
        resolver.cell(
            &table,
            CellPlace {
                row,
                rows: 4,
                column,
                last_column: column,
                columns: 3,
            },
        )
    };
    let first = cell(0, 1);
    assert_eq!(first.run.bold, Some(true));
    assert_eq!(
        first
            .cell
            .borders
            .as_ref()
            .unwrap()
            .bottom
            .as_ref()
            .unwrap()
            .kind,
        BorderKind::Double
    );
    assert!(
        cell(1, 1).cell.shading.is_some()
            && cell(2, 1).cell.shading.is_none()
            && cell(3, 1).cell.shading.is_some()
    );
    assert!(Arc::ptr_eq(&cell(1, 1), &cell(3, 1)));
}

#[test]
fn theme_colours_are_lightened_in_their_lightness() {
    let tint = |rgb, tint, shade| resolve::tint_and_shade(rgb, tint, shade);
    assert_eq!(
        tint([0x44, 0x72, 0xC4], Some(0x99), None),
        [0x8F, 0xAA, 0xDC]
    );
    assert_eq!(
        tint([0x44, 0x72, 0xC4], None, Some(0xBF)),
        [0x2F, 0x54, 0x96]
    );
    assert_eq!(tint([255, 255, 255], None, Some(0xD9)), [0xD9, 0xD9, 0xD9]);
}

#[test]
fn settings_stay_in_the_order_of_the_schema() {
    let mut settings = Settings::default();
    settings.set_flag("trackRevisions", true);
    settings.set_flag("evenAndOddHeaders", true);
    let names: Vec<&str> = settings
        .element
        .elements()
        .map(|element| &*element.local)
        .collect();
    let at = |name: &str| names.iter().position(|other| *other == name).unwrap();
    assert!(at("zoom") < at("trackRevisions") && at("trackRevisions") < at("defaultTabStop"));
    assert!(
        at("defaultTabStop") < at("evenAndOddHeaders") && at("evenAndOddHeaders") < at("compat")
    );
    assert_eq!(
        (settings.default_tab(), settings.compatibility_mode()),
        (720, 15)
    );
    settings.set_protection(&Protection {
        kind: Some(ProtectionKind::Forms),
        enforced: true,
        ..Protection::default()
    });
    assert_eq!(settings.protection().kind, Some(ProtectionKind::Forms));
}

#[test]
fn merged_cells_are_one() {
    use CellMerge::{Continue, Restart};
    fn cell(span: u16, merge: Option<CellMerge>) -> Arc<Cell> {
        Arc::new(Cell {
            props: Arc::new(CellProps {
                grid_span: Some(span),
                vertical_merge: merge,
                ..CellProps::default()
            }),
            ..Cell::empty(100)
        })
    }
    let row = |cells: Vec<Arc<Cell>>| {
        Arc::new(Row {
            cells,
            ..Row::default()
        })
    };
    let table = Table {
        grid: vec![100; 3],
        rows: vec![
            row(vec![cell(1, Some(Restart)), cell(2, None)]),
            row(vec![cell(1, Some(Continue)), cell(2, Some(Continue))]),
            row(vec![cell(1, Some(Continue)), cell(1, None), cell(1, None)]),
        ],
        ..Table::default()
    };
    let places = table.spans();
    assert_eq!((places[0][0].rows, places[0][1].columns), (3, 2));
    assert!(places[1][0].is_covered && places[2][0].is_covered);
    // A part of nothing is a cell.
    assert!(!places[1][1].is_covered);
}
