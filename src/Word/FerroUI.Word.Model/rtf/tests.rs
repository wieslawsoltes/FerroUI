use super::*;
use crate::props::*;
use crate::resolve::Resolver;
use crate::tests::{document, file, paragraphs, styled};
use crate::*;
use ferroui_openxml::{ct, rel, Ns};
use std::sync::Arc;

/// The text of a file with the usual words in front of it.
fn of(text: &str) -> Document {
    let head = r"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0\froman Times New Roman;}{\f1\fswiss\fcharset0 Arial;}{\f2\fcharset2 Symbol;}{\f3\fcharset204 Arial Cyr;}{\f4\fcharset128 MS Mincho;}}{\colortbl;\red255\green0\blue0;\red0\green0\blue255;}";
    read(format!("{head}{text}}}").as_bytes()).unwrap()
}

fn again(document: &Document) -> Document {
    read(&write(document)).unwrap()
}

fn written(document: &Document) -> String {
    String::from_utf8(write(document)).unwrap()
}

/// The text of the runs of a paragraph with their properties.
fn runs(paragraph: &Paragraph) -> Vec<(String, &RunProps)> {
    paragraph
        .spans()
        .map(|(start, run)| {
            let text = &paragraph.text[start..start + run.length as usize];
            (String::from_utf16_lossy(text), &*run.props)
        })
        .collect()
}

fn objects(paragraph: &Paragraph) -> Vec<&Object> {
    paragraph
        .runs
        .iter()
        .filter_map(|run| match &run.content {
            Content::Object(object) => Some(&**object),
            _ => None,
        })
        .collect()
}

#[test]
fn groups_keep_formatting_to_themselves() {
    let document =
        of(r"\pard a{\b b{\i c}\b0 d}e\par \pard\qc\li720\fi-360\sb120\sl360\slmult1 f\par");
    let all = paragraphs(&document);
    assert_eq!(document.body().plain_text(), "abcde\nf\n");
    let runs = runs(all[0]);
    let looks: Vec<_> = runs
        .iter()
        .map(|(text, props)| (&**text, props.bold, props.italic))
        .collect();
    assert_eq!(
        looks,
        [
            ("a", None, None),
            ("b", Some(true), None),
            ("c", Some(true), Some(true)),
            ("de", None, None),
        ]
    );
    let props = &all[1].props;
    assert_eq!(props.justification, Some(Justification::Center));
    assert_eq!(
        (props.indent_start, props.first_line),
        (Some(720), Some(-360))
    );
    assert_eq!((props.before, props.line), (Some(120), Some(360)));
}

#[test]
fn characters_come_from_code_pages_and_numbers() {
    let text = r"caf\'e9 \f3 \'cf\'f0\'e8 \f4 \'93\'fa\'96\'7b \f0\u8364\'80 \u-10179?\u-8704? \uc2\u233xx\uc0\u233 \uc1\{\}\\\~\_\-\emdash\rquote\par";
    let document = of(text);
    assert_eq!(
        document.body().plain_text(),
        "café При 日本 € \u{1F600} éé{}\\\u{A0}-—’\n"
    );
    // The same characters without a font for them, and bytes above 127 as they are.
    let read = read(b"{\\rtf1\\ansi\\ansicpg1251 \xCF\xF0\xE8\\par}").unwrap();
    assert_eq!(read.body().plain_text(), "При\n");
}

#[test]
fn unknown_destinations_are_left_out() {
    let document = of(
        r"a{\*\unknown b{\c d}}{\unknown e}{\*\generator Riched20;}{\info{\title T\u233?}}f\bin3 }}}g\par",
    );
    assert_eq!(document.body().plain_text(), "aefg\n");
    assert_eq!(document.core.title.as_deref(), Some("Té"));
}

#[test]
fn styles_take_what_the_text_repeats() {
    let text = r"{\stylesheet{\s0\ql\fs24 Normal;}{\s1\sb240\keepn\outlinelevel0\b\fs32\sbasedon0\snext0 heading 1;}{\*\cs10\additive Default Paragraph Font;}{\*\cs15\additive\i\cf1 Loud;}}\pard\plain\s1\sb240\keepn\outlinelevel0\b\fs32 Title {\cs15\i\cf1 loud} {\b0 thin}\par\pard\plain\fs24 text\par";
    let document = of(text);
    let all = paragraphs(&document);
    let style = document
        .styles
        .get(all[0].props.style.as_ref().unwrap())
        .unwrap();
    assert_eq!(style.heading_level(), Some(1));
    assert_eq!(style.props.run.bold, Some(true));
    assert_eq!(all[0].props.keep_next, None);
    let runs = runs(all[0]);
    assert!(runs[0].1.is_empty(), "{:?}", runs[0].1);
    assert_eq!(runs[1].1.style.as_deref(), Some("Loud"));
    assert_eq!((runs[1].1.italic, runs[1].1.color), (None, None));
    assert_eq!(runs[3].1.bold, Some(false));
    assert!(all[1].props.style.is_none());
}

