//! Raster page output: a page rendered by the active backend at the printer's resolution, in
//! bands that fit the backend's texture limits and a memory budget, read back once per band.
//!
//! A letter page at 600 DPI is 5100 by 6600 pixels (134 MB as RGBA); at 1200 DPI four times that.
//! A band is at most [`RasterLimits::max_texture_size`] pixels on each side and
//! [`RasterLimits::max_band_bytes`] bytes, and at most two band targets exist at a time, so memory
//! stays bounded whatever the resolution.
//!
//! No rasterizer of the crate draws: the bands are drawn by the active backend, on the GPU into
//! offscreen render targets of its context for the platform's graphics device (the device windows
//! render with), or, where the platform registers no graphics device, into its render target
//! bitmaps (`RenderTargetBitmap`, the path a visual is rendered to a bitmap by).

use crate::page_recording::draw_page;
use crate::print_document_source::PrintPage;
use crate::print_job::PrintError;
use crate::print_ticket::{PrintTicket, DIPS_PER_INCH};
use ferroui_base::media::imaging::{IBitmap, RenderTargetBitmap};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Colors, DrawingContext, IBrush, PlatformDrawingContext};
use ferroui_base::platform::{
    AlphaFormat, IPlatformGraphics, IPlatformGraphicsContext, IPlatformRenderInterface,
    IPlatformRenderInterfaceContext, PixelFormat, PixelFormats, SharedBitmapImpl,
};
use ferroui_base::{FerroLocator, LocatorExtensions, Matrix, PixelSize, Rect, Vector};
use std::rc::Rc;
use std::sync::Arc;

/// The limits of the bands of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RasterLimits {
    /// The largest side of a band, in pixels: the texture limit of the backend.
    pub max_texture_size: u32,
    /// The most bytes of one band (4 bytes a pixel).
    pub max_band_bytes: usize,
}

impl Default for RasterLimits {
    /// 8192 pixels a side (every GPU backend of FerroUI takes it) and 64 MB a band.
    fn default() -> Self {
        Self { max_texture_size: 8192, max_band_bytes: 64 * 1024 * 1024 }
    }
}

/// A band of a page, in device pixels from the top left of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BandRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The bands of a page of `width` by `height` pixels: rows of bands from the top, each row split
/// into columns when the page is wider than a texture.
pub fn plan_bands(width: u32, height: u32, limits: RasterLimits) -> Vec<BandRect> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let max_side = limits.max_texture_size.max(1);
    let column_width = width.min(max_side);
    let rows_by_memory = (limits.max_band_bytes / (column_width as usize * 4)).max(1);
    let band_height = (rows_by_memory.min(max_side as usize) as u32).min(height).max(1);
    let mut bands = Vec::new();
    let mut y = 0;
    while y < height {
        let h = band_height.min(height - y);
        let mut x = 0;
        while x < width {
            let w = column_width.min(width - x);
            bands.push(BandRect { x, y, width: w, height: h });
            x += w;
        }
        y += h;
    }
    bands
}

/// The pixels of one band, as the backend read them back.
pub struct PageBand<'a> {
    /// Where the band is on the page, in device pixels.
    pub rect: BandRect,
    /// The bytes of a row of pixels.
    pub row_bytes: usize,
    pub format: PixelFormat,
    pub alpha_format: AlphaFormat,
    /// `row_bytes` times the height of the band.
    pub pixels: &'a [u8],
}

impl PageBand<'_> {
    /// The pixels as RGB, 8 bits a channel, rows without padding: what a raster printer takes.
    /// The page is painted white before it is drawn, so the pixels are opaque.
    pub fn to_rgb(&self) -> Vec<u8> {
        let (width, height) = (self.rect.width as usize, self.rect.height as usize);
        let bgra = self.format == PixelFormats::BGRA8888;
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            let row = &self.pixels[y * self.row_bytes..y * self.row_bytes + width * 4];
            for pixel in row.chunks_exact(4) {
                let (r, g, b) = if bgra { (pixel[2], pixel[1], pixel[0]) } else { (pixel[0], pixel[1], pixel[2]) };
                rgb.extend_from_slice(&[r, g, b]);
            }
        }
        rgb
    }
}

/// Renders pages to pixels with the active backend: see the module.
#[derive(Clone, Copy, Debug, Default)]
pub struct PageRasterizer {
    limits: RasterLimits,
}

impl PageRasterizer {
    /// A rasterizer with the default limits.
    pub fn new() -> Self {
        Self::default()
    }

    /// A rasterizer with other limits.
    pub fn with_limits(limits: RasterLimits) -> Self {
        Self { limits }
    }

    /// The limits of the bands.
    pub fn limits(&self) -> RasterLimits {
        self.limits
    }

    /// The size of `page` in device pixels at the resolution of `ticket`.
    pub fn page_pixel_size(page: &PrintPage, ticket: &PrintTicket) -> (u32, u32) {
        let x = f64::from(ticket.page_resolution.x.max(1)) / DIPS_PER_INCH;
        let y = f64::from(ticket.page_resolution.y.max(1)) / DIPS_PER_INCH;
        let width = (page.page_size.width * x).ceil().max(0.0);
        let height = (page.page_size.height * y).ceil().max(0.0);
        (width.min(f64::from(u32::MAX)) as u32, height.min(f64::from(u32::MAX)) as u32)
    }

