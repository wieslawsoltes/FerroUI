//! Images and the shared-buffer pattern (docs/c-abi.md, section 20; #2069): bitmaps made from
//! pixels, from encoded bytes and empty, locked and written in place, copied, shown by an `Image`
//! and an image brush, and drawn in a render callback.
//!
//! The tests run without the platform of an application, so they install a renderer of their own
//! that keeps bitmaps in memory (as the bitmap tests of the framework do).

use super::support::*;
use crate::*;
use ferroui_base::media::imaging::{BitmapEncoderOptions, BitmapInterpolationMode};
use ferroui_base::media::{DrawingContext, FillRule, GeometryCombineMode, ImageBrush};
use ferroui_base::platform::{
    AlphaFormat, IBitmapImpl, IGeometryImpl, ILockedFramebuffer, IPlatformGraphicsContext, IPlatformRenderInterface,
    IPlatformRenderInterfaceContext, IPlatformRenderInterfaceRegion, IReadableBitmapImpl, IRenderTargetBitmapImpl,
    IStreamGeometryBuilder, IWriteableBitmapImpl, PixelFormat, PixelFormats, SharedBitmapImpl,
};
use ferroui_base::reactive::IDisposable;
use ferroui_base::rendering::composition::drawing::RenderDataDrawingContext;
use ferroui_base::{FerroLocator, PixelSize, Point, Rect, Vector};
use ferroui_controls::Image;
use std::any::Any;
use std::cell::Cell;
use std::ffi::c_void;
use std::io::{Read, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

// ---- a renderer that keeps bitmaps in memory -----------------------------------------------------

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
        let stride = (size.width * format.bits_per_pixel() as i32).div_ceil(8) + 4;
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
struct MemoryRenderer;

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
        let row = (size.width * format.bits_per_pixel() as i32).div_ceil(8) as usize;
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

/// Runs `body` with the renderer of the tests installed, on the UI thread of the tests.
fn with_renderer<R: Send + 'static>(body: impl FnOnce() -> R + Send + 'static) -> R {
    ui(move || {
        let scope: Rc<dyn IDisposable> = FerroLocator::enter_scope();
        let renderer: Rc<dyn IPlatformRenderInterface> = Rc::new(MemoryRenderer);
        FerroLocator::current_mutable().bind::<dyn IPlatformRenderInterface>().to_constant(renderer);
        let result = body();
        scope.dispose();
        result
    })
}

fn empty_buffer() -> FerroBuffer {
    FerroBuffer {
        layout: 0,
        format: 0,
        alpha: 0,
        width: 0,
        height: 0,
        stride: 0,
        data: std::ptr::null_mut(),
        length: 0,
        generation: 0,
    }
}

// ---- the tests -----------------------------------------------------------------------------------

#[test]
fn bitmaps_need_a_renderer() {
    ui(|| {
        assert_eq!(ferro_bitmap_create(4, 4, FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL), 0);
        assert_eq!(ferro_last_error_code(), FERRO_NOT_SUPPORTED, "{}", last_error());
        assert_eq!(ferro_bitmap_native_format(), i64::from(FERRO_NOT_SUPPORTED));
    });
}

#[test]
fn the_buffer_structure_has_the_layout_of_the_header() {
    assert_eq!(std::mem::size_of::<FerroBuffer>(), 48);
    assert_eq!(std::mem::align_of::<FerroBuffer>(), 8);
    assert_eq!(std::mem::offset_of!(FerroBuffer, data), 24);
    assert_eq!(std::mem::offset_of!(FerroBuffer, length), 32);
    assert_eq!(std::mem::offset_of!(FerroBuffer, generation), 40);
}

