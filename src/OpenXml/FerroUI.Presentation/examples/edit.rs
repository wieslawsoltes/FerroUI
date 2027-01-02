//! Makes a presentation with the commands of the editor.
//!
//! `cargo run --release -p ferroui-presentation --example edit -- deck.pptx`

use ferroui_document_text::TextContext;
use ferroui_drawingml::geometry::PresetShape;
use ferroui_drawingml::properties::{Geometry, PresetGeometry};
use ferroui_drawingml::table::{BuiltInStyle, CellRange};
use ferroui_drawingml::transform::EmuRect;
use ferroui_geometry::Point;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_platform_core::FerroLocator;
use ferroui_presentation::edit::{
    Alignment, ConnectorEnd, ConnectorKind, CorrectOptions, Editor, FooterDate, Footers, Selection, TextPlace,
};
use ferroui_presentation::model::{Connection, PlaceholderKind, Presentation, Shape};
use ferroui_presentation::render::{SlideRenderer, SlideTime};
use ferroui_presentation::show::LinkAction;
use ferroui_presentation::transition::TransitionKind;
use ferroui_render::Renderer;
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use std::rc::Rc;

/// Types into the placeholder of a kind, with a new paragraph at each end of a line.
fn fill(editor: &mut Editor, is_kind: impl Fn(PlaceholderKind) -> bool, text: &str) {
    let sheet = editor.sheet();
    let shape = sheet.shapes.iter().find(|shape| shape.placeholder.as_ref().is_some_and(|place| is_kind(place.kind)));
    let Some(shape) = shape.map(|shape| shape.id) else { return };
    editor.edit_shape(TextPlace { shape, cell: None }, true);
    let options = CorrectOptions::default();
    for character in text.chars() {
        match character {
            '\n' => editor.type_paragraph(&options),
            character => editor.type_text(character.encode_utf8(&mut [0; 4]), &options),
        };
    }
}

fn tenths(x: i64, y: i64, width: i64, height: i64) -> EmuRect {
    let unit = EMU_PER_INCH / 10;
    EmuRect::new(x * unit, y * unit, width * unit, height * unit)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("the argument is the file to write")?;
    let backend = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(backend.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(backend.text_shaper().ok_or("no shaper")?.clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(backend.render_interface().clone());
    let renderer = Rc::new(SlideRenderer::new(backend.render_interface().clone(), TextContext::new()));
    let mut editor = Editor::new(renderer, Presentation::new());
    editor.set_now(Some(SlideTime { year: 2027, month: 1, day: 2, hour: 10, minute: 30, second: 0 }));

    fill(&mut editor, PlaceholderKind::is_title, "Made with commands");
    fill(&mut editor, |kind| kind == PlaceholderKind::Subtitle, "No file was harmed");

    editor.new_slide(None);
    fill(&mut editor, PlaceholderKind::is_title, "Text");
    fill(
        &mut editor,
        PlaceholderKind::is_body,
        "The first point - with a dash\nThe 2nd one\nsee www.example.com for more",
    );

    editor.new_slide(Some((0, 5)));
    fill(&mut editor, PlaceholderKind::is_title, "Shapes");
    let mut shapes = Vec::new();
    for (index, name) in ["roundRect", "ellipse", "hexagon"].into_iter().enumerate() {
        let shape = PresetShape::from_name(name).ok_or("no such shape")?;
        let geometry = Geometry::Preset(PresetGeometry { shape, adjusts: Vec::new() });
        let bounds = tenths(15 + 38 * index as i64, 30 + 4 * index as i64, 25, 15);
        let id = editor.insert_shape("Insert Shape", Shape::drawn(geometry, bounds), name).ok_or("no shape")?;
        editor.insert_text(&format!("Step {}", index + 1));
        shapes.push(id);
    }
    editor.select(Selection::shapes(shapes.clone()));
    editor.align_shapes(Alignment::Middle, false);
    // Their sides, as places where a line can be connected.
    for pair in [(shapes[0], 3, shapes[1], 2), (shapes[1], 6, shapes[2], 3)] {
        let end = |shape, site| ConnectorEnd { point: Point::default(), connection: Some(Connection { shape, site }) };
        editor.insert_connector(ConnectorKind::Straight, end(pair.0, pair.1), end(pair.2, pair.3), |_| {});
    }
    editor.select(Selection::shape(shapes[0]));
    editor.set_link(Some(&LinkAction::Slide(0)), Some("Back to the start"), false);

    editor.new_slide(None);
    fill(&mut editor, PlaceholderKind::is_title, "A table");
    editor.select(Selection::default());
    let table = editor.insert_table(4, 3, Some(tenths(20, 25, 90, 25)), BuiltInStyle::DEFAULT).ok_or("no table")?;
    editor.select_cells(table, CellRange::cell(0, 0));
    editor.paste_text("Quarter\tPlan\tResult\nFirst\t10\t12\nSecond\t14\t13\nThird\t18\t21");

    let date = Some(FooterDate::Today("datetime1".into()));
    let footers = Footers { date, has_number: true, footer: Some("Example".into()), not_on_titles: true };
    editor.set_footers(&footers, true);
    editor.change_transition(true, |transition| transition.kind = TransitionKind::Fade { through_black: false });
    editor.add_section(2, "Pictures");
    editor.select_slides(&[1], 1);
    editor.add_comment("Ann", "A", "Is this the right order?");
    std::fs::write(&path, editor.document().save()?)?;
    println!("{path}: {} slides, {} steps to undo", editor.document().slide_count(), {
        let mut steps = 0;
        while editor.undo() {
            steps += 1;
        }
        steps
    });
    Ok(())
}
