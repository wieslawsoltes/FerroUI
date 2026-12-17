//! Bitmaps and imaging options.

mod bitmap_blending_mode;
mod bitmap_interpolation_mode;

pub use bitmap_blending_mode::BitmapBlendingMode;
pub use bitmap_interpolation_mode::BitmapInterpolationMode;

// --- bitmaps ---

mod async_bitmap_image;
mod bitmap;
mod bitmap_encoder_options;
mod bitmap_image;
mod bitmap_image_options;
mod bitmap_memory;
mod cropped_bitmap;
mod i_bitmap;
mod image_cache;
mod image_fetcher;
mod image_workers;
mod jpeg_bitmap_encoder_options;
mod pixel_format_readers;
pub(crate) mod pixel_format_transcoder;
mod pixel_format_writer;
mod png_bitmap_encoder_options;
mod render_target_bitmap;
mod writeable_bitmap;

pub use async_bitmap_image::{AsyncBitmapImage, AsyncImageLoadStatus, AsyncImageOptions};
pub use bitmap::Bitmap;
pub use bitmap_image::{BitmapImage, DownloadProgressEventArgs};
pub use bitmap_image_options::{BitmapCreateOptions, DecodePixelType};
#[doc(hidden)]
pub use bitmap_memory::BitmapMemory;
pub use bitmap_encoder_options::BitmapEncoderOptions;
pub use cropped_bitmap::{CroppedBitmap, CroppedBitmapImpl, CroppedBitmapImplExt, CroppedBitmapVTable};
pub use i_bitmap::IBitmap;
pub use image_cache::{ImageCache, ImageCacheKey, ImageCacheStatistics};
pub use image_fetcher::{
    set_platform_image_fetcher, IImageFetcher, ImageFetchError, ImageFetchResult, ImageFetchSink,
    PlatformImageFetcherFactory,
};
pub use jpeg_bitmap_encoder_options::JpegBitmapEncoderOptions;
pub use png_bitmap_encoder_options::{CompressionLevel, PngBitmapEncoderOptions};
pub use render_target_bitmap::RenderTargetBitmap;
pub use writeable_bitmap::WriteableBitmap;

#[cfg(test)]
mod bitmap_image_tests;
#[cfg(test)]
mod image_cache_tests;
#[cfg(test)]
mod imaging_tests;
