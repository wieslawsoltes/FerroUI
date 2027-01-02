//! Scrolls through worksheets on the compositor and prints what the frames cost, with pictures of
//! the first and the last one:
//!
//! ```sh
//! cargo run --release -p ferroui-spreadsheet-rendering --example scroll -- target/scroll book.xlsx
//! ```

#[path = "../testing/memory.rs"]
mod memory;

use ferroui_compositor::Compositor;
use ferroui_document_text::TextContext;
use ferroui_geometry::Size;
use ferroui_graphics_contracts::platform::imaging::PngBitmapEncoderOptions;
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_platform_core::threading::Dispatcher;
use ferroui_platform_core::FerroLocator;
use ferroui_render::Renderer;
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use ferroui_rendering_contracts::rendering::testing::ManualRenderLoop;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::{CalculationEnvironment, Calculator};
use ferroui_spreadsheet_rendering::{Cache, Colors, DrawingLayer, Overlay, SceneView, SheetScene};
use memory::MemoryWindow;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn show(times: &mut [Duration], what: &str) {
    times.sort_unstable();
    let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize];
    let sum: Duration = times.iter().sum();
    println!("  {what}: mean {:?}, median {:?}, 99 % {:?}, worst {:?}", sum / times.len() as u32, at(0.5), at(0.99), at(1.0));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().unwrap_or_else(|| "target/scroll".into());
    std::fs::create_dir_all(&folder)?;
    let _dispatcher = Dispatcher::unit_test_scope();
    let renderer = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(renderer.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(renderer.text_shaper().ok_or("no shaper")?.clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(renderer.render_interface().clone());
    let render_loop = ManualRenderLoop::new();
    let compositor = Compositor::standalone(render_loop.clone(), None, None);
    let window = Arc::new(MemoryWindow::default());
    let surface: Arc<dyn IPlatformRenderSurface> = window.clone();
    let target = compositor.create_composition_target(Arc::new(move || vec![surface.clone()]));
    let size = Size::new(1600.0, 900.0);
    target.set_scaling(1.0);
    target.set_size(size);
    target.set_is_enabled(true);
    let cache = Rc::new(Cache::new(renderer.render_interface().clone(), TextContext::new().into(), Colors::default()));
    let frame = || {
        Dispatcher::ui_thread().run_jobs(None);
        compositor.commit();
        render_loop.tick();
        Dispatcher::ui_thread().run_jobs(None);
    };
    let picture = |name: String| -> Result<(), Box<dyn std::error::Error>> {
        let (size, pixels) = window.picture();
        let (width, height) = (size.width as u32, size.height as u32);
        let bitmap = renderer.create_bitmap_from_rgba(width, height, width as usize * 4, &pixels)?;
        bitmap.save(&mut std::fs::File::create(&name)?, &PngBitmapEncoderOptions::DEFAULT.into())?;
        println!("  {name}");
        Ok(())
    };
    for file in arguments {
        let (mut workbook, source) = ferroui_spreadsheet_xlsx::read(std::fs::read(&file)?)?;
        let environment = CalculationEnvironment::default();
        Calculator::new().calculate_all(&mut workbook, &environment);
        let stem = Path::new(&file).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let Some(sheet) = workbook.active().map(|sheet| sheet.id) else { continue };
        println!("{file}");
        let mut scene = SheetScene::new(&compositor, cache.clone());
        scene.set_drawings(DrawingLayer::new(&source));
        target.set_root(Some(scene.root()));
        let settings =
            SceneView { size, density: 1.0, zoom: 1.0, scroll: (0, 0), second_scroll: (0, 0), in_first: (false, false) };
        scene.set_view(settings);
        let start = Instant::now();
        scene.set_workbook(&workbook, sheet, &environment);
        scene.set_overlay(Overlay {
            selection: vec![RangeRef::new(CellRef::new(2, 1), CellRef::new(6, 3))],
            active: Some(CellRef::new(2, 1)),
            has_fill_handle: true,
            frames: Vec::new(),
        });
        let work = scene.update();
        println!("  first frame {:?}: {work:?}", start.elapsed());
        window.watch(true);
        let start = Instant::now();
        frame();
        println!("  drawn in {:?}", start.elapsed());
        picture(format!("{folder}/{stem}-first.png"))?;
        window.watch(false);
        for (name, step) in [("wheel", (0, 100)), ("fast", (0, 3_777)), ("sideways", (77, 0))] {
            let (mut update, mut ahead, mut commit, mut tiles) = (Vec::new(), Vec::new(), Vec::new(), 0);
            for index in 0..300_i64 {
                window.watch(index == 299);
                let start = Instant::now();
                scene.set_view(SceneView { scroll: (step.0 * index, step.1 * index), ..settings });
                tiles += scene.update().tiles;
                let updated = Instant::now();
                scene.prefetch(2);
                let fetched = Instant::now();
                frame();
                update.push(updated - start);
                ahead.push(fetched - updated);
                commit.push(fetched.elapsed());
            }
            println!("  {name}: {tiles} tiles recorded in the frames");
            show(&mut update, "update");
            show(&mut ahead, "ahead");
            show(&mut commit, "commit and draw");
            picture(format!("{folder}/{stem}-{name}.png"))?;
        }
    }
    Ok(())
}