    /// Renders `page` at the resolution of `ticket`, band after band, and hands each band to
    /// `sink` while its pixels are read. Stops at the first error of `sink`.
    ///
    /// The bands are drawn on the GPU, into offscreen render targets of the backend's context
    /// for the platform's graphics device, when the platform has one; otherwise, or when the
    /// backend cannot read such a target back, into the backend's render target bitmaps.
    ///
    /// # Errors
    ///
    /// When the backend cannot read the pixels of its targets back, or `sink` fails.
    pub fn render_page(
        &self,
        page: &PrintPage,
        ticket: &PrintTicket,
        sink: &mut dyn FnMut(&PageBand<'_>) -> Result<(), PrintError>,
    ) -> Result<(), PrintError> {
        let (width, height) = Self::page_pixel_size(page, ticket);
        let dpi = Vector::new(f64::from(ticket.page_resolution.x.max(1)), f64::from(ticket.page_resolution.y.max(1)));
        let band_page = BandPage { page, ticket, scale: Vector::new(dpi.x / DIPS_PER_INCH, dpi.y / DIPS_PER_INCH) };

        if let Some(gpu) = GpuTargets::create() {
            let mut limits = self.limits;
            if let Some(max) = gpu.max_size() {
                let side = max.width.min(max.height).max(1) as u32;
                limits.max_texture_size = limits.max_texture_size.min(side);
            }
            let mut delivered = 0usize;
            let result = gpu.render(&band_page, &plan_bands(width, height, limits), &mut |band| {
                delivered += 1;
                sink(band)
            });
            match result {
                Ok(()) => return Ok(()),
                // A backend whose offscreen targets cannot be read back: the bitmaps take over,
                // unless a band went out already.
                Err(BandFailure::Unreadable) if delivered == 0 => {}
                Err(BandFailure::Unreadable) => {
                    return Err(PrintError::NotSupported("the GPU backend stopped reading its targets back".to_string()));
                }
                Err(BandFailure::Print(error)) => return Err(error),
            }
        }

        match Self::render_bitmaps(&band_page, &plan_bands(width, height, self.limits), dpi, sink) {
            Ok(()) => Ok(()),
            Err(BandFailure::Unreadable) => {
                Err(PrintError::NotSupported("the rendering backend cannot read its bitmaps back".to_string()))
            }
            Err(BandFailure::Print(error)) => Err(error),
        }
    }

    /// Draws the bands into render target bitmaps of the backend.
    fn render_bitmaps(
        page: &BandPage<'_>,
        bands: &[BandRect],
        dpi: Vector,
        sink: &mut dyn FnMut(&PageBand<'_>) -> Result<(), PrintError>,
    ) -> Result<(), BandFailure> {
        let white: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::WHITE));
        // A bitmap is drawn into again for every band of its size. The bands of a row have the
        // height of the row and at most two widths (a full column and the last one), so at most
        // two bitmaps exist at a time; a row of another height drops them.
        let mut bitmaps: Vec<(PixelSize, RenderTargetBitmap)> = Vec::with_capacity(2);
        let result = (|| {
            for &band in bands {
                let size = PixelSize::new(band.width as i32, band.height as i32);
                if !bitmaps.iter().any(|(current, _)| *current == size) {
                    let (kept, dropped): (Vec<_>, Vec<_>) =
                        std::mem::take(&mut bitmaps).into_iter().partition(|(current, _)| current.height == size.height);
                    for (_, old) in dropped {
                        old.dispose();
                    }
                    bitmaps = kept;
                    bitmaps.push((size, RenderTargetBitmap::with_dpi(size, dpi)));
                }
                let (_, target) = bitmaps.iter().find(|(current, _)| *current == size).expect("a band bitmap");

                let mut context = target.create_drawing_context();
                context.fill_rectangle(
                    &white,
                    Rect::new(0.0, 0.0, f64::from(band.width) / page.scale.x, f64::from(band.height) / page.scale.y),
                    0.0,
                );
                page.draw(&mut context, band);
                context.dispose();

                read_back(&IBitmap::platform_impl(target).item(), band, sink)?;
            }
            Ok(())
        })();
        for (_, target) in bitmaps {
            target.dispose();
        }
        result
    }
}

/// Why the bands of a page stopped.
enum BandFailure {
    /// The backend cannot read its target back.
    Unreadable,
    /// The sink failed.
    Print(PrintError),
}

/// A page drawn into bands.
struct BandPage<'a> {
    page: &'a PrintPage,
    ticket: &'a PrintTicket,
    /// Device pixels per DIP.
    scale: Vector,
}

impl BandPage<'_> {
    /// Draws the part of the page in `band` onto a context whose origin is the top left of the
    /// band and whose unit is a DIP.
    fn draw(&self, context: &mut DrawingContext<'_>, band: BandRect) {
        let offset = context.push_transform(Matrix::create_translation(
            -f64::from(band.x) / self.scale.x,
            -f64::from(band.y) / self.scale.y,
        ));
        draw_page(context, self.page, self.ticket);
        context.pop(offset);
    }
}

