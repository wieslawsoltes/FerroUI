//! Printed pages drawn on the GPU (#1900): a page of controls is drawn by the page rasterizer of
//! `ferroui-printing` on an offscreen Metal device with the Skia backend (Graphite), as a raster
//! printer or print to image gets it, and compared with the same page drawn by the reference, the
//! Skia raster backend into a render target bitmap. The rasterizer never draws on the CPU; the
//! raster bitmap is the reference only.
//!
//! A machine without a Metal device skips the test and says so: `skipped: no Metal device`.

use crate::{compare, read_pixels, Backend, Pixels};
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, Colors, DrawingContext, FontWeight, IBrush, PlatformDrawingContext};
use ferroui_base::rendering::ImmediateRenderer;
use ferroui_base::threading::CancellationToken;
use ferroui_base::{CornerRadius, PixelSize, Ref, Thickness, Vector};
use ferroui_controls::{AppBuilder, Application, Border, Control, StackPanel, TextBlock};
use ferroui_platform_integration::HarfBuzzApplicationExtensions;
use ferroui_platform_integration::headless::{FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession};
use ferroui_metal::offscreen::OffscreenMetalGraphics;
use ferroui_printing::{
    page_content_transform, PageMediaSize, PageRasterizer, PageResolution, PrintPage, PrintPageRoot, PrintTicket,
};
use ferroui_platform_integration::SkiaApplicationExtensions;
use std::rc::Rc;

/// The share of pixels (in percent) of the page that may differ from the reference by more than
/// the tolerance: the edges of text and of the rounded border, which Graphite and the raster
/// backend anti-alias each in their own way. To be measured on the build Mac and recorded here.
const PAGE_BOUND: f64 = 1.5;

/// The resolution of the test page: two device pixels a DIP.
const DPI: u32 = 192;

fn build_skia_app() -> AppBuilder {
    let options = FerroHeadlessPlatformOptions { use_headless_drawing: false, ..FerroHeadlessPlatformOptions::default() };
    AppBuilder::configure::<Application>().use_harfbuzz().use_skia().use_headless(options)
}

fn brush(color: Color) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(color))
}

/// The content of the page: a title, bars of solid color and a rounded frame, on white.
fn page_content() -> Ref<Control> {
    let panel = StackPanel::new();
    panel.set_orientation(Orientation::Vertical);
    panel.set_spacing(8.0);
    panel.set_margin(Thickness::uniform(12.0));

    let title = TextBlock::new();
    title.set_text(Some("Quarterly revenue"));
    title.set_font_size(18.0);
    title.set_font_weight(FontWeight::SemiBold);
    title.set_foreground(Some(brush(Color::from_rgb(0x20, 0x20, 0x20))));
    panel.children().add(title);

    for (width, color) in [(150.0, Color::from_rgb(0x00, 0x63, 0xB1)), (210.0, Color::from_rgb(0x10, 0x7C, 0x10)), (90.0, Color::from_rgb(0xC5, 0x0F, 0x1F))] {
        let bar = Border::new();
        bar.set_width(width);
        bar.set_height(16.0);
        bar.set_horizontal_alignment(HorizontalAlignment::Left);
        bar.set_background(Some(brush(color)));
        panel.children().add(bar);
    }

    let frame = Border::new();
    frame.set_background(Some(brush(Colors::WHITE)));
    frame.set_border_brush(Some(brush(Color::from_rgb(0x8A, 0x8A, 0x8A))));
    frame.set_border_thickness(Thickness::uniform(2.0));
    frame.set_corner_radius(CornerRadius::uniform(8.0));
    frame.set_child(panel);
    frame.upcast()
}

/// The page and its ticket: 320 by 180 DIPs without margins, at [`DPI`].
fn page() -> (PrintPage, PrintTicket) {
    let mut ticket =
        PrintTicket::new().with_page_media_size(PageMediaSize::custom(320.0, 180.0)).with_page_margins(Thickness::uniform(0.0));
    ticket.page_resolution = PageResolution::uniform(DPI);
    let root = PrintPageRoot::with_content(page_content(), ticket.printable_area().size());
    (PrintPage::for_ticket(root.upcast(), &ticket), ticket)
}

