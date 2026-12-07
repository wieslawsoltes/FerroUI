//! Raster page output: bands of bounded size, drawn by the backend's render target bitmaps.

use crate::{
    plan_bands, BandRect, PageMediaSizeName, PageOrientation, PageRasterizer, PageResolution, PrintPage,
    PrintPageRoot, PrintTicket, RasterLimits,
};
use ferroui_base::rendering::testing::{DrawingLog, MockPlatformRenderInterface};
use ferroui_base::{Size, Thickness};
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

#[test]
fn a_page_is_drawn_band_by_band_into_render_target_bitmaps() {
    let log = DrawingLog::new();
    let render_interface = MockPlatformRenderInterface::new(log.clone());
    let _app = UnitTestApplication::start(TestServices::styled_window().with_render_interface(render_interface.clone()));
    let mut ticket = PrintTicket::new()
        .with_page_media_size(crate::PageMediaSize::custom(96.0, 48.0))
        .with_page_margins(Thickness::uniform(8.0));
    // 2 pixels a DIP.
    ticket.page_resolution = PageResolution::uniform(192);
    let root = PrintPageRoot::with_content(Border::new(), ticket.printable_area().size());
    let page = PrintPage::for_ticket(root.upcast(), &ticket);
    assert_eq!((192, 96), PageRasterizer::page_pixel_size(&page, &ticket));

    let limits = RasterLimits { max_texture_size: 128, max_band_bytes: 128 * 40 * 4 };
    let before = render_interface.pixel_bitmap_count();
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
    // Bands of the same size share a bitmap: 128x40, 64x40, 128x16, 64x16.
    assert_eq!(4, render_interface.pixel_bitmap_count() - before);
    assert!(!log.entries().is_empty(), "the bands are drawn by the backend");
    assert_eq!(Size::new(80.0, 32.0), page.visual.bounds().size());
}

#[test]
fn an_error_of_the_sink_stops_the_page() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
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
