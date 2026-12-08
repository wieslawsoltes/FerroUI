//! Decoding of images off the UI thread (#1908): the decoder a backend hands out, which runs on any
//! thread, and the decoded image that does not belong to a backend.

use super::{AlphaFormat, PixelFormat, SharedBitmapImpl};
use crate::media::imaging::BitmapInterpolationMode;
use crate::{PixelSize, Vector};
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

/// The decoder of a backend whose bitmaps can be made on any thread
/// ([`IPlatformRenderInterface::bitmap_decoder`](super::IPlatformRenderInterface::bitmap_decoder)).
/// It decodes straight into a bitmap of the backend, so the pixels are not copied again on the UI
/// thread.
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
/// there (#1908): the browser's `createImageBitmap` in a web worker. Bound in the locator by a
/// platform crate; [`Bitmap::decode_async`](crate::media::imaging::Bitmap::decode_async) uses it
/// when the backend's [`IBitmapDecoder`] cannot run on a worker thread of the process (a target
/// without threads), and decodes on the UI thread when it fails.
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
