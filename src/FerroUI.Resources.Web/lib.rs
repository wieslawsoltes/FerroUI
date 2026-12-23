//! Cross-platform asynchronous web resource transports and [`AppBuilderExtension`] for FerroUI.
//!
//! `ferroui-resources-web` is strictly opt-in and pay-for-use:
//! - Enable `http` for pooled, bounded-worker HTTPS/HTTP fetching on macOS, Windows, Linux, iOS, and Android.
//! - Enable `browser` for WebAssembly `fetch()` with `AbortController` cancellation, timeouts, and streaming caps.
//! - Enable `disk-cache` for a pure-Rust SHA-256 on-disk cache on native platforms.
//!
//! Installing a loader via [`AppBuilderExtension::with_web_resources`] wires the shared
//! [`ferroui_base::platform::IWebResourceLoader`] in `FerroLocator` so `AssetLoader::open_async`,
//! `AsyncBitmapImage`, XAML `<Image Source="https://..."/>`, `<ImageBrush Source="https://..."/>`,
//! `LoadedImageSurface`, `WebFontCollection`, `VirtualImagePipeline`, `SvgImage`, `BitmapIcon`,
//! `MarkdownTextBlock`, `LottieVisualSource`, and `PdfView` all share one unified async transport,
//! cache, security policy, and `Compositor` `MemoryTrimLevel` lifecycle.

#![forbid(unsafe_code)]

#[cfg(all(feature = "browser", target_family = "wasm"))]
mod browser_provider;
mod builder;
#[cfg(all(feature = "disk-cache", not(target_family = "wasm")))]
mod disk_cache;
#[cfg(all(feature = "http", not(target_family = "wasm")))]
mod http_provider;
mod options;

#[cfg(test)]
mod tests;

#[cfg(all(feature = "browser", target_family = "wasm"))]
pub use browser_provider::BrowserWebResourceProvider;
pub use builder::{AppBuilderExtension, WebResourcesBuilder};
#[cfg(all(feature = "disk-cache", not(target_family = "wasm")))]
pub use disk_cache::{DiskCachedResourceProvider, DiskWebResourceCache};
#[cfg(all(feature = "http", not(target_family = "wasm")))]
pub use http_provider::HttpWebResourceProvider;
pub use options::{BrowserFetchOptions, DiskCacheOptions, HttpResourceOptions, UrlValidator};
