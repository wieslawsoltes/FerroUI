//! The bitmaps of .NET, by the rules of `members.rs`. A bitmap belongs to no thread: it is loaded, copied, drawn into and encoded where that is
//! asked for, with the renderer of the application. What shows it needs an object of FerroUI, which is made for it on the UI thread when it is
//! shown first ([`ferro_avalonia_bitmap_shown`]).
//!
//! .NET has a handle of the bitmap and nothing else of it. When it is released the bitmap goes, and stays only where it is shown.

use crate::backend::with_renderer;
use crate::custom_draw::begin_drawing;
use crate::managed_released::ferro_avalonia_release_later;
use ferroui_base::media::imaging::{Bitmap, BitmapEncoderOptions, JpegBitmapEncoderOptions, PngBitmapEncoderOptions, RenderTargetBitmap, WriteableBitmap};
use ferroui_base::media::IImage;
use ferroui_base::platform::{self, AlphaFormat, ILockedFramebuffer, PixelFormat};
use ferroui_base::{refusal, PixelRect, PixelSize, Rect, Vector, Visual};
use ferroui_capi::images::{invalidate_bitmap, issue_bitmap};
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{ferro_is_ui_thread, ferro_post, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_NOT_SUPPORTED, FERRO_TYPE_MISMATCH};
use ferroui_capi_base::{enums, memory, opaque, FerroBasePixelFormat, FerroBasePixelRect, FerroBasePixelSize, FerroBaseSize, FerroBaseVector, FerroSlice};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The bitmap of an object of .NET.
struct ManagedBitmap {
    pixels: Pixels,
    /// The pixels were converted to another format, so nobody can copy them in the one they came in.
    is_transcoded: bool,
    /// The object that shows it, 0 for one that was not shown yet.
    shown: AtomicU64,
}

enum Pixels {
    Fixed(Bitmap),
    Writeable(WriteableBitmap),
    Target(RenderTargetBitmap),
}

impl ManagedBitmap {
    fn new(pixels: Pixels, is_transcoded: bool) -> Self {
        Self { pixels, is_transcoded, shown: AtomicU64::new(0) }
    }

    fn bitmap(&self) -> &Bitmap {
        match &self.pixels {
            Pixels::Fixed(bitmap) => bitmap,
            Pixels::Writeable(bitmap) => bitmap,
            Pixels::Target(bitmap) => bitmap,
        }
    }

    fn target(&self) -> Outcome<&RenderTargetBitmap> {
        match &self.pixels {
            Pixels::Target(target) => Ok(target),
            _ => Err(shim::fault(FERRO_TYPE_MISMATCH, "the bitmap is none to draw into")),
        }
    }

    /// What shows the bitmap draws it again. Any thread.
    fn changed(&self) {
        unsafe extern "C" fn turn(shown: i64) -> i64 {
            invalidate_bitmap(shown as FerroHandle);
            0
        }
        match self.shown.load(Ordering::Acquire) {
            0 => {}
            shown if ferro_is_ui_thread() => invalidate_bitmap(shown),
            // Without a UI thread nothing shows it.
            shown => _ = ferro_post(Some(turn), shown as i64),
        }
    }
}

impl Drop for ManagedBitmap {
    fn drop(&mut self) {
        ferro_avalonia_release_later(*self.shown.get_mut(), 0);
    }
}

fn with<R>(bitmap: FerroHandle, body: impl FnOnce(&ManagedBitmap) -> Outcome<R>) -> Outcome<R> {
    opaque::with::<ManagedBitmap, R>(bitmap, body)
}

/// The handle .NET has for a bitmap of FerroUI.
pub(crate) fn fixed_bitmap(bitmap: Bitmap) -> FerroHandle {
    opaque::insert_value(ManagedBitmap::new(Pixels::Fixed(bitmap), false))
}

/// The bitmap of a handle of .NET, which stays as long as this has it.
pub(crate) fn bitmap_of(bitmap: FerroHandle) -> Option<Bitmap> {
    with(bitmap, |known| Ok(Bitmap::from_ref(known.bitmap().platform_impl()))).ok()
}

/// The handle of .NET for a bitmap FerroUI made, as the frame of a window. The images of the C ABI have handles of their own
/// (`ferroui_capi::images`), which a `Bitmap` of .NET can not be made of.
#[cfg(feature = "headless")]
pub(crate) fn issue_writeable(bitmap: WriteableBitmap) -> FerroHandle {
    opaque::insert_value(ManagedBitmap::new(Pixels::Writeable(bitmap), false))
}

