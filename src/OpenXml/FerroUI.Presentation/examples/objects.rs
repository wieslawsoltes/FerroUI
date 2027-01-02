//! Saves the files that are embedded in a presentation, or embeds some.
//!
//! `cargo run --release -p ferroui-presentation --example objects -- deck.pptx folder`
//!
//! `cargo run --release -p ferroui-presentation --example objects -- --new=deck.pptx table.xlsx notes.pdf`
//! makes a presentation with a slide for each file.

use ferroui_document_text::TextContext;
use ferroui_platform_core::FerroLocator;
use ferroui_presentation::edit::Editor;
use ferroui_presentation::model::{ObjectFile, Presentation};
use ferroui_presentation::render::SlideRenderer;
use ferroui_render::Renderer;
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use std::path::Path;
use std::rc::Rc;

fn embed(output: &str, files: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let backend = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(backend.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(backend.text_shaper().ok_or("no shaper")?.clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(backend.render_interface().clone());
    let renderer = SlideRenderer::new(backend.render_interface().clone(), TextContext::new());
    let mut editor = Editor::new(Rc::new(renderer), Presentation::new());
    for file in files {
        let object = ObjectFile::new(file, std::fs::read(file)?);
        editor.new_slide(Some((0, 6)));
        editor.insert_object(&object, None, None).ok_or("the file cannot be embedded")?;
    }
    std::fs::write(output, editor.document().save()?)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match &arguments[..] {
        [output, files @ ..] if output.starts_with("--new=") => embed(&output["--new=".len()..], files),
        [path, folder] => {
            let presentation = Presentation::open(std::fs::read(path)?)?;
            for index in 0..presentation.slide_count() {
                let sheet = presentation.slide(index);
                sheet.visit(&mut |shape| {
                    let Some(about) = shape.object(&sheet) else { return };
                    let file = presentation.object_file(&sheet, shape);
                    let named = file.as_ref().map(|file| format!("{} ({} bytes)", file.name, file.data.len()));
                    println!("{}: {} {}", index + 1, about.program, named.or(about.link).unwrap_or_default());
                    if let Some(file) = file {
                        let target = Path::new(folder).join(format!("{}-{}-{}", index + 1, shape.id, file.name));
                        if let Err(error) = std::fs::write(&target, &file.data) {
                            eprintln!("{}: {error}", target.display());
                        }
                    }
                });
            }
            Ok(())
        }
        _ => Err("the arguments are a presentation and a folder, or --new=deck.pptx and files".into()),
    }
}
