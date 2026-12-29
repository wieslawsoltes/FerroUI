//! Raster page output: a page rendered on the GPU at the printer's resolution, in bands that fit
//! the backend's texture limits and a memory budget, read back once per band.
//!
//! A letter page at 600 DPI is 5100 by 6600 pixels (134 MB as RGBA); at 1200 DPI four times that.
//! A band is at most [`RasterLimits::max_texture_size`] pixels on each side (and the backend's
//! offscreen limit) and [`RasterLimits::max_band_bytes`] bytes, and one band target exists at a
//! time, so memory stays bounded whatever the resolution.
//!
//! The bands are drawn by the active backend into offscreen render targets of a backend context
//! made for the graphics device windows render with (the device of a top level's compositor, or
//! the one the platform registers), and read back from their snapshots. Nothing is drawn on the
//! CPU: without a graphics device, or with a backend that cannot read its targets back, a raster
//! page fails with [`PrintError::NoGpuDevice`] or [`PrintError::NotSupported`]. Printers that take
//! PDF get the vector output instead (the PDF writer), which needs no rasterization.

use crate::page_recording::draw_page;
use crate::print_document_source::PrintPage;
use crate::print_job::PrintError;
use crate::print_ticket::{PrintTicket, DIPS_PER_INCH};
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::media::{Colors, DrawingContext, PlatformDrawingContext};
use ferroui_base::platform::{
    AlphaFormat, IPlatformGraphics, IPlatformGraphicsContext, IPlatformRenderInterface,
    IPlatformRenderInterfaceContext, PixelFormat, PixelFormats, SharedBitmapImpl,
};
use ferroui_base::{FerroLocator, LocatorExtensions, Matrix, PixelSize, Vector};
use ferroui_controls::TopLevel;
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
    /// The pixels as BGRA, 8 bits a channel, rows without padding (a top-down device-independent
    /// bitmap of 32 bits).
    pub fn to_bgra(&self) -> Vec<u8> {
        let (width, height) = (self.rect.width as usize, self.rect.height as usize);
        let bgra = self.format == PixelFormats::BGRA8888;
        let mut out = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            let row = &self.pixels[y * self.row_bytes..y * self.row_bytes + width * 4];
            if bgra {
                out.extend_from_slice(row);
            } else {
                for pixel in row.chunks_exact(4) {
                    out.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
                }
            }
        }
        out
    }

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

/// Renders pages to pixels on the GPU: see the module.
#[derive(Clone, Default)]
pub struct PageRasterizer {
    limits: RasterLimits,
    graphics: Option<Arc<dyn IPlatformGraphics>>,
}

impl std::fmt::Debug for PageRasterizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PageRasterizer")
            .field("limits", &self.limits)
            .field("has_graphics", &self.graphics.is_some())
            .finish()
    }
}

impl PageRasterizer {
    /// A rasterizer with the default limits, for the graphics device the platform registers
    /// (`Arc<dyn IPlatformGraphics>` in the locator).
    pub fn new() -> Self {
        Self::default()
    }

    /// A rasterizer with other limits.
    pub fn with_limits(limits: RasterLimits) -> Self {
        Self { limits, graphics: None }
    }

    /// The rasterizer drawing on `graphics`.
    pub fn with_graphics(mut self, graphics: Arc<dyn IPlatformGraphics>) -> Self {
        self.graphics = Some(graphics);
        self
    }

    /// The rasterizer drawing on the graphics device the compositor of `top_level` renders with,
    /// when it has one.
    pub fn for_top_level(mut self, top_level: &TopLevel) -> Self {
        use ferroui_base::platform::IOptionalFeatureProvider;
        use ferroui_base::rendering::composition::Compositor;
        let compositor = top_level
            .platform_impl()
            .and_then(|platform| (&*platform as &dyn IOptionalFeatureProvider).try_get::<Compositor>())
            .or_else(|| FerroLocator::current().get_service::<Compositor>())
            .or_else(Compositor::try_get_default_compositor);
        if let Some(graphics) = compositor.and_then(|compositor| compositor.platform_graphics()) {
            self.graphics = Some(graphics);
        }
        self
    }

    /// The limits of the bands.
    pub fn limits(&self) -> RasterLimits {
        self.limits
    }