/// [`made_with_size`] for a bitmap whose size nobody asks for yet.
///
/// # Safety
/// `out` can be written.
unsafe fn made(out: *mut FerroHandle, make: impl FnOnce() -> Outcome<(Pixels, bool)>) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made_with_size(out, std::ptr::null_mut(), make) }
}

/// Writes the handle and the size of a new bitmap, which a thread without a renderer gets one for. .NET keeps the size: it never changes, and is
/// asked for with nearly every bitmap.
///
/// # Safety
/// `out` can be written, and `size` too where it is not null.
unsafe fn made_with_size(out: *mut FerroHandle, size: *mut FerroBasePixelSize, make: impl FnOnce() -> Outcome<(Pixels, bool)>) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (out, size) = unsafe { (shim::out(out)?, shim::optional_out(size)) };
        with_renderer();
        let before = refusal::count();
        let (pixels, is_transcoded) = make()?;
        // What was refused leaves no bitmap, which nobody would release: the call says why.
        if !refusal::since(before) {
            let made = ManagedBitmap::new(pixels, is_transcoded);
            if let Some(size) = size {
                size.set(FerroBasePixelSize::from_rust(&made.bitmap().pixel_size()));
            }
            out.set(opaque::insert_value(made));
        }
        Ok(())
    })
}

/// Reads something of a bitmap.
///
/// # Safety
/// `out` can be written.
unsafe fn read<T>(bitmap: FerroHandle, out: *mut T, of: impl FnOnce(&Bitmap) -> T) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(with(bitmap, |known| Ok(of(known.bitmap())))?);
        Ok(())
    })
}

/// What is no picture FerroUI can read.
fn unread(_: std::io::Error) -> shim::Fault {
    shim::fault(FERRO_INVALID_ARGUMENT, "Unable to load bitmap from provided data")
}

/// An encoded picture.
///
/// # Safety
/// `stream` has `stream_count` bytes.
unsafe fn opened(stream: *const u8, stream_count: i64) -> Outcome<(Pixels, bool)> {
    // SAFETY: the caller's.
    let mut bytes = unsafe { shim::slice(stream, stream_count) }?;
    Ok((Pixels::Fixed(Bitmap::from_stream(&mut bytes).map_err(unread)?), false))
}

pub(crate) fn out_of_range(what: &'static str) -> shim::Fault {
    shim::fault(FERRO_INVALID_ARGUMENT, what)
}

/// The bytes a row of pixels has at least.
fn row_of(format: PixelFormat, width: i32) -> i64 {
    (i64::from(width) * i64::from(format.bits_per_pixel()) + 7) / 8
}

/// The pixels of .NET at an address: `size.height` rows `stride` bytes apart.
///
/// # Safety
/// The address has them, for as long as the bytes are used.
unsafe fn pixels_at<'a>(data: isize, format: PixelFormat, size: PixelSize, stride: i32) -> Outcome<&'a [u8]> {
    if size.width <= 0 || size.height <= 0 {
        return Err(out_of_range("Size should be >= (1,1)"));
    }
    if i64::from(stride) < row_of(format, size.width) {
        return Err(out_of_range("The stride is out of range"));
    }
    // SAFETY: the caller's.
    unsafe { shim::slice(data as *const u8, i64::from(stride) * i64::from(size.height)) }
}

// ---- bitmaps ------------------------------------------------------------------------------------

/// A bitmap of an encoded picture. Any thread.
///
/// # Safety
/// `stream` has `stream_count` bytes, `out` and `own_pixel_size` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_new(stream: *const u8, stream_count: i64, out: *mut FerroHandle, own_pixel_size: *mut FerroBasePixelSize) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made_with_size(out, own_pixel_size, || opened(stream, stream_count)) }
}

/// A bitmap of a copy of pixels. Any thread.
///
/// # Safety
/// `data` is the address of `size.height` rows `stride` bytes apart, `out` and `own_pixel_size` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_new_pixels(
    format: FerroBasePixelFormat,
    alpha_format: i32,
    data: isize,
    size: FerroBasePixelSize,
    dpi: FerroBaseVector,
    stride: i32,
    out: *mut FerroHandle,
    own_pixel_size: *mut FerroBasePixelSize,
) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe {
        made_with_size(out, own_pixel_size, || {
            let (format, alpha_format, size) = (format.into_rust()?, enums::alpha_format_from(alpha_format)?, size.into_rust()?);
            let bitmap = Bitmap::from_pixels(format, alpha_format, pixels_at(data, format, size, stride)?, size, dpi.into_rust()?, stride);
            Ok((Pixels::Fixed(bitmap), !platform::render_interface().is_supported_bitmap_pixel_format(format)))
        })
    }
}

