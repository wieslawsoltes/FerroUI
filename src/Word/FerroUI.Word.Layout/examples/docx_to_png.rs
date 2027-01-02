//! Draws the pages of a document into PNG files, without a window:
//! `cargo run --release -p ferroui-word-layout --example docx_to_png -- file.docx out/page [scale] [pages] [view]`.
//! The view is `print`, `web`, `draft`, `read`, `outline` or a number for the levels of an outline.

use ferroui_document_text::TextContext;
use ferroui_platform_core::FerroLocator;
use ferroui_render::{Color, Matrix, Renderer};
use ferroui_rendering_contracts::platform::{
    IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl,
};
use ferroui_word_layout::{Arrangement, Layout, Options, Outlining, PagePainter, PaintOptions};
use std::rc::Rc;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let (Some(input), Some(output)) = (arguments.next(), arguments.next()) else {
        return Err("a document and the start of the names of the pictures are needed".into());
    };
    let scale: f64 = arguments.next().map_or(Ok(1.0), |scale| scale.parse())?;
    let most: usize = arguments
        .next()
        .map_or(Ok(usize::MAX), |pages| pages.parse())?;
    let view = arguments.next();
    let level = view.as_deref().and_then(|view| view.parse().ok());
    let is_outline = level.is_some() || view.as_deref() == Some("outline");
    let options = Options {
        outline: is_outline.then_some(Outlining {
            level,
            first_lines: false,
            plain: false,
        }),
        arrangement: match view.as_deref() {
            _ if is_outline => Arrangement::Web { width: 900.0 },
            Some("web") => Arrangement::Web { width: 900.0 },
            Some("draft") => Arrangement::Draft,
            Some("read") => Arrangement::Read {
                width: 560.0,
                height: 700.0,
            },
            _ => Arrangement::Print,
        },
        ..Options::default()
    };
    let renderer = Renderer::new()?;
    FerroLocator::current_mutable()
        .bind::<dyn IFontManagerImpl>()
        .to_constant(renderer.font_manager().clone())
        .bind::<dyn ITextShaperImpl>()
        .to_constant(renderer.text_shaper().ok_or("no text shaper")?.clone())
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(renderer.render_interface().clone());

    let start = Instant::now();
    let document = ferroui_word_model::docx::read_bytes(std::fs::read(&input)?)?;
    let opened = start.elapsed();
    let start = Instant::now();
    let mut layout = Layout::new(Rc::new(TextContext::new()), &document, options);
    layout.finish();
    let laid_out = start.elapsed();
    let painter = PagePainter::new(renderer.render_interface().clone());
    let options = PaintOptions {
        scale,
        ..PaintOptions::default()
    };
    let start = Instant::now();
    for index in 0..layout.page_count().min(most) {
        layout.ensure_page(index);
        let Some(scene) = layout.paint(index, &painter, options) else {
            continue;
        };
        let (width, height) = layout.page_size(index);
        let target = renderer.create_offscreen(
            (width * scale).round() as u32,
            (height * scale).round() as u32,
        );
        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
            canvas.with_transform(Matrix::create_scale(scale, scale), |canvas| {
                scene.draw_to(canvas.raw_context())
            });
        });
        target.save_png(format!("{output}{}.png", index + 1))?;
    }
    println!(
        "{} pages; read in {opened:.1?}, laid out in {laid_out:.1?}, drawn in {:.1?}",
        layout.page_count(),
        start.elapsed()
    );
    Ok(())
}
