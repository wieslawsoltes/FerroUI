//! The bitmaps of .NET, by the rules of `members.rs`. A bitmap belongs to no thread: it is loaded, copied, drawn into and encoded where that is
//! asked for, with the renderer of the application. What shows it needs an object of FerroUI, which is made for it on the UI thread when it is
//! shown first ([`ferro_avalonia_bitmap_shown`]).
//!
//! .NET has a handle of the bitmap and nothing else of it. When it is released the bitmap goes, and stays only where it is shown.

use crate::custom_draw::begin_drawing;
use crate::managed_owned::has_pixels;
use crate::managed_released::ferro_avalonia_release_later;
use ferroui_base::media::imaging::{Bitmap, BitmapEncoderOptions, JpegBitmapEncoderOptions, PngBitmapEncoderOptions, RenderTargetBitmap, WriteableBitmap};
use ferroui_base::media::IImage;
use ferroui_base::platform::{self, AlphaFormat, HeldPixels, ILockedFramebuffer, PixelFormat, PixelPlace};
use ferroui_base::{refusal, PixelRect, PixelSize, Rect, Vector, Visual};
use ferroui_capi::images::{invalidate_bitmap, issue_bitmap};
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{ferro_is_ui_thread, ferro_post, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_NOT_SUPPORTED, FERRO_TYPE_MISMATCH};
use ferroui_capi_base::{enums, memory, opaque, FerroBasePixelFormat, FerroBasePixelRect, FerroBasePixelSize, FerroBaseSize, FerroBaseVector, FerroSlice};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

/// The bitmap of an object of .NET.
struct ManagedBitmap {
    pixels: Pixels,
    /// The pixels were converted to another format, so nobody can copy them in the one they came in.
    is_transcoded: bool,
    /// The object that shows it, 0 for one that was not shown yet.
    shown: AtomicU64,
    /// Where .NET locks the pixels itself.
    place: OnceLock<&'static PixelPlace>,
}

enum Pixels {
    Fixed(Bitmap),
    /// With the bytes the collector of .NET is told of ([`told`]).
    Writeable(WriteableBitmap, i64),
    Target(RenderTargetBitmap),
}

/// The bytes of a new bitmap from which on the collector of .NET is told of them. Smaller ones are not worth the time it takes for each.
const LARGE: i64 = 1 << 16;

/// The bytes the collector of .NET is told of for a bitmap to write into that was made with a size and a format: those of the official packages, which have the
/// pixels twice where the renderer does not know the format. 0 for a small one.
fn told(bitmap: &WriteableBitmap, size: PixelSize, format: Option<PixelFormat>) -> i64 {
    // No format has more than 8 bytes for a pixel, and nearly every bitmap of a program is a small one.
    if i64::from(size.width) * i64::from(size.height) < LARGE / 8 {
        return 0;
    }
    let of_pixel = |format: Option<PixelFormat>| format.map_or(4, |format| (i64::from(format.bits_per_pixel()) + 7) / 8);
    let of_all = |row: i64| row.saturating_mul(i64::from(size.height));
    let width = i64::from(size.width);
    if of_all(width * of_pixel(format).max(4)) < LARGE {
        return 0;
    }
    let (own, shown) = (bitmap.format(), Bitmap::format(bitmap));
    let own = if own == shown { 0 } else { of_all((width * of_pixel(own) + 3) / 4 * 4) };
    of_all(width * of_pixel(shown)).saturating_add(own)
}

impl ManagedBitmap {
    fn new(pixels: Pixels, is_transcoded: bool) -> Self {
        if let Pixels::Writeable(_, bytes @ 1..) = pixels {
            has_pixels(bytes);
        }
        Self { pixels, is_transcoded, shown: AtomicU64::new(0), place: OnceLock::new() }
    }