#[test]
fn the_fonts_of_scripts_are_named_apart() {
    let text = r"\pard\plain\rtlch\fcs1 \af1\afs28\ab \ltrch\fcs0 \fs20\loch\af0\hich\af0\dbch\f4 \u26085?\loch\f0 a {\rtlch\fcs1 \f1\fs30\b \ltrch\fcs0 \rtlch\u1488?}\par";
    let document = of(text);
    let runs = runs(paragraphs(&document)[0]);
    let resolver = Resolver::new(&document);
    let font = |font: &Option<FontRef>| resolver.font(font.as_ref().unwrap());
    assert_eq!(&*font(&runs[0].1.font_east_asia), "MS Mincho");
    assert_eq!(&*font(&runs[0].1.font_complex), "Arial");
    assert_eq!(runs[0].1.size_complex, Some(28));
    assert_eq!(runs[0].1.bold_complex, Some(true));
    let last = runs.last().unwrap();
    assert_eq!(last.1.right_to_left, Some(true));
}

#[test]
fn tables_have_merged_and_nested_cells() {
    let text = r"\trowd\trgaph108\trleft-108\clvmgf\clbrdrt\brdrs\brdrw10\cellx2000\clcbpat1\cellx4000\cellx6000\pard\intbl a\cell b\cell c\cell\row
\trowd\trgaph108\trleft-108\clvmrg\cellx2000\cellx6000\pard\intbl\cell\pard\intbl\itap2 in\nestcell{\nonesttables\par}{\*\nesttableprops\trowd\cellx1000\nestrow}{\nonesttables\par}\pard\intbl out\cell\row\pard end\par";
    let document = of(text);
    assert_eq!(document.body().blocks.len(), 2);
    let table = document.body().blocks[0].table().unwrap();
    assert_eq!(table.grid, [2108, 2000, 2000]);
    let first = &table.rows[0].cells;
    assert_eq!(first[0].props.vertical_merge, Some(CellMerge::Restart));
    assert_eq!(
        first[1].props.shading.unwrap().fill,
        Color::Rgb([255, 0, 0])
    );
    let top = first[0]
        .props
        .borders
        .as_ref()
        .unwrap()
        .top
        .as_ref()
        .unwrap();
    assert_eq!((top.kind, top.size), (BorderKind::Single, 4));
    let second = &table.rows[1].cells;
    assert_eq!(second[0].props.vertical_merge, Some(CellMerge::Continue));
    assert_eq!(second[1].props.span(), 2);
    let inner = second[1].blocks[0].table().unwrap();
    assert_eq!(inner.rows[0].cells.len(), 1);
    assert_eq!(second[1].blocks.len(), 2);
    assert_eq!(
        document.body().plain_text(),
        again(&document).body().plain_text()
    );
    let back = again(&document);
    let back = back.body().blocks[0].table().unwrap();
    assert_eq!(back.rows[1].cells[1].props.span(), 2);
    assert_eq!(back.rows[0].cells[0].props.borders, first[0].props.borders);
}

#[test]
fn lists_are_kept_with_their_levels() {
    let text = r"{\*\listtable{\list\listtemplateid1\listhybrid{\listlevel\levelnfc0\leveljc0\levelfollow0\levelstartat3{\leveltext\'02\'00.;}{\levelnumbers\'01;}\fi-360\li720}{\listlevel\levelnfc23{\leveltext\'01\u-3913 ?;}{\levelnumbers;}\f2\fi-360\li1440}\listid7}}{\*\listoverridetable{\listoverride\listid7\listoverridecount0\ls1}}\pard\ls1\ilvl0{\listtext 3.\tab}one\par\pard\ls1\ilvl1{\listtext\f2\'b7\tab}two\par";
    for document in [of(text), again(&of(text))] {
        assert_eq!(document.body().plain_text(), "one\ntwo\n");
        let list = paragraphs(&document)[0].props.list.unwrap();
        let (level, start) = document
            .numbering
            .level(list.list.unwrap(), 0, &document.styles)
            .unwrap();
        assert_eq!(
            (&*level.text, level.format, start),
            ("%1.", NumberFormat::Decimal, 3)
        );
        let (level, _) = document
            .numbering
            .level(list.list.unwrap(), 1, &document.styles)
            .unwrap();
        assert_eq!(
            (&*level.text, level.format),
            ("\u{F0B7}", NumberFormat::Bullet)
        );
        assert_eq!(level.paragraph.indent_start, Some(1440));
    }
}