#[test]
fn a_writeable_bitmap_is_locked_written_in_place_and_released() {
    with_renderer(|| {
        assert_eq!(ferro_bitmap_native_format(), i64::from(FERRO_PIXEL_BGRA8888));
        let bitmap = ferro_bitmap_create(4, 2, FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL);
        assert_ne!(bitmap, 0, "{}", last_error());
        assert_eq!(ferro_bitmap_pixel_width(bitmap), 4);
        assert_eq!(ferro_bitmap_pixel_height(bitmap), 2);
        assert_eq!(ferro_buffer_generation(bitmap), 1);

        let mut buffer = empty_buffer();
        // SAFETY: a pointer to a local.
        let lock = unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_WRITE, &mut buffer) };
        assert!(lock > 0, "{}", last_error());
        assert_eq!(buffer.layout, FERRO_BUFFER_LAYOUT);
        assert_eq!((buffer.format, buffer.alpha), (FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL));
        assert_eq!((buffer.width, buffer.height), (4, 2));
        assert_eq!(buffer.stride, 20, "the stride of the memory, not the width of a row");
        assert_eq!(buffer.length, 40);
        assert_eq!(buffer.generation, 1);
        assert!(!buffer.data.is_null());
        // The same through the fields, for a language that cannot read the structure.
        assert_eq!(ferro_buffer_field(lock, FERRO_BUFFER_FIELD_DATA), buffer.data as usize as i64);
        assert_eq!(ferro_buffer_field(lock, FERRO_BUFFER_FIELD_STRIDE), 20);
        assert_eq!(ferro_buffer_field(lock, FERRO_BUFFER_FIELD_WIDTH), 4);
        assert_eq!(ferro_buffer_field(lock, FERRO_BUFFER_FIELD_HEIGHT), 2);
        assert_eq!(ferro_buffer_field(lock, FERRO_BUFFER_FIELD_FORMAT), i64::from(FERRO_PIXEL_BGRA8888));
        assert_eq!(ferro_buffer_field(lock, FERRO_BUFFER_FIELD_ALPHA), i64::from(FERRO_ALPHA_PREMUL));
        assert_eq!(ferro_buffer_field(lock, FERRO_BUFFER_FIELD_LENGTH), 40);
        assert_eq!(ferro_buffer_field(lock, FERRO_BUFFER_FIELD_GENERATION), 1);
        assert_eq!(ferro_buffer_field(lock, 99), i64::from(FERRO_INVALID_ARGUMENT));
        // One lock at a time.
        // SAFETY: a NULL description is allowed.
        assert_eq!(unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_READ, std::ptr::null_mut()) }, i64::from(FERRO_INVALID_STATE));

        // Written in place: the second pixel of the second row.
        // SAFETY: inside the mapped memory of the lock.
        unsafe {
            let pixel = buffer.data.add(buffer.stride as usize + 4);
            std::ptr::copy_nonoverlapping([1u8, 2, 3, 4].as_ptr(), pixel, 4);
        }
        assert_eq!(ferro_buffer_release(lock), FERRO_OK);
        assert_eq!(ferro_buffer_release(lock), FERRO_NOT_FOUND, "a released lock is gone");
        assert_eq!(ferro_buffer_field(lock, FERRO_BUFFER_FIELD_DATA), i64::from(FERRO_NOT_FOUND));
        assert_eq!(ferro_buffer_generation(bitmap), 2, "a release after a write raises the generation");

        // Read back through a lock for reading, which leaves the generation.
        let mut buffer = empty_buffer();
        // SAFETY: a pointer to a local.
        let lock = unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_READ, &mut buffer) };
        assert!(lock > 0, "{}", last_error());
        assert_eq!(buffer.generation, 2);
        // SAFETY: inside the mapped memory of the lock.
        let pixel = unsafe { std::slice::from_raw_parts(buffer.data.add(buffer.stride as usize + 4), 4) };
        assert_eq!(pixel, [1, 2, 3, 4]);
        assert_eq!(ferro_buffer_release(lock), FERRO_OK);
        assert_eq!(ferro_buffer_generation(bitmap), 2);
        assert_eq!(ferro_release(bitmap), FERRO_OK);
    });
}

