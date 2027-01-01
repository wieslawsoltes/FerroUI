//! Draws the slides of a presentation into PNG files.
//!
//! `cargo run --release -p ferroui-presentation --example render -- deck.pptx out/slide 1280`

use ferroui_document_text::TextContext;
use ferroui_geometry::Matrix;
use ferroui_platform_core::FerroLocator;
use ferroui_presentation::model::Presentation;
use ferroui_presentation::render::{FieldValues, RenderOptions, SlideRenderer};
use ferroui_render::{Color, Renderer};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [path, output, rest @ ..] = &arguments[..] else {
        return Err("the arguments are a presentation, the start of the names of the pictures, and their width".into());
    };
    let width: f64 = rest.first().map_or(Ok(1280.0), |width| width.parse())?;
    let shows_prompts = rest.iter().any(|argument| argument == "--prompts");
    let backend = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(backend.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(backend.text_shaper().ok_or("no shaper")?.clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(backend.render_interface().clone());
    let renderer = SlideRenderer::new(backend.render_interface().clone(), TextContext::new());
    let presentation = if path == "--new" { Presentation::new() } else { Presentation::open(std::fs::read(path)?)? };
    let scale = width / ferroui_openxml::units::emu_to_pixels(presentation.slide_size().0);
    for (index, slide) in presentation.slides().enumerate() {
        let start = Instant::now();
        let fields = FieldValues { number: Some(presentation.first_number() + index as i32), ..FieldValues::default() };
        let options = RenderOptions { fields, shows_prompts };
        let laid = renderer.lay_out(presentation.context(&slide), presentation.slide_size(), options, None);
        let laid_out = start.elapsed();
        let size = ((laid.size.width * scale).round() as u32, (laid.size.height * scale).round() as u32);
        let target = backend.create_offscreen(size.0, size.1);
        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
            let context = canvas.raw_context();
            context.set_transform(Matrix::create_scale(scale, scale));
            renderer.draw_to(&laid, context);
        });
        let drawn = start.elapsed();
        let name = format!("{output}{:02}.png", index + 1);
        target.save_png(&name)?;
        println!("{name}: laid out in {laid_out:?}, drawn in {:?}", drawn - laid_out);
    }
    Ok(())
}