#[test]
fn old_numbers_become_lists() {
    let text = r"\pard{\pntext 1.\tab}{\*\pn\pnlvlbody\pndec\pnstart1\pnindent360{\pntxta .}}\fi-360\li360 one\par{\pntext 2.\tab}two\par{\pntext\f2\'b7\tab}\pard{\*\pn\pnlvlblt\pnf2\pnindent360{\pntxtb\'b7}}dot\par";
    let document = of(text);
    assert_eq!(document.body().plain_text(), "one\ntwo\ndot\n");
    let lists: Vec<_> = paragraphs(&document)
        .iter()
        .map(|paragraph| paragraph.props.list.and_then(|list| list.list))
        .collect();
    assert!(lists[0].is_some());
    assert_eq!(lists[0], lists[1]);
    assert_ne!(lists[0], lists[2]);
}

#[test]
fn fields_and_links_are_told_apart() {
    let text = r#"{\field{\*\fldinst HYPERLINK "http://a.example/?q=1" \\l "part"}{\fldrslt{\ul\cf2 link}}} {\field\fldlock{\*\fldinst{ PAGE }}{\fldrslt 7}}{\field{\*\fldinst SYMBOL 183 \\f "Symbol"}}\par"#;
    for document in [of(text), again(&of(text))] {
        let paragraph = paragraphs(&document)[0];
        let link = Wrap::chain(paragraph.runs[0].wrap.as_ref()).next().unwrap();
        let WrapKind::Hyperlink(link) = &link.kind else {
            panic!("{link:?}");
        };
        assert_eq!(link.target.as_deref(), Some("http://a.example/?q=1"));
        assert_eq!(link.anchor.as_deref(), Some("part"));
        let objects = objects(paragraph);
        assert!(matches!(objects[0], Object::FieldBegin(mark) if mark.locked));
        assert!(matches!(objects[1], Object::FieldSeparator));
        assert!(matches!(objects[2], Object::FieldEnd));
        assert_eq!(paragraph.plain_text(), "link 7\u{F0B7}");
    }
}

#[test]
fn notes_comments_and_headers_are_stories() {
    let text = r"\sectd\titlepg{\headerf\pard first\par}{\header\pard head\par}{\footer\pard foot\par}\pard a{\super\chftn{\footnote\pard\plain{\super\chftn} below}}b{\*\atrfstart 1}c{\*\atrfend 1}{\*\atnid AL}{\*\atnauthor Ada}\chatn{\*\annotation{\*\atnref 1}\pard\plain\chatn why?}d*{\footnote\ftnalt\pard\plain * end}\par";
    for document in [of(text), again(&of(text))] {
        let notes = (&document.footnotes, &document.endnotes);
        let normal = |notes: &[Note]| {
            let notes: Vec<_> = notes
                .iter()
                .filter(|note| note.separator.is_none())
                .collect();
            assert_eq!(notes.len(), 1);
            document.story(notes[0].story).unwrap().plain_text()
        };
        assert_eq!(normal(notes.0).trim(), "below");
        assert_eq!(normal(notes.1).trim(), "* end");
        let comment = &document.comments[0];
        assert_eq!(
            (&*comment.author.name, comment.initials.as_deref()),
            ("Ada", Some("AL"))
        );
        let story = document.story(comment.story).unwrap();
        assert_eq!(story.plain_text().trim(), "why?");
        let section = &document.sections()[0].1;
        let headers: Vec<_> = section
            .headers
            .iter()
            .flatten()
            .map(|header| {
                let text = document.story(header.story).unwrap().plain_text();
                (header.footer, header.kind, text)
            })
            .collect();
        assert_eq!(headers.len(), 3, "{headers:?}");
        assert!(headers.contains(&(false, PageKind::First, "first\n".into())));
        assert!(headers.contains(&(true, PageKind::Default, "foot\n".into())));
        let paragraph = paragraphs(&document)[0];
        let marks: Vec<_> = objects(paragraph)
            .iter()
            .filter_map(|object| match object {
                Object::Note {
                    endnote,
                    custom_mark,
                    ..
                } => Some((*endnote, *custom_mark)),
                _ => None,
            })
            .collect();
        assert_eq!(marks, [(false, false), (true, true)]);
        assert_eq!(paragraph.points.len(), 2);
    }
}

