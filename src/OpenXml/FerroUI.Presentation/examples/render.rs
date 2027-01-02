//! Draws the slides of a presentation into PNG files.
//!
//! `cargo run --release -p ferroui-presentation --example render -- deck.pptx out/slide 1280`
//!
//! `--slide=3` draws only one slide. `--gray` and `--black-and-white` draw the slides as they are printed without colors.
//!
//! `--new` in place of the file draws a new presentation, and `--design=Horizon` one in a design, with
//! a slide for each layout.

use ferroui_document_text::TextContext;
use ferroui_drawingml::text::TextBody;
use ferroui_geometry::Matrix;
use ferroui_platform_core::FerroLocator;
use ferroui_presentation::model::{Design, Presentation};
use ferroui_presentation::render::{FieldValues, RenderOptions, SheetColors, SlideRenderer};
use ferroui_render::{Color, Renderer};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use std::time::Instant;

fn in_design(name: &str) -> Option<Presentation> {
    let mut presentation = Design::all().iter().find(|design| design.name == name)?.build();
    for layout in 1..presentation.layout_count(0) {
        presentation.insert_slide(layout, 0, layout);
    }
    let text = "The first point of this slide\nAnother one, which is longer than the line it starts on, so it goes on\nThe end";
    for index in 0..presentation.slide_count() {
        let slide = presentation.slide(index);
        let layout = presentation.layout_of(&slide).and_then(|(master, layout)| presentation.layout(master, layout));
        let name = layout.map(|layout| layout.name.clone()).unwrap_or_default();
        presentation.change_slide(index, |sheet| {
            for shape in &mut sheet.shapes {
                let is_title = shape.placeholder.as_ref().is_some_and(|place| place.kind.is_title());
                let text = TextBody::new(if is_title { &name } else { text });
                std::sync::Arc::make_mut(shape).text = Some(std::sync::Arc::new(text));
            }
        });
    }
    Some(presentation)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [path, output, rest @ ..] = &arguments[..] else {
        return Err("the arguments are a presentation, the start of the names of the pictures, and their width".into());
    };
    let width: f64 = rest.first().map_or(Ok(1280.0), |width| width.parse())?;
    let has = |name: &str| rest.iter().any(|argument| argument == name);
    let shows_prompts = has("--prompts");
    let only = rest.iter().find_map(|argument| argument.strip_prefix("--slide=")?.parse::<usize>().ok());
    let colors = match (has("--gray"), has("--black-and-white")) {
        (true, _) => SheetColors::Grayscale,
        (_, true) => SheetColors::BlackAndWhite,
        _ => SheetColors::Own,
    };
    let backend = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(backend.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(backend.text_shaper().ok_or("no shaper")?.clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(backend.render_interface().clone());
    let renderer = SlideRenderer::new(backend.render_interface().clone(), TextContext::new());
    let presentation = match path.strip_prefix("--design=") {
        Some(name) => in_design(name).ok_or("no such design")?,
        None if path == "--new" => Presentation::new(),
        None => Presentation::open(std::fs::read(path)?)?,
    };
    let scale = width / ferroui_openxml::units::emu_to_pixels(presentation.slide_size().0);
    let is_wanted = |index: usize| only.is_none_or(|only| index + 1 == only);
    for (index, slide) in presentation.slides().enumerate().filter(|(index, _)| is_wanted(*index)) {
        let start = Instant::now();
        let fields = FieldValues { number: Some(presentation.first_number() + index as i32), ..FieldValues::default() };
        let options = RenderOptions { fields, shows_prompts, colors };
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
