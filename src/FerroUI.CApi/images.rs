//! Images and pixel buffers (docs/c-abi.md, section 32; #2069): bitmaps made from pixels, from
//! encoded bytes or empty and writeable, shown by an `Image`, an image brush or a render callback,
//! and written in place through the shared-buffer pattern of `buffers.rs`.
//!
//! A bitmap is an object with a handle, of a class of this crate ([`BitmapSource`]), so it takes
//! the handle rules of every object and goes into properties with
//! [`ferro_set_handle`](crate::ferro_set_handle): the class converts to the image interfaces of
//! the framework (`IImage` for `Image.Source`, `IImageBrushSource` for `ImageBrush.Source`), which
//! it registers with the value conversions the first time a bitmap is made. Nothing of it is
//! linked or registered for a program that makes no bitmap.
//!
//! Bitmaps are drawn by the renderer of the platform, on the GPU: an `Image`, an image brush and
//! [`ferro_draw_image`] record the bitmap into the retained scene as the built-in controls do.
//! When a lock that wrote is released, the bitmap raises its generation and invalidates what
//! shows it: the `Image` elements through the invalidation of the framework, the instances whose
//! render callbacks drew it by themselves.

use crate::buffers::{self, BufferProvider, FERRO_BUFFER_WRITE};
use crate::error::{status, Error, Result};
use crate::foreign;
use crate::handles;
use crate::thread::UiCell;
use crate::{
    FerroHandle, FerroStatus, FERRO_BUFFER_TOO_SMALL, FERRO_INVALID_ARGUMENT, FERRO_INVALID_VALUE, FERRO_NOT_SUPPORTED,
    FERRO_NULL_POINTER, FERRO_TYPE_MISMATCH,
};
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::media::imaging::{Bitmap, BitmapInterpolationMode, IBitmap, RenderTargetBitmap, WriteableBitmap};
use ferroui_base::media::{DrawingContext, IAffectsRender, IImage, IImageBrushSource, RenderOptions};
use ferroui_base::platform::{AlphaFormat, ILockedFramebuffer, IPlatformRenderInterface, SharedBitmapImpl};
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::utilities::{HandlerList, RefCounted};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, BoxedValue, FerroLocator, FerroObject, FerroObjectImpl,
    LocatorExtensions, PixelSize, Rect, Ref, Size, Upcast, Vector, Visual, WeakRef,
};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// [`ferro_bitmap_decode`]: the bitmap is writeable (its pixels can be locked for writing).
pub const FERRO_BITMAP_WRITEABLE: i32 = 1;

/// [`ferro_draw_image`]: the interpolation of the element that renders (its render options).
pub const FERRO_INTERPOLATION_DEFAULT: i32 = 0;
/// [`ferro_draw_image`]: no interpolation (the nearest pixel).
pub const FERRO_INTERPOLATION_NONE: i32 = 1;
/// [`ferro_draw_image`]: a fast interpolation.
pub const FERRO_INTERPOLATION_LOW: i32 = 2;
/// [`ferro_draw_image`]: a balanced interpolation.
pub const FERRO_INTERPOLATION_MEDIUM: i32 = 3;
/// [`ferro_draw_image`]: the best interpolation.
pub const FERRO_INTERPOLATION_HIGH: i32 = 4;

/// The widest and the highest bitmap, in pixels: the largest texture every GPU backend takes.
const MAX_DIMENSION: i32 = 16384;

/// The pixels of a bitmap.
enum Pixels {
    /// Pixels set once (a copy, a decoded image): drawn as they are, read through a lock.
    Fixed(Bitmap),
    /// Pixels locked and written in place.
    Writeable(WriteableBitmap),
    /// Pixels a Rust host of the ABI draws into ([`issue_target`]).
    Target(Rc<RenderTargetBitmap>),
}

/// A bitmap made through the ABI: an object, so that it has a handle and goes into properties.
#[repr(C)]
pub(crate) struct BitmapSource {
    base: FerroObject,
    pixels: Pixels,
    /// Raised by every release of a lock that wrote.
    generation: Cell<u64>,
    /// The handlers of the elements that show the bitmap through a property (`Image.Source`).
    invalidated: HandlerList<dyn Fn()>,
    /// The instances whose render callbacks drew the bitmap ([`ferro_draw_image`]).
    drawn_by: RefCell<Vec<WeakRef<FerroObject>>>,
}

ferro_class!(BitmapSource: FerroObject);
ferro_impl_classes!(BitmapSource: FerroObjectImpl);

