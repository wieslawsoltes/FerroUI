//! `ferroui-controls-virtual-image`: memory-bounded, virtualization-aware asynchronous image loading
//! for FerroUI.
//!
//! Provides:
//! - [`VirtualImage`]: viewport-gated image control with preload margin, offscreen handle release,
//!   scroll debouncing, DPI-aware quantized decode sizing, placeholder/fallback display, and corner clipping.
//! - [`VirtualImageLoader`] / [`VirtualImageBrushLoader`]: attached properties for standard [`Image`](ferroui_controls::Image)
//!   and [`ImageBrush`](ferroui_base::media::ImageBrush).
//! - [`VirtualImagePipeline`] & [`VirtualImagePipelineBuilder`]: extensible source providers, format probing,
//!   priority-aware fetch/decode concurrency limiters, streaming SHA-256 [`DiskByteCache`], and byte-budgeted
//!   O(1) LRU [`MemoryImageStore`] with RAII [`ImageHandle`] leases and shared waiter cancellation.
//! - [`ImagePrefetcher`]: low-priority background prefetching for upcoming virtualized items.

extern crate self as ferroui_controls_virtual_image;

mod attached_loaders;
mod decode_size;
mod decoders;
mod disk_cache;
mod handle;
mod limiter;
mod memory_store;
mod pipeline;
mod prefetcher;
mod probe;
mod register_types;
mod rust_paths;
mod sources;
mod types;
mod virtual_image;

#[cfg(test)]
mod tests;

pub use attached_loaders::{
    VirtualImageBrushLoader, VirtualImageLoader, DEFAULT_ATTACHED_DEBOUNCE_MS,
};
pub use decode_size::{
    quantize_pixels, DecodeSizeCalculator, DEFAULT_DECODE_SIZE_STEP, MAX_DECODE_DIMENSION,
};
#[cfg(feature = "svg")]
pub use decoders::SvgImageDecoder;
pub use decoders::{
    IImageFormatDecoder, ImageDecodeContext, ImageDecoderRegistry, RasterImageDecoder,
};
pub use disk_cache::{
    sha256_hex, DiskByteCache, DiskByteCacheOptions, IByteCache, DEFAULT_DISK_CACHE_BYTES,
    DEFAULT_DISK_CACHE_MAX_AGE, DEFAULT_MAX_ENTRY_BYTES,
};
pub use handle::{DecodedImageResult, ImageHandle, RequestGenerationGate, RequestToken};
pub use limiter::{PriorityLimiter, PriorityPermit};
pub use memory_store::{
    IImageMemoryStore, ImageLoadFactory, MemoryCacheOptions, MemoryImageStore, NoOpMemoryStore,
    DEFAULT_MEMORY_CACHE_BYTES, DEFAULT_MEMORY_CACHE_ENTRIES, DEFAULT_SLIDING_EXPIRATION,
};
pub use pipeline::{
    AppBuilderVirtualImageExtensions, IImageLoaderService, ImageLoaderRef, VirtualImagePipeline,
    VirtualImagePipelineBuilder, DEFAULT_MAX_CONCURRENT_DECODES, DEFAULT_MAX_CONCURRENT_LOADS,
};
pub use prefetcher::ImagePrefetcher;
pub use probe::{
    extract_extension, parse_data_uri, probe_raster_dimensions, ImageFormatProbe, ParsedDataUri,
    PROBE_HEADER_BYTES,
};
pub use register_types::{register_types, ASSEMBLY};
#[cfg(all(feature = "browser", target_family = "wasm"))]
pub use sources::BrowserFetchSourceProvider;
#[cfg(all(feature = "http", not(target_family = "wasm")))]
pub use sources::HttpSourceProvider;
pub use sources::{
    is_network_uri, read_limited, AssetSourceProvider, DataUriSourceProvider, HttpImageOptions,
    IImageSourceProvider, ImageSourcePayload, LocalFileSourceProvider, WebResourceSourceProvider,
    DEFAULT_MAX_SOURCE_BYTES,
};
pub use types::{
    ImageCacheKey, ImageFetchRequest, ImageLoadError, ImageLoadPriority, ImageLoadState,
};
pub use virtual_image::{
    VirtualImage, DEFAULT_DEBOUNCE_DELAY_MS, DEFAULT_VIEWPORT_PRELOAD_MARGIN,
};
