//! A renderer that keeps bitmaps in memory, for the tests and the benchmark of the shared-buffer
//! pattern (docs/c-abi.md, section 21): the platform of an application draws them on the GPU, and
//! these tests run without one. Included by `tests/images_tests.rs` and `benches/call_overhead.rs`.

use ferroui_base::media::imaging::{BitmapEncoderOptions, BitmapInterpolationMode};
use ferroui_base::media::{FillRule, GeometryCombineMode};
use ferroui_base::platform::{
    AlphaFormat, IBitmapImpl, IGeometryImpl, ILockedFramebuffer, IPlatformGraphicsContext, IPlatformRenderInterface,
    IPlatformRenderInterfaceContext, IPlatformRenderInterfaceRegion, IReadableBitmapImpl, IRenderTargetBitmapImpl,
    IStreamGeometryBuilder, IWriteableBitmapImpl, PixelFormat, PixelFormats, SharedBitmapImpl,
};
use ferroui_base::{PixelSize, Point, Rect, Vector};
use std::any::Any;
use std::cell::Cell;
use std::io::{Read, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

struct MemoryBitmap {
    size: PixelSize,
    format: PixelFormat,
    alpha: AlphaFormat,
    stride: i32,
    pixels: Arc<Mutex<Vec<u8>>>,
    version: AtomicI32,
}

impl MemoryBitmap {
    fn new(size: PixelSize, format: PixelFormat, alpha: AlphaFormat) -> Arc<Self> {
        // Rows are padded, so that the stride is not the width of a row.
        let stride = (size.width * format.bits_per_pixel() as i32 + 7) / 8 + 4;
        Arc::new(Self {
            size,
            format,
            alpha,
            stride,
            pixels: Arc::new(Mutex::new(vec![0; (stride * size.height) as usize])),
            version: AtomicI32::new(1),
        })
    }
}

impl IBitmapImpl for MemoryBitmap {
    fn dpi(&self) -> Vector {
        Vector::new(96.0, 96.0)
    }
    fn pixel_size(&self) -> PixelSize {
        self.size
    }
    fn version(&self) -> i32 {
        self.version.load(Ordering::Relaxed)
    }
    fn save(&self, _: &mut dyn Write, _: &BitmapEncoderOptions) -> std::io::Result<()> {
        Ok(())
    }
    fn dispose(&self) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_readable_bitmap(&self) -> Option<&dyn IReadableBitmapImpl> {
        Some(self)
    }
}

impl IReadableBitmapImpl for MemoryBitmap {
    fn format(&self) -> Option<PixelFormat> {
        Some(self.format)
    }
    fn alpha_format(&self) -> Option<AlphaFormat> {
        Some(self.alpha)
    }
    fn lock(&self) -> Rc<dyn ILockedFramebuffer> {
        Rc::new(MemoryFramebuffer {
            size: self.size,
            format: self.format,
            alpha: self.alpha,
            stride: self.stride,
            pixels: self.pixels.clone(),
            disposed: Cell::new(false),
        })
    }
}

impl IWriteableBitmapImpl for MemoryBitmap {}

struct MemoryFramebuffer {
    size: PixelSize,
    format: PixelFormat,
    alpha: AlphaFormat,
    stride: i32,
    pixels: Arc<Mutex<Vec<u8>>>,
    disposed: Cell<bool>,
}

impl ILockedFramebuffer for MemoryFramebuffer {
    fn address(&self) -> *mut u8 {
        self.pixels.lock().unwrap().as_mut_ptr()
    }
    fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
        access(&mut self.pixels.lock().unwrap());
    }
    fn size(&self) -> PixelSize {
        self.size
    }
    fn row_bytes(&self) -> i32 {
        self.stride
    }
    fn dpi(&self) -> Vector {
        Vector::new(96.0, 96.0)
    }
    fn format(&self) -> PixelFormat {
        self.format
    }
    fn alpha_format(&self) -> AlphaFormat {
        self.alpha
    }
    fn dispose(&self) {
        self.disposed.set(true);
    }
}

/// The renderer of the tests: bitmaps in memory; an "encoded" image is two bytes, its width and
/// its height.
pub(crate) struct MemoryRenderer;

impl MemoryRenderer {
    fn decode(stream: &mut dyn Read) -> std::io::Result<Arc<MemoryBitmap>> {
        let mut header = [0u8; 2];
        stream.read_exact(&mut header)?;
        if header[0] == 0 || header[1] == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "an empty image"));
        }
        Ok(MemoryBitmap::new(
            PixelSize::new(i32::from(header[0]), i32::from(header[1])),
            PixelFormats::BGRA8888,
            AlphaFormat::Premul,
        ))
    }
}