impl BitmapSource {
    fn new(pixels: Pixels) -> Ref<BitmapSource> {
        instantiate(BitmapSource {
            base: FerroObject::construct(),
            pixels,
            generation: Cell::new(1),
            invalidated: HandlerList::new(),
            drawn_by: RefCell::new(Vec::new()),
        })
    }

    fn bitmap(&self) -> &Bitmap {
        match &self.pixels {
            Pixels::Fixed(bitmap) => bitmap,
            Pixels::Writeable(bitmap) => bitmap,
            Pixels::Target(bitmap) => bitmap,
        }
    }

    /// Remembers an instance whose render callback drew the bitmap.
    fn drawn_by(&self, object: &Ref<FerroObject>) {
        let mut drawn_by = self.drawn_by.borrow_mut();
        drawn_by.retain(|known| known.upgrade().is_some());
        let address = handles::address(object);
        if !drawn_by.iter().any(|known| known.upgrade().is_some_and(|known| handles::address(&known) == address)) {
            drawn_by.push(object.downgrade());
        }
    }

    /// The pixels changed: the generation is raised and what shows the bitmap is invalidated.
    fn changed(&self) {
        self.generation.set(self.generation.get() + 1);
        if !self.invalidated.is_empty() {
            for (_, handler) in self.invalidated.snapshot().iter() {
                handler();
            }
        }
        let drawn_by: Vec<Ref<FerroObject>> = self.drawn_by.borrow().iter().filter_map(WeakRef::upgrade).collect();
        for object in drawn_by {
            if let Some(visual) = object.cast::<Visual>() {
                visual.invalidate_visual();
            }
        }
    }
}

impl IAffectsRender for BitmapSource {
    fn invalidated(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let token = self.invalidated.add(handler);
        let weak = self.to_ref().downgrade();
        Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.invalidated.remove(token);
            }
        })
    }
}

/// A bitmap seen as the image interfaces of the framework.
struct ImageOf(Ref<BitmapSource>);

impl IImage for ImageOf {
    fn size(&self) -> Size {
        self.0.bitmap().size()
    }

    fn draw(&self, context: &mut DrawingContext<'_>, source_rect: Rect, dest_rect: Rect) {
        IImage::draw(self.0.bitmap(), context, source_rect, dest_rect)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_object(&self) -> Option<&FerroObject> {
        Some((*self.0).upcast())
    }

    fn as_bitmap(&self) -> Option<&dyn IBitmap> {
        Some(self.0.bitmap())
    }

    fn as_affects_render(&self) -> Option<&dyn IAffectsRender> {
        Some(&*self.0)
    }

    fn reference_id(&self) -> *const () {
        handles::address((*self.0).upcast()) as *const ()
    }
}

impl IImageBrushSource for ImageOf {
    fn bitmap(&self) -> Option<&RefCounted<SharedBitmapImpl>> {
        Some(self.0.bitmap().platform_impl())
    }

    fn reference_id(&self) -> *const () {
        handles::address((*self.0).upcast()) as *const ()
    }
}

/// The memory of a bitmap, for the shared-buffer pattern.
struct BitmapBuffer(Ref<BitmapSource>);

impl BufferProvider for BitmapBuffer {
    fn lock(&self, access: i32) -> Result<Rc<dyn ILockedFramebuffer>> {
        match &self.0.pixels {
            Pixels::Writeable(bitmap) => Ok(bitmap.lock()),
            Pixels::Fixed(_) | Pixels::Target(_) if access & FERRO_BUFFER_WRITE != 0 => Err(Error::new(
                FERRO_NOT_SUPPORTED,
                "the bitmap is not writeable: make it with ferro_bitmap_create or FERRO_BITMAP_WRITEABLE",
            )),
            _ => {
                let platform = self.0.bitmap().platform_impl().item();
                let readable = platform
                    .as_readable_bitmap()
                    .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "the renderer does not give the pixels of the bitmap"))?;
                Ok(readable.lock())
            }
        }
    }

    fn unlocked(&self, written: bool) {
        if written {
            self.0.changed();
        }
    }

    fn generation(&self) -> u64 {
        self.0.generation.get()
    }
}

fn buffer_of(object: &Ref<FerroObject>) -> Option<Rc<dyn BufferProvider>> {
    let bitmap = object.cast::<BitmapSource>()?;
    Some(Rc::new(BitmapBuffer(bitmap)))
}

/// Whether the conversions and the buffer provider are registered: once, by the first bitmap.
static REGISTERED: UiCell<bool> = UiCell::new(false);

