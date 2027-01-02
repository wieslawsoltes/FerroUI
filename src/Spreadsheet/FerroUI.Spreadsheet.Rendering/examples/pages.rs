//! Draws the printed pages of workbooks into images, to look at them after a change:
//!
//! ```sh
//! cargo run -p ferroui-spreadsheet-rendering --example pages -- target/pages book.xlsx
//! ```

use ferroui_document_text::TextContext;
use ferroui_geometry::Matrix;
use ferroui_platform_core::FerroLocator;
use ferroui_render::{Color, Renderer};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use ferroui_spreadsheet_core::{CalculationEnvironment, Calculator, Visibility};
use ferroui_spreadsheet_rendering::{DrawingLayer, ImmediateCanvas, PageOptions, Pages, PrintedSheet};
use std::path::Path;
use std::rc::Rc;

/// The most pages of a workbook that are drawn.
const MOST: usize = 12;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().unwrap_or_else(|| "target/pages".into());
    std::fs::create_dir_all(&folder)?;
    let renderer = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(renderer.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(renderer.text_shaper().ok_or("no shaper")?.clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(renderer.render_interface().clone());
    let context: Rc<TextContext> = TextContext::new().into();
    for file in arguments {
        let path = Path::new(&file);
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let environment = CalculationEnvironment { path: Some((String::new(), name)), ..CalculationEnvironment::default() };
        let (mut workbook, source) = ferroui_spreadsheet_xlsx::read(std::fs::read(&file)?)?;
        Calculator::new().calculate_all(&mut workbook, &environment);
        let sheets = workbook.sheets().filter(|sheet| sheet.visibility == Visibility::Visible);
        let printed: Vec<PrintedSheet> = sheets.map(|sheet| PrintedSheet::new(sheet.id)).collect();
        let (render, drawings) = (renderer.render_interface().clone(), DrawingLayer::new(&source));
        let start = std::time::Instant::now();
        let pages = Pages::new(render, context.clone(), drawings, workbook, environment, &printed, PageOptions::default());
        println!("{file}: {} pages in {:?}", pages.count(), start.elapsed());
        for index in 0..pages.count().min(MOST) {
            let Some(page) = pages.page(index) else { continue };
            let target = renderer.create_offscreen(page.size.width as u32, page.size.height as u32);
            let start = std::time::Instant::now();
            target.draw(|canvas| {
                canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
                let context = canvas.raw_context();
                let transform = Matrix::IDENTITY * context.transform();
                context.set_transform(transform);
                pages.draw(index, &mut ImmediateCanvas::new(context, &**renderer.render_interface()));
            });
            let name = format!("{folder}/{}-{index}.png", path.file_stem().unwrap_or_default().to_string_lossy());
            println!("{name}: {:?} at {:?} in {:?}", page.content, pages.scale_of(index), start.elapsed());
            target.save_png(&name)?;
        }
    }
    Ok(())
}