    fn bitmap(&self) -> &Bitmap {
        match &self.pixels {
            Pixels::Fixed(bitmap) => bitmap,
            Pixels::Writeable(bitmap, _) => bitmap,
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
        if let Some(place) = self.place.get() {
            // Who has the pixels has them until it gives them back.
            place.release(|| Box::new(Bitmap::from_ref(self.bitmap().platform_impl())));
        }
        ferro_avalonia_release_later(*self.shown.get_mut(), 0);
        if let Pixels::Writeable(_, bytes @ 1..) = self.pixels {
            has_pixels(-bytes);
        }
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
    opaque::insert_value(ManagedBitmap::new(Pixels::Writeable(bitmap, 0), false))
}

/// [`made_with_size`] for a bitmap whose size nobody asks for yet.
///
/// # Safety
/// `out` can be written.
unsafe fn made(out: *mut FerroHandle, make: impl FnOnce() -> Outcome<(Pixels, bool)>) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made_with_size(out, std::ptr::null_mut(), make) }
}

/// Writes the handle and the size of a new bitmap whose picture says how large it is ([`has_size`] is for the others). .NET keeps the size: it never changes, and
/// is asked for with nearly every bitmap.
///
/// # Safety
/// `out` can be written, and `size` too where it is not null.
unsafe fn made_with_size(out: *mut FerroHandle, size: *mut FerroBasePixelSize, make: impl FnOnce() -> Outcome<(Pixels, bool)>) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (out, size) = unsafe { (shim::out(out)?, shim::optional_out(size)) };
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

