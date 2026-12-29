//! Decoding of images off the UI thread (#1908): the decoder a backend hands out, which runs on any
//! thread, and the decoded image that does not belong to a backend.

use super::{AlphaFormat, IPlatformRenderInterface, PixelFormat, SharedBitmapImpl};
use crate::media::imaging::BitmapInterpolationMode;
use crate::{FerroLocator, LocatorExtensions, PixelSize, Vector};
use std::cell::OnceCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::Arc;

/// Decoded pixels that belong to no backend: what an application's own decoder makes on a worker
/// thread, turned into a bitmap on the UI thread with
/// [`Bitmap::from_decoded`](crate::media::imaging::Bitmap::from_decoded). `Send`: it crosses
/// threads.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedImage {
    /// `stride * size.height` bytes of pixels of `format`.
    pub pixels: Vec<u8>,
    /// The size in device pixels.
    pub size: PixelSize,
    /// The bytes from one row to the next.
    pub stride: i32,
    pub format: PixelFormat,
    pub alpha_format: AlphaFormat,
    /// The dots per inch, 96 when the image does not say.
    pub dpi: Vector,
}

impl DecodedImage {
    /// Pixels of `format` in rows of `size.width` pixels without padding, at 96 DPI.
    ///
    /// # Panics
    /// When `pixels` is shorter than the rows.
    pub fn new(pixels: Vec<u8>, size: PixelSize, format: PixelFormat, alpha_format: AlphaFormat) -> Self {
        let stride = (size.width.max(0) * format.bits_per_pixel() as i32 + 7) / 8;
        assert!(pixels.len() >= stride as usize * size.height.max(0) as usize, "the pixels are shorter than the rows");
        Self { pixels, size, stride, format, alpha_format, dpi: Vector::new(96.0, 96.0) }
    }
}

