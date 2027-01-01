//! Draws shapes with every kind of fill, line and effect into one image, to look at after a change
//! of the drawing code:
//!
//! ```sh
//! cargo run -p ferroui-drawingml --example shape_sheet -- target/shapes.png
//! ```

use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::drawing::{Image, ImageCache, ImageSource, Painter, Scene, ShapeInput};
use ferroui_drawingml::properties::{Appearance, ShapeProperties, ShapeStyle, ThemeContext};
use ferroui_drawingml::theme::Theme;
use ferroui_openxml::Element;
use ferroui_render::{Color, Matrix, Point, Renderer, Size, TextStyle};
use std::rc::Rc;

const COLUMNS: usize = 8;
const CELL: (f64, f64) = (170.0, 140.0);
const SHAPE: Size = Size { width: 110.0, height: 70.0 };
const NAMESPACES: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const BLUE: &str = r#"<a:solidFill><a:schemeClr val="accent1"/></a:solidFill>"#;
const ORANGE_LINE: &str = r#"<a:solidFill><a:schemeClr val="accent2"/></a:solidFill>"#;
const RAINBOW: &str = r#"<a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="50000"><a:srgbClr val="FFFF00"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst>"#;

/// One picture: a gradient with a dark and a light corner.
struct Pictures(Image);

impl ImageSource for Pictures {
    fn image(&self, _relationship: &str) -> Option<Image> {
        Some(self.0.clone())
    }
}