#[test]
fn a_lock_keeps_its_bitmap_after_the_handle_is_released() {
    with_renderer(|| {
        let bitmap = ferro_bitmap_create(2, 2, FERRO_PIXEL_RGBA8888, FERRO_ALPHA_UNPREMUL);
        assert_ne!(bitmap, 0, "{}", last_error());
        let mut buffer = empty_buffer();
        // SAFETY: a pointer to a local.
        let lock = unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_READ_WRITE, &mut buffer) };
        assert!(lock > 0, "{}", last_error());
        assert_eq!(buffer.alpha, FERRO_ALPHA_UNPREMUL);
        assert_eq!(ferro_release(bitmap), FERRO_OK);
        assert_eq!(ferro_buffer_generation(bitmap), i64::from(FERRO_BAD_HANDLE));
        // SAFETY: the memory stays mapped until the release.
        unsafe { buffer.data.write(7) };
        assert_eq!(ferro_buffer_release(lock), FERRO_OK);
    });
}

#[test]
fn pixels_are_copied_in_and_out_of_a_rectangle() {
    with_renderer(|| {
        let bitmap = ferro_bitmap_create(4, 4, FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL);
        assert_ne!(bitmap, 0, "{}", last_error());
        let pixels: Vec<u8> = (1..=16).collect();
        // Two pixels wide and two high, rows 8 bytes apart.
        // SAFETY: two rows of 8 bytes.
        let written = unsafe { ferro_buffer_write(bitmap, 1, 1, 2, 2, pixels.as_ptr(), 8) };
        assert_eq!(written, FERRO_OK, "{}", last_error());
        assert_eq!(ferro_buffer_generation(bitmap), 2, "a copy in is a write");
        let mut read = vec![0u8; 16];
        // SAFETY: two rows of 8 bytes.
        let code = unsafe { ferro_buffer_read(bitmap, 1, 1, 2, 2, read.as_mut_ptr(), 8) };
        assert_eq!(code, FERRO_OK, "{}", last_error());
        assert_eq!(read, pixels);
        // The pixel left of the rectangle was not written.
        let mut left = [9u8; 4];
        // SAFETY: one row of 4 bytes.
        assert_eq!(unsafe { ferro_buffer_read(bitmap, 0, 1, 1, 1, left.as_mut_ptr(), 4) }, FERRO_OK);
        assert_eq!(left, [0, 0, 0, 0]);
        // A rectangle outside the bitmap, a stride shorter than a row, no pixels.
        // SAFETY: the calls fail before they read.
        unsafe {
            assert_eq!(ferro_buffer_read(bitmap, 3, 3, 2, 2, read.as_mut_ptr(), 8), FERRO_INVALID_ARGUMENT);
            assert_eq!(ferro_buffer_read(bitmap, 0, 0, 2, 2, read.as_mut_ptr(), 4), FERRO_BUFFER_TOO_SMALL);
            assert_eq!(ferro_buffer_write(bitmap, 0, 0, 1, 1, std::ptr::null(), 4), FERRO_NULL_POINTER);
        }
        // A failed copy leaves no lock behind.
        // SAFETY: a NULL description is allowed.
        let lock = unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_READ, std::ptr::null_mut()) };
        assert!(lock > 0, "{}", last_error());
        assert_eq!(ferro_buffer_release(lock), FERRO_OK);
        assert_eq!(ferro_release(bitmap), FERRO_OK);
    });
}