/// Writes the size of a bitmap that is made with it: every renderer makes the size it is asked for, and .NET has it without a look at the bitmap.
///
/// # Safety
/// `size` is null or can be written.
unsafe fn has_size(size: *mut FerroBasePixelSize, asked: PixelSize) {
    // SAFETY: the caller's.
    if let Some(size) = unsafe { shim::optional_out(size) } {
        size.set(FerroBasePixelSize::from_rust(&asked));
    }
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
        made(out, || {
            let (format, alpha_format, size) = (format.into_rust()?, enums::alpha_format_from(alpha_format)?, size.into_rust()?);
            has_size(own_pixel_size, size);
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
        let format = with(this, |known| Ok(if let Pixels::Writeable(bitmap, _) = &known.pixels { bitmap.format() } else { known.bitmap().format() }))?;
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
            let is_writeable = matches!(known.pixels, Pixels::Writeable(..));
            let format = if let Pixels::Writeable(bitmap, _) = &known.pixels { bitmap.format() } else { known.bitmap().format() };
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
                Pixels::Writeable(bitmap, _) => bitmap.copy_pixels(part, buffer, stride),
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
        made(out, || {
            let size = size.into_rust()?;
            if size.width <= 0 || size.height <= 0 {
                return Err(out_of_range("Size should be >= (1,1)"));
            }
            has_size(own_pixel_size, size);
            let format = has_format.then(|| format.into_rust()).transpose()?;
            let alpha_format = has_alpha_format.then(|| enums::alpha_format_from(alpha_format)).transpose()?;
            let bitmap = WriteableBitmap::new(size, dpi.into_rust()?, format, alpha_format);
            let bytes = told(&bitmap, size, format);
            Ok((Pixels::Writeable(bitmap, bytes), false))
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
        made(out, || {
            let (format, alpha_format, size) = (format.into_rust()?, enums::alpha_format_from(alpha_format)?, size.into_rust()?);
            let pixels = pixels_at(data, format, size, stride)?;
            has_size(own_pixel_size, size);
            let bitmap = WriteableBitmap::from_pixels(format, alpha_format, pixels, size, dpi.into_rust()?, stride);
            let bytes = told(&bitmap, size, Some(format));
            Ok((Pixels::Writeable(bitmap, bytes), false))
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
    unsafe { made(out, || Ok((Pixels::Writeable(WriteableBitmap::decode(&mut shim::slice(stream, stream_count)?).map_err(unread)?, 0), false))) }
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
            Ok((Pixels::Writeable(WriteableBitmap::decode_to_width(&mut shim::slice(stream, stream_count)?, width, mode).map_err(unread)?, 0), false))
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
            Ok((Pixels::Writeable(WriteableBitmap::decode_to_height(&mut shim::slice(stream, stream_count)?, height, mode).map_err(unread)?, 0), false))
        })
    }
}

/// The pixels of a bitmap for one lock, where they do not stay at one place: they are the bitmap's again when this goes, on the thread that locked it.
struct LockedOnce {
    buffer: FerroHandle,
    _place: HeldPixels,
}

impl Drop for LockedOnce {
    fn drop(&mut self) {
        let _ = opaque::ferro_opaque_release(self.buffer);
    }
}

/// The framebuffer of such a lock.
struct Buffer(Rc<dyn ILockedFramebuffer>);

impl Drop for Buffer {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

/// Locks a bitmap for this thread, which gives the pixels back at the place `out` gets (`shared.rs`). Where the pixels stay at one place as long as the bitmap
/// lives, the place has its handle, and .NET takes them there itself the next time. Waits while another thread has them. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_lock(this: FerroHandle, out: *mut *const PixelPlace) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out)? };
        let place = with(this, |known| {
            let Pixels::Writeable(bitmap, _) = &known.pixels else {
                return Err(shim::fault(FERRO_TYPE_MISMATCH, "the bitmap is none to write into"));
            };
            let buffer = bitmap.lock();
            let Some(place) = bitmap.pixel_place() else {
                let once = HeldPixels::default();
                let place = once.place();
                describe(place, &*buffer);
                place.lend_once(Box::new(LockedOnce { buffer: opaque::insert(Buffer(buffer)), _place: once }));
                return Ok(place);
            };
            if known.place.set(place).is_ok() {
                describe(place, &*buffer);
                place.bitmap.store(this, Ordering::Release);
            }
            // This thread has them already, and has them on when the buffer goes.
            place.take(ferroui_base::platform::thread_number());
            buffer.dispose();
            Ok(place)
        })?;
        out.set(place);
        Ok(())
    })
}

/// Writes down where the pixels are. This thread has them.
fn describe(place: &PixelPlace, buffer: &dyn ILockedFramebuffer) {
    let (size, dpi) = (buffer.size(), buffer.dpi());
    place.address.set(buffer.address() as isize);
    place.row_bytes.set(buffer.row_bytes());
    place.width.set(size.width);
    place.height.set(size.height);
    place.dpi_x.set(dpi.x);
    place.dpi_y.set(dpi.y);
    place.format.set(FerroBasePixelFormat::from_rust(&buffer.format()).format);
    place.alpha_format.set(enums::alpha_format_to(buffer.alpha_format()));
}

/// Sleeps until no other thread has the pixels, and has them then for this one, whose number is `thread`. Any thread.
///
/// # Safety
/// `place` is one [`ferro_avalonia_bitmap_lock`] gave.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_pixels_wait(place: *const PixelPlace, thread: u32) {
    // SAFETY: a place is never freed.
    unsafe { &*place }.wait(thread);
}

/// Gives the pixels back where another thread waits for them, or something goes with them. The thread that has them.
///
/// # Safety
/// `place` is one [`ferro_avalonia_bitmap_lock`] gave.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_pixels_give(place: *const PixelPlace) {
    // SAFETY: a place is never freed.
    unsafe { &*place }.give_back();
}

/// The number this thread has the pixels of a bitmap with: the same each time, and that of no other thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_thread_number() -> u32 {
    ferroui_base::platform::thread_number()
}

/// What shows the bitmap draws it again: its pixels are other ones. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_bitmap_changed(this: FerroHandle) {
    // One that was released in between is not shown by this handle any more.
    let _ = with(this, |known| {
        known.changed();
        Ok(())
    });
}

// ---- bitmaps to draw into -----------------------------------------------------------------------

/// An empty bitmap to draw into. Any thread.
///
/// # Safety
/// `out` and `own_pixel_size` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_render_target_bitmap_new(pixel_size: FerroBasePixelSize, dpi: FerroBaseVector, out: *mut FerroHandle, own_pixel_size: *mut FerroBasePixelSize) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe {
        made(out, || {
            let size = pixel_size.into_rust()?;
            has_size(own_pixel_size, size);
            Ok((Pixels::Target(RenderTargetBitmap::with_dpi(size, dpi.into_rust()?)), false))
        })
    }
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

