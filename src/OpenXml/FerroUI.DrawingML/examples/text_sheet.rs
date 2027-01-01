//! Draws text bodies with every feature of the layout into one image, to look at after a change:
//!
//! ```sh
//! cargo run -p ferroui-drawingml --example text_sheet -- target/text.png
//! ```

use ferroui_document_text::TextContext;
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::drawing::{ImageCache, NoImages, Painter, Scene};
use ferroui_drawingml::properties::ThemeContext;
use ferroui_drawingml::text::{ListStyle, TextBody, TextInput, TextLayout};
use ferroui_drawingml::theme::Theme;
use ferroui_openxml::Element;
use ferroui_platform_core::FerroLocator;
use ferroui_render::{Color, Matrix, Paint, Point, Rect, Renderer, TextStyle};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use std::rc::Rc;

const COLUMNS: usize = 5;
const CELL: (f64, f64) = (270.0, 190.0);
const BOX: (f64, f64) = (240.0, 150.0);
const NAMESPACES: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const LOREM: &str = "The quick brown fox jumps over the lazy dog and runs away.";

fn texts() -> Vec<(&'static str, String)> {
    let run = |attributes: &str, children: &str, text: &str| {
        format!("<a:r><a:rPr {attributes}>{children}</a:rPr><a:t>{text}</a:t></a:r>")
    };
    let paragraph = |properties: &str, runs: &str| format!("<a:p>{properties}{runs}</a:p>");
    let body = |properties: &str, text: &str| format!("<a:bodyPr {properties}/><a:lstStyle/>{text}");
    let plain = |text: &str| run(r#"lang="en-US" sz="1400""#, "", text);
    let bullet = r#"<a:pPr marL="228600" indent="-228600"><a:buFont typeface="Arial"/><a:buChar char="•"/></a:pPr>"#;
    let number = |level: u8, scheme: &str| {
        format!(
            r#"<a:pPr marL="{}" indent="-285750" lvl="{level}"><a:buFont typeface="+mj-lt"/><a:buAutoNum type="{scheme}"/></a:pPr>"#,
            285_750 * (i32::from(level) + 1)
        )
    };
    let warp = |name: &str, adjust: &str| {
        format!(
            r#"<a:bodyPr wrap="none"><a:prstTxWarp prst="{name}"><a:avLst>{adjust}</a:avLst></a:prstTxWarp></a:bodyPr><a:lstStyle/>{}"#,
            paragraph(
                r#"<a:pPr algn="ctr"/>"#,
                &run(
                    r#"sz="2800" b="1""#,
                    r#"<a:ln w="6350"><a:solidFill><a:schemeClr val="accent2"/></a:solidFill></a:ln><a:gradFill><a:gsLst><a:gs pos="0"><a:schemeClr val="accent1"/></a:gs><a:gs pos="100000"><a:schemeClr val="accent4"/></a:gs></a:gsLst><a:lin ang="5400000"/></a:gradFill>"#,
                    "Bent into a form"
                )
            )
        )
    };
    let underlines: String = ["sng", "dbl", "heavy", "dotted", "dashHeavy", "dotDash", "wavy", "wavyDbl"]
        .iter()
        .map(|kind| run(&format!(r#"sz="1400" u="{kind}""#), "", kind) + &plain("  "))
        .collect();
    let mixed = run(r#"sz="1400" b="1""#, "", "Bold ")
        + &run(r#"sz="1400" i="1""#, "", "italic ")
        + &run(r#"sz="2400""#, r#"<a:solidFill><a:schemeClr val="accent2"/></a:solidFill>"#, "large ")
        + &plain("x")
        + &run(r#"sz="1400" baseline="30000""#, "", "2")
        + &plain(" H")
        + &run(r#"sz="1400" baseline="-25000""#, "", "2")
        + &plain("O ")
        + &run(r#"sz="1400" cap="small""#, "", "Small Caps ")
        + &run(r#"sz="1400" strike="sngStrike""#, "", "gone ")
        + &run(r#"sz="1400" spc="300""#, "", "spaced ")
        + &run(r#"sz="1400""#, r#"<a:highlight><a:srgbClr val="FFFF00"/></a:highlight>"#, "marked")
        + &run(r#"sz="1400""#, r#"<a:hlinkClick r:id="rId1"/>"#, " a link");
    vec![
        ("wrapped", body("", &paragraph("", &plain(LOREM)))),
        ("centred, in the middle", body(r#"anchor="ctr""#, &paragraph(r#"<a:pPr algn="ctr"/>"#, &plain(LOREM)))),
        ("right, at the bottom", body(r#"anchor="b""#, &paragraph(r#"<a:pPr algn="r"/>"#, &plain(LOREM)))),
        ("justified", body("", &paragraph(r#"<a:pPr algn="just"/>"#, &plain(&LOREM.repeat(2))))),
        ("looks", body("", &paragraph("", &mixed))),
        ("underlines", body("", &paragraph("", &underlines))),
        (
            "bullets",
            body(
                "",
                &(paragraph(bullet, &plain(LOREM))
                    + &paragraph(bullet, &plain("Second"))
                    + &paragraph(
                        r#"<a:pPr marL="457200" lvl="1" indent="-228600"><a:buClr><a:schemeClr val="accent2"/></a:buClr><a:buSzPct val="120000"/><a:buFont typeface="Wingdings"/><a:buChar char="§"/></a:pPr>"#,
                        &plain("Nested with its own color"),
                    )),
            ),
        ),
        (
            "numbers",
            body(
                "",
                &[
                    (0, "arabicPeriod", "One"),
                    (1, "alphaLcParenR", "Nested"),
                    (1, "alphaLcParenR", "Nested"),
                    (0, "arabicPeriod", "Two"),
                    (0, "romanUcPeriod", "Other scheme"),
                ]
                .iter()
                .map(|(level, scheme, text)| paragraph(&number(*level, scheme), &plain(text)))
                .collect::<String>(),
            ),
        ),
        (
            "spacing 150 %, 12 pt between",
            body(
                "",
                &(paragraph(
                    r#"<a:pPr><a:lnSpc><a:spcPct val="150000"/></a:lnSpc><a:spcAft><a:spcPts val="1200"/></a:spcAft></a:pPr>"#,
                    &plain(LOREM),
                ) + &paragraph("", &plain("Next paragraph"))),
            ),
        ),
        (
            "two columns",
            body(
                r#"numCol="2" spcCol="91440""#,
                &paragraph("", &run(r#"sz="1100""#, "", &format!("{LOREM} ").repeat(5))),
            ),
        ),
        (
            "tabs",
            body(
                "",
                &(paragraph(
                    r#"<a:pPr><a:tabLst><a:tab pos="1143000" algn="ctr"/><a:tab pos="2057400" algn="dec"/></a:tabLst></a:pPr>"#,
                    &plain("left\tmiddle\t1.25"),
                ) + &paragraph(
                    r#"<a:pPr><a:tabLst><a:tab pos="1143000" algn="ctr"/><a:tab pos="2057400" algn="dec"/></a:tabLst></a:pPr>"#,
                    &plain("left\tm\t100.5"),
                )),
            ),
        ),
        ("vert", body(r#"vert="vert" anchor="ctr""#, &paragraph("", &plain(LOREM)))),
        ("vert270", body(r#"vert="vert270""#, &paragraph("", &plain(LOREM)))),
        (
            "wordArtVert",
            body(r#"vert="wordArtVert""#, &(paragraph("", &plain("Stacked")) + &paragraph("", &plain("Text")))),
        ),
        (
            "eaVert",
            body(r#"vert="eaVert""#, &paragraph("", &run(r#"lang="ja-JP" sz="1600""#, "", "日本語の縦書き text 123"))),
        ),
        (
            "right to left",
            body(
                "",
                &paragraph(
                    r#"<a:pPr marL="228600" indent="-228600" algn="r" rtl="1"><a:buChar char="•"/></a:pPr>"#,
                    &run(r#"lang="ar-SA" sz="1600""#, "", "السلام عليكم، هذه فقرة 2027 من اليمين"),
                ),
            ),
        ),
        (
            "does not wrap",
            body(
                r#"wrap="none" anchor="ctr""#,
                &paragraph(r#"<a:pPr algn="ctr"/>"#, &plain("This line does not wrap and runs over both edges")),
            ),
        ),
        (
            "shrinks",
            format!(
                "<a:bodyPr><a:normAutofit/></a:bodyPr><a:lstStyle/>{}",
                paragraph("", &run(r#"sz="2400""#, "", &LOREM.repeat(3)))
            ),
        ),
        (
            "shadow and glow",
            body(
                "",
                &(paragraph(
                    "",
                    &run(
                        r#"sz="2800" b="1""#,
                        r#"<a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:effectLst><a:outerShdw blurRad="38100" dist="38100" dir="2700000"><a:srgbClr val="000000"><a:alpha val="50000"/></a:srgbClr></a:outerShdw></a:effectLst>"#,
                        "Shadow",
                    ),
                ) + &paragraph(
                    "",
                    &run(
                        r#"sz="2800" b="1""#,
                        r#"<a:solidFill><a:schemeClr val="lt1"/></a:solidFill><a:effectLst><a:glow rad="76200"><a:schemeClr val="accent2"/></a:glow></a:effectLst>"#,
                        "Glow",
                    ),
                )),
            ),
        ),
        (
            "line breaks",
            body(
                "",
                &format!(
                    "<a:p>{}<a:br/>{}<a:br/></a:p>{}",
                    plain("One"),
                    plain("Two"),
                    paragraph("", &plain("After an empty line"))
                ),
            ),
        ),
        ("textWave1", warp("textWave1", "")),
        ("textArchUp", warp("textArchUp", "")),
        ("textInflate", warp("textInflate", "")),
        ("textTriangle", warp("textTriangle", "")),
        ("textCircle", warp("textCircle", "")),
    ]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::env::args().nth(1).unwrap_or_else(|| "target/text.png".into());
    let renderer = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(renderer.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(renderer.text_shaper().ok_or("no shaper")?.clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(renderer.render_interface().clone());
    let context = TextContext::new();
    let (theme, map, images) = (Theme::office(), ColorMap::default(), ImageCache::default());
    let painter = Painter {
        render: &**renderer.render_interface(),
        images: &images,
        source: &NoImages,
        context: ThemeContext { theme: &theme, map: &map },
    };
    let texts = texts();
    let (mut sheet, styles) = (Scene::new(), ListStyle::default());
    let place =
        |index: usize| Point::new((index % COLUMNS) as f64 * CELL.0 + 15.0, (index / COLUMNS) as f64 * CELL.1 + 10.0);
    for (index, (name, markup)) in texts.iter().enumerate() {
        let body = TextBody::read(&Element::parse(&format!("<a:txBody {NAMESPACES}>{markup}</a:txBody>"))?);
        let input = TextInput {
            body: &body,
            properties: &body.properties,
            styles: &styles,
            fonts: &theme.fonts,
            area: Rect::new(0.0, 0.0, BOX.0, BOX.1),
            field: &|_| None,
        };
        let layout =
            if *name == "shrinks" { TextLayout::fit(&context, input) } else { TextLayout::new(&context, input) };
        let at = place(index);
        sheet.transformed(&Rc::new(painter.text(&layout, 0.0)), Matrix::create_translation(at.x, at.y));
    }
    let size = ((COLUMNS as f64 * CELL.0) as u32, (texts.len().div_ceil(COLUMNS) as f64 * CELL.1) as u32);
    let target = renderer.create_offscreen(size.0, size.1);
    target.draw(|canvas| {
        canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
        for (index, (name, _)) in texts.iter().enumerate() {
            let at = place(index);
            canvas.draw_rect(Rect::new(at.x, at.y, BOX.0, BOX.1), &Paint::stroke_rgb(0xC8, 0xD0, 0xD8, 1.0));
            let style = TextStyle::new(10.0, Color::from_rgb(0x80, 0x80, 0x80));
            let _ = canvas.draw_text(name, Point::new(at.x, at.y + BOX.1 + 14.0), &style);
        }
        sheet.draw_to(canvas.raw_context());
    });
    target.save_png(&output)?;
    println!("{} texts, {} commands in {output}", texts.len(), sheet.count());
    Ok(())
}