/// Registers what a bitmap needs beyond its class, the first time one is made: the conversions to
/// the image interfaces and the provider of the shared-buffer pattern.
fn register() -> Result<()> {
    if REGISTERED.with(|registered| std::mem::replace(registered, true))? {
        return Ok(());
    }
    ValueTypes::register_interface::<BitmapSource, Rc<dyn IImage>>(|bitmap| Rc::new(ImageOf(bitmap)) as Rc<dyn IImage>);
    ValueTypes::register_interface::<BitmapSource, Rc<dyn IImageBrushSource>>(|bitmap| {
        Rc::new(ImageOf(bitmap)) as Rc<dyn IImageBrushSource>
    });
    buffers::register_provider(buffer_of)
}

/// The renderer of the platform: bitmaps are its own.
fn renderer() -> Result<Rc<dyn IPlatformRenderInterface>> {
    crate::thread::check()?;
    FerroLocator::current()
        .get_service::<dyn IPlatformRenderInterface>()
        .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "no renderer: bitmaps need the platform of an application"))
}

fn check_size(width: i32, height: i32) -> Result<PixelSize> {
    if !(1..=MAX_DIMENSION).contains(&width) || !(1..=MAX_DIMENSION).contains(&height) {
        return Err(Error::new(
            FERRO_INVALID_ARGUMENT,
            format!("a bitmap is 1 to {MAX_DIMENSION} pixels wide and high, not {width}x{height}"),
        ));
    }
    Ok(PixelSize::new(width, height))
}

