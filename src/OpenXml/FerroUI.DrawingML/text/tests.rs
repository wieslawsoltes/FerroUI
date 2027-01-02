use super::*;
use crate::color::ColorMap;
use crate::drawing::{ImageCache, NoImages, Painter};
use crate::geometry::TextWarp;
use crate::properties::ThemeContext;
use crate::theme::Theme;
use crate::xml::parse;
use ferroui_document_text::TextContext;
use ferroui_geometry::{Point, Rect};
use ferroui_openxml::Ns;
use ferroui_platform_core::FerroLocator;
use ferroui_render::Renderer;
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use std::sync::Arc;

const AREA: Rect = Rect { x: 0.0, y: 0.0, width: 219.2, height: 109.6 };

/// Runs a test with the fonts of the system. Nothing in the tests depends on which fonts it has.
fn with_context(test: impl FnOnce(&TextContext, &Renderer)) {
    let _scope = FerroLocator::enter_scope();
    let renderer = Renderer::new().unwrap();
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(renderer.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(renderer.text_shaper().unwrap().clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(renderer.render_interface().clone());
    test(&TextContext::new(), &renderer);
}

fn body(markup: &str) -> TextBody {
    TextBody::read(&parse(&format!("<a:txBody>{markup}</a:txBody>")))
}

fn layout_in(context: &TextContext, body: &TextBody, area: Rect) -> TextLayout {
    let (styles, theme) = (ListStyle::default(), Theme::office());
    let field = |field: &Field| (field.kind.as_deref() == Some("slidenum")).then(|| "1234".to_owned());
    let input =
        TextInput { body, properties: &body.properties, styles: &styles, fonts: &theme.fonts, area, field: &field };
    TextLayout::new(context, input)
}

fn layout(context: &TextContext, body: &TextBody) -> TextLayout {
    layout_in(context, body, AREA)
}

fn at(paragraph: usize, offset: usize) -> TextPosition {
    TextPosition::new(paragraph, offset)
}

fn range(start: (usize, usize), end: (usize, usize)) -> TextRange {
    TextRange { start: at(start.0, start.1), end: at(end.0, end.1) }
}

fn bold() -> CharacterProperties {
    CharacterProperties { bold: Some(true), ..CharacterProperties::default() }
}

/// The text of each run, with a star for a bold one.
fn runs(body: &TextBody, paragraph: usize) -> Vec<String> {
    let run = |run: &Run| format!("{}{}", run.text, if run.properties.bold == Some(true) { "*" } else { "" });
    body.paragraphs[paragraph].runs.iter().map(run).collect()
}

#[test]
fn text_is_not_bent_when_it_says_so() {
    let layout = BodyProperties {
        warp: Some(Arc::new(WarpReference::new(TextWarp::from_name("textWave1")))),
        ..BodyProperties::default()
    };
    let source = parse(r#"<a:bodyPr><a:prstTxWarp prst="textNoShape"><a:avLst/></a:prstTxWarp></a:bodyPr>"#);
    let mut own = BodyProperties::read(&source);
    assert_eq!(own.write(), source);
    own.inherit(&layout);
    assert!(own.bent().is_none());
    let mut silent = BodyProperties::default();
    silent.inherit(&layout);
    assert!(silent.bent().is_some());
}

#[test]
fn a_text_is_written_as_it_was_read() {
    let markup = r#"<a:txBody><a:bodyPr rot="60000" vert="vert270" wrap="none" lIns="0" tIns="1" rIns="2" bIns="3" numCol="2" spcCol="4" anchor="ctr" anchorCtr="1"><a:prstTxWarp prst="textWave1"><a:avLst><a:gd name="adj1" fmla="val 20000"/></a:avLst></a:prstTxWarp><a:normAutofit fontScale="92500" lnSpcReduction="10000"/></a:bodyPr><a:lstStyle><a:lvl1pPr marL="0" algn="ctr"><a:buNone/><a:defRPr sz="2400"/></a:lvl1pPr></a:lstStyle><a:p><a:pPr marL="342900" lvl="1" indent="-342900" algn="just" rtl="0"><a:lnSpc><a:spcPct val="90000"/></a:lnSpc><a:spcBef><a:spcPts val="600"/></a:spcBef><a:buClr><a:srgbClr val="FF0000"/></a:buClr><a:buSzPct val="80000"/><a:buFont typeface="+mj-lt" panose="01"/><a:buAutoNum type="romanUcPeriod" startAt="3"/><a:tabLst><a:tab pos="914400" algn="r"/></a:tabLst></a:pPr><a:r><a:rPr lang="en-US" sz="1800" b="1" i="0" u="sng" strike="sngStrike" kern="1200" cap="small" spc="100" baseline="30000" dirty="0"><a:ln w="100"/><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:effectLst/><a:highlight><a:srgbClr val="FFFF00"/></a:highlight><a:uLnTx/><a:uFillTx/><a:latin typeface="Arial"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/><a:sym typeface="Symbol"/><a:hlinkClick r:id="rId1" tooltip="Go"/></a:rPr><a:t> a &lt; b </a:t></a:r><a:br><a:rPr lang="en-US"/></a:br><a:fld id="{1}" type="slidenum"><a:rPr lang="en-US"/><a:t>7</a:t></a:fld><a:endParaRPr lang="en-US" dirty="0"/></a:p><a:p/></a:txBody>"#;
    let element = parse(markup);
    let body = TextBody::read(&element);
    assert_eq!(body.write(Ns::A, "txBody"), element);
    assert_eq!(body.text(), " a < b \u{B}7\n");
    ferroui_openxml::schema::validate(&body.write(Ns::A, "txBody"), 10);
}

#[test]
fn levels_inherit_from_their_bases() {
    let list = |markup: &str| ListStyle::read(&parse(&format!("<a:lstStyle>{markup}</a:lstStyle>")));
    let mut own = list(r#"<a:lvl2pPr indent="5"><a:defRPr sz="1000"/></a:lvl2pPr>"#);
    own.inherit(&list(
        r#"<a:lvl1pPr marL="1"/><a:lvl2pPr marL="2" indent="6"><a:buNone/><a:defRPr sz="2000" b="1"/></a:lvl2pPr>"#,
    ));
    let level = own.level(1).unwrap();
    assert_eq!((level.margin_start, level.indent, level.bullet.clone()), (Some(2), Some(5), Some(Bullet::None)));
    let characters = level.characters.as_ref().unwrap();
    assert_eq!((characters.size, characters.bold), (Some(1000), Some(true)));
    assert_eq!(own.level(0).unwrap().margin_start, Some(1));
    assert_eq!(own.level(4), None);
}

#[test]
fn typing_takes_the_look_of_the_text_before_it() {
    let mut text = body(r#"<a:p><a:r><a:t>ab</a:t></a:r><a:r><a:rPr b="1"/><a:t>cd</a:t></a:r></a:p>"#);
    assert_eq!(text.insert(at(0, 4), "e", None), at(0, 5));
    assert_eq!(text.insert(at(0, 2), "x", None), at(0, 3));
    assert_eq!(text.insert(at(0, 0), "𝄞", None), at(0, 2));
    assert_eq!(runs(&text, 0), ["𝄞abx", "cde*"]);
    // A new paragraph, a line break and a tab.
    assert_eq!(text.insert(at(0, 3), "1\n2\u{B}3\t\u{1}", None), at(1, 4));
    assert_eq!(text.text(), "𝄞a1\n2\u{B}3\tbxcde");
}

#[test]
fn a_deletion_joins_paragraphs_and_keeps_the_look_of_what_is_gone() {
    let mut text = body(
        r#"<a:p><a:pPr algn="ctr"/><a:r><a:t>one</a:t></a:r></a:p><a:p><a:r><a:t>two</a:t></a:r></a:p><a:p><a:r><a:rPr b="1"/><a:t>three</a:t></a:r></a:p>"#,
    );
    assert_eq!(text.delete(range((0, 1), (2, 2))), at(0, 1));
    assert_eq!(text.paragraphs.len(), 1);
    assert_eq!(runs(&text, 0), ["o", "ree*"]);
    assert_eq!(text.paragraphs[0].properties.alignment, Some(TextAlignment::Center));
    text.delete(range((0, 0), (0, 4)));
    assert!(text.is_empty());
    let mut text = body(r#"<a:p><a:r><a:rPr b="1"/><a:t>x</a:t></a:r></a:p>"#);
    text.delete(text.all());
    text.insert(at(0, 0), "y", None);
    assert_eq!(runs(&text, 0), ["y*"]);
}

#[test]
fn a_look_is_given_to_a_range_and_its_runs_are_joined_again() {
    let mut text = TextBody::new("one two\nthree");
    text.format_characters(range((0, 4), (1, 2)), &bold());
    assert_eq!(
        (runs(&text, 0), runs(&text, 1)),
        (vec!["one ".into(), "two*".into()], vec!["th*".into(), "ree".into()])
    );
    assert_eq!(text.paragraphs[0].end.as_ref().unwrap().bold, Some(true));
    assert_eq!(text.paragraphs[1].end, None);
    assert_eq!(text.characters_in(range((0, 0), (0, 7))).len(), 2);
    text.change_characters(text.all(), |own| own.bold = None);
    assert_eq!((runs(&text, 0), runs(&text, 1)), (vec!["one two".to_owned()], vec!["three".to_owned()]));
}

#[test]
fn a_part_is_taken_out_and_put_in() {
    let mut text = TextBody::new("one\ntwo\nthree");
    let part = text.slice(range((0, 1), (2, 2)));
    assert_eq!(text.text_in(range((0, 1), (2, 2))), "ne\ntwo\nth");
    assert_eq!(text.insert_paragraphs(at(1, 1), &part), at(3, 2));
    assert_eq!(text.text(), "one\ntne\ntwo\nthwo\nthree");
}

#[test]
fn a_field_is_deleted_as_a_whole() {
    let mut text =
        body(r#"<a:p><a:r><a:t>a</a:t></a:r><a:fld id="{1}"><a:t>123</a:t></a:fld><a:r><a:t>b</a:t></a:r></a:p>"#);
    text.delete(range((0, 0), (0, 2)));
    assert_eq!(text.text(), "b");
}

#[test]
fn words_are_found() {
    let text = TextBody::new("Hello, big  world");
    let next = |offset| text.next_word(at(0, offset), true).offset;
    assert_eq!([next(0), next(5), next(7), next(12)], [5, 7, 12, 17]);
    let previous = |offset| text.next_word(at(0, offset), false).offset;
    assert_eq!([previous(17), previous(12), previous(9), previous(7)], [12, 7, 7, 5]);
    assert_eq!(text.word_at(at(0, 2)), range((0, 0), (0, 5)));
    assert_eq!(text.word_at(at(0, 5)), range((0, 0), (0, 5)));
    assert_eq!(text.word_at(at(0, 17)), range((0, 12), (0, 17)));
    assert_eq!(text.find("WORLD", false, true), [range((0, 12), (0, 17))]);
    assert!(text.find("WORLD", true, false).is_empty() && text.find("orl", false, true).is_empty());
    // A caret does not go between a letter and its mark.
    assert_eq!(TextBody::new("e\u{301}x").next_caret(at(0, 0), true), at(0, 2));
}

#[test]
fn numbers_are_written_in_their_schemes() {
    use AutoNumber as N;
    let samples = [
        (N::ArabicPeriod, 12, "12."),
        (N::AlphaLowerParenRight, 28, "bb)"),
        (N::AlphaUpperParenBoth, 3, "(C)"),
        (N::RomanUpperPeriod, 1994, "MCMXCIV."),
        (N::RomanLowerParenRight, 4, "iv)"),
        (N::CircleDoubleBytePlain, 21, "㉑"),
        (N::ChineseSimplifiedPlain, 10, "十"),
        (N::ChineseSimplifiedPeriod, 105, "一百〇五."),
        (N::Hebrew2Minus, 15, "טו-"),
        (N::ThaiNumberPeriod, 10, "๑๐."),
    ];
    for (scheme, number, text) in samples {
        assert_eq!(scheme.format(number), text, "{scheme:?}");
    }
}

#[test]
fn lines_wrap_and_stand_at_their_anchor() {
    with_context(|context, _| {
        let text = TextBody::new("The quick brown fox jumps over the lazy dog");
        let top = layout(context, &text);
        assert!(top.lines.len() > 1);
        assert!((top.lines[0].top - 0.0).abs() < 0.01);
        assert!(top.lines.iter().all(|line| line.line.width <= AREA.width - 19.2 + 0.1));
        for (anchor, part) in [("ctr", 0.5), ("b", 1.0)] {
            let body = TextBody {
                properties: Arc::new(BodyProperties::read(&parse(&format!(r#"<a:bodyPr anchor="{anchor}"/>"#)))),
                ..text.clone()
            };
            let moved = layout(context, &body);
            let free = 100.0 - top.size.height;
            assert!((moved.lines[0].top - free * part).abs() < 0.01, "{anchor}");
        }
        // Spacing in points is exact.
        let exact = body(
            r#"<a:p><a:pPr><a:lnSpc><a:spcPts val="3000"/></a:lnSpc></a:pPr><a:r><a:t>a</a:t></a:r><a:br/><a:r><a:t>b</a:t></a:r></a:p>"#,
        );
        assert!((layout(context, &exact).size.height - 80.0).abs() < 0.01);
    });
}

#[test]
fn a_point_beside_a_narrow_letter_of_a_stacked_text_is_on_it() {
    with_context(|context, _| {
        let mut text = TextBody::new("WiW");
        text.properties = Arc::new(BodyProperties::read(&parse(r#"<a:bodyPr vert="wordArtVert"/>"#)));
        let layout = layout_in(context, &text, Rect::new(10.0, 20.0, 260.0, 240.0));
        let caret = |offset| layout.caret(TextPosition::new(0, offset), false).unwrap();
        let (wide, narrow) = (caret(0).0, caret(1));
        assert!(wide.x + 1.0 < narrow.0.x);
        let beside = Point::new(wide.x + 0.5, (narrow.0.y + narrow.1.y) / 2.0);
        assert_eq!(layout.hit(beside).unwrap().0, TextPosition::new(0, 1));
    });
}

#[test]
fn a_caret_is_found_again_where_it_was_drawn() {
    with_context(|context, _| {
        for vertical in ["horz", "vert", "vert270", "mongolianVert", "wordArtVert"] {
            let mut text = TextBody::new("The quick brown fox\njumps\n\nover the lazy dog");
            text.properties = Arc::new(BodyProperties::read(&parse(&format!(r#"<a:bodyPr vert="{vertical}"/>"#))));
            let layout = layout_in(context, &text, Rect::new(10.0, 20.0, 260.0, 240.0));
            let mut position = text.start();
            loop {
                let (top, bottom) = layout.caret(position, false).unwrap();
                let middle = Point::new((top.x + bottom.x) / 2.0, (top.y + bottom.y) / 2.0);
                let (found, trailing, _) = layout.hit(middle).unwrap();
                let (again, _) = layout.caret(found, trailing).unwrap();
                assert!((again.x - top.x).abs() + (again.y - top.y).abs() < 0.1, "{vertical} {position:?} {found:?}");
                let next = text.next_caret(position, true);
                if next == position {
                    break;
                }
                position = next;
            }
        }
    });
}

#[test]
fn a_field_shows_its_value_and_offsets_stay_those_of_the_document() {
    with_context(|context, _| {
        let text = body(
            r#"<a:p><a:r><a:t>No </a:t></a:r><a:fld id="{1}" type="slidenum"><a:t>‹#›</a:t></a:fld><a:r><a:t>!</a:t></a:r></a:p>"#,
        );
        let layout = layout(context, &text);
        let shown = String::from_utf16_lossy(layout.paragraphs[0].shaped.text());
        assert_eq!(shown, "No 1234!");
        let (end, _) = layout.caret(text.end(), true).unwrap();
        assert_eq!(layout.hit(Point::new(end.x + 5.0, end.y + 2.0)).unwrap().0, at(0, 7));
        let (behind, _) = layout.caret(at(0, 6), false).unwrap();
        assert_eq!(layout.hit(Point::new(behind.x + 0.1, behind.y + 2.0)).unwrap().0, at(0, 6));
        assert_eq!(layout.selection(range((0, 3), (0, 6))).len(), 1);
    });
}

#[test]
fn numbers_count_through_deeper_levels() {
    with_context(|context, _| {
        let paragraph =
            |level: u8, kind: &str| format!(r#"<a:p><a:pPr lvl="{level}">{kind}</a:pPr><a:r><a:t>x</a:t></a:r></a:p>"#);
        let number = r#"<a:buAutoNum type="arabicPeriod"/>"#;
        let markup = paragraph(0, number)
            + &paragraph(1, number)
            + "<a:p/>"
            + &paragraph(1, number)
            + &paragraph(0, number)
            + &paragraph(1, number)
            + &paragraph(0, "<a:buNone/>")
            + &paragraph(0, number);
        let layout = layout(context, &body(&markup));
        let numbers: Vec<String> = layout
            .paragraphs
            .iter()
            .map(|paragraph| match &paragraph.bullet {
                Some(LaidBullet { text: Some((shaped, _)), .. }) => String::from_utf16_lossy(shaped.text()),
                _ => String::new(),
            })
            .collect();
        assert_eq!(numbers, ["1.", "1.", "", "2.", "2.", "1.", "", "1."]);
    });
}

#[test]
fn a_text_shrinks_until_it_fits() {
    with_context(|context, _| {
        let text = TextBody::new(&"The quick brown fox jumps over the lazy dog. ".repeat(6));
        let (styles, theme) = (ListStyle::default(), Theme::office());
        let input = |area| TextInput {
            body: &text,
            properties: &text.properties,
            styles: &styles,
            fonts: &theme.fonts,
            area,
            field: &|_| None,
        };
        let fitted = TextLayout::fit(context, input(AREA));
        assert!(fitted.size.height <= fitted.room.height + 0.5);
        assert!(fitted.step.font_scale < 100_000);
        let larger = FitStep::steps().take_while(|step| *step != fitted.step).last().unwrap();
        assert!(TextLayout::at(context, input(AREA), larger).size.height > fitted.room.height);
        let large = TextLayout::fit(context, input(Rect::new(0.0, 0.0, 800.0, 400.0)));
        assert_eq!(large.step, FitStep::FULL);
    });
}

#[test]
fn a_shape_of_the_size_of_its_text_gets_no_line_more() {
    with_context(|context, _| {
        let text = |autofit: &str| {
            body(&format!(
                r#"<a:bodyPr lIns="0" tIns="0" rIns="0" bIns="0">{autofit}</a:bodyPr>
                <a:p><a:pPr algn="ctr"/><a:r><a:t>Cooperatives and others</a:t></a:r></a:p>"#
            ))
        };
        let own = layout_in(context, &text("<a:spAutoFit/>"), Rect::new(0.0, 0.0, 1_000.0, 100.0));
        let (width, height) = (own.lines[0].line.width, own.lines[0].height);
        let lines = |autofit: &str, part: f64, count: f64| {
            let layout = layout_in(context, &text(autofit), Rect::new(0.0, 0.0, width * part, height * count));
            (layout.lines.len(), layout.lines[0].x + layout.lines[0].line.offset)
        };
        // The line is a little longer than the shape on both sides.
        let (count, left) = lines("<a:spAutoFit/>", 0.995, 1.0);
        assert_eq!(count, 1);
        assert!((left + width * 0.0025).abs() < 0.5, "{left}");
        // Not when the shape has room for two lines, its text is much longer, or its size is its own.
        assert_eq!(lines("<a:spAutoFit/>", 0.995, 2.0).0, 2);
        assert_eq!(lines("<a:spAutoFit/>", 0.95, 1.0).0, 2);
        assert_eq!(lines("<a:noAutofit/>", 0.995, 1.0).0, 2);
    });
}

#[test]
fn a_text_that_does_not_wrap_grows_from_its_alignment() {
    with_context(|context, _| {
        let long = "A line that is much longer than the box it stands in, on both sides";
        for (alignment, part) in [("l", 0.0), ("ctr", 0.5), ("r", 1.0)] {
            let text = body(&format!(
                r#"<a:bodyPr wrap="none" lIns="0" rIns="0"/><a:p><a:pPr algn="{alignment}"/><a:r><a:t>{long}</a:t></a:r></a:p>"#
            ));
            let layout = layout(context, &text);
            assert_eq!(layout.lines.len(), 1);
            let bounds = layout.bounds();
            assert!(bounds.width > AREA.width);
            let expected = (AREA.width - bounds.width) * part;
            assert!((bounds.x - expected).abs() < 1.5, "{alignment}: {} {expected}", bounds.x);
        }
    });
}

#[test]
fn every_warp_draws_the_text() {
    with_context(|context, renderer| {
        let (theme, map, images) = (Theme::office(), ColorMap::default(), ImageCache::default());
        let painter = Painter {
            render: &**renderer.render_interface(),
            images: &images,
            source: &NoImages,
            context: ThemeContext { theme: &theme, map: &map },
        };
        for warp in crate::geometry::TextWarp::all() {
            let text = body(&format!(
                r#"<a:bodyPr><a:prstTxWarp prst="{}"><a:avLst/></a:prstTxWarp></a:bodyPr><a:p><a:r><a:t>Bent text</a:t></a:r></a:p>"#,
                warp.name()
            ));
            let scene = painter.text(&layout(context, &text), 0.0);
            let bounds = scene.bounds();
            assert!(!scene.is_empty(), "{warp:?}");
            assert!(bounds.intersects(AREA) && bounds.width < 400.0 && bounds.height < 300.0, "{warp:?}: {bounds:?}");
        }
    });
}

#[test]
fn effects_follow_the_letters() {
    with_context(|context, renderer| {
        let (theme, map, images) = (Theme::office(), ColorMap::default(), ImageCache::default());
        let painter = Painter {
            render: &**renderer.render_interface(),
            images: &images,
            source: &NoImages,
            context: ThemeContext { theme: &theme, map: &map },
        };
        let black = r#"<a:srgbClr val="000000"/>"#;
        let draw = |effects: &str| {
            let text = body(&format!(
                r#"<a:p><a:r><a:rPr><a:effectLst>{effects}</a:effectLst></a:rPr><a:t>HIH</a:t></a:r></a:p>"#
            ));
            painter.text(&layout(context, &text), 0.0)
        };
        let plain = draw("").bounds();
        // The glow is wider than the letters by half its radius, and its blur does the rest.
        let glow = draw(&format!(r#"<a:glow rad="127000">{black}</a:glow>"#)).bounds();
        assert!(glow.x < plain.x - 6.0 && glow.bottom() > plain.bottom() + 6.0, "{plain:?} {glow:?}");
        // The mirror image begins where the letters end.
        let mirror = r#"<a:reflection stA="50000" endPos="100000" dir="5400000" sy="-100000" algn="bl"/>"#;
        let mirrored = draw(mirror).bounds();
        assert!((mirrored.bottom() - plain.bottom() - plain.height).abs() < 1.0, "{plain:?} {mirrored:?}");
        // An inner shadow stays inside.
        let inner = draw(&format!(r#"<a:innerShdw blurRad="63500" dist="50800" dir="2700000">{black}</a:innerShdw>"#));
        assert!(inner.count() > 1 && inner.bounds().width < plain.width + 2.0, "{:?}", inner.bounds());
    });
}

#[test]
fn a_new_text_keeps_what_it_has_in_common() {
    let mut body = TextBody::default();
    body.insert(TextPosition::default(), "one two\nthree", None);
    let word = TextRange::new(TextPosition::new(0, 4), TextPosition::new(0, 7));
    body.change_characters(word, |own| own.bold = Some(true));
    assert!(body.set_text("one or two\nthree") && body.set_text("one or two\nfour\nthree"));
    assert_eq!(body.text_in(body.all()), "one or two\nfour\nthree");
    let bold = |at: usize| body.paragraphs[0].properties_at(at).bold == Some(true);
    assert!(bold(10) && !bold(2));
    assert!(!body.set_text("one or two\nfour\nthree"));
}

#[test]
fn a_tab_goes_to_the_place_where_the_other_lines_start() {
    with_context(|context, _| {
        let start = |properties: &str| {
            let text = body(&format!("<a:p>{properties}<a:r><a:t>1.\u{9}Text</a:t></a:r></a:p>"));
            layout(context, &text).caret(at(0, 3), false).unwrap().0.x
        };
        // The tab stops of a text without any are an inch apart.
        let edge = start("") - 96.0;
        let hanging = start(r#"<a:pPr marL="685800" indent="-457200"/>"#);
        assert!((hanging - edge - 72.0).abs() < 0.1, "{hanging} {edge}");
        // A tab stop before it comes first.
        let own =
            r#"<a:pPr marL="685800" indent="-457200"><a:tabLst><a:tab pos="571500" algn="l"/></a:tabLst></a:pPr>"#;
        assert!((start(own) - edge - 60.0).abs() < 0.1);
    });
}

#[test]
fn symbols_between_letters_have_a_font_of_their_own() {
    with_context(|context, _| {
        let runs = |text: &str| {
            let fonts = r#"<a:latin typeface="Arial"/><a:sym typeface="Wingdings"/>"#;
            let text = body(&format!("<a:p><a:r><a:rPr>{fonts}</a:rPr><a:t>{text}</a:t></a:r></a:p>"));
            layout(context, &text).paragraphs[0].runs.len()
        };
        assert_eq!((runs("ab"), runs("\u{F0A7}"), runs("a\u{F0A7}\u{F0A8} b")), (1, 1, 3));
    });
}