#[test]
fn a_bitmap_from_pixels_is_a_copy_read_only() {
    with_renderer(|| {
        // Two rows of two RGBA pixels, 12 bytes apart; the last row only has its 8 bytes.
        let pixels: [u8; 20] = [1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0, 9, 10, 11, 12, 13, 14, 15, 16];
        // SAFETY: the rows as described.
        let bitmap = unsafe { ferro_bitmap_from_pixels(2, 2, FERRO_PIXEL_RGBA8888, FERRO_ALPHA_UNPREMUL, pixels.as_ptr(), 12) };
        assert_ne!(bitmap, 0, "{}", last_error());
        let mut read = [0u8; 16];
        // SAFETY: two rows of 8 bytes.
        assert_eq!(unsafe { ferro_buffer_read(bitmap, 0, 0, 2, 2, read.as_mut_ptr(), 8) }, FERRO_OK);
        assert_eq!(read, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
        // SAFETY: a NULL description is allowed.
        let write = unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_WRITE, std::ptr::null_mut()) };
        assert_eq!(write, i64::from(FERRO_NOT_SUPPORTED));
        // A stride shorter than a row, NULL pixels, a size out of range, a format that is not one.
        // SAFETY: the calls fail before they read.
        unsafe {
            assert_eq!(ferro_bitmap_from_pixels(2, 2, FERRO_PIXEL_RGBA8888, 0, pixels.as_ptr(), 4), 0);
            assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT);
            assert_eq!(ferro_bitmap_from_pixels(2, 2, FERRO_PIXEL_RGBA8888, 0, std::ptr::null(), 8), 0);
            assert_eq!(ferro_last_error_code(), FERRO_NULL_POINTER);
        }
        assert_eq!(ferro_bitmap_create(0, 2, FERRO_PIXEL_RGBA8888, 0), 0);
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_bitmap_create(2, 2, 42, 0), 0);
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_bitmap_create(2, 2, FERRO_PIXEL_RGBA8888, 42), 0);
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_release(bitmap), FERRO_OK);
    });
}

#[test]
fn encoded_bytes_decode_into_a_bitmap() {
    with_renderer(|| {
        let encoded = [3u8, 5];
        // SAFETY: two readable bytes.
        let bitmap = unsafe { ferro_bitmap_decode(encoded.as_ptr(), 2, 0) };
        assert_ne!(bitmap, 0, "{}", last_error());
        assert_eq!((ferro_bitmap_pixel_width(bitmap), ferro_bitmap_pixel_height(bitmap)), (3, 5));
        // SAFETY: a NULL description is allowed.
        assert_eq!(unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_WRITE, std::ptr::null_mut()) }, i64::from(FERRO_NOT_SUPPORTED));
        // SAFETY: two readable bytes.
        let writeable = unsafe { ferro_bitmap_decode(encoded.as_ptr(), 2, FERRO_BITMAP_WRITEABLE) };
        assert_ne!(writeable, 0, "{}", last_error());
        // SAFETY: a NULL description is allowed.
        let lock = unsafe { ferro_buffer_lock(writeable, FERRO_BUFFER_WRITE, std::ptr::null_mut()) };
        assert!(lock > 0, "{}", last_error());
        assert_eq!(ferro_buffer_release(lock), FERRO_OK);
        // Bytes that do not decode, no bytes, flags that are not ones.
        let broken = [0u8, 0];
        // SAFETY: the readable bytes given, or a failure before a read.
        unsafe {
            assert_eq!(ferro_bitmap_decode(broken.as_ptr(), 2, 0), 0);
            assert_eq!(ferro_last_error_code(), FERRO_INVALID_VALUE, "{}", last_error());
            assert_eq!(ferro_bitmap_decode(encoded.as_ptr(), 0, 0), 0);
            assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT);
            assert_eq!(ferro_bitmap_decode(std::ptr::null(), 2, 0), 0);
            assert_eq!(ferro_last_error_code(), FERRO_NULL_POINTER);
            assert_eq!(ferro_bitmap_decode(encoded.as_ptr(), 2, 8), 0);
            assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT);
        }
        assert_eq!(ferro_release(bitmap), FERRO_OK);
        assert_eq!(ferro_release(writeable), FERRO_OK);
    });
}