#[cfg(test)]
pub(crate) mod tests {
    use super::{describe, opaque, FerroBasePixelFormat, FerroBasePixelSize, FerroBaseVector};
    use crate::backend::{FERRO_RENDERER_PROGPU, FERRO_RENDERER_PROGPU_RUST};
    use crate::managed_owned::gc;
    use crate::offered::{self, RENDERERS};
    use crate::shared::{owners, pixels};
    use ferroui_base::media::imaging::PngBitmapEncoderOptions;
    use ferroui_base::media::Colors;
    use ferroui_base::platform::{thread_number, AlphaFormat, ILockedFramebuffer, IPlatformRenderInterface, PixelFormat, PixelFormats, PixelPlace};
    use ferroui_base::{FerroLocator, PixelSize, Rect, Vector};
    use ferroui_capi::FERRO_OK;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{mpsc, Arc};
    use std::thread;
    use std::time::Duration;

    /// The handle .NET would have for the bitmap.
    const BITMAP: u64 = 7;
    const SIDE: i32 = 8;
    const WHITE: [u8; 4] = [255; 4];
    const BLACK: [u8; 4] = [0, 0, 0, 255];

    /// Writes some of the rows as .NET does, without FerroUI. This thread has the pixels.
    fn write(place: &PixelPlace, rows: std::ops::Range<i32>, pixel: [u8; 4]) {
        for row in rows {
            // SAFETY: the pixels are where the place says, for the thread that has them.
            let row = unsafe { std::slice::from_raw_parts_mut((place.address.get() as *mut u8).add((row * place.row_bytes.get()) as usize), SIDE as usize * 4) };
            row.chunks_exact_mut(4).for_each(|one| one.copy_from_slice(&pixel));
        }
    }

    /// Runs a test that would never end where one waits for itself.
    fn within(limit: Duration, test: fn()) {
        let (ends, is_over) = mpsc::channel();
        let runs = thread::spawn(move || {
            test();
            let _ = ends.send(());
        });
        assert_ne!(is_over.recv_timeout(limit), Err(mpsc::RecvTimeoutError::Timeout), "somebody waits for what is never given back");
        if let Err(panic) = runs.join() {
            std::panic::resume_unwind(panic);
        }
    }

    /// .NET has the size of a new bitmap from what it asked for ([`super::has_size`]).
    #[test]
    fn every_renderer_makes_the_size_it_is_asked_for() {
        offered::all();
        let mut count = 0;
        for renderer in RENDERERS.iter() {
            let interface = (renderer.on_thread)();
            for size in [PixelSize::new(1, 1), PixelSize::new(3, 2), PixelSize::new(641, 7)] {
                let (dpi, format, pixels) = (Vector::new(120.0, 96.0), PixelFormat::BGRA8888, vec![0; (size.width * size.height * 4) as usize]);
                let sizes = [
                    interface.create_writeable_bitmap(size, dpi, format, AlphaFormat::Premul).pixel_size(),
                    interface.create_render_target_bitmap(size, dpi).pixel_size(),
                    interface.load_bitmap_from_pixels(format, AlphaFormat::Premul, &pixels, size, dpi, size.width * 4).pixel_size(),
                ];
                assert_eq!(sizes, [size; 3], "renderer {:?}", renderer.numbers);
                count += 1;
            }
        }
        assert!(count > 0, "a renderer is in the library");
    }

