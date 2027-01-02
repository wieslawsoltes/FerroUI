use super::*;
use crate::color::ColorMap;
use crate::properties::{Appearance, Geometry, ShapeProperties, ThemeContext};
use crate::theme::Theme;
use crate::xml::parse;
use ferroui_geometry::{Matrix, Rect, Size};
use ferroui_render::{Color, Renderer};
use std::rc::Rc;

const SIZE: Size = Size { width: 100.0, height: 60.0 };

struct OneImage(Image);

impl ImageSource for OneImage {
    fn image(&self, relationship: &str) -> Option<Image> {
        (relationship == "rId1").then(|| self.0.clone())
    }
}

/// An image whose left half is red and whose right half is blue.
fn red_and_blue(renderer: &Renderer) -> OneImage {
    let pixels: Vec<u8> =
        (0..8 * 4).flat_map(|i| if i % 8 < 4 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }).collect();
    let png = renderer.create_bitmap_from_rgba(8, 4, 32, &pixels).unwrap().encode_png().unwrap();
    OneImage(Image { data: png.into(), content_type: "image/png".into() })
}

/// The pixels of a shape drawn 20 pixels from the edges of a white page.
struct Page(Vec<u8>, usize);

impl Page {
    /// The pixel at a point of the shape.
    fn at(&self, x: i32, y: i32) -> [u8; 3] {
        let index = ((y + 20) as usize * self.1 + (x + 20) as usize) * 4;
        [self.0[index], self.0[index + 1], self.0[index + 2]]
    }

    fn is_white(&self, x: i32, y: i32) -> bool {
        self.at(x, y).iter().all(|channel| *channel > 250)
    }
}

fn draw(markup: &str, turn: f64) -> Page {
    draw_as(markup, turn, |scene, _| scene)
}

/// Draws what is made of the scene of a shape.
fn draw_as(markup: &str, turn: f64, make: impl FnOnce(Scene, &Renderer) -> Scene) -> Page {
    let renderer = Renderer::new().unwrap();
    let source = red_and_blue(&renderer);
    let (theme, map, images) = (Theme::office(), ColorMap::default(), ImageCache::default());
    let context = ThemeContext { theme: &theme, map: &map };
    let painter = Painter { render: &**renderer.render_interface(), images: &images, source: &source, context };
    let properties = ShapeProperties::read(&parse(&format!("<a:spPr>{markup}</a:spPr>")));
    let geometry = properties.geometry.clone().unwrap_or_else(Geometry::rectangle).evaluate(SIZE);
    let transform = Matrix::create_translation(-50.0, -30.0)
        * Matrix::create_rotation(turn.to_radians())
        * Matrix::create_translation(70.0, 50.0);
    let appearance = Appearance::resolve(&[&properties], None, None, context);
    let input = ShapeInput { size: SIZE, geometry: &geometry, appearance: &appearance, content: None, transform };
    let mut scene = Scene::new();
    scene.transformed(&Rc::new(painter.shape(&input)), transform);
    let scene = make(scene, &renderer);
    let target = renderer.create_offscreen(140, 100);
    target.draw(|canvas| {
        canvas.clear(Color::from_rgb(255, 255, 255));
        scene.draw_to(canvas.raw_context());
    });
    let pixels = target.read_pixels();
    assert_eq!(pixels.stride, pixels.width as usize * 4);
    let swaps = pixels.format == ferroui_graphics_contracts::platform::PixelFormat::BGRA8888;
    let mut data = pixels.pixels;
    if swaps {
        data.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    }
    Page(data, pixels.width as usize)
}

const RED: &str = r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#;

