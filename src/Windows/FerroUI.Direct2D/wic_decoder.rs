//! The decoder of the backend on the image workers (#1908, docs/porting/memory-and-lifetimes.md,
//! section 3): WIC on the calling thread with a factory of that thread, the scaler of WIC for the
//! decode sizes of a `BitmapImage`, and the pixels uploaded to a bitmap of the backend there. The
//! decoding holds no lock of the backend: only the upload of the finished pixels does.

use crate::bitmap::Bitmap;
use crate::ffi;
use ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode;
use ferroui_rendering_contracts::platform::{IBitmapDecoder, SharedBitmapImpl};
use ferroui_rendering_contracts::PixelSize;
use std::io;
use std::sync::Arc;

/// The largest side of a bitmap of the backend (the texture limit of Direct3D 11 feature level
/// 11.0, as `d2_decode` checks).
pub(crate) const MAX_SIDE: i32 = 16_384;

/// The size an image of `natural` size is decoded to for a decode `width` and `height`: 0 for both
/// is its own size, one of them keeps the aspect ratio (rounded down, at least 1), both is exactly
/// that size. The same rules as the decoding on the UI thread (`resized` in `lib.rs`).
pub(crate) fn target_size(natural: PixelSize, width: i32, height: i32) -> PixelSize {
    match (width.max(0), height.max(0)) {
        (0, 0) => natural,
        (width, 0) => PixelSize::new(
            width,
            (natural.height as f64 * width as f64 / natural.width.max(1) as f64).floor().max(1.0) as i32,
        ),
        (0, height) => PixelSize::new(
            (natural.width as f64 * height as f64 / natural.height.max(1) as f64).floor().max(1.0) as i32,
            height,
        ),
        (width, height) => PixelSize::new(width, height),
    }
}

/// Whether a bitmap of `size` can be made: positive and within [`MAX_SIDE`].
pub(crate) fn check_size(size: PixelSize) -> io::Result<()> {
    if size.width <= 0 || size.height <= 0 || size.width > MAX_SIDE || size.height > MAX_SIDE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("a decoded image of {}x{} pixels is outside the bitmap limits of Direct2D", size.width, size.height),
        ));
    }
    Ok(())
}

/// The `WICBitmapInterpolationMode` of an interpolation mode: nearest neighbour, linear, Fant (an
/// area average, which suits downscaling) and the high-quality cubic of Windows 10.
pub(crate) fn wic_interpolation(mode: BitmapInterpolationMode) -> i32 {
    const NEAREST_NEIGHBOR: i32 = 0;
    const LINEAR: i32 = 1;
    const FANT: i32 = 3;
    const HIGH_QUALITY_CUBIC: i32 = 4;
    match mode {
        BitmapInterpolationMode::None => NEAREST_NEIGHBOR,
        BitmapInterpolationMode::LowQuality => LINEAR,
        BitmapInterpolationMode::Unspecified | BitmapInterpolationMode::MediumQuality => FANT,
        BitmapInterpolationMode::HighQuality => HIGH_QUALITY_CUBIC,
    }
}

/// Decoded premultiplied BGRA rows without padding.
pub(crate) struct WicPixels {
    pub(crate) size: PixelSize,
    pub(crate) pixels: Vec<u8>,
}

/// An image opened by WIC; closed when dropped.
struct Opened(ffi::Ptr);

impl Drop for Opened {
    fn drop(&mut self) {
        unsafe { ffi::d2_wic_close(self.0) }
    }
}

/// Decodes `bytes` on this thread to the size [`target_size`] gives for `width` and `height`.
pub(crate) fn decode_pixels(
    bytes: &[u8],
    width: i32,
    height: i32,
    interpolation_mode: BitmapInterpolationMode,
) -> io::Result<WicPixels> {
    let (mut natural_width, mut natural_height) = (0u32, 0u32);
    let opened = unsafe { ffi::d2_wic_open(bytes.as_ptr(), bytes.len(), &mut natural_width, &mut natural_height) };
    if opened.is_null() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "WIC could not decode this image"));
    }
    // `bytes` outlives the opened image: it is closed at the end of this function.
    let opened = Opened(opened);
    let natural = PixelSize::new(
        natural_width.min(i32::MAX as u32) as i32,
        natural_height.min(i32::MAX as u32) as i32,
    );
    let size = target_size(natural, width, height);
    check_size(size)?;
    let mut pixels = vec![0u8; size.width as usize * size.height as usize * 4];
    let copied = unsafe {
        ffi::d2_wic_copy(
            opened.0,
            size.width as u32,
            size.height as u32,
            wic_interpolation(interpolation_mode),
            pixels.as_mut_ptr(),
            pixels.len(),
        )
    };
    if copied == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "WIC could not decode this image"));
    }
    Ok(WicPixels { size, pixels })
}