/// How a backend whose bitmaps can be made on any thread decodes on the image workers
/// ([`set_backend_bitmap_decoder`]), as long as the process lives (a backend gives a
/// `static`). Both decode straight into a bitmap of the backend, so the pixels are not copied again
/// on the UI thread.
#[derive(Clone, Copy)]
pub enum BitmapDecoder {
    /// The bitmap loading of the render interface runs on any thread: its `load_bitmap`,
    /// `load_bitmap_to_width`, `load_bitmap_to_height` and `resize_bitmap` are called on the image
    /// workers, through a render interface of the backend that lives as long as the process.
    ///
    /// The decoding is then the backend's own, which every application links: a backend that
    /// gives this adds no code to the applications that decode no image (docs/binary-size.md,
    /// section 4.36).
    RenderInterface(&'static (dyn IPlatformRenderInterface + Sync)),
    /// A decoder of the backend's own.
    Decoder(&'static dyn IBitmapDecoder),
}

impl BitmapDecoder {
    /// Decodes `bytes` to `width` and `height` in device pixels on the calling thread: 0 for both
    /// is the image's own size, one of them keeps the aspect ratio, and both is exactly that size.
    /// `interpolation_mode` is used when the image is resized.
    pub fn decode(
        &self,
        bytes: &[u8],
        width: i32,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> std::io::Result<Arc<SharedBitmapImpl>> {
        match self {
            BitmapDecoder::RenderInterface(loading) => load_to_size(*loading, bytes, width, height, interpolation_mode),
            BitmapDecoder::Decoder(decoder) => decoder.decode(bytes, width, height, interpolation_mode),
        }
    }
}

/// Decodes `bytes` with the bitmap loading of `loading` to a decode size (the rules of
/// [`BitmapDecoder::decode`]): the image's own size, one side with the aspect ratio kept, or the
/// image at its own size resized to both.
pub fn load_to_size(
    loading: &dyn IPlatformRenderInterface,
    bytes: &[u8],
    width: i32,
    height: i32,
    interpolation_mode: BitmapInterpolationMode,
) -> std::io::Result<Arc<SharedBitmapImpl>> {
    let mut stream = bytes;
    match (width.max(0), height.max(0)) {
        (0, 0) => loading.load_bitmap(&mut stream),
        (width, 0) => loading.load_bitmap_to_width(&mut stream, width, interpolation_mode),
        (0, height) => loading.load_bitmap_to_height(&mut stream, height, interpolation_mode),
        (width, height) => {
            let natural = loading.load_bitmap(&mut stream)?;
            let size = PixelSize::new(width, height);
            if natural.pixel_size() == size {
                return Ok(natural);
            }
            let resized = loading.resize_bitmap(&*natural, size, interpolation_mode);
            // The image at its own size was only the step to the decode size: released as a
            // bitmap releases its image.
            natural.dispose();
            Ok(resized)
        }
    }
}

/// A decoder of a backend's own that runs on any thread ([`BitmapDecoder::Decoder`]).
pub trait IBitmapDecoder: Send + Sync {
    /// Decodes `bytes` to `width` and `height` in device pixels: 0 for both is the image's own
    /// size, one of them keeps the aspect ratio, and both is exactly that size.
    /// `interpolation_mode` is used when the image is resized.
    fn decode(
        &self,
        bytes: &[u8],
        width: i32,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> std::io::Result<Arc<SharedBitmapImpl>>;
}

/// The future of an [`IAsyncBitmapDecoder`]: the decoded pixels, completed on the UI thread.
pub type DecodedImageFuture = std::pin::Pin<Box<dyn std::future::Future<Output = std::io::Result<DecodedImage>>>>;

/// A decoder of the platform that decodes without the time of the UI thread although it is called
/// there (#1908): the browser's `createImageBitmap` in a web worker. Handed over by a platform crate
/// when it starts ([`set_platform_bitmap_decoder`]), or bound in the locator;
/// [`Bitmap::decode_async`](crate::media::imaging::Bitmap::decode_async) uses it when the backend's
/// decoder cannot run on a worker thread of the process (a target without threads), and decodes
/// on the UI thread when it fails.
pub trait IAsyncBitmapDecoder {
    /// Starts decoding `bytes` to `width` and `height` in device pixels, with the size rules of
    /// [`IBitmapDecoder::decode`]. The bytes are copied before this returns; the future is polled
    /// on the UI thread. Dropping it drops the result.
    fn decode(
        &self,
        bytes: &[u8],
        width: i32,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> DecodedImageFuture;
}

/// What makes the asynchronous decoder of the platform on the thread of the first image it decodes.
pub type PlatformBitmapDecoderFactory = fn() -> Option<Rc<dyn IAsyncBitmapDecoder>>;

/// The off-UI-thread decoder of the rendering backend ([`set_backend_bitmap_decoder`]), as a
/// pointer: null until a backend sets it.
static BACKEND_DECODER: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());

#[cfg(any(test, feature = "testing"))]
crate::ferro_thread_local! {
    static TEST_BACKEND_DECODER: std::cell::Cell<Option<Option<&'static BitmapDecoder>>> =
        const { std::cell::Cell::new(None) };
}

/// Hands over the rendering backend's off-UI-thread bitmap decoder (#1908). Called by a backend
/// when its render interface is created.
///
/// Only [`Bitmap::decode_async`](crate::media::imaging::Bitmap::decode_async) reads this hook:
/// in an application that decodes no image asynchronously, link-time optimisation removes the
/// store, the hook, and the backend's static decoder (docs/binary-size.md, section 4.37).
/// Inlined, so that `decoder` is a constant at the store.
#[inline(always)]
pub fn set_backend_bitmap_decoder(decoder: &'static BitmapDecoder) {
    BACKEND_DECODER.store(decoder as *const BitmapDecoder as *mut (), Ordering::Release);
}

/// The off-UI-thread decoder of the rendering backend, if the active backend registered one.
pub fn current_backend_bitmap_decoder() -> Option<&'static BitmapDecoder> {
    #[cfg(any(test, feature = "testing"))]
    if let Some(override_decoder) = TEST_BACKEND_DECODER.with(std::cell::Cell::get) {
        return override_decoder;
    }
    let ptr = BACKEND_DECODER.load(Ordering::Acquire);
    if ptr.is_null() {
        return None;
    }
    // SAFETY: the only non-null value stored in `BACKEND_DECODER` is a `&'static BitmapDecoder`
    // written by `set_backend_bitmap_decoder`.
    Some(unsafe { &*(ptr as *const BitmapDecoder) })
}

#[cfg(any(test, feature = "testing"))]
pub fn set_test_backend_bitmap_decoder(
    decoder: Option<Option<&'static BitmapDecoder>>,
) -> Option<Option<&'static BitmapDecoder>> {
    TEST_BACKEND_DECODER.with(|cell| cell.replace(decoder))
}

/// The factory of the asynchronous decoder of the platform ([`set_platform_bitmap_decoder`]), as a
/// pointer: null until a platform sets it.
static PLATFORM_DECODER: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());

/// Hands over the asynchronous decoder of the platform: `create` makes it on the thread of the
/// first image it decodes, which keeps it. Called by a platform crate when it starts; a decoder
/// bound in the locator is used before it.
///
/// Only the decoding of a bitmap image reads this hook, as only the loading of one reads the hook
/// of the fetcher ([`set_platform_image_fetcher`](crate::media::imaging::set_platform_image_fetcher)):
/// in an application that decodes no image the link-time optimisation of a shipped build removes
/// it with the decoder it names (docs/binary-size.md, section 4.36). Inlined, so that `create` is a
/// constant at the store.
#[inline(always)]
pub fn set_platform_bitmap_decoder(create: PlatformBitmapDecoderFactory) {
    PLATFORM_DECODER.store(create as *mut (), Ordering::Release);
}

/// The asynchronous decoder of the platform on this thread: the one bound in the locator, else the
/// platform's, made by the first image that asks for it and kept for the thread.
pub fn current_async_bitmap_decoder() -> Option<Rc<dyn IAsyncBitmapDecoder>> {
    if let Some(decoder) = FerroLocator::current().get_service::<dyn IAsyncBitmapDecoder>() {
        return Some(decoder);
    }
    crate::ferro_thread_local! {
        static PLATFORM: OnceCell<Rc<dyn IAsyncBitmapDecoder>> = const { OnceCell::new() };
    }
    PLATFORM.with(|platform| {
        if let Some(decoder) = platform.get() {
            return Some(decoder.clone());
        }
        let create = PLATFORM_DECODER.load(Ordering::Acquire);
        if create.is_null() {
            return None;
        }
        // SAFETY: the only value other than null is a `PlatformBitmapDecoderFactory`, stored by
        // `set_platform_bitmap_decoder`.
        let create = unsafe { std::mem::transmute::<*mut (), PlatformBitmapDecoderFactory>(create) };
        let decoder = create()?;
        Some(platform.get_or_init(|| decoder).clone())
    })
}