impl IPlatformRenderInterface for MemoryRenderer {
    fn create_ellipse_geometry(&self, _: Rect) -> Arc<dyn IGeometryImpl> {
        unimplemented!()
    }
    fn create_line_geometry(&self, _: Point, _: Point) -> Arc<dyn IGeometryImpl> {
        unimplemented!()
    }
    fn create_rectangle_geometry(&self, _: Rect) -> Arc<dyn IGeometryImpl> {
        unimplemented!()
    }
    fn create_stream_geometry_builder(&self, _: Option<&dyn IGeometryImpl>) -> Box<dyn IStreamGeometryBuilder> {
        unimplemented!()
    }
    fn create_geometry_group(&self, _: FillRule, _: &[Arc<dyn IGeometryImpl>]) -> Arc<dyn IGeometryImpl> {
        unimplemented!()
    }
    fn create_combined_geometry(
        &self,
        _: GeometryCombineMode,
        _: Arc<dyn IGeometryImpl>,
        _: Arc<dyn IGeometryImpl>,
    ) -> Arc<dyn IGeometryImpl> {
        unimplemented!()
    }
    fn build_glyph_run_geometry(&self, _: &ferroui_base::media::GlyphRun) -> Arc<dyn IGeometryImpl> {
        unimplemented!()
    }
    fn create_glyph_run(
        &self,
        _: &Rc<ferroui_base::media::GlyphTypeface>,
        _: f64,
        _: &[ferroui_base::media::text_formatting::GlyphInfo],
        _: Point,
    ) -> Arc<dyn ferroui_base::platform::IGlyphRunImpl> {
        unimplemented!()
    }
    fn create_render_target_bitmap(&self, _: PixelSize, _: Vector) -> Arc<dyn IRenderTargetBitmapImpl> {
        unimplemented!()
    }
    fn create_writeable_bitmap(
        &self,
        size: PixelSize,
        _: Vector,
        format: PixelFormat,
        alpha: AlphaFormat,
    ) -> Arc<dyn IWriteableBitmapImpl> {
        MemoryBitmap::new(size, format, alpha)
    }
    fn load_bitmap_from_file(&self, name: &str) -> std::io::Result<Arc<SharedBitmapImpl>> {
        Err(std::io::Error::new(std::io::ErrorKind::NotFound, name.to_owned()))
    }
    fn load_bitmap(&self, stream: &mut dyn Read) -> std::io::Result<Arc<SharedBitmapImpl>> {
        Ok(Self::decode(stream)?)
    }
    fn load_writeable_bitmap_to_width(
        &self,
        stream: &mut dyn Read,
        _: i32,
        _: BitmapInterpolationMode,
    ) -> std::io::Result<Arc<dyn IWriteableBitmapImpl>> {
        Ok(Self::decode(stream)?)
    }
    fn load_writeable_bitmap_to_height(
        &self,
        stream: &mut dyn Read,
        _: i32,
        _: BitmapInterpolationMode,
    ) -> std::io::Result<Arc<dyn IWriteableBitmapImpl>> {
        Ok(Self::decode(stream)?)
    }
    fn load_writeable_bitmap_from_file(&self, name: &str) -> std::io::Result<Arc<dyn IWriteableBitmapImpl>> {
        Err(std::io::Error::new(std::io::ErrorKind::NotFound, name.to_owned()))
    }
    fn load_writeable_bitmap(&self, stream: &mut dyn Read) -> std::io::Result<Arc<dyn IWriteableBitmapImpl>> {
        Ok(Self::decode(stream)?)
    }
    fn load_bitmap_to_width(
        &self,
        stream: &mut dyn Read,
        _: i32,
        _: BitmapInterpolationMode,
    ) -> std::io::Result<Arc<SharedBitmapImpl>> {
        Ok(Self::decode(stream)?)
    }
    fn load_bitmap_to_height(
        &self,
        stream: &mut dyn Read,
        _: i32,
        _: BitmapInterpolationMode,
    ) -> std::io::Result<Arc<SharedBitmapImpl>> {
        Ok(Self::decode(stream)?)
    }
    fn resize_bitmap(&self, _: &dyn IBitmapImpl, _: PixelSize, _: BitmapInterpolationMode) -> Arc<SharedBitmapImpl> {
        unimplemented!()
    }
    fn load_bitmap_from_pixels(
        &self,
        format: PixelFormat,
        alpha: AlphaFormat,
        data: &[u8],
        size: PixelSize,
        _: Vector,
        stride: i32,
    ) -> Arc<SharedBitmapImpl> {
        let bitmap = MemoryBitmap::new(size, format, alpha);
        let row = ((size.width * format.bits_per_pixel() as i32 + 7) / 8) as usize;
        {
            let mut pixels = bitmap.pixels.lock().unwrap();
            for y in 0..size.height as usize {
                let (from, to) = (y * stride as usize, y * bitmap.stride as usize);
                pixels[to..to + row].copy_from_slice(&data[from..from + row]);
            }
        }
        bitmap
    }
    fn create_backend_context(&self, _: Option<Rc<dyn IPlatformGraphicsContext>>) -> Rc<dyn IPlatformRenderInterfaceContext> {
        unimplemented!()
    }
    fn supports_individual_round_rects(&self) -> bool {
        false
    }
    fn default_alpha_format(&self) -> AlphaFormat {
        AlphaFormat::Premul
    }
    fn default_pixel_format(&self) -> PixelFormat {
        PixelFormats::BGRA8888
    }
    fn is_supported_bitmap_pixel_format(&self, format: PixelFormat) -> bool {
        format == PixelFormats::BGRA8888 || format == PixelFormats::RGBA8888
    }
    fn supports_regions(&self) -> bool {
        false
    }
    fn create_region(&self) -> Rc<dyn IPlatformRenderInterfaceRegion> {
        unimplemented!()
    }
}