/// A bitmap of an encoded picture that has a width, and the height that goes with it. Any thread.
///
/// # Safety
/// `stream` has `stream_count` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_decode_to_width(stream: *const u8, stream_count: i64, width: i32, interpolation_mode: i32, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe {
        made(out, || {
            let mode = enums::bitmap_interpolation_mode_from(interpolation_mode)?;
            Ok((Pixels::Fixed(Bitmap::decode_to_width(&mut shim::slice(stream, stream_count)?, width, mode).map_err(unread)?), false))
        })
    }
}

/// A bitmap of an encoded picture that has a height, and the width that goes with it. Any thread.
///
/// # Safety
/// `stream` has `stream_count` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_decode_to_height(stream: *const u8, stream_count: i64, height: i32, interpolation_mode: i32, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe {
        made(out, || {
            let mode = enums::bitmap_interpolation_mode_from(interpolation_mode)?;
            Ok((Pixels::Fixed(Bitmap::decode_to_height(&mut shim::slice(stream, stream_count)?, height, mode).map_err(unread)?), false))
        })
    }
}

/// The bitmap in another size. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_create_scaled_bitmap(this: FerroHandle, destination_size: FerroBasePixelSize, interpolation_mode: i32, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe {
        made(out, || {
            let (size, mode) = (destination_size.into_rust()?, enums::bitmap_interpolation_mode_from(interpolation_mode)?);
            with(this, |known| Ok((Pixels::Fixed(known.bitmap().create_scaled_bitmap(size, mode)), false)))
        })
    }
}

/// The dots per inch of a bitmap. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_dpi(this: FerroHandle, out: *mut FerroBaseVector) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |bitmap| FerroBaseVector::from_rust(&bitmap.dpi())) }
}

/// The size of a bitmap in units. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_size(this: FerroHandle, out: *mut FerroBaseSize) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |bitmap| FerroBaseSize::from_rust(&bitmap.size())) }
}

/// The size of a bitmap in pixels. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_pixel_size(this: FerroHandle, out: *mut FerroBasePixelSize) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |bitmap| FerroBasePixelSize::from_rust(&bitmap.pixel_size())) }
}

/// The format of the pixels, which a bitmap that can not be read has none of. Any thread.
///
/// # Safety
/// `out` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_format(this: FerroHandle, out: *mut FerroBasePixelFormat, present: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (out, present) = unsafe { (shim::out(out)?, shim::out(present)?) };
        let format = with(this, |known| Ok(if let Pixels::Writeable(bitmap) = &known.pixels { bitmap.format() } else { known.bitmap().format() }))?;
        present.set(format.is_some());
        out.set(FerroBasePixelFormat::from_rust(&format.unwrap_or(PixelFormat::BGRA8888)));
        Ok(())
    })
}

/// How the pixels have their transparency, which a bitmap that can not be read does not say. Any thread.
///
/// # Safety
/// `out` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_alpha_format(this: FerroHandle, out: *mut i32, present: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (out, present) = unsafe { (shim::out(out)?, shim::out(present)?) };
        let format = with(this, |known| Ok(known.bitmap().alpha_format()))?;
        present.set(format.is_some());
        out.set(enums::alpha_format_to(format.unwrap_or(AlphaFormat::Premul)));
        Ok(())
    })
}

/// Encodes a bitmap: as JPEG with a quality, as PNG without one. The bytes are the caller's (`ferro_slice_release`). Any thread.
///
/// # Safety
/// `stream` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_save(this: FerroHandle, has_quality: bool, quality: i32, stream: *mut FerroSlice) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let stream = unsafe { shim::out(stream) }?;
        let options: BitmapEncoderOptions = if has_quality { JpegBitmapEncoderOptions { quality }.into() } else { PngBitmapEncoderOptions::DEFAULT.into() };
        let mut bytes = Vec::new();
        with(this, |known| known.bitmap().save(&mut bytes, &options).map_err(|_| shim::fault(FERRO_NOT_SUPPORTED, "the renderer can not encode the bitmap")))?;
        memory::view(bytes, stream)
    })
}