    /// The graphics device the pages are drawn on: the one given, else the one the platform
    /// registers.
    fn graphics(&self) -> Option<Arc<dyn IPlatformGraphics>> {
        self.graphics.clone().or_else(|| {
            FerroLocator::current().get_service::<Arc<dyn IPlatformGraphics>>().map(|graphics| (*graphics).clone())
        })
    }

    /// The size of `page` in device pixels at the resolution of `ticket`.
    pub fn page_pixel_size(page: &PrintPage, ticket: &PrintTicket) -> (u32, u32) {
        let x = f64::from(ticket.page_resolution.x.max(1)) / DIPS_PER_INCH;
        let y = f64::from(ticket.page_resolution.y.max(1)) / DIPS_PER_INCH;
        let width = (page.page_size.width * x).ceil().max(0.0);
        let height = (page.page_size.height * y).ceil().max(0.0);
        (width.min(f64::from(u32::MAX)) as u32, height.min(f64::from(u32::MAX)) as u32)
    }

    /// Renders `page` at the resolution of `ticket` on the GPU, band after band, and hands each
    /// band to `sink` while its pixels are read. Stops at the first error of `sink`.
    ///
    /// # Errors
    ///
    /// [`PrintError::NoGpuDevice`] without a graphics device (a headless host), or when the
    /// device is lost; [`PrintError::NotSupported`] when the backend cannot read its render
    /// targets back; the error of `sink`.
    pub fn render_page(
        &self,
        page: &PrintPage,
        ticket: &PrintTicket,
        sink: &mut dyn FnMut(&PageBand<'_>) -> Result<(), PrintError>,
    ) -> Result<(), PrintError> {
        let gpu = GpuTargets::create(self.graphics())?;
        let (width, height) = Self::page_pixel_size(page, ticket);
        let dpi = Vector::new(f64::from(ticket.page_resolution.x.max(1)), f64::from(ticket.page_resolution.y.max(1)));
        let band_page = BandPage { page, ticket, scale: Vector::new(dpi.x / DIPS_PER_INCH, dpi.y / DIPS_PER_INCH) };
        let mut limits = self.limits;
        if let Some(max) = gpu.max_size() {
            let side = max.width.min(max.height).max(1) as u32;
            limits.max_texture_size = limits.max_texture_size.min(side);
        }
        for band in plan_bands(width, height, limits) {
            let snapshot = gpu.draw(&band_page, band);
            read_back(&snapshot, band, sink)?;
        }
        Ok(())
    }
}

/// A page drawn into bands.
struct BandPage<'a> {
    page: &'a PrintPage,
    ticket: &'a PrintTicket,
    /// Device pixels per DIP.
    scale: Vector,
}

/// The offscreen GPU render targets of the active backend: a backend context made for a graphics
/// device, used for the bands of one page.
struct GpuTargets {
    graphics: Rc<dyn IPlatformGraphicsContext>,
    owns_graphics: bool,
    backend: Rc<dyn IPlatformRenderInterfaceContext>,
}

impl GpuTargets {
    /// The targets on `platform`'s device.
    fn create(platform: Option<Arc<dyn IPlatformGraphics>>) -> Result<Self, PrintError> {
        let platform = platform.ok_or(PrintError::NoGpuDevice)?;
        let render_interface = FerroLocator::current()
            .get_service::<dyn IPlatformRenderInterface>()
            .ok_or_else(|| PrintError::NotSupported("no rendering backend is registered".to_string()))?;
        let shared = platform.uses_shared_context();
        let graphics = if shared { platform.get_shared_context() } else { platform.create_context() };
        if graphics.is_lost() {
            if !shared {
                graphics.dispose();
            }
            return Err(PrintError::NoGpuDevice);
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
            return Err(PrintError::NoGpuDevice);
        }
        Ok(Self { graphics, owns_graphics: !shared, backend })
    }

    fn max_size(&self) -> Option<PixelSize> {
        self.backend.max_offscreen_render_target_pixel_size()
    }