fn shapes() -> Vec<(&'static str, String, f64)> {
    let preset = |name: &str, rest: String| format!(r#"<a:prstGeom prst="{name}"><a:avLst/></a:prstGeom>{rest}"#);
    let line = |attributes: &str, rest: &str| format!(r#"<a:ln {attributes}>{ORANGE_LINE}{rest}</a:ln>"#);
    let effect = |rest: &str| format!("{BLUE}<a:effectLst>{rest}</a:effectLst>");
    let gradient = |rest: &str| format!(r#"<a:gradFill>{RAINBOW}{rest}</a:gradFill>"#);
    let picture = |effects: &str, rest: &str| {
        format!(r#"<a:blipFill><a:blip r:embed="rId1">{effects}</a:blip>{rest}</a:blipFill>"#)
    };
    let stretch = "<a:stretch><a:fillRect/></a:stretch>";
    let pattern = |name: &str| {
        format!(
            r#"<a:pattFill prst="{name}"><a:fgClr><a:schemeClr val="accent1"/></a:fgClr><a:bgClr><a:schemeClr val="lt1"/></a:bgClr></a:pattFill>"#
        )
    };
    let black = r#"<a:srgbClr val="000000"><a:alpha val="60000"/></a:srgbClr>"#;
    vec![
        ("solid", preset("roundRect", BLUE.into()), 0.0),
        ("can: darker parts", preset("can", BLUE.into()), 0.0),
        ("linear 45, scaled", preset("rect", gradient(r#"<a:lin ang="2700000" scaled="1"/>"#)), 0.0),
        ("linear 90, star", preset("star5", gradient(r#"<a:lin ang="5400000"/>"#)), 0.0),
        (
            "circle, centre",
            preset(
                "rect",
                gradient(r#"<a:path path="circle"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path>"#),
            ),
            0.0,
        ),
        (
            "rect, centre",
            preset(
                "ellipse",
                gradient(r#"<a:path path="rect"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path>"#),
            ),
            0.0,
        ),
        (
            "shape, centre",
            preset(
                "star5",
                gradient(r#"<a:path path="shape"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path>"#),
            ),
            0.0,
        ),
        (
            "upright gradient",
            preset("rect", format!(r#"<a:gradFill rotWithShape="0">{RAINBOW}<a:lin ang="5400000"/></a:gradFill>"#)),
            30.0,
        ),
        ("pattern pct25", preset("rect", pattern("pct25")), 0.0),
        ("pattern wdUpDiag", preset("ellipse", pattern("wdUpDiag")), 0.0),
        ("picture", preset("rect", picture("", stretch)), 0.0),
        (
            "cropped picture",
            preset("ellipse", picture("", r#"<a:srcRect l="25000" t="25000"/><a:stretch><a:fillRect/></a:stretch>"#)),
            0.0,
        ),
        (
            "tiled, mirrored",
            preset("rect", picture("", r#"<a:tile tx="0" ty="0" sx="30000" sy="30000" flip="xy" algn="ctr"/>"#)),
            0.0,
        ),
        (
            "gray picture, 50 %",
            preset("roundRect", picture(r#"<a:alphaModFix amt="50000"/><a:grayscl/>"#, stretch)),
            0.0,
        ),
        (
            "duotone",
            preset(
                "rect",
                picture(r#"<a:duotone><a:schemeClr val="accent1"/><a:schemeClr val="lt1"/></a:duotone>"#, stretch),
            ),
            0.0,
        ),
        ("turned picture", preset("rect", picture("", stretch)), -20.0),
        ("line 6 pt, miter", preset("triangle", line(r#"w="76200""#, r#"<a:miter lim="800000"/>"#)), 0.0),
        ("dashes", preset("rect", line(r#"w="38100""#, r#"<a:prstDash val="dashDot"/>"#)), 0.0),
        ("round dots", preset("ellipse", line(r#"w="57150" cap="rnd""#, r#"<a:prstDash val="sysDot"/>"#)), 0.0),
        ("double", preset("rect", line(r#"w="114300" cmpd="dbl""#, "")), 0.0),
        ("thick and thin", preset("ellipse", line(r#"w="114300" cmpd="thickThin""#, "")), 0.0),
        ("triple", preset("line", line(r#"w="114300" cmpd="tri""#, "")), 0.0),
        ("inside", preset("rect", line(r#"w="114300" algn="in""#, "")), 0.0),
        (
            "gradient line",
            preset(
                "roundRect",
                format!(r#"<a:ln w="76200"><a:gradFill>{RAINBOW}<a:lin ang="0"/></a:gradFill></a:ln>"#),
            ),
            0.0,
        ),
        (
            "triangle, stealth",
            preset(
                "line",
                line(r#"w="38100""#, r#"<a:headEnd type="triangle"/><a:tailEnd type="stealth" w="lg" len="lg"/>"#),
            ),
            0.0,
        ),
        (
            "diamond, oval",
            preset("line", line(r#"w="38100""#, r#"<a:headEnd type="diamond"/><a:tailEnd type="oval"/>"#)),
            0.0,
        ),
        ("arrow on a curve", preset("curvedConnector3", line(r#"w="38100""#, r#"<a:tailEnd type="arrow"/>"#)), 0.0),
        ("thin arrow", preset("line", line(r#"w="6350""#, r#"<a:tailEnd type="triangle"/>"#)), 0.0),
        (
            "shadow",
            preset(
                "rect",
                effect(&format!(
                    r#"<a:outerShdw blurRad="76200" dist="76200" dir="2700000" algn="tl" rotWithShape="0">{black}</a:outerShdw>"#
                )),
            ),
            0.0,
        ),
        (
            "the same, turned",
            preset(
                "rect",
                effect(&format!(
                    r#"<a:outerShdw blurRad="76200" dist="76200" dir="2700000" algn="tl" rotWithShape="0">{black}</a:outerShdw>"#
                )),
            ),
            40.0,
        ),
        (
            "shadow on a floor",
            preset(
                "rect",
                effect(&format!(
                    r#"<a:outerShdw blurRad="76200" dir="18900000" sy="23000" kx="-1200000" algn="bl" rotWithShape="0">{black}</a:outerShdw>"#
                )),
            ),
            0.0,
        ),
        (
            "inner shadow",
            preset(
                "ellipse",
                effect(&format!(r#"<a:innerShdw blurRad="101600" dist="76200" dir="13500000">{black}</a:innerShdw>"#)),
            ),
            0.0,
        ),
        (
            "glow",
            preset(
                "star5",
                effect(
                    r#"<a:glow rad="139700"><a:schemeClr val="accent2"><a:alpha val="60000"/></a:schemeClr></a:glow>"#,
                ),
            ),
            0.0,
        ),
        ("soft edges", preset("rect", effect(r#"<a:softEdge rad="127000"/>"#)), 0.0),
        (
            "soft picture",
            preset("rect", format!(r#"{}<a:effectLst><a:softEdge rad="127000"/></a:effectLst>"#, picture("", stretch))),
            0.0,
        ),
        (
            "reflection",
            preset(
                "roundRect",
                effect(
                    r#"<a:reflection blurRad="6350" stA="50000" endA="300" endPos="55000" dir="5400000" sy="-100000" algn="bl" rotWithShape="0"/>"#,
                ),
            ),
            0.0,
        ),
        ("bevel", preset("roundRect", format!(r#"{BLUE}<a:sp3d><a:bevelT/></a:sp3d>"#)), 0.0),
        (
            "depth",
            preset(
                "roundRect",
                format!(
                    r#"{BLUE}<a:scene3d><a:camera prst="isometricOffAxis1Right"/><a:lightRig rig="threePt" dir="t"/></a:scene3d><a:sp3d extrusionH="254000"/>"#
                ),
            ),
            0.0,
        ),
        (
            "perspective",
            preset(
                "rect",
                format!(
                    r#"{}<a:scene3d><a:camera prst="perspectiveContrastingRightFacing"/><a:lightRig rig="threePt" dir="t"/></a:scene3d>"#,
                    gradient(r#"<a:lin ang="0"/>"#)
                ),
            ),
            0.0,
        ),
        ("style of the theme", String::new(), 0.0),
    ]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::env::args().nth(1).unwrap_or_else(|| "target/shapes.png".into());
    let renderer = Renderer::new()?;
    let pixels: Vec<u8> = (0..120u32 * 80)
        .flat_map(|index| {
            let (x, y) = (index % 120, index / 80);
            let light = if (x / 20 + index / 120 / 20) % 2 == 0 { 255 } else { 120 };
            [(x * 2) as u8, (y / 2 + 60) as u8, light, 255]
        })
        .collect();
    let png = renderer.create_bitmap_from_rgba(120, 80, 480, &pixels)?.encode_png()?;
    let pictures = Pictures(Image { data: png.into(), content_type: "image/png".into() });
    let theme = Theme::office();
    let (images, map) = (ImageCache::default(), ColorMap::default());
    let painter = Painter {
        render: &**renderer.render_interface(),
        images: &images,
        source: &pictures,
        context: ThemeContext { theme: &theme, map: &map },
    };
    let style = ShapeStyle::read(&Element::parse(&format!(
        r#"<a:style {NAMESPACES}><a:lnRef idx="2"><a:schemeClr val="accent6"/></a:lnRef><a:fillRef idx="3"><a:schemeClr val="accent6"/></a:fillRef><a:effectRef idx="3"><a:schemeClr val="accent6"/></a:effectRef><a:fontRef idx="minor"/></a:style>"#
    ))?);

    let shapes = shapes();
    let mut sheet = Scene::new();
    for (index, (_, markup, angle)) in shapes.iter().enumerate() {
        let properties = ShapeProperties::read(&Element::parse(&format!("<a:spPr {NAMESPACES}>{markup}</a:spPr>"))?);
        let style = markup.is_empty().then_some(&style);
        let appearance = Appearance::resolve(&[&properties], style, None, painter.context);
        let geometry = properties
            .geometry
            .unwrap_or_else(|| ferroui_drawingml::properties::Geometry::of_name("roundRect"))
            .evaluate(SHAPE);
        let left = (index % COLUMNS) as f64 * CELL.0 + (CELL.0 - SHAPE.width) / 2.0;
        let top = (index / COLUMNS) as f64 * CELL.1 + 22.0;
        let transform = Matrix::create_translation(-SHAPE.width / 2.0, -SHAPE.height / 2.0)
            * Matrix::create_rotation(angle.to_radians())
            * Matrix::create_translation(left + SHAPE.width / 2.0, top + SHAPE.height / 2.0);
        let input = ShapeInput { size: SHAPE, geometry: &geometry, appearance: &appearance, content: None, transform };
        sheet.transformed(&Rc::new(painter.shape(&input)), transform);
    }
    let rows = shapes.len().div_ceil(COLUMNS);
    let target = renderer.create_offscreen((COLUMNS as f64 * CELL.0) as u32, (rows as f64 * CELL.1) as u32);
    target.draw(|canvas| {
        canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
        sheet.draw_to(canvas.raw_context());
        for (index, (name, ..)) in shapes.iter().enumerate() {
            let style = TextStyle::new(10.0, Color::from_rgb(0x40, 0x40, 0x40));
            let left = (index % COLUMNS) as f64 * CELL.0 + 30.0;
            let top = (index / COLUMNS) as f64 * CELL.1 + CELL.1 - 8.0;
            let _ = canvas.draw_text(name, Point::new(left, top), &style);
        }
    });
    target.save_png(&output)?;
    println!("{} shapes, {} commands in {output}", shapes.len(), sheet.count());
    Ok(())
}