    /// The collector hears of the bytes of a large bitmap once when .NET has it and once when it lets go, and not at all where it is small, was refused or is one
    /// of a picture. Called by the test of what needs the UI thread, whose objects tell the collector too.
    pub(crate) fn the_collector_is_told_of_the_pixels_of_a_large_bitmap() {
        thread::spawn(|| {
            offered::all();
            let interface = (RENDERERS.iter().find(|one| !one.numbers.contains(&FERRO_RENDERER_PROGPU)).expect("a renderer is in the library").on_thread)();
            FerroLocator::current_mutable().bind::<dyn IPlatformRenderInterface>().to_constant(interface);
            // What it was told since it was asked last, with what nobody has told it yet.
            let told = || {
                // SAFETY: the number is a static.
                unsafe { owners::tell() };
                gc::PRESSURE.swap(0, Ordering::SeqCst)
            };
            told();
            let new = |width: i32, height: i32, format: Option<PixelFormat>| {
                let (size, dpi) = (FerroBasePixelSize::from_rust(&PixelSize::new(width, height)), FerroBaseVector::from_rust(&Vector::new(96.0, 96.0)));
                let (mut bitmap, known) = (0, FerroBasePixelFormat::from_rust(&format.unwrap_or(PixelFormat::BGRA8888)));
                // SAFETY: there is room for the handle.
                let status = unsafe { super::ferro_avalonia_writeable_bitmap_new(size, dpi, format.is_some(), known, false, 0, &mut bitmap, std::ptr::null_mut()) };
                (status, bitmap)
            };
            for (width, height, format, bytes) in [
                (128, 127, None, 0),
                (128, 128, None, 128 * 128 * 4),
                (1024, 256, Some(PixelFormat::RGBA8888), 1024 * 256 * 4),
                // The renderer has it in a format of its own, and the program in this one, whose rows end at a multiple of 4 bytes.
                (255, 200, Some(PixelFormats::GRAY8), 255 * 200 * 4 + 256 * 200),
            ] {
                let (status, bitmap) = new(width, height, format);
                assert_eq!((status, gc::PRESSURE.load(Ordering::SeqCst)), (FERRO_OK, 0), "{width} x {height}");
                // SAFETY: this is not the UI thread, and the place is for this object.
                let at = unsafe { owners::hold(owners::take(false), bitmap) };
                assert_eq!(gc::PRESSURE.swap(0, Ordering::SeqCst), bytes, "{width} x {height}");
                // Somebody has one more handle of it.
                assert_eq!((opaque::ferro_opaque_retain(bitmap), opaque::ferro_opaque_release(bitmap), told()), (FERRO_OK, FERRO_OK, 0));
                // SAFETY: nobody else has the place.
                thread::spawn(move || unsafe { owners::give(at, false) }).join().expect("a thread like that of the finalizers");
                assert_eq!((gc::PRESSURE.swap(0, Ordering::SeqCst), told()), (-bytes, 0), "{width} x {height}");
            }
            assert_ne!(new(0, 100_000, None).0, FERRO_OK);
            assert_eq!(told(), 0);
        })
        .join()
        .expect("the thread of the test");
    }

    /// Whatever the pixels of a renderer are in, the rule is the same. ProGPU, which is made elsewhere, lends them for one lock each time.
    #[test]
    fn every_renderer_waits_for_who_writes_the_pixels_and_draws_what_was_written() {
        within(Duration::from_secs(120), waits_and_draws);
    }