/// Copies the pixels of a part of a bitmap, of all for an empty one, to an address: rows `stride` bytes apart. Any thread.
///
/// # Safety
/// `buffer` is the address of `buffer_size` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_copy_pixels(this: FerroHandle, source_rect: FerroBasePixelRect, buffer: isize, buffer_size: i32, stride: i32) -> FerroStatus {
    shim::run(|| {
        let rect = source_rect.into_rust()?;
        // SAFETY: the caller's.
        let buffer = unsafe { shim::slice_mut(buffer as *mut u8, i64::from(buffer_size)) }?;
        with(this, |known| {
            let is_writeable = matches!(known.pixels, Pixels::Writeable(_));
            let format = if let Pixels::Writeable(bitmap) = &known.pixels { bitmap.format() } else { known.bitmap().format() };
            let Some(format) = format.filter(|_| is_writeable || !known.is_transcoded) else {
                return Err(shim::fault(FERRO_NOT_SUPPORTED, "CopyPixels is not supported for this bitmap type"));
            };
            let size = known.bitmap().pixel_size();
            let is_all = rect.width <= 0 || rect.height <= 0;
            if rect.x < 0 || rect.y < 0 || is_all && (rect.x, rect.y) != (0, 0) {
                return Err(out_of_range("The source rectangle is out of range"));
            }
            let part = PixelRect::new(rect.x, rect.y, if rect.width <= 0 { size.width } else { rect.width }, if rect.height <= 0 { size.height } else { rect.height });
            if i64::from(part.x) + i64::from(part.width) > i64::from(size.width) || i64::from(part.y) + i64::from(part.height) > i64::from(size.height) {
                return Err(out_of_range("The source rectangle is out of range"));
            }
            if i64::from(stride) < row_of(format, part.width) {
                return Err(out_of_range("The stride is out of range"));
            }
            if i64::from(stride) * i64::from(part.height) > buffer.len() as i64 {
                return Err(out_of_range("The size of the buffer is out of range"));
            }
            match &known.pixels {
                Pixels::Writeable(bitmap) => bitmap.copy_pixels(part, buffer, stride),
                _ => known.bitmap().copy_pixels(part, buffer, stride),
            }
            Ok(())
        })
    })
}

/// Memory of .NET that pixels are copied into.
struct Memory {
    address: *mut u8,
    size: PixelSize,
    row_bytes: i32,
    dpi: Vector,
    format: PixelFormat,
    alpha_format: AlphaFormat,
}

impl ILockedFramebuffer for Memory {
    fn address(&self) -> *mut u8 {
        self.address
    }

    fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
        // SAFETY: .NET says that the memory has these rows, and nobody else uses it through the call.
        access(unsafe { std::slice::from_raw_parts_mut(self.address, self.row_bytes as usize * self.size.height as usize) });
    }

    fn size(&self) -> PixelSize {
        self.size
    }

    fn row_bytes(&self) -> i32 {
        self.row_bytes
    }

    fn dpi(&self) -> Vector {
        self.dpi
    }

    fn format(&self) -> PixelFormat {
        self.format
    }

    fn alpha_format(&self) -> AlphaFormat {
        self.alpha_format
    }

    fn dispose(&self) {}
}

/// Copies the pixels of a bitmap into the memory of a frame buffer, which has a format of its own and room for all of them. A bitmap whose pixels
/// can not be read is drawn into one that can. Any thread.
///
/// # Safety
/// `address` is the address of `size.height` rows of `row_bytes` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_copy_pixels_to(
    this: FerroHandle,
    address: isize,
    size: FerroBasePixelSize,
    row_bytes: i32,
    dpi: FerroBaseVector,
    format: FerroBasePixelFormat,
    alpha_format: i32,
) -> FerroStatus {
    shim::run(|| {
        let (size, format) = (size.into_rust()?, format.into_rust()?);
        let memory = Memory { address: address as *mut u8, size, row_bytes, dpi: dpi.into_rust()?, format, alpha_format: enums::alpha_format_from(alpha_format)? };
        with(this, |known| {
            let bitmap = known.bitmap();
            let own = bitmap.pixel_size();
            if address == 0 || size.width < own.width || size.height < own.height {
                return Err(out_of_range("The size of the buffer is out of range"));
            }
            if i64::from(row_bytes) < row_of(format, own.width) {
                return Err(out_of_range("The size of a row of the buffer is out of range"));
            }
            if bitmap.format().is_some() && bitmap.alpha_format().is_some() {
                bitmap.copy_pixels_to_framebuffer(&memory);
                return Ok(());
            }
            with_renderer();
            let target = RenderTargetBitmap::new(own);
            let mut context = target.create_drawing_context();
            IImage::draw(bitmap, &mut context, Rect::from_size(bitmap.size()), Rect::from_size(target.size()));
            context.dispose();
            target.copy_pixels_to_framebuffer(&memory);
            Ok(())
        })
    })
}

