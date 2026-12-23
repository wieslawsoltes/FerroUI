//! Raster page output: bands of bounded size, drawn on the GPU into offscreen targets of the backend.

use crate::{
    plan_bands, BandRect, PageMediaSizeName, PageOrientation, PageRasterizer, PageResolution, PrintPage,
    PrintPageRoot, PrintTicket, RasterLimits,
};
use ferroui_base::platform::{IOptionalFeatureProvider, IPlatformGraphics, IPlatformGraphicsContext};
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::rendering::testing::{DrawingLog, MockPlatformRenderInterface};
use ferroui_base::{FerroLocator, Size, Thickness};
use std::any::{Any, TypeId};
use std::rc::Rc;
use std::sync::Arc;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::Border;

/// Every pixel of the page is in exactly one band, and each band keeps to the limits.
fn assert_covers(bands: &[BandRect], width: u32, height: u32, limits: RasterLimits) {
    let area: u64 = bands.iter().map(|band| u64::from(band.width) * u64::from(band.height)).sum();
    assert_eq!(u64::from(width) * u64::from(height), area);
    for band in bands {
        assert!(band.width <= limits.max_texture_size && band.height <= limits.max_texture_size, "{band:?}");
        assert!(band.width as usize * band.height as usize * 4 <= limits.max_band_bytes.max(band.width as usize * 4), "{band:?}");
        assert!(band.x + band.width <= width && band.y + band.height <= height, "{band:?}");
    }
}

#[test]
fn a_letter_page_at_600_dpi_is_three_bands() {
    let ticket = PrintTicket::new().with_page_media_size(PageMediaSizeName::NorthAmericaLetter);
    let (width, height) = ticket.page_pixel_size();
    assert_eq!((5100, 6600), (width, height));
    let limits = RasterLimits::default();
    let bands = plan_bands(width, height, limits);
    assert_covers(&bands, width, height, limits);
    // 64 MB hold 3289 rows of 5100 pixels.
    assert_eq!(vec![3289, 3289, 22], bands.iter().map(|band| band.height).collect::<Vec<_>>());
}

#[test]
fn memory_stays_bounded_for_a_large_page_at_1200_dpi() {
    let mut ticket = PrintTicket::new()
        .with_page_media_size(PageMediaSizeName::IsoA3)
        .with_page_orientation(PageOrientation::Landscape);
    ticket.page_resolution = PageResolution::uniform(1200);
    let (width, height) = ticket.page_pixel_size();
    assert!(width > 19_000 && height > 14_000, "{width} x {height}");
    let limits = RasterLimits::default();
    let bands = plan_bands(width, height, limits);
    assert_covers(&bands, width, height, limits);
    // Wider than a texture: three columns of bands.
    assert_eq!(3, bands.iter().filter(|band| band.y == 0).count());
    let largest = bands.iter().map(|band| band.width as usize * band.height as usize * 4).max().unwrap();
    assert!(largest <= limits.max_band_bytes);
}

#[test]
fn tiny_limits_still_make_progress() {
    let limits = RasterLimits { max_texture_size: 3, max_band_bytes: 1 };
    let bands = plan_bands(7, 2, limits);
    assert_eq!(
        vec![
            BandRect { x: 0, y: 0, width: 3, height: 1 },
            BandRect { x: 3, y: 0, width: 3, height: 1 },
            BandRect { x: 6, y: 0, width: 1, height: 1 },
            BandRect { x: 0, y: 1, width: 3, height: 1 },
            BandRect { x: 3, y: 1, width: 3, height: 1 },
            BandRect { x: 6, y: 1, width: 1, height: 1 },
        ],
        bands
    );
    assert!(plan_bands(0, 10, limits).is_empty());
}

/// A graphics device for the tests: its contexts are never lost and need nothing to be current.
pub(crate) struct TestGraphics;

struct TestGraphicsContext;

impl IOptionalFeatureProvider for TestGraphicsContext {
    fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
        None
    }
}

impl IPlatformGraphicsContext for TestGraphicsContext {
    fn is_lost(&self) -> bool {
        false
    }

    fn ensure_current(&self) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }

    fn dispose(&self) {}

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IPlatformGraphics for TestGraphics {
    fn uses_shared_context(&self) -> bool {
        false
    }

    fn create_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        Rc::new(TestGraphicsContext)
    }

    fn get_shared_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        Rc::new(TestGraphicsContext)
    }
}

