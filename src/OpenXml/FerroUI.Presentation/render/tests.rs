use super::*;
use crate::model::{Placeholder, Presentation, Shape, SheetRef};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::table::{BuiltInStyle, Table};
use ferroui_drawingml::text::{TextBody, TextPosition};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::Point;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_platform_core::FerroLocator;
use ferroui_render::{Color, Renderer};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, ITextShaperImpl};
use std::sync::Arc;

/// A renderer for the tests, which also is what the platform has.
pub(crate) fn renderer() -> (Renderer, SlideRenderer) {
    let backend = Renderer::new().unwrap();
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(backend.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(backend.text_shaper().unwrap().clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(backend.render_interface().clone());
    let renderer = SlideRenderer::new(backend.render_interface().clone(), TextContext::new());
    (backend, renderer)
}

/// A rectangle in tenths of an inch, which are 9.6 pixels.
fn tenths(x: i64, y: i64, width: i64, height: i64) -> EmuRect {
    let unit = EMU_PER_INCH / 10;
    EmuRect::new(x * unit, y * unit, width * unit, height * unit)
}

fn lay_out(
    renderer: &SlideRenderer,
    presentation: &Presentation,
    options: RenderOptions,
    previous: Option<&LaidSheet>,
) -> LaidSheet {
    renderer.lay_out(presentation.context(&presentation.slide(0)), presentation.slide_size(), options, previous)
}

fn with_shapes(shapes: Vec<Shape>) -> Presentation {
    let mut presentation = Presentation::new();
    presentation.set_layout(0, 0, 6);
    presentation.change_slide(0, |sheet| {
        sheet.shapes.clear();
        for shape in shapes {
            sheet.add_shape(shape, "Shape");
        }
    });
    presentation
}

fn close(one: Point, two: (f64, f64)) -> bool {
    (one.x - two.0).abs() < 0.01 && (one.y - two.1).abs() < 0.01
}

#[test]
fn a_group_stretches_its_shapes_but_not_their_text() {
    let (_, renderer) = renderer();
    let mut inner = Shape::new(Geometry::rectangle(), tenths(10, 10, 10, 10));
    *inner.text_mut() = TextBody::new("Text");
    let mut plain = inner.clone();
    (inner.id, plain.id) = (20, 21);
    let mut group = Shape::group(vec![Arc::new(inner)], tenths(10, 10, 20, 10));
    let mut transform = group.transform().unwrap();
    transform.bounds = tenths(40, 10, 40, 10);
    group.set_transform(Some(transform));
    let presentation = with_shapes(vec![group, plain]);
    let sheet = lay_out(&renderer, &presentation, RenderOptions::default(), None);
    let laid = sheet.shape(20).unwrap();
    let bounds = laid.bounds();
    assert!((bounds.x - 384.0).abs() < 0.01 && (bounds.width - 192.0).abs() < 0.01, "{bounds:?}");
    let height = |laid: &LaidShape| laid.text.as_ref().unwrap().layout.size.height;
    assert_eq!(height(laid), height(sheet.shape(21).unwrap()));
    // The shape of the document itself is the same.
    assert_eq!(laid.shape.transform().unwrap().bounds, tenths(10, 10, 10, 10));
}

#[test]
fn text_is_never_mirrored() {
    let (_, renderer) = renderer();
    let shape = |flips: (bool, bool), degrees: f64| {
        let mut shape = Shape::new(Geometry::rectangle(), tenths(10, 10, 30, 10));
        *shape.text_mut() = TextBody::new("Text");
        let mut transform = shape.transform().unwrap();
        (transform.flips_horizontally, transform.flips_vertically) = flips;
        transform.set_rotation_degrees(degrees);
        shape.set_transform(Some(transform));
        shape
    };
    let shapes = vec![
        shape((false, false), 0.0),
        shape((true, false), 0.0),
        shape((false, true), 0.0),
        shape((true, true), 90.0),
    ];
    let presentation = with_shapes(shapes);
    let sheet = lay_out(&renderer, &presentation, RenderOptions::default(), None);
    let directions: Vec<(f64, f64)> = sheet
        .shapes
        .iter()
        .map(|laid| {
            let matrix = laid.text.as_ref().unwrap().transform * laid.to_sheet();
            assert!(matrix.m11 * matrix.m22 - matrix.m12 * matrix.m21 > 0.0);
            (matrix.m11.round(), matrix.m12.round())
        })
        .collect();
    // A shape that is mirrored upside down has its text upside down.
    assert_eq!(directions, [(1.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, -1.0)]);
}

#[test]
fn upright_text_moves_with_the_shape() {
    let (_, renderer) = renderer();
    let mut shape = Shape::new(Geometry::of_name("homePlate"), tenths(10, 10, 40, 10));
    let text = shape.text_mut();
    *text = TextBody::new("Text");
    Arc::make_mut(&mut text.properties).upright = Some(true);
    let mut transform = shape.transform().unwrap();
    transform.set_rotation_degrees(90.0);
    shape.set_transform(Some(transform));
    let sheet = lay_out(&renderer, &with_shapes(vec![shape]), RenderOptions::default(), None);
    let text = sheet.shapes[0].text.as_ref().unwrap();
    let matrix = text.transform * sheet.shapes[0].to_sheet();
    assert!((matrix.m11 - 1.0).abs() < 1e-9 && matrix.m12.abs() < 1e-9);
    // The point of the arrow is at the bottom now, so the text is in the upper part.
    let (middle, shape) = (text.area.center() * matrix, sheet.shapes[0].bounds());
    assert!((middle.x - shape.center().x).abs() < 0.01 && middle.y < shape.center().y - 5.0);
    assert!(text.area.height > text.area.width);
}

#[test]
fn what_did_not_change_is_used_again() {
    let (_, renderer) = renderer();
    let shape = |x: i64| {
        let mut shape = Shape::new(Geometry::rectangle(), tenths(x, 10, 10, 10));
        *shape.text_mut() = TextBody::new("Text");
        shape
    };
    let mut presentation = with_shapes(vec![shape(10), shape(30), shape(50)]);
    let options = RenderOptions::default();
    let before = lay_out(&renderer, &presentation, options, None);
    let scenes: Vec<_> = before.shapes.iter().map(|laid| renderer.scene(laid)).collect();
    presentation.change_slide(0, |sheet| {
        sheet.change_shape(3, |shape| shape.set_transform(Some(Transform2D::new(tenths(30, 30, 10, 10)))));
        sheet.change_shape(4, |shape| *shape.text_mut() = TextBody::new("Other"));
    });
    let after = lay_out(&renderer, &presentation, options, Some(&before));
    assert!(Rc::ptr_eq(&before.shapes[0], &after.shapes[0]));
    assert!(!Rc::ptr_eq(&before.shapes[1], &after.shapes[1]));
    assert!(Rc::ptr_eq(&scenes[1], &renderer.scene(&after.shapes[1])), "a moved shape looks the same");
    assert!(close(after.shapes[1].corners()[0], (288.0, 288.0)));
    assert!(!Rc::ptr_eq(&scenes[2], &renderer.scene(&after.shapes[2])));
}

#[test]
fn empty_placeholders_are_seen_only_in_an_editor() {
    let (_, renderer) = renderer();
    let presentation = Presentation::new();
    let shown = lay_out(&renderer, &presentation, RenderOptions::default(), None);
    assert!(shown.shapes.iter().all(|laid| laid.is_left_out));
    let options = RenderOptions { shows_prompts: true, ..RenderOptions::default() };
    let edited = lay_out(&renderer, &presentation, options, None);
    let title = edited.shapes[0].text.as_ref().unwrap();
    assert!(title.is_prompt && !title.layout.lines.is_empty());
}

#[test]
fn an_empty_placeholder_with_a_fill_is_seen_in_a_show() {
    let (_, renderer) = renderer();
    let mut presentation = Presentation::new();
    presentation.change_slide(0, |sheet| {
        let id = sheet.shapes[0].id;
        sheet.change_shape(id, |shape| {
            shape.properties_mut().fill = Some(Fill::Solid(DrawingColor::rgb(0xFF_0000)));
        });
    });
    let shown = lay_out(&renderer, &presentation, RenderOptions::default(), None);
    let left_out: Vec<bool> = shown.shapes.iter().map(|laid| laid.is_left_out).collect();
    assert_eq!(left_out, [false, true]);
    assert!(shown.shapes[0].text.as_ref().is_none_or(|text| !text.is_prompt));
    // What only the layout fills is a place for something, and nothing to be seen.
    let (master, layout) = presentation.layout_of(&presentation.slide(0)).unwrap();
    presentation.change_layout(master, layout, |sheet| {
        for id in sheet.shapes.iter().map(|shape| shape.id).collect::<Vec<_>>() {
            sheet.change_shape(id, |shape| {
                shape.properties_mut().fill = Some(Fill::Solid(DrawingColor::rgb(0xFF)));
            });
        }
    });
    let shown = lay_out(&renderer, &presentation, RenderOptions::default(), None);
    let left_out: Vec<bool> = shown.shapes.iter().map(|laid| laid.is_left_out).collect();
    assert_eq!(left_out, [false, true]);
}

#[test]
fn a_field_on_the_master_has_the_number_of_each_slide() {
    let (_, renderer) = renderer();
    let mut presentation = Presentation::new();
    presentation.change_master(0, |master| {
        let number = master.shapes.last().unwrap();
        let mut number = Shape::text_box(TextBody::clone(number.text.as_ref().unwrap()), tenths(10, 10, 20, 10));
        number.placeholder = None::<Placeholder>;
        master.add_shape(number, "Number");
    });
    let of = |number: i32| {
        let fields = FieldValues { number: Some(number), now: None };
        lay_out(&renderer, &presentation, RenderOptions { fields, ..RenderOptions::default() }, None)
    };
    let (one, two, again) = (of(1), of(1234), of(1));
    let width = |sheet: &LaidSheet| sheet.behind[0][0].text.as_ref().unwrap().layout.size.width;
    assert!(width(&two) > width(&one) * 2.0);
    assert!(Rc::ptr_eq(&one.behind[0], &again.behind[0]), "the shapes of a master are laid out once");
}

#[test]
fn points_find_shapes() {
    let (_, renderer) = renderer();
    let mut filled = Shape::new(Geometry::rectangle(), tenths(10, 10, 20, 20));
    filled.properties_mut().fill = Some(Fill::Solid(ferroui_drawingml::color::DrawingColor::rgb(0xFF0000)));
    let mut hollow = Shape::new(Geometry::rectangle(), tenths(10, 10, 20, 20));
    hollow.properties_mut().fill = Some(Fill::None);
    let mut inner = Shape::new(Geometry::rectangle(), tenths(50, 10, 10, 10));
    inner.properties_mut().fill = Some(Fill::Solid(ferroui_drawingml::color::DrawingColor::rgb(0xFF)));
    inner.id = 30;
    let group = Shape::group(vec![Arc::new(inner)], tenths(50, 10, 10, 10));
    let text = Shape::text_box(TextBody::new("Text"), tenths(10, 50, 30, 10));
    let sheet = lay_out(&renderer, &with_shapes(vec![filled, hollow, group, text]), RenderOptions::default(), None);
    let hit = |x: f64, y: f64| renderer.hit(&sheet, Point::new(x * 9.6, y * 9.6), 2.0);
    let ids = |hit: &Hit| hit.path.iter().map(|laid| laid.shape.id).collect::<Vec<_>>();
    assert_eq!(ids(&hit(20.0, 20.0).unwrap()), [2], "through the shape without a fill");
    assert_eq!(ids(&hit(10.0, 20.0).unwrap()), [3], "on its border");
    assert_eq!(ids(&hit(55.0, 15.0).unwrap()), [4, 30]);
    let text = hit(12.0, 53.0).unwrap();
    assert_eq!((ids(&text), text.part), (vec![31], HitPart::Text));
    assert!(hit(80.0, 60.0).is_none());
    assert_eq!(renderer.inside(&sheet, ferroui_geometry::Rect::new(90.0, 90.0, 210.0, 210.0)), [2, 3]);
}

#[test]
fn a_slide_is_drawn() {
    let (backend, renderer) = renderer();
    let mut shape = Shape::new(Geometry::rectangle(), tenths(10, 10, 20, 20));
    shape.properties_mut().fill = Some(Fill::Solid(ferroui_drawingml::color::DrawingColor::rgb(0xFF0000)));
    let mut window = Shape::new(Geometry::rectangle(), tenths(15, 15, 10, 10));
    window.uses_background = true;
    let table = Shape::table(Table::new(2, 2, 2 * EMU_PER_INCH, BuiltInStyle::DEFAULT), 5 * EMU_PER_INCH, 0);
    let mut presentation = with_shapes(vec![shape, window, table]);
    let blue = ferroui_drawingml::color::DrawingColor::rgb(0x0000FF);
    presentation.change_slide(0, |sheet| sheet.background = Some(crate::model::Background::solid(blue)));
    presentation.ensure_table_style(BuiltInStyle::DEFAULT);
    let sheet = lay_out(&renderer, &presentation, RenderOptions::default(), None);
    let target = backend.create_offscreen(1280, 720);
    target.draw(|canvas| {
        canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
        renderer.draw_to(&sheet, canvas.raw_context());
    });
    let pixels = target.read_pixels();
    let pixel = |x: u32, y: u32| {
        let [red, green, blue, _] = pixels.rgba_pixel(x, y).unwrap();
        u32::from_be_bytes([0, red, green, blue])
    };
    assert_eq!(pixel(5, 700), 0x0000FF);
    assert_eq!(pixel(110, 110), 0xFF0000);
    assert_eq!(pixel(192, 192), 0x0000FF, "the shape in front shows the background");
    assert_ne!(pixel(500, 10), 0x0000FF, "the first row of the table has a fill");
}

#[test]
fn a_caret_is_where_the_text_is() {
    let (_, renderer) = renderer();
    let text = Shape::text_box(TextBody::new("Text"), tenths(10, 10, 30, 10));
    let sheet = lay_out(&renderer, &with_shapes(vec![text]), RenderOptions::default(), None);
    let text = sheet.shapes[0].text.as_ref().unwrap();
    let (top, _) = text.layout.caret(TextPosition { paragraph: 0, offset: 0 }, false).unwrap();
    let top = top * text.transform * sheet.shapes[0].to_sheet();
    // A tenth of an inch for the margin.
    assert!((top.x - 105.6).abs() < 0.5 && top.y > 96.0);
}

#[test]
fn a_page_of_notes_shows_its_slide() {
    let (backend, renderer) = renderer();
    let mut shape = Shape::new(Geometry::rectangle(), tenths(0, 0, 100, 50));
    shape.properties_mut().fill = Some(Fill::Solid(ferroui_drawingml::color::DrawingColor::rgb(0xFF_0000)));
    let mut presentation = with_shapes(vec![shape]);
    presentation.ensure_notes_master();
    let view = crate::model::SheetRef::Notes(0);
    let page = presentation.sheet(view).unwrap();
    let size = presentation.sheet_size(view);
    let page = renderer.lay_out(presentation.context(&page), size, RenderOptions::default(), None);
    let slide = lay_out(&renderer, &presentation, RenderOptions::default(), None);
    let page = renderer.with_slide_image(page, &slide);
    let place = page.shapes.iter().find(|laid| {
        laid.shape.placeholder.as_ref().is_some_and(|place| place.kind == crate::model::PlaceholderKind::SlideImage)
    });
    let bounds = place.unwrap().bounds();
    let target = backend.create_offscreen(page.size.width as u32, page.size.height as u32);
    target.draw(|canvas| {
        canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
        let mut recorder = ferroui_drawingml::drawing::SceneRecorder::new();
        renderer.draw_final(&page, &mut recorder);
        recorder.finish().draw_to(canvas.raw_context());
    });
    let pixels = target.read_pixels();
    let at =
        |x: f64, y: f64| pixels.rgba_pixel((bounds.x + bounds.width * x) as u32, (bounds.y + bounds.height * y) as u32);
    assert_eq!(at(0.25, 0.25), Some([255, 0, 0, 255]));
    assert_eq!(at(0.5, 0.95), Some([255, 255, 255, 255]));
}

#[test]
fn a_page_of_notes_has_places_without_a_master_and_with_one_that_has_none() {
    let (_, renderer) = renderer();
    let mut presentation = with_shapes(vec![]);
    let view = crate::model::SheetRef::Notes(0);
    let places = |presentation: &Presentation| {
        let page = presentation.sheet(view).unwrap();
        let size = presentation.sheet_size(view);
        let page = renderer.lay_out(presentation.context(&page), size, RenderOptions::default(), None);
        page.shapes.iter().map(|laid| laid.bounds()).collect::<Vec<_>>()
    };
    let without = places(&presentation);
    // The slide, the notes, and the number of the page in the corner.
    assert_eq!(without.len(), 3);
    assert!(without[..2].iter().all(|place| place.width > 200.0 && place.height > 200.0), "{without:?}");
    assert!(without[0].bottom() < without[1].y && without[1].bottom() < without[2].y);
    presentation.ensure_notes_master();
    assert_eq!(places(&presentation), without);
    presentation.change_sheet(crate::model::SheetRef::NotesMaster, |sheet| {
        let all: Vec<u32> = sheet.shapes.iter().map(|shape| shape.id).collect();
        all.into_iter().for_each(|id| {
            sheet.change_shape(id, |shape| shape.set_transform(None));
        });
    });
    assert_eq!(places(&presentation), without);
}

#[test]
fn a_missing_picture_is_seen_to_be_missing() {
    let (_, renderer) = renderer();
    let blip = ferroui_drawingml::picture::Blip::embedded("rId99");
    let presentation = with_shapes(vec![Shape::picture(blip, tenths(10, 10, 20, 20))]);
    let sheet = lay_out(&renderer, &presentation, RenderOptions::default(), None);
    assert!(!renderer.scene(&sheet.shapes[0]).is_empty());
}

const CHART: &str = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea>
<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>SERIES<c:axId val="1"/><c:axId val="2"/></c:barChart>
<c:catAx><c:axId val="1"/><c:scaling/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx>
<c:valAx><c:axId val="2"/><c:scaling/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx>
</c:plotArea><c:legend><c:legendPos val="r"/></c:legend></c:chart></c:chartSpace>"#;

#[test]
fn a_chart_is_drawn_and_built_up_by_its_parts() {
    use crate::timing::{ChartStep, State, Target};
    let (_, renderer) = renderer();
    let series = |index: u32| {
        format!(
            r#"<c:ser><c:idx val="{index}"/><c:order val="{index}"/><c:val><c:numRef><c:f/><c:numCache><c:ptCount val="3"/>
            <c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt><c:pt idx="2"><c:v>3</c:v></c:pt>
            </c:numCache></c:numRef></c:val></c:ser>"#
        )
    };
    let mut presentation = with_shapes(Vec::new());
    let data = CHART.replace("SERIES", &(series(0) + &series(1))).into_bytes();
    presentation.add_part("/ppt/charts/chart1.xml", ferroui_openxml::ct::CHART, data, None);
    presentation.change_slide(0, |sheet| {
        let id = sheet.relate(ferroui_openxml::rel::CHART, "/ppt/charts/chart1.xml");
        sheet.add_shape(Shape::chart(&id, None, tenths(10, 10, 60, 40)), "Chart");
    });
    let sheet = lay_out(&renderer, &presentation, RenderOptions::default(), None);
    let laid = &sheet.shapes[0];
    let id = laid.shape.id;
    let chart = renderer.chart(laid).unwrap();
    assert_eq!(chart.counts(), (2, 3));
    assert!(renderer.scene(laid).count() > 10);

    // The area of a bar is in the ones of its series and of its category.
    let point = chart.area_of(ChartStep::Point { series: 1, category: 2, by_category: false });
    let (series, category) = (chart.area_of(ChartStep::Series(1)), chart.area_of(ChartStep::Category(2)));
    assert!(point.width > 1.0 && series.contains_rect(point) && category.contains_rect(point), "{point:?} {series:?}");
    assert!(series.width > category.width);

    // What is not there yet leaves the rest as it is.
    let hidden = State { is_visible: false, ..State::default() };
    let count = |target: Target| {
        let states = [(target, hidden.clone())].into_iter().collect();
        renderer.animated_frame(&sheet, &states).content.count()
    };
    let everything = count(Target::Chart(id, ChartStep::Series(7)));
    let without_series = count(Target::Chart(id, ChartStep::Series(1)));
    let without_category = count(Target::Chart(id, ChartStep::Category(0)));
    let without_points = count(Target::Chart(id, ChartStep::Points));
    assert!(without_series < everything && without_category < everything, "{without_series} {everything}");
    assert!(without_points < without_series && without_points < without_category);
}

#[test]
fn a_chart_has_the_colors_of_its_own_document_and_what_was_drawn_into_it() {
    use ferroui_openxml::{ct, rel, Relationships};
    const A: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
    let (_, renderer) = renderer();
    let color = |name: &str, value: &str| format!(r#"<a:{name}><a:srgbClr val="{value}"/></a:{name}>"#);
    let accents = ["accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];
    let colors: String =
        ["dk1", "lt1", "dk2", "lt2"].into_iter().chain(accents).map(|name| color(name, "123456")).collect();
    let theme = format!(r#"<a:themeOverride {A}><a:clrScheme name="Other">{colors}</a:clrScheme></a:themeOverride>"#);
    let shapes = format!(
        r#"<c:userShapes xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" {A}>
        <cdr:relSizeAnchor xmlns:cdr="http://schemas.openxmlformats.org/drawingml/2006/chartDrawing">
        <cdr:from><cdr:x>0.5</cdr:x><cdr:y>0.25</cdr:y></cdr:from><cdr:to><cdr:x>1</cdr:x><cdr:y>0.5</cdr:y></cdr:to>
        <cdr:sp><cdr:nvSpPr><cdr:cNvPr id="2" name="Box"/><cdr:cNvSpPr/></cdr:nvSpPr><cdr:spPr>
        <a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF00FF"/></a:solidFill>
        </cdr:spPr></cdr:sp></cdr:relSizeAnchor></c:userShapes>"#
    );
    let series = r#"<c:ser><c:idx val="0"/><c:order val="0"/>
        <c:spPr><a:solidFill xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:schemeClr val="accent1"/></a:solidFill></c:spPr>
        <c:val><c:numLit><c:ptCount val="1"/><c:pt idx="0"><c:v>1</c:v></c:pt></c:numLit></c:val></c:ser>"#;
    let mut presentation = with_shapes(Vec::new());
    presentation.add_part("/ppt/theme/themeOverride1.xml", ct::THEME_OVERRIDE, theme.into_bytes(), None);
    presentation.add_part("/ppt/drawings/drawing1.xml", ct::CHART_DRAWING, shapes.into_bytes(), None);
    let mut related = Relationships::default();
    related.add(rel::THEME_OVERRIDE, "../theme/themeOverride1.xml", false);
    related.add(rel::CHART_DRAWING, "../drawings/drawing1.xml", false);
    let data = CHART.replace("SERIES", series).into_bytes();
    presentation.add_part("/ppt/charts/chart1.xml", ct::CHART, data, Some(related));
    presentation.change_slide(0, |sheet| {
        let id = sheet.relate(rel::CHART, "/ppt/charts/chart1.xml");
        sheet.add_shape(Shape::chart(&id, None, tenths(10, 10, 60, 40)), "Chart");
    });
    let sheet = lay_out(&renderer, &presentation, RenderOptions::default(), None);
    let mut found = Vec::new();
    paints(&renderer.scene(&sheet.shapes[0]), &mut found);
    assert!(found.contains(&("fill", 0x12_3456)), "{found:?}");
    assert_eq!(found.last(), Some(&("fill", 0xFF00FF)));
    // A chart in a slide that says nothing about its ground lets the slide through.
    assert!(!found.contains(&("fill", 0xFFFFFF)), "{found:?}");
    // The next chart has the colors of the slide.
    let space = ferroui_openxml_charts::model::ChartSpace::parse(
        CHART.replace("SERIES", series).as_bytes(),
        ferroui_openxml_charts::Defaults::of_version(None),
    );
    let sample = renderer.draw_chart_sample(
        &sheet.shapes[0].context,
        &space.unwrap(),
        ferroui_geometry::Size::new(300.0, 200.0),
    );
    let mut found = Vec::new();
    sample.parts.iter().for_each(|part| paints(&part.scene, &mut found));
    assert!(!found.contains(&("fill", 0x12_3456)) && !found.contains(&("fill", 0xFFFFFF)), "{found:?}");
}

/// The colors that a scene is painted with, from the back to the front: of fills, of lines and of
/// letters.
fn paints(scene: &ferroui_drawingml::drawing::Scene, out: &mut Vec<(&'static str, u32)>) {
    use ferroui_drawingml::drawing::DrawCommand;
    let of = |kind, brush: &Rc<dyn ferroui_rendering_contracts::media::IBrush>| {
        let color = brush.as_solid_color_brush()?.color();
        Some((kind, u32::from(color.r) << 16 | u32::from(color.g) << 8 | u32::from(color.b)))
    };
    for command in scene.commands() {
        match command {
            DrawCommand::Geometry { brush, pen, .. } => {
                out.extend(brush.as_ref().and_then(|brush| of("fill", brush)));
                out.extend(pen.as_ref().and_then(|pen| of("line", &pen.brush()?)));
            }
            DrawCommand::Glyphs { brush, .. } => out.extend(of("text", brush)),
            DrawCommand::Group(group) => paints(&group.content, out),
            DrawCommand::Image { .. } => out.push(("picture", 0)),
        }
    }
}

#[test]
fn a_sheet_without_colors_has_grays() {
    use ferroui_drawingml::color::DrawingColor;
    use ferroui_drawingml::properties::BlackWhiteMode;
    let (_, renderer) = renderer();
    let filled = |mode: Option<BlackWhiteMode>, line: Option<u32>| {
        let mut shape = Shape::new(Geometry::rectangle(), tenths(10, 10, 20, 10));
        shape.text = Some(Arc::new(TextBody::new("Text")));
        let properties = shape.properties_mut();
        properties.fill = Some(Fill::Solid(DrawingColor::rgb(0xFF0000)));
        properties.line = line.map(|color| {
            let fill = Some(Fill::Solid(DrawingColor::rgb(color)));
            Arc::new(ferroui_drawingml::line::Line { fill, ..Default::default() })
        });
        properties.black_white = mode;
        shape
    };
    let group = {
        let mut inner = filled(None, Some(0xFF));
        inner.id = 40;
        let mut group = Shape::group(vec![Arc::new(inner)], tenths(50, 10, 20, 10));
        group.properties_mut().black_white = Some(BlackWhiteMode::White);
        group
    };
    let shapes = vec![
        filled(None, Some(0x0000FF)),
        filled(None, None),
        filled(Some(BlackWhiteMode::Gray), Some(0xFFFFFF)),
        filled(Some(BlackWhiteMode::Hidden), None),
        filled(Some(BlackWhiteMode::Color), None),
        group,
    ];
    let presentation = with_shapes(shapes);
    let of = |colors: SheetColors| {
        let sheet = lay_out(&renderer, &presentation, RenderOptions { colors, ..RenderOptions::default() }, None);
        let one = |laid: &Rc<LaidShape>| {
            let mut found = Vec::new();
            paints(&renderer.scene(laid), &mut found);
            found
        };
        sheet.shapes.iter().map(one).collect::<Vec<_>>()
    };
    let own = of(SheetColors::Own);
    assert_eq!(own[0][..2], [("fill", 0xFF0000), ("line", 0x0000FF)]);
    let gray = of(SheetColors::Grayscale);
    // The red is light enough for the black text on it.
    assert_eq!(gray[0], [("fill", 0x9D9D9D), ("line", 0), ("text", 0)]);
    assert_eq!(gray[2][..2], [("fill", 0x4C4C4C), ("line", 0xFFFFFF)]);
    assert!(gray[3].is_empty());
    assert_eq!(gray[4], own[4]);
    assert!(gray[5].iter().all(|(_, color)| *color == 0xFFFFFF) && gray[5].len() == 3);
    let plain = of(SheetColors::BlackAndWhite);
    assert_eq!(plain[0], [("fill", 0xFFFFFF), ("line", 0), ("text", 0)]);
    // What only a color can show gets a line.
    assert_eq!(plain[1], plain[0]);
    assert_eq!(plain[2], gray[2]);
}

#[test]
fn a_picture_bullet_of_the_master_is_one_of_its_pictures() {
    use ferroui_drawingml::text::{Bullet, TextBody};
    use ferroui_openxml::rel;
    let (_backend, renderer) = renderer();
    let mut presentation = Presentation::new();
    let mut insert = |data: std::sync::Arc<[u8]>| presentation.add_media(data, "png", "image/png");
    let (picture, other) = (insert(crate::edit::tests::picture()), insert([1, 2, 3].into()));
    presentation.change_sheet(SheetRef::Master(0), |sheet| {
        let blip = ferroui_drawingml::picture::Blip::embedded(sheet.relate(rel::IMAGE, &picture));
        let styles = Arc::make_mut(sheet.text_styles.as_mut().unwrap());
        let level = Arc::make_mut(&mut styles.body).levels[0].get_or_insert_default();
        Arc::make_mut(level).bullet = Some(Bullet::Picture(Box::new(blip)));
    });
    presentation.set_layout(0, 0, 1);
    presentation.change_slide(0, |sheet| {
        // The slide uses the same names for other things.
        for _ in 0..3 {
            sheet.relate(rel::IMAGE, &other);
        }
        let body = sheet.shapes.iter().find(|shape| !shape.placeholder.as_ref().unwrap().kind.is_title()).unwrap().id;
        sheet.change_shape(body, |shape| shape.text = Some(Arc::new(TextBody::new("Point"))));
    });
    let sheet = lay_out(&renderer, &presentation, RenderOptions::default(), None);
    let mut painted = Vec::new();
    sheet.shapes.iter().for_each(|shape| paints(&renderer.scene(shape), &mut painted));
    assert_eq!(painted.iter().filter(|(kind, _)| *kind == "picture").count(), 1, "{painted:?}");
}