/// The object that shows a bitmap, which a property and a drawing take: the same each time. It goes with the bitmap, and stays where it is shown.
/// `0` for a handle that was released. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_bitmap_shown(bitmap: FerroHandle) -> FerroHandle {
    let shown = with(bitmap, |known| {
        let shown = known.shown.load(Ordering::Acquire);
        if shown != 0 {
            return Ok(shown);
        }
        let made = issue_bitmap(Bitmap::from_ref(known.bitmap().platform_impl()));
        known.shown.store(made, Ordering::Release);
        Ok(made)
    });
    shown.unwrap_or(0)
}

// ---- bitmaps to write into ----------------------------------------------------------------------

/// An empty bitmap to write into, in the formats of the renderer where none are given. Any thread.
///
/// # Safety
/// `out` and `own_pixel_size` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_writeable_bitmap_new(
    size: FerroBasePixelSize,
    dpi: FerroBaseVector,
    has_format: bool,
    format: FerroBasePixelFormat,
    has_alpha_format: bool,
    alpha_format: i32,
    out: *mut FerroHandle,
    own_pixel_size: *mut FerroBasePixelSize,
) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe {
        made_with_size(out, own_pixel_size, || {
            let size = size.into_rust()?;
            if size.width <= 0 || size.height <= 0 {
                return Err(out_of_range("Size should be >= (1,1)"));
            }
            let format = has_format.then(|| format.into_rust()).transpose()?;
            let alpha_format = has_alpha_format.then(|| enums::alpha_format_from(alpha_format)).transpose()?;
            Ok((Pixels::Writeable(WriteableBitmap::new(size, dpi.into_rust()?, format, alpha_format)), false))
        })
    }
}

/// A bitmap to write into with a copy of pixels. Any thread.
///
/// # Safety
/// `data` is the address of `size.height` rows `stride` bytes apart, `out` and `own_pixel_size` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_writeable_bitmap_new_pixels(
    format: FerroBasePixelFormat,
    alpha_format: i32,
    data: isize,
    size: FerroBasePixelSize,
    dpi: FerroBaseVector,
    stride: i32,
    out: *mut FerroHandle,
    own_pixel_size: *mut FerroBasePixelSize,
) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe {
        made_with_size(out, own_pixel_size, || {
            let (format, alpha_format, size) = (format.into_rust()?, enums::alpha_format_from(alpha_format)?, size.into_rust()?);
            let pixels = pixels_at(data, format, size, stride)?;
            Ok((Pixels::Writeable(WriteableBitmap::from_pixels(format, alpha_format, pixels, size, dpi.into_rust()?, stride)), false))
        })
    }
}

/// A bitmap to write into with an encoded picture. Any thread.
///
/// # Safety
/// `stream` has `stream_count` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_writeable_bitmap_decode(stream: *const u8, stream_count: i64, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made(out, || Ok((Pixels::Writeable(WriteableBitmap::decode(&mut shim::slice(stream, stream_count)?).map_err(unread)?), false))) }
}

/// [`ferro_avalonia_bitmap_decode_to_width`] for a bitmap to write into. Any thread.
///
/// # Safety
/// `stream` has `stream_count` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_writeable_bitmap_decode_to_width(stream: *const u8, stream_count: i64, width: i32, interpolation_mode: i32, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe {
        made(out, || {
            let mode = enums::bitmap_interpolation_mode_from(interpolation_mode)?;
            Ok((Pixels::Writeable(WriteableBitmap::decode_to_width(&mut shim::slice(stream, stream_count)?, width, mode).map_err(unread)?), false))
        })
    }
}

/// [`ferro_avalonia_bitmap_decode_to_height`] for a bitmap to write into. Any thread.
///
/// # Safety
/// `stream` has `stream_count` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_writeable_bitmap_decode_to_height(stream: *const u8, stream_count: i64, height: i32, interpolation_mode: i32, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe {
        made(out, || {
            let mode = enums::bitmap_interpolation_mode_from(interpolation_mode)?;
            Ok((Pixels::Writeable(WriteableBitmap::decode_to_height(&mut shim::slice(stream, stream_count)?, height, mode).map_err(unread)?), false))
        })
    }
}