    /// Draws `band` of `page` into an offscreen target painted white and returns the snapshot
    /// of the target.
    fn draw(&self, page: &BandPage<'_>, band: BandRect) -> Arc<SharedBitmapImpl> {
        let current = self.graphics.ensure_current();
        let target = self.backend.create_offscreen_render_target(
            PixelSize::new(band.width as i32, band.height as i32),
            page.scale,
            true,
        );
        let mut platform = target.create_drawing_context();
        platform.clear(Colors::WHITE);
        let mut context = DrawingContext::owned(Box::new(PlatformDrawingContext::new(platform)));
        // Offscreen targets draw in device pixels (no implicit DPI scale on the canvas), so scale
        // DIPs by `page.scale` and shift by the band origin in device pixels.
        let offset = context.push_transform(Matrix::new(
            page.scale.x,
            0.0,
            0.0,
            page.scale.y,
            -f64::from(band.x),
            -f64::from(band.y),
        ));
        draw_page(&mut context, page.page, page.ticket);
        context.pop(offset);
        context.dispose();
        let snapshot = match target.as_layer_with_render_context_affinity() {
            Some(affine) if affine.has_render_context_affinity() => affine.create_non_affined_snapshot(),
            _ => target.create_shared_snapshot(),
        };
        drop(target);
        current.dispose();
        snapshot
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
) -> Result<(), PrintError> {
    let unreadable = || PrintError::NotSupported("the GPU backend cannot read its render targets back".to_string());
    let Some(readable) = bitmap.as_readable_bitmap() else {
        return Err(unreadable());
    };
    let framebuffer = readable.lock();
    let row_bytes = framebuffer.row_bytes().max(0) as usize;
    let format = framebuffer.format();
    let alpha_format = framebuffer.alpha_format();
    let mut result = Ok(());
    framebuffer.with_data(&mut |data: &mut [u8]| {
        let needed = row_bytes * band.height as usize;
        if data.len() < needed || row_bytes < band.width as usize * 4 {
            result = Err(unreadable());
            return;
        }
        result = sink(&PageBand { rect: band, row_bytes, format, alpha_format, pixels: &data[..needed] });
    });
    framebuffer.dispose();
    result
}

/// Renders a whole page into an image at `dpi` (print to image) on the GPU, with a
/// [`PageRasterizer::new`] (the graphics device the platform registers); see
/// [`PageRasterizer::render_page_image`].
///
/// # Errors
///
/// As [`PageRasterizer::render_page_image`].
pub fn render_page_image(page: &PrintPage, ticket: &PrintTicket, dpi: f64) -> Result<Bitmap, PrintError> {
    PageRasterizer::new().render_page_image(page, ticket, dpi)
}

impl PageRasterizer {
    /// Renders a whole page into an image at `dpi` (print to image): one offscreen GPU target of
    /// the page size at `dpi`, painted white with the page on it, read back once into a bitmap
    /// (which `Bitmap::save` writes as PNG or JPEG). For previews and image export at moderate
    /// resolutions; printers get bands ([`render_page`](Self::render_page)).
    ///
    /// # Errors
    ///
    /// [`PrintError::NoGpuDevice`] without a graphics device; [`PrintError::NotSupported`] for an
    /// image larger than one target of the backend (use bands) or a backend that cannot read its
    /// targets back.
    pub fn render_page_image(&self, page: &PrintPage, ticket: &PrintTicket, dpi: f64) -> Result<Bitmap, PrintError> {
        let gpu = GpuTargets::create(self.graphics())?;
        let dpi = if dpi.is_finite() && dpi > 0.0 { dpi } else { DIPS_PER_INCH };
        let scale = dpi / DIPS_PER_INCH;
        let width = (page.page_size.width * scale).ceil().clamp(1.0, f64::from(u32::MAX)) as u32;
        let height = (page.page_size.height * scale).ceil().clamp(1.0, f64::from(u32::MAX)) as u32;
        let max_side = gpu
            .max_size()
            .map_or(self.limits.max_texture_size, |max| self.limits.max_texture_size.min(max.width.min(max.height).max(1) as u32));
        if width > max_side || height > max_side || width as usize * height as usize * 4 > self.limits.max_band_bytes {
            return Err(PrintError::NotSupported(format!(
                "a page image of {width} x {height} pixels is larger than one render target; render the page in bands"
            )));
        }
        let band = BandRect { x: 0, y: 0, width, height };
        let band_page = BandPage { page, ticket, scale: Vector::new(scale, scale) };
        let snapshot = gpu.draw(&band_page, band);
        if snapshot.as_readable_bitmap().is_none() {
            return Err(PrintError::NotSupported("the GPU backend cannot read its render targets back".to_string()));
        }
        Ok(Bitmap::from_impl(snapshot))
    }
}