#[test]
fn revisions_name_who_and_when() {
    let text = r"{\*\revtbl{Unknown;}{Ada;}{Bob;}}\pard a{\revised\revauth1\revdttm-2030752811 b}{\deleted\revauthdel2\revdttmdel-2030752811 c}{\crauth1\crdate-2030752811{\*\oldcprops\plain\i}\b d}\par";
    for document in [of(text), again(&of(text))] {
        let paragraph = paragraphs(&document)[0];
        let revision = |index: usize| {
            Wrap::revisions(paragraph.runs[index].wrap.as_ref())
                .next()
                .cloned()
                .unwrap()
        };
        assert_eq!(revision(1).kind, RevisionKind::Inserted);
        assert_eq!(&*revision(1).author.name, "Ada");
        assert_eq!(
            revision(1).author.date.as_deref(),
            Some("2011-05-05T15:21:00Z")
        );
        assert_eq!(revision(2).kind, RevisionKind::Deleted);
        assert_eq!(&*revision(2).author.name, "Bob");
        let change = paragraph.runs[3].props.change.as_ref().unwrap();
        assert_eq!(change.old.italic, Some(true));
        assert_eq!(paragraph.runs[3].props.bold, Some(true));
    }
}

/// A picture of one point.
const PNG: &str = "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000c49444154789c63f8cfc000000301010018dd8db00000000049454e44ae426082";

#[test]
fn pictures_and_shapes_keep_their_links() {
    let link = r"{\sp{\sn pihlShape}{\sv {\*\hl{\hlfr x}{\hlloc part}{\hlsrc http://example.com/a}}}}{\sp{\sn wzTooltip}{\sv Tip}}";
    let text = format!(
        r"{{\*\shppict{{\pict{{\*\picprop{link}}}\picwgoal720\pichgoal720\pngblip {PNG}}}}}{{\shp{{\*\shpinst\shpleft0\shptop0\shpright1000\shpbottom1000{{\sp{{\sn shapeType}}{{\sv 3}}}}{{\sp{{\sn pihlShape}}{{\sv {{\*\hl{{\hlloc there}}}}}}}}}}}}\par"
    );
    for document in [of(&text), again(&of(&text))] {
        let objects = objects(paragraphs(&document)[0]);
        let links: Vec<_> = objects
            .iter()
            .filter_map(|object| match object {
                Object::Drawing(drawing) => document.drawing_link(drawing),
                _ => None,
            })
            .map(|link| {
                [link.target, link.anchor, link.tooltip]
                    .map(|text| text.map(|text| text.to_string()))
            })
            .collect();
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(
            links,
            [
                [some("http://example.com/a"), some("part"), some("Tip")],
                [None, some("there"), None],
            ]
        );
    }
}

#[test]
fn pictures_are_taken_from_hex_and_from_bytes() {
    let hex = format!(
        r"{{\*\shppict{{\pict\picwgoal1440\pichgoal720\picscalex50\picscaley100\pngblip {PNG}}}}}{{\nonshppict{{\pict\wmetafile8 0102}}}}\par"
    );
    let data: Vec<u8> = (0..PNG.len() / 2)
        .map(|at| u8::from_str_radix(&PNG[at * 2..at * 2 + 2], 16).unwrap())
        .collect();
    let mut binary = format!(
        r"{{\rtf1{{\pict\picwgoal720\pichgoal720\pngblip\bin{} ",
        data.len()
    )
    .into_bytes();
    binary.extend(&data);
    binary.extend(b"}\\par}");
    for document in [of(&hex), read(&binary).unwrap(), again(&of(&hex))] {
        let paragraph = paragraphs(&document)[0];
        let objects = objects(paragraph);
        let [Object::Drawing(drawing)] = &*objects else {
            panic!("{objects:?}");
        };
        assert_eq!((drawing.width, drawing.height), (457_200, 457_200));
        let figures = crate::figures::figures(&document, &Resolver::new(&document), drawing);
        let crate::figures::FigureKind::Picture { resource, .. } = figures[0].kind else {
            panic!("no picture");
        };
        let (bytes, kind) = document.resource_data(resource).unwrap();
        assert_eq!((&*bytes, kind), (&*data, "image/png"));
    }
}