#[test]
fn a_solid_fill_ends_at_the_outline() {
    let page = draw(RED, 0.0);
    assert_eq!(page.at(1, 1), [255, 0, 0]);
    assert_eq!(page.at(98, 58), [255, 0, 0]);
    assert!(page.is_white(-2, 30) && page.is_white(50, 62));
    let page = draw(&format!(r#"<a:prstGeom prst="ellipse"/>{RED}"#), 0.0);
    assert!(page.is_white(3, 3));
    assert_eq!(page.at(50, 30), [255, 0, 0]);
}

#[test]
fn a_gradient_goes_through_the_corners() {
    let stops = r#"<a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst>"#;
    for angle in [0, 2_700_000, 5_400_000] {
        let page = draw(&format!(r#"<a:gradFill>{stops}<a:lin ang="{angle}"/></a:gradFill>"#), 0.0);
        let (first, last) = (page.at(0, 0), page.at(99, 59));
        assert!(first[0] > 245 && first[2] < 10, "{angle}: {first:?}");
        assert!(last[2] > 245 && last[0] < 10, "{angle}: {last:?}");
    }
    for path in ["circle", "rect", "shape"] {
        let page = draw(
            &format!(
                r#"<a:gradFill>{stops}<a:path path="{path}"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path></a:gradFill>"#
            ),
            0.0,
        );
        let (middle, corner) = (page.at(50, 30), page.at(0, 0));
        assert!(middle[0] > 240, "{path}: {middle:?}");
        assert!(corner[2] > 240, "{path}: {corner:?}");
        // From a corner, the tile is larger than the shape and has its center there.
        let page = draw(
            &format!(
                r#"<a:gradFill>{stops}<a:path path="{path}"><a:fillToRect l="100000" t="100000"/></a:path><a:tileRect r="-100000" b="-100000"/></a:gradFill>"#
            ),
            0.0,
        );
        let (focus, corner) = (page.at(98, 58), page.at(0, 0));
        assert!(focus[0] > 240, "{path}: {focus:?}");
        assert!(corner[2] > 240, "{path}: {corner:?}");
    }
}

#[test]
fn a_picture_is_cropped_stretched_and_tiled() {
    let picture = |rest: &str| format!(r#"<a:blipFill><a:blip r:embed="rId1"/>{rest}</a:blipFill>"#);
    let stretch = "<a:stretch><a:fillRect/></a:stretch>";
    let page = draw(&picture(stretch), 0.0);
    assert_eq!((page.at(10, 30), page.at(90, 30)), ([255, 0, 0], [0, 0, 255]));
    let page = draw(&picture(&format!(r#"<a:srcRect l="50000"/>{stretch}"#)), 0.0);
    assert_eq!(page.at(20, 30), [0, 0, 255]);
    // A negative crop leaves a margin.
    let page = draw(&picture(&format!(r#"<a:srcRect l="-100000"/>{stretch}"#)), 0.0);
    assert!(page.is_white(20, 30));
    assert_eq!(page.at(60, 30), [255, 0, 0]);
    // Tiles of 20 by 10 pixels, the second one mirrored.
    let page = draw(&picture(r#"<a:tile tx="0" ty="0" sx="250000" sy="250000" flip="x" algn="tl"/>"#), 0.0);
    let row: Vec<bool> = [5, 15, 25, 35, 45].iter().map(|x| page.at(*x, 5)[0] > 200).collect();
    assert_eq!(row, [true, false, false, true, true]);
    // Without a word about how it covers the shape, it is repeated in its own size.
    let (page, tiles) = (draw(&picture(""), 0.0), draw(&picture(r#"<a:tile algn="tl"/>"#), 0.0));
    assert!(page.0 == tiles.0 && page.0 != draw(&picture(stretch), 0.0).0);
    // A missing picture draws nothing.
    let page = draw(&picture(stretch).replace("rId1", "rId2"), 0.0);
    assert!(page.is_white(50, 30));
}

#[test]
fn the_effects_of_a_picture_change_its_colors() {
    let page = draw(
        r#"<a:blipFill><a:blip r:embed="rId1"><a:clrChange><a:clrFrom><a:srgbClr val="FF0000"/></a:clrFrom><a:clrTo><a:srgbClr val="FF0000"><a:alpha val="0"/></a:srgbClr></a:clrTo></a:clrChange></a:blip><a:stretch><a:fillRect/></a:stretch></a:blipFill>"#,
        0.0,
    );
    assert!(page.is_white(10, 30));
    assert_eq!(page.at(90, 30), [0, 0, 255]);
}

#[test]
fn the_effects_of_a_vector_picture_change_its_colors_too() {
    let recolored = r#"<a:blip><a:clrChange><a:clrFrom><a:srgbClr val="FF0000"/></a:clrFrom><a:clrTo><a:srgbClr val="00FF00"/></a:clrTo></a:clrChange></a:blip>"#;
    let blip = crate::picture::Blip::read(&parse(recolored));
    let page = draw_as("<a:noFill/>", 0.0, |_, renderer| {
        let render = &**renderer.render_interface();
        let images = ImageCache::default();
        images.add_vector_reader(Box::new(|_, render| {
            let mut scene = Scene::new();
            for (x, red) in [(20.0, 1.0), (70.0, 0.0)] {
                let half = scene::rectangle_path(Rect::new(x, 20.0, 50.0, 60.0)).to_geometry(render);
                let color = crate::color::Rgba { red, green: 0.0, blue: 1.0 - red, alpha: 1.0 };
                scene.geometry(&half, Some(solid_brush(color)), None);
            }
            Some((Rc::new(scene), SIZE))
        }));
        let (theme, map) = (Theme::office(), ColorMap::default());
        let context = ThemeContext { theme: &theme, map: &map };
        let image = Image { data: b"any".as_slice().into(), content_type: "image/x-emf".into() };
        let content = images.with_effects(&image, &blip.effects, &context.colors(None), render);
        let Some(ImageContent::Vector(scene, SIZE)) = content else { panic!("no vector picture") };
        Scene::clone(&scene)
    });
    assert_eq!((page.at(10, 30), page.at(90, 30)), ([0, 255, 0], [0, 0, 255]));
}

#[test]
fn a_compound_line_has_a_gap() {
    let rows = |kind: &str| -> Vec<bool> {
        let page = draw(&format!(r#"<a:noFill/><a:ln w="114300" cmpd="{kind}">{RED}</a:ln>"#), 0.0);
        // The line is 12 pixels wide.
        [-5, -3, 0, 2, 5].iter().map(|y| !page.is_white(50, *y)).collect()
    };
    assert_eq!(rows("dbl"), [true, true, false, true, true]);
    assert_eq!(rows("thickThin"), [true, true, true, false, true]);
    assert_eq!(rows("tri"), [true, false, true, false, true]);
}

#[test]
fn an_arrowhead_is_wider_than_its_line_and_ends_with_it() {
    let line = |end: &str| {
        draw(
            &format!(
                r#"<a:custGeom><a:pathLst><a:path w="10" h="10"><a:moveTo><a:pt x="0" y="5"/></a:moveTo><a:lnTo><a:pt x="10" y="5"/></a:lnTo></a:path></a:pathLst></a:custGeom><a:ln w="38100">{RED}{end}</a:ln>"#
            ),
            0.0,
        )
    };
    let (plain, arrow) = (line(""), line(r#"<a:tailEnd type="triangle"/>"#));
    assert!(plain.is_white(90, 34));
    assert!(!arrow.is_white(90, 34), "the head is 12 pixels wide");
    assert!(arrow.is_white(102, 30) && arrow.is_white(99, 32));
}

#[test]
fn a_shadow_falls_the_same_way_when_the_shape_is_turned() {
    let shadow = |rotates: u8| {
        format!(
            r#"{RED}<a:effectLst><a:outerShdw dist="95250" dir="5400000" rotWithShape="{rotates}"><a:srgbClr val="000000"/></a:outerShdw></a:effectLst>"#
        )
    };
    let page = draw(&shadow(0), 0.0);
    assert_eq!(page.at(50, 65), [0, 0, 0]);
    assert!(page.is_white(50, -5));
    let page = draw(&shadow(0), 180.0);
    assert_eq!(page.at(50, 65), [0, 0, 0]);
    let page = draw(&shadow(1), 180.0);
    assert_eq!(page.at(50, -5), [0, 0, 0]);
}

#[test]
fn soft_edges_fade_to_nothing_at_the_outline() {
    let soft = r#"<a:effectLst><a:softEdge rad="127000"/></a:effectLst>"#;
    let picture = r#"<a:blipFill><a:blip r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>"#;
    for fill in [RED, picture] {
        let page = draw(&format!("{fill}{soft}"), 0.0);
        assert!(page.at(0, 30)[1] > 220, "{:?}", page.at(0, 30));
        assert!(page.at(30, 30)[1] < 20, "{:?}", page.at(30, 30));
    }
}

#[test]
fn the_cache_lets_go_of_the_oldest_image() {
    let renderer = Renderer::new().unwrap();
    let render = &**renderer.render_interface();
    let images: Vec<_> = (0..3).map(|_| red_and_blue(&renderer).0).collect();
    let cache = ImageCache::new(8 * 4 * 4 * 2);
    for image in &images {
        assert!(cache.decode(image, render).is_some());
    }
    assert_eq!(cache.bytes(), 8 * 4 * 4 * 2);
    assert!(cache.decode(&images[0], render).is_some(), "it is decoded again");
    let broken = Image { data: vec![1, 2, 3].into(), content_type: "image/png".into() };
    assert!(cache.decode(&broken, render).is_none());
}

/// How many pictures a scene has, and how many paths.
fn count(scene: &Scene) -> (usize, usize) {
    scene.commands().iter().fold((0, 0), |(pictures, paths), command| match command {
        DrawCommand::Image { .. } => (pictures + 1, paths),
        DrawCommand::Geometry { .. } => (pictures, paths + 1),
        DrawCommand::Glyphs { .. } => (pictures, paths),
        DrawCommand::Group(group) => {
            let inner = count(&group.content);
            (pictures + inner.0, paths + inner.1)
        }
    })
}

#[test]
fn only_what_a_printer_cannot_have_becomes_a_picture() {
    const LINE: &str = r#"<a:ln w="38100"><a:solidFill><a:srgbClr val="0000FF"/></a:solidFill></a:ln>"#;
    const STOPS: &str = r#"<a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst>"#;
    let cases = [
        (format!("{RED}{LINE}"), 0),
        (format!(r#"<a:gradFill>{STOPS}<a:lin ang="0"/></a:gradFill>"#), 0),
        (format!(r#"<a:gradFill>{STOPS}<a:path path="rect"/></a:gradFill>"#), 1),
        (r#"<a:pattFill prst="wdUpDiag"><a:fgClr><a:srgbClr val="FF0000"/></a:fgClr></a:pattFill>"#.to_owned(), 1),
        (
            format!(
                r#"{RED}<a:effectLst><a:outerShdw blurRad="63500" dist="63500" dir="2700000"><a:srgbClr val="000000"/></a:outerShdw></a:effectLst>"#
            ),
            1,
        ),
    ];
    for (markup, pictures) in cases {
        for turn in [0.0, 25.0] {
            let screen = draw(&markup, turn);
            let paper = draw_as(&markup, turn, |scene, renderer| {
                let page = ferroui_geometry::Rect::new(0.0, 0.0, 140.0, 100.0);
                let scene = scene.for_print(page, 2.0, &**renderer.render_interface());
                assert_eq!(count(&scene).0, pictures, "{markup}");
                assert!(pictures > 0 || count(&scene).1 > 0);
                scene
            });
            let differences = screen.0.iter().zip(&paper.0).map(|(one, two)| f64::from(one.abs_diff(*two)));
            let mean = differences.sum::<f64>() / screen.0.len() as f64;
            // The lines of a pattern are a pixel wide, and softer in a picture that is turned.
            let most = if markup.contains("pattFill") { 5.0 } else { 1.5 };
            assert!(mean < most, "{markup} turned by {turn}: {mean}");
        }
    }
}

#[test]
fn a_recorded_scene_is_the_one_that_was_drawn() {
    let markup = format!(r#"{RED}<a:effectLst><a:softEdge rad="63500"/></a:effectLst>"#);
    let record = |scene: Scene, _: &Renderer| {
        let mut recorder = SceneRecorder::new();
        scene.draw(&mut recorder);
        let recorded = recorder.finish();
        assert_eq!(count(&recorded), count(&scene));
        recorded
    };
    assert!(draw(&markup, 10.0).0 == draw_as(&markup, 10.0, record).0);
}

#[test]
fn a_picture_that_is_made_much_smaller_is_even() {
    // Two of eight pixels are white: those that are in the middle of a pixel of the small picture.
    let renderer = Renderer::new().unwrap();
    let pixels: Vec<u8> = (0..512 * 512)
        .flat_map(|i| [if matches!(i % 8, 3 | 4) { 255 } else { 0 }; 3].into_iter().chain([255]))
        .collect();
    let png = renderer.create_bitmap_from_rgba(512, 512, 512 * 4, &pixels).unwrap().encode_png().unwrap();
    let image = Image { data: png.into(), content_type: "image/png".into() };
    let (images, mut scene) = (ImageCache::default(), Scene::new());
    let Some(ImageContent::Bitmap(bitmap)) = images.decode(&image, &**renderer.render_interface()) else {
        panic!("the picture is not read");
    };
    scene.image(&bitmap, Rect::new(0.0, 0.0, 512.0, 512.0), Rect::new(0.0, 0.0, 64.0, 64.0));
    let target = renderer.create_offscreen(64, 64);
    target.draw(|canvas| scene.draw_to(canvas.raw_context()));
    let drawn = target.read_pixels();
    let row = &drawn.pixels[32 * drawn.stride..][..64 * 4];
    assert!(row.as_chunks::<4>().0.iter().all(|pixel| (50..=80).contains(&pixel[0])), "{row:?}");
}

#[test]
fn the_shadow_of_a_fill_to_see_through_is_light() {
    const SHADOW: &str = r#"<a:effectLst><a:outerShdw dist="95250" dir="5400000" rotWithShape="0"><a:srgbClr val="000000"/></a:outerShdw></a:effectLst>"#;
    let solid = |alpha: u32| {
        format!(r#"<a:solidFill><a:srgbClr val="FFFFFF"><a:alpha val="{alpha}"/></a:srgbClr></a:solidFill>{SHADOW}"#)
    };
    assert_eq!(draw(&solid(100_000), 0.0).at(50, 65), [0, 0, 0]);
    let light = draw(&solid(40_000), 0.0).at(50, 65)[0];
    assert!((light as i32 - 153).abs() <= 2, "{light}");
    let fading = format!(
        r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="FF0000"><a:alpha val="0"/></a:srgbClr></a:gs></a:gsLst><a:lin ang="0"/></a:gradFill>{SHADOW}"#
    );
    let page = draw(&fading, 0.0);
    let (dark, light) = (page.at(5, 65)[0], page.at(95, 65)[0]);
    assert!(dark < 40 && light > 215, "{dark} {light}");
}

/// A red rectangle before a camera, without a line.
fn solid(camera: &str, light: &str, depth: &str) -> Page {
    let turned = r#"<a:camera prst="orthographicFront"><a:rot lat="0" lon="LON" rev="0"/></a:camera>"#;
    let camera = match camera.parse::<u32>() {
        Ok(degrees) => turned.replace("LON", &(degrees * 60_000).to_string()),
        Err(_) => format!(r#"<a:camera prst="{camera}"/>"#),
    };
    let scene = format!(r#"<a:scene3d>{camera}<a:lightRig rig="{light}" dir="t"/></a:scene3d>"#);
    draw(&format!(r#"<a:prstGeom prst="rect"/>{RED}<a:ln><a:noFill/></a:ln>{scene}{depth}"#), 0.0)
}

#[test]
fn a_solid_shows_the_side_that_the_camera_sees() {
    const DEPTH: &str = r#"<a:sp3d extrusionH="254000"/>"#;
    let page = solid("60", "threePt", DEPTH);
    // Half of the width, and the side behind it, which has less light.
    assert_eq!(page.at(50, 30), [255, 0, 0]);
    assert!(page.is_white(20, 30) && page.is_white(99, 30));
    let side = page.at(85, 30);
    assert!((20..100).contains(&side[0]) && side[1] == 0, "{side:?}");
    // A color of its own, in a light that changes no color.
    let green = r#"<a:sp3d extrusionH="254000"><a:extrusionClr><a:srgbClr val="00FF00"/></a:extrusionClr></a:sp3d>"#;
    let page = solid("60", "flat", green);
    assert_eq!((page.at(50, 30), page.at(85, 30)), ([255, 0, 0], [0, 255, 0]));
    // From the front there is no side, and from behind there is a dark back.
    let page = solid("orthographicFront", "threePt", DEPTH);
    assert!(page.at(50, 30) == [255, 0, 0] && page.is_white(-2, 30) && page.is_white(102, 30));
    let back = solid("180", "threePt", DEPTH).at(50, 30);
    assert!((20..100).contains(&back[0]), "{back:?}");
}

#[test]
fn the_far_side_of_a_solid_in_perspective_is_smaller() {
    let height_at = |page: &Page, x: i32| (-15..75).filter(|y| !page.is_white(x, *y)).count();
    let page = solid("perspectiveRight", "flat", "");
    assert!(height_at(&page, 10).abs_diff(height_at(&page, 85)) > 0, "a perspective");
    let page = solid("60", "flat", "");
    assert_eq!(height_at(&page, 30), height_at(&page, 70));
}

#[test]
fn a_bevel_is_light_where_the_light_comes_from() {
    let page = solid("orthographicFront", "threePt", r#"<a:sp3d><a:bevelT w="95250" h="95250"/></a:sp3d>"#);
    let brightness = |x: i32, y: i32| page.at(x, y).iter().map(|part| u32::from(*part)).sum::<u32>();
    assert_eq!(page.at(50, 30), [255, 0, 0]);
    assert!(brightness(50, 4) > 255 && brightness(97, 30) < 255 && brightness(0, 30) < 255);
}

#[test]
fn a_solid_of_wire_has_only_its_edges() {
    let page = solid("60", "threePt", r#"<a:sp3d extrusionH="254000" prstMaterial="legacyWireframe"/>"#);
    assert!(page.is_white(50, 30) && page.is_white(85, 30));
    let edges = (0..115).filter(|x| !page.is_white(*x, 30)).count();
    assert!((3..=8).contains(&edges), "{edges}");
}

#[test]
fn a_solid_has_no_soft_edges() {
    let effects = r#"<a:effectLst><a:softEdge rad="127000"/></a:effectLst>"#;
    let camera = r#"<a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d>"#;
    let bevel = r#"<a:sp3d><a:bevelT w="12700" h="12700"/></a:sp3d>"#;
    assert!(draw(&format!("{RED}{effects}"), 0.0).at(3, 30)[1] > 150);
    assert!(draw(&format!("{RED}{effects}{camera}{bevel}"), 0.0).at(3, 30)[1] < 60);
}

#[test]
fn two_colors_are_mixed_as_light_and_more_of_them_as_numbers() {
    let fill = |stops: &str| format!(r#"<a:gradFill><a:gsLst>{stops}</a:gsLst><a:lin ang="0"/></a:gradFill>"#);
    let stop = |at: u32, color: &str| format!(r#"<a:gs pos="{at}"><a:srgbClr val="{color}"/></a:gs>"#);
    let two = draw(&fill(&(stop(0, "000000") + &stop(100_000, "FFFFFF"))), 0.0).at(50, 30)[0];
    assert!((180..=195).contains(&two), "{two}");
    let all = stop(0, "000000") + &stop(50_000, "808080") + &stop(100_000, "FFFFFF");
    let three = draw(&fill(&all), 0.0).at(50, 30)[0];
    assert!((124..=132).contains(&three), "{three}");
}

#[test]
fn a_scaled_angle_goes_along_with_the_form_of_the_shape() {
    let fill = |is_scaled: u8| {
        format!(
            r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="000000"/></a:gs><a:gs pos="100000"><a:srgbClr val="FFFFFF"/></a:gs></a:gsLst><a:lin ang="2700000" scaled="{is_scaled}"/></a:gradFill>"#
        )
    };
    // The line with one color through the middle goes to the two other corners only when scaled.
    let difference = |page: &Page| (i32::from(page.at(3, 57)[0]) - i32::from(page.at(50, 30)[0])).abs();
    assert!(difference(&draw(&fill(1), 0.0)) < 12);
    assert!(difference(&draw(&fill(0), 0.0)) > 30);
}

#[test]
fn an_inner_shadow_is_below_the_line_and_as_strong_as_the_fill() {
    let shadow = r#"<a:effectLst><a:innerShdw blurRad="0" dist="127000" dir="0"><a:srgbClr val="000000"/></a:innerShdw></a:effectLst>"#;
    let fill = |alpha: u32| {
        format!(r#"<a:solidFill><a:srgbClr val="FF0000"><a:alpha val="{alpha}"/></a:srgbClr></a:solidFill>"#)
    };
    let line = r#"<a:ln w="38100"><a:solidFill><a:srgbClr val="0000FF"/></a:solidFill></a:ln>"#;
    let page = draw(&format!("{}{line}{shadow}", fill(100_000)), 0.0);
    assert_eq!((page.at(0, 30), page.at(5, 30), page.at(50, 30)), ([0, 0, 255], [0, 0, 0], [255, 0, 0]));
    // The half of a fill has a quarter of the shadow everywhere.
    let page = draw(&format!("{}{shadow}", fill(50_000)), 0.0);
    let (edge, inside) = (page.at(5, 30)[0], page.at(50, 30)[0]);
    assert!((189..=193).contains(&inside) && (138..=148).contains(&edge), "{edge} {inside}");
}
