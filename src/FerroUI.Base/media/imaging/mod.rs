//! Bitmaps and imaging options.

pub use ferroui_rendering_contracts::media::imaging::{
    bitmap_memory, image_fetcher, image_workers, pixel_format_readers, pixel_format_transcoder, pixel_format_writer,
    set_platform_image_fetcher, BitmapBlendingMode, BitmapEncoderOptions, BitmapInterpolationMode, BitmapMemory,
    CompressionLevel, IImageFetcher, ImageFetchError, ImageFetchResult, ImageFetchSink, JpegBitmapEncoderOptions,
    PlatformImageFetcherFactory, PngBitmapEncoderOptions,
};

// --- bitmaps ---

mod async_bitmap_image;
mod bitmap;
mod bitmap_image;
mod bitmap_image_options;
mod cropped_bitmap;
mod i_bitmap;
mod image_cache;
mod render_target_bitmap;
mod writeable_bitmap;

pub use async_bitmap_image::{AsyncBitmapImage, AsyncImageLoadStatus, AsyncImageOptions};
pub use bitmap::Bitmap;
pub use bitmap_image::{BitmapImage, DownloadProgressEventArgs};
pub use bitmap_image_options::{BitmapCreateOptions, DecodePixelType};
pub use cropped_bitmap::{CroppedBitmap, CroppedBitmapImpl, CroppedBitmapImplExt, CroppedBitmapVTable};
pub use i_bitmap::IBitmap;
pub use image_cache::{ImageCache, ImageCacheKey, ImageCacheStatistics};
pub use render_target_bitmap::RenderTargetBitmap;
pub use writeable_bitmap::WriteableBitmap;

#[cfg(test)]
mod bitmap_image_tests;
#[cfg(test)]
mod image_cache_tests;
#[cfg(test)]
mod imaging_tests;