/// A handle of a new bitmap, with one reference counted, or `0` with the failure recorded.
fn issue(make: impl FnOnce() -> Result<Pixels>) -> FerroHandle {
    crate::error::guard(0, || {
        let issued = make().and_then(|pixels| {
            register()?;
            handles::insert(BitmapSource::new(pixels).upcast())
        });
        issued.unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

const DPI: Vector = Vector::new(96.0, 96.0);

/// A handle of a new bitmap of pixels set once (`bitmap`): a frame captured or a PNG read by the
/// headless API (#2042) or a diff image from [`ferro_window_compare_frame`](crate::ferro_window_compare_frame)
/// (#2368), locked for reading through the shared-buffer pattern without a copy.
#[cfg(any(all(feature = "headless-core", not(target_os = "android")), feature = "capture"))]
pub(crate) fn insert_fixed(bitmap: Bitmap) -> Result<FerroHandle> {
    register()?;
    handles::insert(BitmapSource::new(Pixels::Fixed(bitmap)).upcast())
}

/// The handle of a bitmap of a Rust host of the ABI, with one reference counted, or `0`. UI thread only.
pub fn issue_bitmap(bitmap: Bitmap) -> FerroHandle {
    issue(|| Ok(Pixels::Fixed(bitmap)))
}

/// [`issue_bitmap`] for a bitmap that is written in place through the shared-buffer pattern.
pub fn issue_writeable(bitmap: WriteableBitmap) -> FerroHandle {
    issue(|| Ok(Pixels::Writeable(bitmap)))
}

/// [`issue_bitmap`] for a bitmap that is drawn into. The handle keeps it, and [`target_of_handle`] finds it.
pub fn issue_target(bitmap: RenderTargetBitmap) -> FerroHandle {
    issue(|| Ok(Pixels::Target(Rc::new(bitmap))))
}

/// The bitmap to draw into of a handle of [`issue_target`]. UI thread only.
pub fn target_of_handle(bitmap: FerroHandle) -> Option<Rc<RenderTargetBitmap>> {
    match &bitmap_of(bitmap).ok()?.pixels {
        Pixels::Target(target) => Some(target.clone()),
        _ => None,
    }
}

/// The bitmap of a handle, for a Rust host of the ABI. UI thread only.
pub fn bitmap_of_handle(bitmap: FerroHandle) -> Option<Bitmap> {
    Some(Bitmap::from_ref(bitmap_of(bitmap).ok()?.bitmap().platform_impl()))
}

/// Tells what shows the bitmap of a handle that a Rust host drew into it. UI thread only.
pub fn invalidate_bitmap(bitmap: FerroHandle) {
    if let Ok(bitmap) = bitmap_of(bitmap) {
        bitmap.changed();
    }
}

/// Extracts the underlying [`Bitmap`] from a bitmap handle (`BitmapSource`), for frame comparison
/// (#2368).
#[cfg(feature = "capture")]
pub(crate) fn bitmap_from_object(object: &Ref<FerroObject>) -> Option<Bitmap> {
    let source = object.cast::<BitmapSource>()?;
    Some(Bitmap::from_ref(source.bitmap().platform_impl()))
}

/// A writeable bitmap of `width` by `height` pixels (1 to 16384 each) in the pixel format
/// `format` (`FERRO_PIXEL_*`) and the alpha format `alpha` (`FERRO_ALPHA_*`), transparent: its
/// handle with one reference counted, or `0` (the failure recorded: [`FERRO_NOT_SUPPORTED`]
/// without a renderer). Lock it with [`ferro_buffer_lock`](crate::ferro_buffer_lock) to write its
/// pixels in place; [`ferro_bitmap_native_format`] is the format the renderer keeps without a
/// conversion. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_bitmap_create(width: i32, height: i32, format: i32, alpha: i32) -> FerroHandle {
    issue(|| {
        let size = check_size(width, height)?;
        let format = buffers::pixel_format(format)?;
        let alpha = buffers::alpha_format(alpha)?;
        renderer()?;
        Ok(Pixels::Writeable(WriteableBitmap::new(size, DPI, Some(format), Some(alpha))))
    })
}

/// A bitmap with a copy of `pixels` (`length` bytes): `height` rows of `width` pixels of the format
/// `format` and the alpha format `alpha`, `stride` bytes apart (the last row needs only its
/// pixels; fewer bytes are [`FERRO_BUFFER_TOO_SMALL`]). Its handle with one reference counted, or
/// `0` (the failure recorded). The bitmap is not writeable (it can
/// be locked for reading): the renderer keeps it as it draws it best. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_bitmap_from_pixels(
    width: i32,
    height: i32,
    format: i32,
    alpha: i32,
    stride: i32,
    pixels: *const u8,
    length: i64,
) -> FerroHandle {
    issue(|| {
        let size = check_size(width, height)?;
        let pixel_format = buffers::pixel_format(format)?;
        let alpha = buffers::alpha_format(alpha)?;
        if pixels.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "the pixels are NULL"));
        }
        let row = (width as usize * pixel_format.bits_per_pixel() as usize).div_ceil(8);
        if stride < 0 || (stride as usize) < row {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("a stride of {stride} is less than a row of {row}")));
        }
        let needed = stride as usize * (height as usize - 1) + row;
        if length < 0 || (length as u64) < needed as u64 {
            return Err(Error::new(FERRO_BUFFER_TOO_SMALL, format!("{length} bytes are less than the {needed} of the pixels")));
        }
        renderer()?;
        let length = needed;
        // SAFETY: the caller passes `height` rows, `stride` bytes apart, the last of `row` bytes.
        let data = unsafe { std::slice::from_raw_parts(pixels, length) };
        // The copy reads whole strides: the last row is padded to one.
        let padded;
        let data = if stride as usize > row {
            padded = [data, &vec![0; stride as usize - row]].concat();
            &padded[..]
        } else {
            data
        };
        let alpha = if pixel_format.has_alpha() { alpha } else { AlphaFormat::Opaque };
        Ok(Pixels::Fixed(Bitmap::from_pixels(pixel_format, alpha, data, size, DPI, stride)))
    })
}

/// A bitmap decoded from `length` bytes of an encoded image (PNG, JPEG, WebP, and what else the
/// renderer of the platform decodes): its handle with one reference counted, or `0` with
/// [`FERRO_INVALID_VALUE`] when the bytes do not decode. With [`FERRO_BITMAP_WRITEABLE`] in
/// `flags` the bitmap is writeable. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_bitmap_decode(data: *const u8, length: i64, flags: i32) -> FerroHandle {
    issue(|| {
        if data.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "the data is NULL"));
        }
        let length = usize::try_from(length)
            .ok()
            .filter(|&length| length > 0)
            .ok_or_else(|| Error::new(FERRO_INVALID_ARGUMENT, "the length of encoded data is positive"))?;
        if flags & !FERRO_BITMAP_WRITEABLE != 0 {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{flags} has flags a decode does not know")));
        }
        renderer()?;
        // SAFETY: the caller passes `length` readable bytes.
        let mut bytes = unsafe { std::slice::from_raw_parts(data, length) };
        let undecoded = |error: std::io::Error| Error::new(FERRO_INVALID_VALUE, format!("the image does not decode: {error}"));
        if flags & FERRO_BITMAP_WRITEABLE != 0 {
            Ok(Pixels::Writeable(WriteableBitmap::decode(&mut bytes).map_err(undecoded)?))
        } else {
            Ok(Pixels::Fixed(Bitmap::from_stream(&mut bytes).map_err(undecoded)?))
        }
    })
}