#[test]
fn shapes_keep_their_text_and_place() {
    let text = r"{\shp{\*\shpinst\shpleft1440\shptop720\shpright4320\shpbottom2160\shpbxpage\shpbypage\shpwr2\shpwrk1\shpz3{\sp{\sn shapeType}{\sv 202}}{\sp{\sn fillColor}{\sv 255}}{\shptxt\pard boxed\par}}{\shprslt ignored}}\pard after\par";
    for document in [of(text), again(&of(text))] {
        let objects = objects(paragraphs(&document)[0]);
        let [Object::Drawing(drawing)] = &*objects else {
            panic!("{objects:?}");
        };
        let anchor = drawing.anchor.as_ref().unwrap();
        assert_eq!(
            anchor.horizontal,
            (HorizontalBase::Page, Place::Offset(914_400))
        );
        assert_eq!(
            anchor.vertical,
            (VerticalBase::Page, Place::Offset(457_200))
        );
        assert!(matches!(anchor.wrap, TextWrap::Square(WrapSide::Left)));
        let story = document.story(drawing.stories[0]).unwrap();
        assert_eq!(story.plain_text(), "boxed\n");
        assert_eq!(document.body().plain_text(), "after\n");
    }
}

/// The figures of the only drawing of the first paragraph.
fn figures(document: &Document) -> (Drawing, Vec<crate::figures::Figure>) {
    let all = paragraphs(document);
    let objects = objects(all[0]);
    let [Object::Drawing(drawing)] = &*objects else {
        panic!("{objects:?}");
    };
    let figures = crate::figures::figures(document, &Resolver::new(document), drawing);
    (drawing.clone(), figures)
}

#[test]
fn a_group_is_one_drawing() {
    let shape = |place: [i32; 4], more: &str| {
        let [left, top, right, bottom] = place;
        format!(
            r"{{\shp{{\*\shpinst{{\sp{{\sn relLeft}}{{\sv {left}}}}}{{\sp{{\sn relTop}}{{\sv {top}}}}}{{\sp{{\sn relRight}}{{\sv {right}}}}}{{\sp{{\sn relBottom}}{{\sv {bottom}}}}}{more}}}}}"
        )
    };
    let text = r"{\sp{\sn shapeType}{\sv 202}}{\shptxt \pard Boxed\par}";
    let arrow = r"{\sp{\sn shapeType}{\sv 13}}{\sp{\sn rotation}{\sv 5898240}}";
    let document = of(&format!(
        r"\pard {{\shpgrp{{\*\shpinst\shpleft1000\shptop200\shpright3000\shpbottom1200{{\sp{{\sn groupLeft}}{{\sv 0}}}}{{\sp{{\sn groupTop}}{{\sv 0}}}}{{\sp{{\sn groupRight}}{{\sv 200}}}}{{\sp{{\sn groupBottom}}{{\sv 100}}}}{{\sp{{\sn fPseudoInline}}{{\sv 1}}}}{}{}}}}}\par",
        shape([0, 0, 100, 50], text),
        shape([100, 50, 200, 100], arrow),
    ));
    for document in [again(&document), document] {
        let (drawing, figures) = figures(&document);
        assert!(drawing.anchor.is_none());
        assert_eq!((drawing.width, drawing.height), (2000 * 635, 1000 * 635));
        let places: Vec<_> = figures.iter().map(|figure| figure.rect).collect();
        let [half, full] = [1000 * 635, 500 * 635];
        assert_eq!(places, [[0, 0, half, full], [half, full, half, full]]);
        assert_eq!(figures[1].rotation, 90 * 60_000);
        let story = document.story(drawing.stories[0]).unwrap();
        assert_eq!(story.plain_text(), "Boxed\n");
    }
}