/// `IBitmapDecoder` of the backend: hands out bitmaps decoded on the calling thread.
pub(crate) struct WicBitmapDecoder;

impl IBitmapDecoder for WicBitmapDecoder {
    fn decode(
        &self,
        bytes: &[u8],
        width: i32,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<Arc<SharedBitmapImpl>> {
        Ok(Arc::new(Bitmap::decode_bytes_to_size(bytes, width, height, interpolation_mode)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_rendering_contracts::platform::IBitmapImpl;

    #[test]
    fn target_sizes() {
        let natural = PixelSize::new(400, 300);
        assert_eq!(target_size(natural, 0, 0), natural);
        assert_eq!(target_size(natural, -5, 0), natural);
        assert_eq!(target_size(natural, 200, 0), PixelSize::new(200, 150));
        assert_eq!(target_size(natural, 0, 100), PixelSize::new(133, 100));
        assert_eq!(target_size(natural, 64, 64), PixelSize::new(64, 64));
        // A thin image keeps one row.
        assert_eq!(target_size(PixelSize::new(1000, 1), 10, 0), PixelSize::new(10, 1));
    }

    #[test]
    fn size_limits() {
        assert!(check_size(PixelSize::new(1, 1)).is_ok());
        assert!(check_size(PixelSize::new(MAX_SIDE, MAX_SIDE)).is_ok());
        assert!(check_size(PixelSize::new(MAX_SIDE + 1, 10)).is_err());
        assert!(check_size(PixelSize::new(0, 10)).is_err());
    }

    #[test]
    fn interpolation_modes() {
        assert_eq!(wic_interpolation(BitmapInterpolationMode::None), 0);
        assert_eq!(wic_interpolation(BitmapInterpolationMode::LowQuality), 1);
        assert_eq!(wic_interpolation(BitmapInterpolationMode::Unspecified), 3);
        assert_eq!(wic_interpolation(BitmapInterpolationMode::MediumQuality), 3);
        assert_eq!(wic_interpolation(BitmapInterpolationMode::HighQuality), 4);
    }

    /// A PNG of `size` opaque white pixels, encoded by the backend.
    fn png(size: PixelSize) -> Vec<u8> {
        let bitmap = Bitmap::new(size, ferroui_rendering_contracts::Vector::new(96., 96.));
        bitmap.write(&vec![255u8; size.width as usize * size.height as usize * 4]);
        let mut png = Vec::new();
        bitmap.save(&mut png, &ferroui_rendering_contracts::media::imaging::PngBitmapEncoderOptions::default().into()).unwrap();
        png
    }

    #[test]
    fn decodes_on_a_worker_thread() {
        let png = png(PixelSize::new(8, 4));
        let result = std::thread::spawn(move || {
            let natural = decode_pixels(&png, 0, 0, BitmapInterpolationMode::Unspecified).unwrap();
            let scaled = decode_pixels(&png, 4, 0, BitmapInterpolationMode::HighQuality).unwrap();
            let bitmap = Bitmap::decode_bytes_to_size(&png, 0, 2, BitmapInterpolationMode::LowQuality).unwrap();
            (natural.size, natural.pixels, scaled.size, scaled.pixels.len(), bitmap.pixel_size())
        })
        .join()
        .unwrap();
        assert_eq!(result.0, PixelSize::new(8, 4));
        assert!(result.1.iter().all(|&byte| byte == 255));
        assert_eq!((result.2, result.3), (PixelSize::new(4, 2), 32));
        assert_eq!(result.4, PixelSize::new(4, 2));
        assert!(decode_pixels(b"not an image", 0, 0, BitmapInterpolationMode::Unspecified).is_err());
    }
}
