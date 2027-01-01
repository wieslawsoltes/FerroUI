//! Draws metafiles into PNG files, without a window:
//! `cargo run --release -p ferroui-metafile --example metafile_to_png -- out 2 picture.wmf picture.emf`
//! writes `out/picture.wmf.png` and so on, twice as large as the files say.

use ferroui_platform_core::FerroLocator;
use ferroui_render::{Color, Matrix, Renderer};
use ferroui_rendering_contracts::platform::{
    IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl,
};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let (Some(folder), Some(scale)) = (arguments.next(), arguments.next()) else {
        return Err("a folder for the pictures, a scale and metafiles are needed".into());
    };
    let (folder, scale) = (PathBuf::from(folder), scale.parse::<f64>()?);
    let renderer = Renderer::new()?;
    FerroLocator::current_mutable()
        .bind::<dyn IFontManagerImpl>()
        .to_constant(renderer.font_manager().clone())
        .bind::<dyn ITextShaperImpl>()
        .to_constant(renderer.text_shaper().ok_or("no text shaper")?.clone())
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(renderer.render_interface().clone());

    for input in arguments {
        let data = std::fs::read(&input)?;
        let start = Instant::now();
        let Some((scene, size)) = ferroui_metafile::read(&data, &**renderer.render_interface())
        else {
            println!("{input}: not a metafile, or empty");
            continue;
        };
        let pixels = |length: f64| (length * scale).ceil().clamp(1.0, 8192.0) as u32;
        let target = renderer.create_offscreen(pixels(size.width), pixels(size.height));
        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
            canvas.with_transform(Matrix::create_scale(scale, scale), |canvas| {
                scene.draw_to(canvas.raw_context())
            });
        });
        let name = Path::new(&input)
            .file_name()
            .ok_or("a file is needed")?
            .to_string_lossy()
            .into_owned();
        target.save_png(folder.join(name + ".png"))?;
        let commands = scene.count();
        println!(
            "{input}: {:.1} x {:.1}, {commands} commands, {:?}",
            size.width,
            size.height,
            start.elapsed()
        );
    }
    Ok(())
}