/// The page drawn by the rasterizer on the Metal device, band after band.
fn gpu_page(graphics: std::sync::Arc<OffscreenMetalGraphics>, page: &PrintPage, ticket: &PrintTicket) -> Result<Pixels, String> {
    let (width, height) = PageRasterizer::page_pixel_size(page, ticket);
    let (width, height) = (width as usize, height as usize);
    let mut rgba = vec![0u8; width * height * 4];
    PageRasterizer::new()
        .with_graphics(graphics)
        .render_page(page, ticket, &mut |band| {
            let bgra = band.to_bgra();
            let (x, y, band_width) = (band.rect.x as usize, band.rect.y as usize, band.rect.width as usize);
            for (row, pixels) in bgra.chunks_exact(band_width * 4).enumerate() {
                let start = ((y + row) * width + x) * 4;
                for (column, pixel) in pixels.chunks_exact(4).enumerate() {
                    let at = start + column * 4;
                    rgba[at..at + 4].copy_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
                }
            }
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    Ok(Pixels { width, height, rgba })
}

/// The page drawn by the reference: the Skia raster backend, on white, as the rasterizer draws a
/// band.
fn reference_page(page: &PrintPage, ticket: &PrintTicket) -> Pixels {
    let (width, height) = PageRasterizer::page_pixel_size(page, ticket);
    let backend = Backend::skia();
    let bitmap = backend
        .interface
        .create_render_target_bitmap(PixelSize::new(width as i32, height as i32), Vector::new(f64::from(DPI), f64::from(DPI)));
    let mut platform = bitmap.create_drawing_context();
    platform.clear(Colors::WHITE);
    {
        let mut context = DrawingContext::owned(Box::new(PlatformDrawingContext::new(platform)));
        let clip = context.push_clip(page.content_rect);
        let transform = context.push_transform(page_content_transform(page, ticket));
        ImmediateRenderer::render(&mut context, &page.visual);
        context.pop(transform);
        context.pop(clip);
        context.dispose();
    }
    let pixels = read_pixels(&*bitmap);
    bitmap.dispose();
    pixels
}

/// The pixels that are not white.
fn ink(pixels: &Pixels) -> usize {
    pixels.rgba.chunks_exact(4).filter(|pixel| pixel[..3].iter().any(|channel| *channel < 208)).count()
}

#[test]
fn a_printed_page_is_drawn_on_the_gpu_as_the_reference_draws_it() {
    if OffscreenMetalGraphics::try_new().is_none() {
        println!("skipped: no Metal device");
        return;
    }
    let session = HeadlessUnitTestSession::start_new(build_skia_app);
    let task = session.dispatch_result(
        || {
            let graphics = OffscreenMetalGraphics::try_new().ok_or_else(|| "no Metal device".to_string())?;
            let (page, ticket) = page();
            let gpu = gpu_page(graphics, &page, &ticket)?;
            Ok::<_, String>((gpu, reference_page(&page, &ticket)))
        },
        CancellationToken::none(),
    );
    let result = task.wait().expect("the test was cancelled");
    session.dispose();
    let (gpu, reference) = result.unwrap_or_else(|error| panic!("the page was not drawn on the GPU: {error}"));

    assert_eq!((640, 360), (gpu.width, gpu.height));
    assert_eq!((gpu.width, gpu.height), (reference.width, reference.height));
    let difference = compare(&gpu, &reference);
    println!(
        "A printed page, 320 by 180 DIPs at {DPI} dpi (text, bars, a rounded frame): {:.3} % of the pixels beyond the tolerance, largest difference {}, mean {:.3}; ink: {} (GPU), {} (reference)",
        difference.share,
        difference.largest,
        difference.mean,
        ink(&gpu),
        ink(&reference)
    );
    // The page is drawn, not left white, and it is the page the reference draws.
    assert!(ink(&gpu) > 4000, "the GPU page has {} pixels of ink", ink(&gpu));
    assert!(difference.share < PAGE_BOUND, "{difference:?}");
}
