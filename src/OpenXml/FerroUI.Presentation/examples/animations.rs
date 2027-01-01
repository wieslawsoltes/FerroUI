//! Draws every effect of a class at moments of it, on a contact sheet.
//!
//! `cargo run -p ferroui-presentation --example animations -- entrance out/prefix`

use ferroui_document_text::TextContext;
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::properties::{Geometry, ShapeStyle};
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::transform::EmuRect;
use ferroui_geometry::Matrix;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_platform_core::FerroLocator;
use ferroui_presentation::model::{Presentation, Shape};
use ferroui_presentation::render::{RenderOptions, SlideRenderer};
use ferroui_presentation::show::preview;
use ferroui_presentation::timing::{EffectClass, Preset, Target, Timeline, Trigger};
use ferroui_render::{Color, Renderer};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};

const MOMENTS: [f64; 6] = [0.1, 0.3, 0.5, 0.7, 0.9, 1.0];
const SCALE: f64 = 0.15;
const ROWS: usize = 16;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let (Some(class), Some(prefix)) = (arguments.next(), arguments.next()) else {
        return Err("usage: animations entrance|emphasis|exit|path out/prefix".into());
    };
    let class = match &*class {
        "entrance" => EffectClass::Entrance,
        "emphasis" => EffectClass::Emphasis,
        "exit" => EffectClass::Exit,
        _ => EffectClass::Path,
    };
    let backend = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(backend.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(backend.text_shaper().ok_or("no text")?.clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(backend.render_interface().clone());
    let renderer = SlideRenderer::new(backend.render_interface().clone(), TextContext::new());

    let mut presentation = Presentation::new();
    presentation.set_layout(0, 0, 6);
    let id = presentation.change_slide(0, |sheet| {
        sheet.shapes.clear();
        let unit = EMU_PER_INCH;
        let mut shape = Shape::new(Geometry::of_name("star5"), EmuRect::new(4 * unit, 2 * unit, 5 * unit, 4 * unit));
        shape.style = Some(std::sync::Arc::new(ShapeStyle::new_shape()));
        *shape.text_mut() = TextBody::new("Star");
        sheet.add_shape(shape, "Star")
    });
    let id = id.ok_or("no slide")?;
    let slide = presentation.slide(0);
    let options = RenderOptions::default();
    let sheet = renderer.lay_out(presentation.context(&slide), presentation.slide_size(), options, None);
    let (width, height) = (sheet.size.width * SCALE, sheet.size.height * SCALE);
    let presets: Vec<&Preset> = Preset::all().iter().filter(|preset| preset.class == class).collect();
    for (page, presets) in presets.chunks(ROWS).enumerate() {
        let mut all = Scene::new();
        for (row, preset) in presets.iter().enumerate() {
            let effect = preset.build(&Target::Shape(id), None, Trigger::Click);
            let timeline = Timeline::new(&[effect], Some(&*slide));
            let duration = timeline.steps.first().map_or(0.0, |step| step.duration);
            println!("{page} {row} {} {duration}", preset.name);
            for (column, moment) in MOMENTS.iter().enumerate() {
                let states = preview(&renderer, &sheet, &timeline, 1, duration * moment);
                let scene = renderer.animated_frame(&sheet, &states).whole;
                let place = Matrix::create_scale(SCALE, SCALE)
                    * Matrix::create_translation(column as f64 * (width + 6.0), row as f64 * (height + 6.0));
                all.transformed(&scene, place);
            }
        }
        let size = (MOMENTS.len() as f64 * (width + 6.0), presets.len() as f64 * (height + 6.0));
        let surface = backend.create_offscreen(size.0 as u32, size.1 as u32);
        surface.draw(|canvas| {
            canvas.clear(Color::from_rgb(90, 90, 90));
            all.draw_to(canvas.raw_context());
        });
        surface.save_png(format!("{prefix}{:02}.png", page + 1))?;
    }
    Ok(())
}