#[test]
fn a_bitmap_is_the_source_of_an_image_and_of_an_image_brush() {
    with_renderer(|| {
        let bitmap = ferro_bitmap_create(8, 4, FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL);
        assert_ne!(bitmap, 0, "{}", last_error());
        let image = create("Image");
        assert_eq!(ferro_set_handle(image, property_id("Source"), bitmap), FERRO_OK, "{}", last_error());
        let control = object_of(image).and_then(|object| object.cast::<Image>()).expect("an image");
        let source = control.source().expect("the image has the bitmap");
        assert_eq!(source.size(), ferroui_base::Size::new(8.0, 4.0));
        let found = source.as_object().map(ferroui_base::FerroObject::to_ref).and_then(handle_of);
        assert_eq!(found, Some(bitmap), "the source is the object of the handle");
        // `handle_of` counted a reference.
        assert_eq!(ferro_release(bitmap), FERRO_OK);

        // What shows the bitmap through a property is told when a write is released.
        static INVALIDATED: AtomicI64 = AtomicI64::new(0);
        let subscription = source
            .as_affects_render()
            .expect("a bitmap affects rendering")
            .invalidated(Rc::new(|| {
                INVALIDATED.fetch_add(1, Ordering::Relaxed);
            }));
        let before = INVALIDATED.load(Ordering::Relaxed);
        // SAFETY: a NULL description is allowed.
        let lock = unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_WRITE, std::ptr::null_mut()) };
        assert_eq!(ferro_buffer_release(lock), FERRO_OK);
        assert_eq!(INVALIDATED.load(Ordering::Relaxed), before + 1);
        // A lock for reading changes nothing.
        // SAFETY: a NULL description is allowed.
        let lock = unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_READ, std::ptr::null_mut()) };
        assert_eq!(ferro_buffer_release(lock), FERRO_OK);
        assert_eq!(INVALIDATED.load(Ordering::Relaxed), before + 1);
        subscription.dispose();

        let brush = create("ImageBrush");
        assert_eq!(ferro_set_handle(brush, property_id("Source"), bitmap), FERRO_OK, "{}", last_error());
        let image_brush = object_of(brush).and_then(|object| object.cast::<ImageBrush>()).expect("an image brush");
        let bitmap_impl = image_brush.source().and_then(|source| source.get_bitmap()).expect("the brush has the bitmap");
        assert_eq!(bitmap_impl.pixel_size(), PixelSize::new(8, 4));

        // A bitmap is no control, nor a text.
        assert_eq!(ferro_set_handle(image, property_id("Width"), bitmap), FERRO_TYPE_MISMATCH);
        drop((control, source, image_brush));
        assert_eq!(ferro_release(brush), FERRO_OK);
        assert_eq!(ferro_release(image), FERRO_OK);
        assert_eq!(ferro_release(bitmap), FERRO_OK);
    });
}

static IMAGE: AtomicU64 = AtomicU64::new(0);
static DRAW_STATUS: AtomicI64 = AtomicI64::new(0);
static BAD_STATUS: AtomicI64 = AtomicI64::new(0);

unsafe extern "C" fn render_image(_data: *mut c_void, object: FerroHandle, context: i64) -> FerroStatus {
    let image = IMAGE.load(Ordering::Relaxed);
    let code = ferro_draw_image(context, image, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 16.0, 8.0, FERRO_INTERPOLATION_NONE);
    DRAW_STATUS.store(i64::from(code), Ordering::Relaxed);
    // An interpolation that is not one; an object that is not an image.
    let bad = ferro_draw_image(context, image, 0.0, 0.0, 2.0, 2.0, 0.0, 0.0, 4.0, 4.0, 9);
    let not_image = ferro_draw_image(context, object, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0, 4.0, 0);
    BAD_STATUS.store(i64::from(bad.max(not_image)), Ordering::Relaxed);
    code
}

