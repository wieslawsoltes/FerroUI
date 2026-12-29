//! Pure bitmap, writeable bitmap, pixel-format, interpolation, blending, and transcoding contracts.

mod bitmap;
mod bitmap_blending_mode;
mod bitmap_interpolation_mode;
#[doc(hidden)]
pub mod bitmap_memory;
#[doc(hidden)]
pub mod image_fetcher;
#[doc(hidden)]
pub mod image_workers;
#[doc(hidden)]
pub mod pixel_format_readers;
#[doc(hidden)]
pub mod pixel_format_transcoder;
#[doc(hidden)]
pub mod pixel_format_writer;
mod writeable_bitmap;

pub use bitmap::Bitmap;
#[doc(hidden)]
pub use bitmap::create_bitmap_ref;
pub use bitmap_blending_mode::BitmapBlendingMode;
pub use bitmap_interpolation_mode::BitmapInterpolationMode;
#[doc(hidden)]
pub use bitmap_memory::BitmapMemory;
pub use ferroui_graphics_contracts::platform::imaging::{
    BitmapEncoderOptions, CompressionLevel, JpegBitmapEncoderOptions, PngBitmapEncoderOptions,
};
pub use image_fetcher::{
    set_platform_image_fetcher, IImageFetcher, ImageFetchError, ImageFetchResult, ImageFetchSink,
    PlatformImageFetcherFactory,
};
pub use writeable_bitmap::WriteableBitmap;