#[test]
fn shapes_keep_their_form() {
    let free = |shape: &str| {
        let text = format!(
            r#"<w:p><w:r><w:pict><v:shape id="a" style="width:100pt;height:50pt" {shape}/></w:pict></w:r></w:p>"#
        );
        let document = again(&crate::tests::document(&text));
        let (_, figures) = figures(&document);
        let crate::figures::FigureKind::Shape(shape) = &figures[0].kind else {
            panic!("{figures:?}");
        };
        (**shape).clone()
    };
    let line = free(r##"type="#_x0000_t32""##);
    assert_eq!((&*line.geometry, line.fill), ("straightConnector1", None));
    assert_eq!(
        &*free(r##"type="#_x0000_t120""##).geometry,
        "flowChartConnector"
    );
    let path = r#"coordsize="200,100" path="m,l200,c200,50,100,100,,100xe""#;
    let outline = free(path).outline.unwrap();
    let (points, parts) = outline.numbers();
    assert_eq!(points, "8;5;(0,0);(200,0);(200,50);(100,100);(0,100)");
    assert_eq!(parts, "2;5;16384;1;8193;24577;32768");
}

#[test]
fn boxes_keep_their_place_and_the_way_their_text_goes() {
    let text = r#"<w:p><w:r><w:pict><v:rect id="a" style="position:absolute;width:100pt;height:50pt;mso-left-percent:500;mso-position-horizontal-relative:page"><v:textbox inset="1pt,,0,0" style="layout-flow:vertical;mso-layout-flow-alt:bottom-to-top"><w:txbxContent><w:p><w:r><w:t>up</w:t></w:r></w:p></w:txbxContent></v:textbox></v:rect></w:pict></w:r></w:p>"#;
    let original = crate::tests::document(text);
    // Programs that do not know shares take the distance.
    assert!(written(&original).contains(r"\shpleft6120\"));
    let margins = [
        r"{\sn dxTextLeft}{\sv 12700}",
        r"{\sn dyTextTop}{\sv 45720}",
        r"{\sn dxTextRight}{\sv 0}",
    ];
    for margin in margins {
        assert!(written(&original).contains(margin), "{margin}");
    }
    for document in [
        again(&original),
        crate::html::read(&crate::html::write(&original, &Default::default()), None),
        original,
    ] {
        let (_, figures) = figures(&document);
        let crate::figures::FigureKind::Shape(shape) = &figures[0].kind else {
            panic!("{figures:?}");
        };
        assert_eq!(shape.direction, Some(TextDirection::BtLr));
    }
}

#[test]
fn a_frame_keeps_its_wrapping() {
    let wrap = |document: &Document| {
        let frame = paragraphs(document)[0].props.frame.as_ref();
        frame.and_then(|frame| frame.wrap)
    };
    let framed = of(r"\pard\phpg\posx100\posy200\wrapdefault framed\par");
    assert_eq!(wrap(&framed), Some(FrameWrap::Auto));
    assert_eq!(wrap(&again(&framed)), Some(FrameWrap::Auto));
    let plain = of(r"\pard\wrapdefault plain\par");
    assert!(paragraphs(&plain)[0].props.frame.is_none());
}

#[test]
fn settings_of_the_layout_are_kept() {
    let settings = r#"<w:settings><w:gutterAtTop/><w:bordersDoNotSurroundHeader/><w:documentProtection w:edit="forms" w:enforcement="1"/><w:autoHyphenation/><w:hyphenationZone w:val="425"/><w:doNotHyphenateCaps/><w:compat><w:ulTrailSpace/><w:growAutofit/><w:cachedColBalance/><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#;
    let part = (
        rel::DOCUMENT_SETTINGS,
        ct::DOCUMENT_SETTINGS,
        "/word/settings.xml",
        settings,
    );
    let original = docx::read_bytes(file("<w:p/>", &[part])).unwrap();
    let read = again(&original);
    for name in [
        "gutterAtTop",
        "bordersDoNotSurroundHeader",
        "autoHyphenation",
        "doNotHyphenateCaps",
    ] {
        assert!(
            original.settings.flag(name) && read.settings.flag(name),
            "{name}"
        );
    }
    assert!(!read.settings.flag("bordersDoNotSurroundFooter"));
    assert_eq!(read.settings.value("hyphenationZone"), Some("425"));
    assert_eq!(read.settings.protection(), original.settings.protection());
    for name in ["ulTrailSpace", "growAutofit", "cachedColBalance"] {
        assert!(read.settings.compatibility_flag(name), "{name}");
    }
    for name in ["spaceForUL", "doNotUseIndentAsNumberingTabStop"] {
        assert!(!read.settings.compatibility_flag(name), "{name}");
    }
    assert_eq!(read.settings.compatibility_mode(), 15);
    // Other programs do not have these words, and mean nothing by it.
    let read = of(r"\gutterprl text\par");
    assert!(read.settings.flag("gutterAtTop"));
    assert!(!read.settings.flag("bordersDoNotSurroundHeader"));
    assert!(!read.settings.compatibility_flag("ulTrailSpace"));
}

#[test]
fn the_marks_of_a_field_look_like_its_code() {
    let document = of(r"\pard{\field{\*\fldinst{\b\fs40 PAGE}}{\fldrslt{\b\fs40 3}}}\par");
    for run in &paragraphs(&document)[0].runs {
        assert_eq!((run.props.bold, run.props.size), (Some(true), Some(40)));
    }
}

#[test]
fn an_upright_section_is_none_on_its_side() {
    let document = of(
        r"\paperw16838\paperh11906\landscape\sectd\lndscpsxn a\sect\sectd\pgwsxn11906\pghsxn16838 b\par",
    );
    let sides: Vec<_> = document
        .sections()
        .iter()
        .map(|(_, section)| section.size().landscape)
        .collect();
    assert_eq!(sides, [true, false]);
}

#[test]
fn sections_have_pages_of_their_own() {
    let text = r"\paperw11906\paperh16838\margl1134\sectd\sbkpage\cols2\colsx708\pgnstarts5\pgnrestart\pgnlcrm\pard one\par\sect\sectd\sbknone\pgwsxn16838\pghsxn11906\lndscpsxn\pard two\par";
    for document in [of(text), again(&of(text))] {
        let sections = document.sections();
        assert_eq!(sections.len(), 2);
        let (first, second) = (&sections[0].1, &sections[1].1);
        assert_eq!(first.size().width, 11_906);
        assert_eq!(first.page_margins().left, 1134);
        assert_eq!(first.columns.as_ref().unwrap().count, 2);
        let numbers = first.page_numbers.as_ref().unwrap();
        assert_eq!(
            (numbers.start, numbers.format),
            (Some(5), Some(NumberFormat::LowerRoman))
        );
        assert_eq!(second.start, Some(SectionStart::Continuous));
        assert!(second.size().landscape);
    }
}

#[test]
fn equations_come_as_elements() {
    let text = r"{\mmath{\*\moMath{\mf{\mfPr{\mctrlPr\f0}}{\mnum{\mr a}}{\mden{\mr b}}}{\msSup{\me{\mr x}}{\msup{\mr 2}}}}}\par";
    for document in [of(text), again(&of(text))] {
        let objects = objects(paragraphs(&document)[0]);
        let [Object::Equation(equation)] = &*objects else {
            panic!("{objects:?}");
        };
        let fraction = equation.element.child(Ns::M, "f").unwrap();
        let top = fraction.child(Ns::M, "num").unwrap();
        assert!(top.to_xml().contains(">a</"), "{}", top.to_xml());
        assert!(equation.element.child(Ns::M, "sSup").is_some());
    }
}

#[test]
fn broken_files_give_what_can_be_read() {
    for text in [
        r"{\rtf1 a{\b b",
        r"{\rtf1 a}}}}{b",
        r"{\rtf1{\fonttbl{\f0",
        r"{\rtf1\'",
        r"{\rtf1\'zz\u",
        r"{\rtf1\bin99999999 a",
        r"{\rtf1{\pict\pngblip 89504",
        r"{\rtf1\trowd\cellx100\row\nestrow\cell\nestcell\row x}",
        r"{\rtf1\itap99999\intbl a\cell\row}",
        r"{\rtf1{\field{\*\fldinst{\field{\*\fldinst}}}{\fldrslt}}\sect\sect}",
        r"{\rtf1{\*\atrfend 3}{\*\bkmkend x}{\shp{\*\shpinst{\sp{\sn pib}{\sv}}}}}",
        r"{\rtf1\li-2147483648\fs99999999999\sl-2147483648\tx99999999\par}",
    ] {
        let document = read(text.as_bytes()).unwrap();
        again(&document);
    }
    assert!(read(b"no such text").is_err());
    let deep = format!("{{\\rtf1 {}x", "{".repeat(200_000));
    assert_eq!(read(deep.as_bytes()).unwrap().body().plain_text(), "x\n");
    let nested = format!(r"{{\rtf1 {}", r"{\footnote ".repeat(5000));
    read(nested.as_bytes()).unwrap();
    // No part of a file makes the reader fail.
    let whole = written(&document(
        r#"<w:p><w:r><w:t>a</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl><w:p/>"#,
    ));
    for end in 0..whole.len() {
        let _ = read(&whole.as_bytes()[..end]);
    }
}

#[test]
fn text_that_looks_like_words_is_escaped() {
    let text = "a\\b {c} \u{2014} é \u{4E2D} \u{1F600} \u{A0}x";
    let mut document = Document::blank();
    let paragraph = Arc::new(Block::Paragraph(Paragraph::new(text)));
    document.set_story(
        StoryId::BODY,
        Arc::new(Story {
            kind: StoryKind::Body,
            blocks: vec![paragraph],
        }),
    );
    assert!(write(&document).is_ascii());
    assert_eq!(again(&document).body().plain_text(), format!("{text}\n"));
}

#[test]
fn a_document_comes_back_with_its_looks() {
    let styles = concat!(
        r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="22"/></w:rPr></w:rPrDefault>"#,
        r#"<w:pPrDefault><w:pPr><w:spacing w:after="160"/></w:pPr></w:pPrDefault></w:docDefaults>"#,
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/>"#,
        r#"<w:pPr><w:keepNext/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style>"#,
        r#"<w:style w:type="table" w:styleId="Grid"><w:name w:val="Table Grid"/><w:tblPr><w:tblBorders>"#,
        r#"<w:top w:val="single" w:sz="4"/><w:insideV w:val="single" w:sz="4"/></w:tblBorders></w:tblPr>"#,
        r#"<w:tblStylePr w:type="firstRow"><w:rPr><w:b/></w:rPr></w:tblStylePr></w:style>"#,
    );
    let body = concat!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title </w:t></w:r><w:r><w:rPr><w:b w:val="0"/></w:rPr><w:t>thin</w:t></w:r></w:p>"#,
        r#"<w:tbl><w:tblPr><w:tblStyle w:val="Grid"/><w:tblW w:w="5000" w:type="pct"/><w:tblLook w:val="0020" w:firstRow="1"/></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="6000"/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:p><w:r><w:t>head</w:t></w:r></w:p></w:tc><w:tc><w:p/></w:tc></w:tr>"#,
        r#"<w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>body</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        r#"<w:p><w:pPr><w:jc w:val="both"/><w:ind w:left="720" w:hanging="360"/></w:pPr><w:r><w:rPr><w:color w:val="FF0000"/><w:u w:val="wave"/><w:highlight w:val="yellow"/></w:rPr><w:t>red</w:t></w:r></w:p>"#,
    );
    let before = styled(body, styles);
    let after = again(&before);
    assert_eq!(before.body().plain_text(), after.body().plain_text());
    let all = paragraphs(&after);
    // Nothing is said twice.
    assert_eq!(all[0].props.style.as_deref(), Some("Heading1"));
    assert_eq!(all[0].props.keep_next, None);
    assert!(all[0].runs[0].props.is_empty());
    assert_eq!(all[0].runs[1].props.bold, Some(false));
    assert!(
        all[1].runs[0].props.is_empty(),
        "{:?}",
        all[1].runs[0].props
    );
    assert_eq!(all[2].props.after, None);
    let last = all.last().unwrap();
    assert_eq!(last.props.justification, Some(Justification::Both));
    assert_eq!(last.props.first_line, Some(-360));
    let props = &last.runs[0].props;
    assert_eq!(props.color, Some(Color::Rgb([255, 0, 0])));
    assert_eq!(props.underline.unwrap().kind, UnderlineKind::Wave);
    assert_eq!(props.highlight, Some(Highlight::Yellow));
    let table = after.body().blocks[1].table().unwrap();
    assert_eq!(table.grid, [3000, 6000]);
    assert_eq!(table.props.width, Some(Measure::Percent(5000)));
}

#[test]
fn theme_colours_and_fonts_keep_their_names() {
    let theme = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="T"><a:themeElements><a:clrScheme name="c"><a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="111111"/></a:dk2><a:lt2><a:srgbClr val="EEEEEE"/></a:lt2><a:accent1><a:srgbClr val="4472C4"/></a:accent1></a:clrScheme><a:fontScheme name="f"><a:majorFont><a:latin typeface="Georgia"/></a:majorFont><a:minorFont><a:latin typeface="Verdana"/></a:minorFont></a:fontScheme></a:themeElements></a:theme>"#;
    let body = r#"<w:p><w:r><w:rPr><w:rFonts w:asciiTheme="majorHAnsi" w:hAnsiTheme="majorHAnsi"/><w:color w:val="8EAADB" w:themeColor="accent1" w:themeTint="99"/></w:rPr><w:t>x</w:t></w:r></w:p>"#;
    let parts = [(rel::THEME, ct::THEME, "/word/theme/theme1.xml", theme)];
    let document = docx::read_bytes(file(body, &parts)).unwrap();
    let check = |document: &Document| {
        let props = &paragraphs(document)[0].runs[0].props;
        assert_eq!(
            props.font_ascii,
            Some(FontRef::Theme(ThemeFont::MajorHAnsi))
        );
        let Some(Color::Theme { color, tint, .. }) = props.color else {
            panic!("{:?}", props.color);
        };
        assert_eq!((color, tint), (ThemeColor::Accent1, Some(0x99)));
    };
    check(&document);
    check(&again(&document));
    // The clipboard has the plain ones.
    let plain = read(&write_part(&document, true, false)).unwrap();
    let props = &paragraphs(&plain)[0].runs[0].props;
    assert_eq!(props.font_ascii, Some(FontRef::Name("Georgia".into())));
    assert!(matches!(props.color, Some(Color::Rgb(_))));
}
