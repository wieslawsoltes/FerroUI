//! Draws every transition between the first two slides of a presentation at a few moments.
//!
//! `cargo run --release -p ferroui-presentation --example transitions -- deck.pptx out/transitions`

use ferroui_document_text::TextContext;
use ferroui_drawingml::drawing::{DrawTarget, ImmediateTarget};
use ferroui_geometry::Matrix;
use ferroui_platform_core::FerroLocator;
use ferroui_presentation::model::Presentation;
use ferroui_presentation::render::{RenderOptions, SlideRenderer};
use ferroui_presentation::transition::{Frame, TransitionKind};
use ferroui_render::{Color, Renderer};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use std::time::Instant;

const MOMENTS: [f64; 5] = [0.15, 0.35, 0.5, 0.7, 0.9];
const WIDTH: f64 = 320.0;
const ROWS: usize = 10;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [path, output] = &arguments[..] else {
        return Err("the arguments are a presentation and the start of the names of the pictures".into());
    };
    let backend = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(backend.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(backend.text_shaper().ok_or("no shaper")?.clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(backend.render_interface().clone());
    let renderer = SlideRenderer::new(backend.render_interface().clone(), TextContext::new());
    let presentation = Presentation::open(std::fs::read(path)?)?;
    let mut slides = presentation.slides().map(|slide| {
        let context = presentation.context(&slide);
        renderer.lay_out(context, presentation.slide_size(), RenderOptions::default(), None)
    });
    let (Some(one), Some(two)) = (slides.next(), slides.next()) else { return Err("two slides are needed".into()) };
    let (size, scale) = (one.size, WIDTH / one.size.width);
    let frames = [renderer.frame(&one), renderer.frame(&two)];
    let flat = frames.clone().map(|frame| {
        let flatten = |scene| renderer.flatten(scene, size, scale * 2.0);
        Frame { background: flatten(&frame.background), content: flatten(&frame.content), whole: flatten(&frame.whole) }
    });
    let kinds: Vec<TransitionKind> = TransitionKind::all().iter().map(|variants| variants[0]).collect();
    let height = size.height * scale;
    for (page, kinds) in kinds.chunks(ROWS).enumerate() {
        let target =
            backend.create_offscreen((WIDTH as u32 + 4) * MOMENTS.len() as u32, (height as u32 + 4) * ROWS as u32);
        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(0x40, 0x80, 0x40));
            let mut target = ImmediateTarget::new(canvas.raw_context());
            for (row, kind) in kinds.iter().enumerate() {
                let start = Instant::now();
                let [from, to] = if kind.is_in_pieces() { &flat } else { &frames };
                for (column, progress) in MOMENTS.into_iter().enumerate() {
                    let scene = kind.draw(&**backend.render_interface(), size, from, to, progress);
                    let (x, y) = (column as f64 * (WIDTH + 4.0), row as f64 * (height + 4.0));
                    target.push_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(x, y));
                    scene.draw(&mut target);
                    target.pop();
                }
                println!("{}: {:?} for a frame", kind.name(), start.elapsed() / MOMENTS.len() as u32);
            }
        });
        target.save_png(format!("{output}{:02}.png", page + 1))?;
    }
    Ok(())
}
