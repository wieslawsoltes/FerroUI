//! Draws the worksheets of workbooks into images, to look at them after a change:
//!
//! ```sh
//! cargo run -p ferroui-spreadsheet-rendering --example sheet -- target/sheets book.xlsx
//! ```
//!
//! `ZOOM`, `DENSITY` and `RANGE` (such as `A1:Z50`) are read from the environment.

use ferroui_document_text::TextContext;
use ferroui_geometry::Matrix;
use ferroui_platform_core::FerroLocator;
use ferroui_render::{Color, Renderer};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use ferroui_spreadsheet_core::conditional::Looks;
use ferroui_spreadsheet_core::{Calculator, Environment, RangeRef};
use ferroui_spreadsheet_rendering::{Cache, Colors, ImmediateCanvas, SheetLayout, SheetPainter};
use std::path::Path;

fn number(name: &str) -> Option<f64> {
    std::env::var(name).ok()?.parse().ok()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().unwrap_or_else(|| "target/sheets".into());
    std::fs::create_dir_all(&folder)?;
    let renderer = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(renderer.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(renderer.text_shaper().ok_or("no shaper")?.clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(renderer.render_interface().clone());
    let cache = Cache::new(renderer.render_interface().clone(), TextContext::new().into(), Colors::default());
    let wanted = std::env::var("RANGE").ok().and_then(|range| range.parse::<RangeRef>().ok());
    for file in arguments {
        let workbook = match ferroui_spreadsheet_xlsx::read(std::fs::read(&file)?) {
            Ok((mut workbook, _)) => {
                // Files of other programs may have no results.
                Calculator::new().calculate_all(&mut workbook, &Environment::default());
                workbook
            }
            Err(error) => {
                eprintln!("{file}: {error}");
                continue;
            }
        };
        let stem = Path::new(&file).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        for (index, sheet) in workbook.sheets().enumerate() {
            let scale = cache.scale(&workbook, number("ZOOM").unwrap_or(1.0), number("DENSITY").unwrap_or(1.0));
            let layout = SheetLayout::new(sheet, scale);
            let looks = Looks::new(&workbook, &Environment::default(), sheet.id);
            let range = wanted.or_else(|| {
                let last = layout.cell_at(1400, 1000);
                sheet.cells.used_range().and_then(|used| used.intersection(&RangeRef::new(Default::default(), last)))
            });
            let Some(range) = range.map(|range| RangeRef::new(Default::default(), range.end)) else { continue };
            let [left, top, right, bottom] = layout.pixels(range);
            let (width, height) = ((right - left + 20) as u32, (bottom - top + 20) as u32);
            let target = renderer.create_offscreen(width, height);
            let start = std::time::Instant::now();
            target.draw(|canvas| {
                canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
                let context = canvas.raw_context();
                let pixels = Matrix::create_translation(4.0, 4.0) * Matrix::create_scale(scale.density, scale.density);
                let transform = pixels * context.transform();
                context.set_transform(transform);
                let mut canvas = ImmediateCanvas::new(context, &**renderer.render_interface());
                SheetPainter::new(&cache, &workbook, sheet, &layout, &looks).paint(range, &mut canvas);
            });
            let name = format!("{folder}/{stem}-{index}.png");
            println!("{name}: {} of {} in {:?}", range, sheet.name, start.elapsed());
            target.save_png(&name)?;
        }
    }
    Ok(())
}