    fn waits_and_draws() {
        offered::all();
        let (size, dpi, all) = (PixelSize::new(SIDE, SIDE), Vector::new(96.0, 96.0), Rect::new(0.0, 0.0, f64::from(SIDE), f64::from(SIDE)));
        let mut count = 0;
        for renderer in RENDERERS.iter().filter(|one| !one.numbers.contains(&FERRO_RENDERER_PROGPU) && !one.numbers.contains(&FERRO_RENDERER_PROGPU_RUST)) {
            let interface = (renderer.on_thread)();
            for format in [PixelFormat::BGRA8888, PixelFormat::RGBA8888] {
                let name = format!("renderer {:?} with {format}", renderer.numbers);
                let bitmap = interface.create_writeable_bitmap(size, dpi, format, AlphaFormat::Premul);
                let target = interface.create_render_target_bitmap(size, dpi);
                let shows = |pixel: [u8; 4]| {
                    let mut context = target.create_drawing_context();
                    context.clear(Colors::TRANSPARENT);
                    context.draw_bitmap(&*bitmap, 1.0, all, all);
                    context.dispose();
                    let lock = target.lock();
                    let (row_bytes, mut is_all) = (lock.row_bytes() as usize, true);
                    lock.with_data(&mut |bytes| is_all = bytes.chunks_exact(row_bytes).all(|row| row[..SIDE as usize * 4].chunks_exact(4).all(|one| one == pixel)));
                    lock.dispose();
                    is_all
                };
                let place = bitmap.held_pixels().unwrap_or_else(|| panic!("the pixels of {name} have no place")).place();
                let me = thread_number();
                // Drawn before anybody knows where the pixels are.
                assert!(shows([0; 4]), "{name}");
                // SAFETY: a place is never freed, and this is what .NET calls.
                let (take, give) = (|thread| unsafe { pixels::take(place, BITMAP, thread) }, |thread| unsafe { pixels::give(place, thread) });
                assert!(!take(me), "the place of {name} belongs to nobody yet");
                // The first lock, which tells .NET the place.
                let first = bitmap.lock();
                describe(place, &*first);
                place.bitmap.store(BITMAP, Ordering::Release);
                first.dispose();

                // Without a call from here on, one lock inside the other, and the picture of the thread that has the pixels.
                assert!(take(me) && take(me), "{name}");
                write(place, 0..SIDE, WHITE);
                assert!(give(me), "{name}");
                shows(WHITE);
                assert!(give(me), "{name}");
                assert!(shows(WHITE), "{name} draws what was written");
                assert!(shows(WHITE), "{name} draws it again");

                // The picture waits for another thread that is about to write the second half.
                let is_drawn = AtomicBool::new(false);
                thread::scope(|scope| {
                    let (has, begins) = mpsc::channel();
                    let is_drawn = &is_drawn;
                    scope.spawn(move || {
                        let other = thread_number();
                        // SAFETY: as above.
                        assert!(unsafe { pixels::take(place, BITMAP, other) });
                        write(place, 0..SIDE / 2, BLACK);
                        has.send(()).expect("the other thread waits");
                        // Bit 31: somebody waits.
                        while place.holder.load(Ordering::Acquire) >> 31 == 0 && !is_drawn.load(Ordering::Acquire) {
                            thread::yield_now();
                        }
                        write(place, SIDE / 2..SIDE, BLACK);
                        // SAFETY: as above.
                        assert!(unsafe { pixels::give(place, other) });
                    });
                    begins.recv().expect("the other thread has the pixels");
                    let is_black = shows(BLACK);
                    is_drawn.store(true, Ordering::Release);
                    assert!(is_black, "{name} draws no half of a picture");
                });

                // A program may know the address for as long as the bitmap lives.
                let last = bitmap.lock();
                assert_eq!(last.address() as isize, place.address.get(), "the pixels of {name} stay where they are");
                last.dispose();
                assert_eq!(place.holder.load(Ordering::Acquire), 0, "{name}");
                count += 1;
            }
        }
        assert!(count > 0, "a renderer is in the library");
    }

    /// One thread locks a bitmap while another one releases it: who has the pixels has them until it gives them back, and in every case they go. The bitmaps have
    /// one place, one after the other, as those of a program.
    #[test]
    fn pixels_do_not_go_while_a_thread_has_them() {
        within(Duration::from_secs(120), takes_while_it_is_released);
    }