/// Registers [`TestGraphics`] as the graphics device of the platform.
pub(crate) fn register_test_graphics() {
    let graphics: Arc<dyn IPlatformGraphics> = Arc::new(TestGraphics);
    FerroLocator::current_mutable().bind::<Arc<dyn IPlatformGraphics>>().to_constant(Rc::new(graphics));
}

fn small_page() -> (PrintPage, PrintTicket) {
    let mut ticket = PrintTicket::new()
        .with_page_media_size(crate::PageMediaSize::custom(96.0, 48.0))
        .with_page_margins(Thickness::uniform(8.0));
    // 2 pixels a DIP.
    ticket.page_resolution = PageResolution::uniform(192);
    let root = PrintPageRoot::with_content(Border::new(), ticket.printable_area().size());
    (PrintPage::for_ticket(root.upcast(), &ticket), ticket)
}

#[test]
fn a_page_is_drawn_band_by_band_into_gpu_targets() {
    let log = DrawingLog::new();
    let render_interface = MockPlatformRenderInterface::new(log.clone());
    let _app = UnitTestApplication::start(TestServices::styled_window().with_render_interface(render_interface.clone()));
    register_test_graphics();
    let (page, ticket) = small_page();
    assert_eq!((192, 96), PageRasterizer::page_pixel_size(&page, &ticket));

    let limits = RasterLimits { max_texture_size: 128, max_band_bytes: 128 * 40 * 4 };
    let bitmaps = render_interface.pixel_bitmap_count();
    let mut bands = Vec::new();
    PageRasterizer::with_limits(limits)
        .render_page(&page, &ticket, &mut |band| {
            assert_eq!(band.row_bytes * band.rect.height as usize, band.pixels.len());
            assert_eq!(band.rect.width as usize * band.rect.height as usize * 3, band.to_rgb().len());
            bands.push(band.rect);
            Ok(())
        })
        .unwrap();
    assert_eq!(plan_bands(192, 96, limits), bands);
    assert!(!log.entries().is_empty(), "the bands are drawn by the backend");
    // No render target bitmap: the bands are offscreen targets of the backend context.
    assert_eq!(bitmaps, render_interface.pixel_bitmap_count());
    assert_eq!(Size::new(80.0, 32.0), page.visual.bounds().size());
}

#[test]
fn without_a_gpu_device_a_raster_page_fails_and_nothing_is_drawn() {
    let log = DrawingLog::new();
    let render_interface = MockPlatformRenderInterface::new(log.clone());
    let _app = UnitTestApplication::start(TestServices::styled_window().with_render_interface(render_interface.clone()));
    let (page, ticket) = small_page();
    let bitmaps = render_interface.pixel_bitmap_count();
    log.take();
    let mut calls = 0;
    let result = PageRasterizer::new().render_page(&page, &ticket, &mut |_| {
        calls += 1;
        Ok(())
    });
    assert_eq!(Err(crate::PrintError::NoGpuDevice), result);
    assert_eq!(0, calls);
    assert_eq!(bitmaps, render_interface.pixel_bitmap_count(), "no bitmap is drawn on the CPU");
    assert!(log.entries().is_empty(), "{:?}", log.entries());

    // A device given to the rasterizer is used.
    let graphics: Arc<dyn IPlatformGraphics> = Arc::new(TestGraphics);
    let result = PageRasterizer::new().with_graphics(graphics).render_page(&page, &ticket, &mut |_| Ok(()));
    assert_eq!(Ok(()), result);
}

#[test]
fn an_error_of_the_sink_stops_the_page() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    register_test_graphics();
    let ticket = PrintTicket::new().with_page_media_size(crate::PageMediaSize::custom(96.0, 96.0));
    let root = PrintPageRoot::with_content(Border::new(), ticket.printable_area().size());
    let page = PrintPage::for_ticket(root.upcast(), &ticket);
    let limits = RasterLimits { max_texture_size: 100, max_band_bytes: 100 * 4 * 10 };
    let mut calls = 0;
    let result = PageRasterizer::with_limits(limits).render_page(&page, &ticket, &mut |_| {
        calls += 1;
        Err(crate::PrintError::Io("full".to_string()))
    });
    assert_eq!(Err(crate::PrintError::Io("full".to_string())), result);
    assert_eq!(1, calls);
}