/// The pixels of a bitmap while .NET writes them. They are the bitmap's again when the handle is released, and what shows it draws it then.
struct Locked {
    buffer: Rc<dyn ILockedFramebuffer>,
    bitmap: FerroHandle,
}

impl Drop for Locked {
    fn drop(&mut self) {
        self.buffer.dispose();
        // One that was released in between is not shown by this handle any more.
        let _ = with(self.bitmap, |known| {
            known.changed();
            Ok(())
        });
    }
}

/// Gives out the memory of a bitmap itself, until the handle `on_dispose` is released: on this thread, or on another one, which gives it back to
/// this one. Any thread.
///
/// # Safety
/// All of the results can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_writeable_bitmap_lock(
    this: FerroHandle,
    address: *mut isize,
    size: *mut FerroBasePixelSize,
    row_bytes: *mut i32,
    dpi: *mut FerroBaseVector,
    format: *mut FerroBasePixelFormat,
    alpha_format: *mut i32,
    on_dispose: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for each of them.
        let (address, size, row_bytes, dpi) = unsafe { (shim::out(address)?, shim::out(size)?, shim::out(row_bytes)?, shim::out(dpi)?) };
        // SAFETY: as above.
        let (format, alpha_format, on_dispose) = unsafe { (shim::out(format)?, shim::out(alpha_format)?, shim::out(on_dispose)?) };
        let buffer = with(this, |known| match &known.pixels {
            Pixels::Writeable(bitmap) => Ok(bitmap.lock()),
            _ => Err(shim::fault(FERRO_TYPE_MISMATCH, "the bitmap is none to write into")),
        })?;
        address.set(buffer.address() as isize);
        size.set(FerroBasePixelSize::from_rust(&buffer.size()));
        row_bytes.set(buffer.row_bytes());
        dpi.set(FerroBaseVector::from_rust(&buffer.dpi()));
        format.set(FerroBasePixelFormat::from_rust(&buffer.format()));
        alpha_format.set(enums::alpha_format_to(buffer.alpha_format()));
        on_dispose.set(opaque::insert(Locked { buffer, bitmap: this }));
        Ok(())
    })
}

// ---- bitmaps to draw into -----------------------------------------------------------------------

/// An empty bitmap to draw into. Any thread.
///
/// # Safety
/// `out` and `own_pixel_size` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_render_target_bitmap_new(pixel_size: FerroBasePixelSize, dpi: FerroBaseVector, out: *mut FerroHandle, own_pixel_size: *mut FerroBasePixelSize) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made_with_size(out, own_pixel_size, || Ok((Pixels::Target(RenderTargetBitmap::with_dpi(pixel_size.into_rust()?, dpi.into_rust()?)), false))) }
}

/// Draws a visual into a bitmap. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_render_target_bitmap_render(this: FerroHandle, visual: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let visual = shim::object::<Visual>(visual)?;
        with(this, |known| {
            known.target()?.render(&visual);
            known.changed();
            Ok(())
        })
    })
}

/// Begins to draw into a bitmap, which `clear` empties first: the token of the drawing, until `ferro_avalonia_drawing_end`. The thread that began it
/// draws and ends it.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_render_target_bitmap_create_drawing_context(this: FerroHandle, clear: bool, out: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let context = with(this, |known| Ok(known.target()?.create_drawing_context_with_clear(clear)))?;
        out.set(begin_drawing(context, move || {
            let _ = with(this, |known| {
                known.changed();
                Ok(())
            });
        }));
        Ok(())
    })
}

// ---- icons of windows ---------------------------------------------------------------------------

/// The icon of a window with the picture of an encoded one. Any thread.
///
/// # Safety
/// `stream` has `stream_count` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_window_icon_new(stream: *const u8, stream_count: i64, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made(out, || opened(stream, stream_count)) }
}

/// The icon of a window with the picture of a bitmap, which it keeps when that is released. The platform gets it with the window it is set for. Any
/// thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_window_icon_new_bitmap(bitmap: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made(out, || with(bitmap, |known| Ok((Pixels::Fixed(Bitmap::from_ref(known.bitmap().platform_impl())), known.is_transcoded)))) }
}

/// Encodes the picture of an icon as PNG. The bytes are the caller's (`ferro_slice_release`). Any thread.
///
/// # Safety
/// As [`ferro_avalonia_bitmap_save`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_window_icon_save(this: FerroHandle, stream: *mut FerroSlice) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { ferro_avalonia_bitmap_save(this, false, 0, stream) }
}