    fn takes_while_it_is_released() {
        const ROUNDS: u64 = 200_000;
        /// The pixels of a bitmap, which say that they have gone.
        struct Counted(Arc<AtomicU64>);
        impl Drop for Counted {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let until = |what: &AtomicU64, round: u64| {
            let mut looks = 0;
            while what.load(Ordering::Acquire) < round {
                looks += 1;
                if looks < 1000 { std::hint::spin_loop() } else { thread::yield_now() }
            }
        };
        let place: &'static PixelPlace = Box::leak(Box::new(PixelPlace::of_none()));
        let (gone, begun, ended) = (Arc::new(AtomicU64::new(0)), AtomicU64::new(0), AtomicU64::new(0));
        let (kept, lost) = thread::scope(|scope| {
            let locks = scope.spawn(|| {
                let (me, mut kept, mut lost) = (thread_number(), 0, 0);
                for round in 1..=ROUNDS {
                    until(&begun, round);
                    // SAFETY: the place is never freed, and this is what .NET calls.
                    if unsafe { pixels::take(place, round, me) } {
                        // The pixels of this round are the next to go.
                        let is_there = (0..8).all(|_| gone.load(Ordering::SeqCst) < round);
                        // SAFETY: as above.
                        let is_given = unsafe { pixels::give(place, me) };
                        kept += 1;
                        lost += u32::from(!is_there || !is_given);
                    }
                    ended.store(round, Ordering::Release);
                }
                (kept, lost)
            });
            for round in 1..=ROUNDS {
                let pixels = Counted(gone.clone());
                place.bitmap.store(round, Ordering::Release);
                begun.store(round, Ordering::Release);
                // Not always at the same step of the other one.
                (0..round % 32).for_each(|_| std::hint::spin_loop());
                place.release(move || Box::new(pixels));
                until(&ended, round);
                assert_eq!((gone.load(Ordering::SeqCst), place.holder.load(Ordering::SeqCst)), (round, 0), "the pixels of a bitmap that was released go");
            }
            locks.join().expect("the thread that locks")
        });
        assert_eq!(lost, 0, "of {kept} times a thread had pixels they went {lost} times before it gave them back");
        assert!(kept > 0, "it had the pixels of a bitmap in time");
    }

    /// Who writes the pixels of a bitmap needs the length of a row for it, and may ask the framebuffer that lends them. ProGPU, which is made elsewhere, is not
    /// among them: its framebuffer waits for itself where it is asked for the address.
    #[test]
    fn a_framebuffer_answers_what_it_is_asked_while_it_lends_its_pixels() {
        within(Duration::from_secs(120), answers_while_it_lends);
    }

    fn answers_while_it_lends() {
        let asked = |lock: &dyn ILockedFramebuffer| (lock.address() as usize, lock.size(), lock.row_bytes(), lock.dpi(), lock.format(), lock.alpha_format());
        offered::all();
        let (size, dpi) = (PixelSize::new(SIDE, SIDE), Vector::new(96.0, 96.0));
        let mut count = 0;
        for renderer in RENDERERS.iter().filter(|one| !one.numbers.contains(&FERRO_RENDERER_PROGPU) && !one.numbers.contains(&FERRO_RENDERER_PROGPU_RUST)) {
            let interface = (renderer.on_thread)();
            let target = interface.create_render_target_bitmap(size, dpi);
            let mut encoded = Vec::new();
            target.save(&mut encoded, &PngBitmapEncoderOptions::default().into()).expect("a bitmap is saved into memory");
            let bitmaps = [
                Some(interface.create_writeable_bitmap(size, dpi, PixelFormat::BGRA8888, AlphaFormat::Premul)),
                interface.load_writeable_bitmap(&mut encoded.as_slice()).ok(),
            ];
            let decoded = interface.load_bitmap(&mut encoded.as_slice()).ok();
            let all = bitmaps.iter().flatten().filter_map(|one| one.as_readable_bitmap()).chain(target.as_readable_bitmap()).chain(decoded.as_ref().and_then(|one| one.as_readable_bitmap()));
            for (place, bitmap) in all.enumerate() {
                let lock = bitmap.lock();
                let (before, mut lent) = (asked(&*lock), None);
                lock.with_data(&mut |bytes| lent = Some((bytes.as_ptr() as usize, asked(&*lock))));
                assert_eq!(lent, Some((before.0, before)), "bitmap {place} of renderer {:?}", renderer.numbers);
                assert_eq!(asked(&*lock), before);
                lock.dispose();
                count += 1;
            }
        }
        assert!(count > 1, "a renderer is in the library");
    }
}