#[test]
fn a_render_callback_draws_a_bitmap() {
    with_renderer(|| {
        let bitmap = ferro_bitmap_create(8, 4, FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL);
        assert_ne!(bitmap, 0, "{}", last_error());
        IMAGE.store(bitmap, Ordering::Relaxed);
        let name = "CPicture";
        // SAFETY: a pointer and the length of a Rust string.
        let class = unsafe { ferro_class_register(name.as_ptr().cast(), name.len() as i64, FERRO_BASE_CONTROL) };
        assert!(class > 0, "{}", last_error());
        assert_eq!(ferro_class_on_render(class, Some(render_image)), FERRO_OK);
        let object = ferro_create(class);
        let visual = object_of(object).and_then(|o| o.cast::<ferroui_base::Visual>()).expect("a visual");
        let mut recorder = RenderDataDrawingContext::new(None);
        {
            let mut context = DrawingContext::new(&mut recorder);
            visual.render(&mut context);
        }
        assert_eq!(DRAW_STATUS.load(Ordering::Relaxed), i64::from(FERRO_OK), "{}", last_error());
        assert_eq!(BAD_STATUS.load(Ordering::Relaxed), i64::from(FERRO_TYPE_MISMATCH).max(i64::from(FERRO_INVALID_ARGUMENT)));
        assert!(!recorder.recorded_nothing(), "the bitmap is recorded");
        // Outside a render callback a context is refused.
        assert_eq!(ferro_draw_image(1, bitmap, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0), FERRO_INVALID_STATE);
        // The instance that drew it is invalidated by a write (no failure, nothing left locked).
        // SAFETY: one row of 4 bytes.
        assert_eq!(unsafe { ferro_buffer_write(bitmap, 0, 0, 1, 1, [1u8, 2, 3, 4].as_ptr(), 4) }, FERRO_OK);
        drop(visual);
        assert_eq!(ferro_release(object), FERRO_OK);
        assert_eq!(ferro_release(bitmap), FERRO_OK);
    });
}

#[test]
fn a_buffer_is_checked_before_it_is_locked() {
    with_renderer(|| {
        let button = create("Button");
        // SAFETY: a NULL description is allowed.
        unsafe {
            assert_eq!(ferro_buffer_lock(button, FERRO_BUFFER_READ, std::ptr::null_mut()), i64::from(FERRO_NOT_SUPPORTED));
            assert_eq!(ferro_buffer_lock(button, 0, std::ptr::null_mut()), i64::from(FERRO_INVALID_ARGUMENT));
            assert_eq!(ferro_buffer_lock(0, FERRO_BUFFER_READ, std::ptr::null_mut()), i64::from(FERRO_BAD_HANDLE));
        }
        assert_eq!(ferro_buffer_generation(button), i64::from(FERRO_NOT_SUPPORTED));
        assert_eq!(ferro_buffer_release(0), FERRO_NOT_FOUND);
        assert_eq!(ferro_buffer_release(-5), FERRO_NOT_FOUND);
        assert_eq!(ferro_bitmap_pixel_width(button), i64::from(FERRO_TYPE_MISMATCH));
        assert_eq!(ferro_release(button), FERRO_OK);
    });
}

#[test]
fn bitmaps_and_buffers_are_ui_thread_only() {
    let bitmap = with_renderer(|| ferro_bitmap_create(2, 2, FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL));
    assert_ne!(bitmap, 0);
    std::thread::spawn(move || {
        assert_eq!(ferro_bitmap_create(2, 2, FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL), 0);
        assert_eq!(ferro_last_error_code(), FERRO_WRONG_THREAD);
        // SAFETY: a NULL description is allowed.
        assert_eq!(unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_READ, std::ptr::null_mut()) }, i64::from(FERRO_WRONG_THREAD));
        assert_eq!(ferro_buffer_release(1), FERRO_WRONG_THREAD);
        assert_eq!(ferro_buffer_generation(bitmap), i64::from(FERRO_WRONG_THREAD));
    })
    .join()
    .expect("the thread runs");
    ui(move || assert_eq!(ferro_release(bitmap), FERRO_OK));
}
