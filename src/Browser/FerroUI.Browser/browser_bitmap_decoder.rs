//! The [`IAsyncBitmapDecoder`] of the browser (#1908): images are decoded in a web worker with
//! `createImageBitmap` (resized by the browser to the decode size with `resizeWidth` and
//! `resizeHeight`) or `ImageDecoder` where `createImageBitmap` is missing, drawn into an
//! `OffscreenCanvas` and read back as RGBA pixels, which the UI thread copies into a bitmap of the
//! backend (`Bitmap::from_decoded`).
//!
//! Handed over by the platform with `set_platform_bitmap_decoder` (a hook only the decoding of a
//! bitmap image reads); made, and the worker started, by the first image.
//! `Bitmap::decode_async` asks it only when the backend's decoder cannot run on a thread of the
//! module (a module built without threads), and decodes on the UI thread when it fails (a browser
//! without `OffscreenCanvas` in workers, a format the browser does not read, a canvas over the
//! browser's size limit).

use ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode;
use ferroui_graphics_contracts::platform::{AlphaFormat, PixelFormats};
use ferroui_rendering_contracts::platform::{DecodedImage, DecodedImageFuture, IAsyncBitmapDecoder};
use ferroui_geometry::PixelSize;

/// The decoder of the browser, in a web worker.
#[derive(Default)]
pub struct BrowserBitmapDecoder;

impl IAsyncBitmapDecoder for BrowserBitmapDecoder {
    #[cfg(target_arch = "wasm32")]
    fn decode(
        &self,
        bytes: &[u8],
        width: i32,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> DecodedImageFuture {
        use crate::interop::image_decoding_helper as page;

        let pending = page::decode(bytes, width.max(0), height.max(0), resize_quality(interpolation_mode));
        Box::pin(async move {
            let decoded = pending.await.map_err(std::io::Error::from)?;
            let (pixels, width, height) = page::take_pixels(&decoded);
            decoded_image(pixels, width, height)
        })
    }

    /// Without a page (the host tests) there is no worker to decode in.
    #[cfg(not(target_arch = "wasm32"))]
    fn decode(&self, _: &[u8], _: i32, _: i32, _: BitmapInterpolationMode) -> DecodedImageFuture {
        Box::pin(std::future::ready(Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "there is no page to decode in",
        ))))
    }
}

/// The `resizeQuality` of `createImageBitmap` for an interpolation mode.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn resize_quality(mode: BitmapInterpolationMode) -> &'static str {
    match mode {
        BitmapInterpolationMode::None => "pixelated",
        BitmapInterpolationMode::LowQuality => "low",
        BitmapInterpolationMode::MediumQuality => "medium",
        BitmapInterpolationMode::HighQuality | BitmapInterpolationMode::Unspecified => "high",
    }
}

/// The decoded image of the pixels the worker answered with: RGBA rows without padding, not
/// premultiplied (what `getImageData` gives).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn decoded_image(pixels: Vec<u8>, width: u32, height: u32) -> std::io::Result<DecodedImage> {
    let expected = width as u64 * height as u64 * 4;
    if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 || pixels.len() as u64 != expected {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("the decoder answered {} bytes for {width}x{height} pixels", pixels.len()),
        ));
    }
    Ok(DecodedImage::new(pixels, PixelSize::new(width as i32, height as i32), PixelFormats::RGBA8888, AlphaFormat::Unpremul))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;

    #[test]
    fn interpolation_modes_map_to_resize_qualities() {
        assert_eq!("pixelated", resize_quality(BitmapInterpolationMode::None));
        assert_eq!("low", resize_quality(BitmapInterpolationMode::LowQuality));
        assert_eq!("medium", resize_quality(BitmapInterpolationMode::MediumQuality));
        assert_eq!("high", resize_quality(BitmapInterpolationMode::HighQuality));
        assert_eq!("high", resize_quality(BitmapInterpolationMode::Unspecified));
    }

    #[test]
    fn the_pixels_of_the_worker_are_unpremultiplied_rgba_rows() {
        let image = decoded_image(vec![1; 3 * 2 * 4], 3, 2).unwrap();
        assert_eq!(PixelSize::new(3, 2), image.size);
        assert_eq!(12, image.stride);
        assert_eq!(PixelFormats::RGBA8888, image.format);
        assert_eq!(AlphaFormat::Unpremul, image.alpha_format);
    }

    #[test]
    fn pixels_that_do_not_fill_the_size_are_refused() {
        for (length, width, height) in [(23, 3, 2), (25, 3, 2), (0, 0, 0), (4, 1, 0)] {
            let error = decoded_image(vec![0; length], width, height).unwrap_err();
            assert_eq!(std::io::ErrorKind::InvalidData, error.kind(), "{length} {width}x{height}");
        }
    }

    #[test]
    fn without_a_page_the_decoder_fails_so_the_ui_thread_decodes() {
        let future = BrowserBitmapDecoder.decode(&[1, 2], 0, 0, BitmapInterpolationMode::HighQuality);
        let waker = std::task::Waker::noop();
        let mut context = std::task::Context::from_waker(waker);
        let mut future = future;
        match Future::poll(future.as_mut(), &mut context) {
            std::task::Poll::Ready(Err(error)) => assert_eq!(std::io::ErrorKind::Unsupported, error.kind()),
            _ => panic!("the decoder of the host fails at once"),
        }
    }
}