/// The bitmap of a handle.
fn bitmap_of(bitmap: FerroHandle) -> Result<Ref<BitmapSource>> {
    handles::get(bitmap)?
        .cast::<BitmapSource>()
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the object is not a bitmap"))
}

/// The width of a bitmap in pixels, or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_bitmap_pixel_width(bitmap: FerroHandle) -> i64 {
    crate::error::status_or_value(|| Ok(i64::from(bitmap_of(bitmap)?.bitmap().pixel_size().width)))
}

/// The height of a bitmap in pixels, or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_bitmap_pixel_height(bitmap: FerroHandle) -> i64 {
    crate::error::status_or_value(|| Ok(i64::from(bitmap_of(bitmap)?.bitmap().pixel_size().height)))
}

/// The pixel format (`FERRO_PIXEL_*`) the renderer of the platform keeps without a conversion: a
/// writeable bitmap of it is written in place and drawn with no copy on the way; another format is
/// converted when the lock is released. A negative status without a renderer. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_bitmap_native_format() -> i64 {
    crate::error::status_or_value(|| Ok(i64::from(buffers::format_code(renderer()?.default_pixel_format()))))
}

/// An image to draw, and the bitmap of this crate it is when it is one.
type DrawnImage = (Rc<dyn IImage>, Option<Ref<BitmapSource>>);

/// The image of a handle: a bitmap, or an object of an image class of the framework.
fn image_of(image: FerroHandle) -> Result<DrawnImage> {
    let object = handles::get(image)?;
    if let Some(bitmap) = object.cast::<BitmapSource>() {
        return Ok((Rc::new(ImageOf(bitmap.clone())), Some(bitmap)));
    }
    let boxed: BoxedValue = Rc::new(object);
    ValueTypes::try_convert(Some(&boxed), ValueType::of::<Rc<dyn IImage>>())
        .flatten()
        .and_then(|value| value.downcast_ref::<Rc<dyn IImage>>().cloned())
        .map(|image| (image, None))
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the object is not an image"))
}

/// Draws the part `source_x`, `source_y`, `source_width`, `source_height` of `image` (a bitmap,
/// or an object of an image class) into the rectangle `x`, `y`, `width`, `height`, with the
/// interpolation `interpolation` (`FERRO_INTERPOLATION_*`). A source width or height that is not
/// positive draws the whole image. The bitmap is drawn by the renderer on the GPU, recorded into the
/// retained scene; the instance that draws it is invalidated when its pixels change. UI thread
/// only, in a render callback.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn ferro_draw_image(
    context: i64,
    image: FerroHandle,
    source_x: f64,
    source_y: f64,
    source_width: f64,
    source_height: f64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    interpolation: i32,
) -> FerroStatus {
    status(|| {
        let mode = match interpolation {
            FERRO_INTERPOLATION_DEFAULT => BitmapInterpolationMode::Unspecified,
            FERRO_INTERPOLATION_NONE => BitmapInterpolationMode::None,
            FERRO_INTERPOLATION_LOW => BitmapInterpolationMode::LowQuality,
            FERRO_INTERPOLATION_MEDIUM => BitmapInterpolationMode::MediumQuality,
            FERRO_INTERPOLATION_HIGH => BitmapInterpolationMode::HighQuality,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{interpolation} is not an interpolation"))),
        };
        let (image, bitmap) = image_of(image)?;
        let source = if source_width > 0.0 && source_height > 0.0 {
            Rect::new(source_x, source_y, source_width, source_height)
        } else {
            Rect::from_size(image.size())
        };
        let destination = Rect::new(x, y, width, height);
        let code = foreign::draw(context, 0, 0, |target, _, _, _| {
            if mode == BitmapInterpolationMode::Unspecified {
                image.draw(target, source, destination);
            } else {
                let options = RenderOptions { bitmap_interpolation_mode: mode, ..RenderOptions::default() };
                let pushed = target.push_render_options(options);
                image.draw(target, source, destination);
                target.pop(pushed);
            }
        });
        if code < 0 {
            return Err(Error::new(code, crate::error::last_message()));
        }
        if let (Some(bitmap), Some(object)) = (bitmap, foreign::rendering_object(context)) {
            bitmap.drawn_by(&object);
        }
        Ok(())
    })
}