/// The offscreen GPU render targets of the active backend: a backend context made for the
/// platform's graphics device (what a window renders with), used for the bands of one page.
struct GpuTargets {
    graphics: Rc<dyn IPlatformGraphicsContext>,
    owns_graphics: bool,
    backend: Rc<dyn IPlatformRenderInterfaceContext>,
}

impl GpuTargets {
    /// The targets, when the platform has a graphics device and the backend makes a context
    /// for it.
    fn create() -> Option<Self> {
        let platform = FerroLocator::current().get_service::<Arc<dyn IPlatformGraphics>>()?;
        let render_interface = FerroLocator::current().get_service::<dyn IPlatformRenderInterface>()?;
        let shared = platform.uses_shared_context();
        let graphics = if shared { platform.get_shared_context() } else { platform.create_context() };
        if graphics.is_lost() {
            if !shared {
                graphics.dispose();
            }
            return None;
        }
        let backend = {
            let current = graphics.ensure_current();
            let backend = render_interface.create_backend_context(Some(graphics.clone()));
            current.dispose();
            backend
        };
        if backend.is_lost() {
            backend.dispose();
            if !shared {
                graphics.dispose();
            }
            return None;
        }
        Some(Self { graphics, owns_graphics: !shared, backend })
    }

    fn max_size(&self) -> Option<PixelSize> {
        self.backend.max_offscreen_render_target_pixel_size()
    }

    /// Draws each band into an offscreen target, reads it back once and hands it to `sink`.
    fn render(
        &self,
        page: &BandPage<'_>,
        bands: &[BandRect],
        sink: &mut dyn FnMut(&PageBand<'_>) -> Result<(), PrintError>,
    ) -> Result<(), BandFailure> {
        for &band in bands {
            let current = self.graphics.ensure_current();
            let target = self.backend.create_offscreen_render_target(
                PixelSize::new(band.width as i32, band.height as i32),
                page.scale,
                true,
            );
            let mut platform = target.create_drawing_context();
            platform.clear(Colors::WHITE);
            let mut context = DrawingContext::owned(Box::new(PlatformDrawingContext::new(platform)));
            page.draw(&mut context, band);
            context.dispose();
            let snapshot = match target.as_layer_with_render_context_affinity() {
                Some(affine) if affine.has_render_context_affinity() => affine.create_non_affined_snapshot(),
                _ => target.create_shared_snapshot(),
            };
            drop(target);
            current.dispose();
            read_back(&snapshot, band, sink)?;
        }
        Ok(())
    }
}

impl Drop for GpuTargets {
    fn drop(&mut self) {
        self.backend.dispose();
        if self.owns_graphics {
            self.graphics.dispose();
        }
    }
}

/// Reads the pixels of `bitmap` once and hands them to `sink`.
fn read_back(
    bitmap: &Arc<SharedBitmapImpl>,
    band: BandRect,
    sink: &mut dyn FnMut(&PageBand<'_>) -> Result<(), PrintError>,
) -> Result<(), BandFailure> {
    let Some(readable) = bitmap.as_readable_bitmap() else {
        return Err(BandFailure::Unreadable);
    };
    let framebuffer = readable.lock();
    let row_bytes = framebuffer.row_bytes().max(0) as usize;
    let format = framebuffer.format();
    let alpha_format = framebuffer.alpha_format();
    let mut result = Ok(());
    framebuffer.with_data(&mut |data: &mut [u8]| {
        let needed = row_bytes * band.height as usize;
        if data.len() < needed || row_bytes < band.width as usize * 4 {
            result = Err(BandFailure::Unreadable);
            return;
        }
        result = sink(&PageBand { rect: band, row_bytes, format, alpha_format, pixels: &data[..needed] })
            .map_err(BandFailure::Print);
    });
    framebuffer.dispose();
    result
}

/// Renders a whole page into a bitmap of the active backend at `dpi` (print to image): the page
/// painted white with its content on it. For previews and image export at moderate resolutions;
/// printers get bands ([`PageRasterizer`]).
///
/// The size of the bitmap is the page size at `dpi`, at least one pixel a side.
pub fn render_page_image(page: &PrintPage, ticket: &PrintTicket, dpi: f64) -> RenderTargetBitmap {
    let dpi = if dpi.is_finite() && dpi > 0.0 { dpi } else { DIPS_PER_INCH };
    let scale = dpi / DIPS_PER_INCH;
    let width = (page.page_size.width * scale).ceil().clamp(1.0, f64::from(i32::MAX)) as i32;
    let height = (page.page_size.height * scale).ceil().clamp(1.0, f64::from(i32::MAX)) as i32;
    let bitmap = RenderTargetBitmap::with_dpi(PixelSize::new(width, height), Vector::new(dpi, dpi));
    let white: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::WHITE));
    let mut context = bitmap.create_drawing_context();
    context.fill_rectangle(&white, Rect::from_size(page.page_size), 0.0);
    draw_page(&mut context, page, ticket);
    context.dispose();
    bitmap
}
