//! Virtual image loading pipeline, builder, default singleton management, and `AppBuilder` extension.

use crate::decoders::{IImageFormatDecoder, ImageDecodeContext, ImageDecoderRegistry, RasterImageDecoder};
use crate::disk_cache::{DiskByteCache, DiskByteCacheOptions, IByteCache};
use crate::handle::{DecodedImageResult, ImageHandle};
use crate::limiter::PriorityLimiter;
use crate::memory_store::{IImageMemoryStore, MemoryCacheOptions, MemoryImageStore, NoOpMemoryStore};
use crate::probe::{extract_extension, ImageFormatProbe};
use crate::sources::{
    is_network_uri, AssetSourceProvider, DataUriSourceProvider, IImageSourceProvider,
    ImageSourcePayload, LocalFileSourceProvider, WebResourceSourceProvider,
};
use crate::types::{ImageFetchRequest, ImageLoadError};
use ferroui_base::platform::MemoryTrimLevel;
use ferroui_controls::AppBuilder;
use ferroui_system::threading::CancellationToken;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;

/// Default maximum concurrent fetch operations.
pub const DEFAULT_MAX_CONCURRENT_LOADS: usize = 6;
/// Default maximum concurrent decode operations.
pub const DEFAULT_MAX_CONCURRENT_DECODES: usize = 4;

/// Identity-compared handle wrapping an [`IImageLoaderService`] for storage in FerroUI properties.
#[derive(Clone)]
pub struct ImageLoaderRef(pub Rc<dyn IImageLoaderService>);

impl ImageLoaderRef {
    /// Wraps an [`IImageLoaderService`] reference for property assignment.
    pub fn new(service: Rc<dyn IImageLoaderService>) -> Self {
        Self(service)
    }

    /// Returns the underlying service reference.
    pub fn service(&self) -> &Rc<dyn IImageLoaderService> {
        &self.0
    }
}

impl PartialEq for ImageLoaderRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ImageLoaderRef {}

impl std::fmt::Debug for ImageLoaderRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ImageLoaderRef")
            .field(&(Rc::as_ptr(&self.0) as *const ()))
            .finish()
    }
}

impl From<Rc<VirtualImagePipeline>> for ImageLoaderRef {
    fn from(pipeline: Rc<VirtualImagePipeline>) -> Self {
        Self(pipeline)
    }
}

impl From<Rc<dyn IImageLoaderService>> for ImageLoaderRef {
    fn from(service: Rc<dyn IImageLoaderService>) -> Self {
        Self(service)
    }
}

ferroui_base::styled_value!(shared ImageLoaderRef);

/// Core service interface implemented by [`VirtualImagePipeline`] and mock test pipelines.
pub trait IImageLoaderService {
    /// Loads (or retrieves from cache) an image for `request`, returning a leased [`ImageHandle`].
    fn load(
        self: Rc<Self>,
        request: ImageFetchRequest,
        cancellation_token: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageHandle>, ImageLoadError>>>>;

    /// Evicts `ratio` (`0.0..=1.0`) of least-recently-used decoded images from memory.
    fn trim_memory(&self, ratio: f64);

    /// Trims cached decoded images according to [`MemoryTrimLevel`].
    fn trim_memory_level(&self, level: MemoryTrimLevel);

    /// Clears all strong cached decoded images from memory.
    fn clear_memory(&self);

    /// Permanently disposes the pipeline, canceling queued work and releasing unleased images.
    fn dispose(&self);
}

ferroui_base::ferro_thread_local! {
    static DEFAULT_PIPELINE: RefCell<Option<Rc<dyn IImageLoaderService>>> = const { RefCell::new(None) };
}

/// Orchestrates source resolution, persistent byte caching, priority-limited fetching/decoding,
/// format sniffing, and byte-budgeted LRU memory caching with active-handle leases.
pub struct VirtualImagePipeline {
    source_providers: Vec<Rc<dyn IImageSourceProvider>>,
    decoder_registry: ImageDecoderRegistry,
    memory_store: Rc<dyn IImageMemoryStore>,
    byte_cache: Option<Arc<dyn IByteCache>>,
    fetch_limiter: PriorityLimiter,
    decode_limiter: PriorityLimiter,
    disposed: Cell<bool>,
    _trim_subscription: RefCell<Option<ferroui_base::reactive::Subscription>>,
}

impl VirtualImagePipeline {
    /// Returns the UI-thread default pipeline, lazily creating one with default bounded
    /// settings (64 MiB / 256 entries / 5 min sliding expiration) if not yet configured.
    pub fn default_pipeline() -> Rc<dyn IImageLoaderService> {
        DEFAULT_PIPELINE.with(|slot| {
            let mut guard = slot.borrow_mut();
            if let Some(existing) = guard.as_ref() {
                return existing.clone();
            }
            let created: Rc<dyn IImageLoaderService> = VirtualImagePipelineBuilder::new().build();
            *guard = Some(created.clone());
            created
        })
    }

    /// Replaces the default pipeline on the current UI thread, optionally disposing the previous one.
    pub fn set_default(pipeline: Rc<dyn IImageLoaderService>, dispose_previous: bool) {
        let previous = DEFAULT_PIPELINE.with(|slot| {
            let mut guard = slot.borrow_mut();
            if guard.as_ref().is_some_and(|cur| Rc::ptr_eq(cur, &pipeline)) {
                return None;
            }
            guard.replace(pipeline)
        });
        if dispose_previous {
            if let Some(prev) = previous {
                prev.dispose();
            }
        }
    }

    /// Resets the default pipeline to unset, optionally disposing the previous one.
    pub fn reset_default(dispose_previous: bool) {
        let previous = DEFAULT_PIPELINE.with(|slot| slot.borrow_mut().take());
        if dispose_previous {
            if let Some(prev) = previous {
                prev.dispose();
            }
        }
    }

    /// Forwards an OS/compositor [`MemoryTrimLevel`] to the currently installed default pipeline (if any).
    pub fn trim_default_for_level(level: MemoryTrimLevel) {
        let current = DEFAULT_PIPELINE.with(|slot| slot.borrow().clone());
        if let Some(pipeline) = current {
            pipeline.trim_memory_level(level);
        }
    }

    /// Returns the underlying [`IImageMemoryStore`].
    pub fn memory_store(&self) -> &Rc<dyn IImageMemoryStore> {
        &self.memory_store
    }

    /// Returns the registered [`ImageDecoderRegistry`].
    pub fn decoders(&self) -> &ImageDecoderRegistry {
        &self.decoder_registry
    }

    /// Returns the optional persistent [`IByteCache`].
    pub fn byte_cache(&self) -> Option<&Arc<dyn IByteCache>> {
        self.byte_cache.as_ref()
    }

    async fn fetch_and_decode(
        self: Rc<Self>,
        request: ImageFetchRequest,
        disk_key: String,
        token: CancellationToken,
    ) -> Result<Option<DecodedImageResult>, ImageLoadError> {
        if self.disposed.get() {
            return Err(ImageLoadError::Disposed);
        }
        if token.is_cancelled() {
            return Err(ImageLoadError::Canceled);
        }

        let mut extension = extract_extension(&request.source);
        let mut content_type: Option<String> = None;
        let mut payload_bytes: Option<Vec<u8>> = None;

        // 1. Check persistent disk cache first for network URIs.
        if let Some(cache) = self.byte_cache.as_ref().filter(|_| is_network_uri(&request.source)) {
            let cache = cache.clone();
            let key_clone = disk_key.clone();
            #[cfg(not(target_family = "wasm"))]
            {
                payload_bytes = crate::sources::run_blocking(move || cache.try_read(&key_clone), &token).await?;
            }
            #[cfg(target_family = "wasm")]
            {
                payload_bytes = cache.try_read(&key_clone)?;
            }
        }

        // 2. On miss, acquire priority fetch permit and query registered source providers in order.
        if payload_bytes.is_none() {
            let _fetch_permit = self.fetch_limiter.enter(request.priority, &token).await?;
            let Some(fetched) = self.open_from_providers(&request, &token).await? else {
                return Ok(None);
            };
            content_type = fetched.content_type;
            if extension.is_none() {
                extension = fetched.file_extension;
            }
            if fetched.is_cacheable_network_source {
                if let Some(cache) = self.byte_cache.as_ref() {
                    let cache = cache.clone();
                    let key_clone = disk_key.clone();
                    let bytes_to_store = fetched.bytes.clone();
                    #[cfg(not(target_family = "wasm"))]
                    {
                        let _ = crate::sources::run_blocking(
                            move || cache.store(&key_clone, &bytes_to_store),
                            &token,
                        )
                        .await;
                    }
                    #[cfg(target_family = "wasm")]
                    {
                        let _ = cache.store(&key_clone, &bytes_to_store);
                    }
                }
            }
            payload_bytes = Some(fetched.bytes);
        }

        let Some(bytes) = payload_bytes else {
            return Ok(None);
        };
        if token.is_cancelled() {
            return Err(ImageLoadError::Canceled);
        }

        // 3. Acquire priority decode permit and sniff header bytes to resolve format decoder.
        let _decode_permit = self.decode_limiter.enter(request.priority, &token).await?;
        if token.is_cancelled() {
            return Err(ImageLoadError::Canceled);
        }

        let probe = ImageFormatProbe::new(
            &request.source,
            &bytes,
            content_type.as_deref(),
            extension.as_deref(),
            request.format_hint.as_deref(),
        );
        let Some(decoder) = self.decoder_registry.resolve(&probe) else {
            return Err(ImageLoadError::UnsupportedFormat(
                probe
                    .detect_known_format_id()
                    .unwrap_or("unknown")
                    .to_owned(),
            ));
        };

        let ctx = ImageDecodeContext {
            bytes: &bytes,
            probe: &probe,
            target_width: request.decode_width,
            target_height: request.decode_height,
            cancellation_token: &token,
        };
        let result = decoder.decode(&ctx)?;
        if token.is_cancelled() {
            return Err(ImageLoadError::Canceled);
        }
        Ok(Some(result))
    }

    async fn open_from_providers(
        &self,
        request: &ImageFetchRequest,
        token: &CancellationToken,
    ) -> Result<Option<ImageSourcePayload>, ImageLoadError> {
        for provider in &self.source_providers {
            if token.is_cancelled() {
                return Err(ImageLoadError::Canceled);
            }
            if let Some(payload) = provider.fetch(request, token).await? {
                return Ok(Some(payload));
            }
        }
        Ok(None)
    }
}

impl IImageLoaderService for VirtualImagePipeline {
    fn load(
        self: Rc<Self>,
        request: ImageFetchRequest,
        cancellation_token: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageHandle>, ImageLoadError>>>> {
        Box::pin(async move {
            if self.disposed.get() {
                return Err(ImageLoadError::Disposed);
            }
            let key = request.cache_key();
            let disk_key = key.to_disk_key().to_owned();
            let pipeline = self.clone();
            let store = self.memory_store.clone();
            store
                .get_or_load(
                    key,
                    Box::new(move |shared_token| {
                        Box::pin(pipeline.fetch_and_decode(request, disk_key, shared_token))
                    }),
                    cancellation_token,
                )
                .await
        })
    }

    fn trim_memory(&self, ratio: f64) {
        self.memory_store.trim_memory(ratio);
    }

    fn trim_memory_level(&self, level: MemoryTrimLevel) {
        crate::attached_loaders::sweep_dead_attached_states();
        self.memory_store.trim_memory_level(level);
    }

    fn clear_memory(&self) {
        crate::attached_loaders::sweep_dead_attached_states();
        self.memory_store.clear();
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        let _ = self._trim_subscription.borrow_mut().take();
        crate::attached_loaders::sweep_dead_attached_states();
        self.fetch_limiter.dispose();
        self.decode_limiter.dispose();
        self.memory_store.dispose();
    }
}

/// Fluent builder for constructing a [`VirtualImagePipeline`].
pub struct VirtualImagePipelineBuilder {
    memory_options: Option<MemoryCacheOptions>,
    custom_memory_store: Option<Rc<dyn IImageMemoryStore>>,
    byte_cache: Option<Arc<dyn IByteCache>>,
    source_providers: Vec<Rc<dyn IImageSourceProvider>>,
    decoders: Vec<Rc<dyn IImageFormatDecoder>>,
    max_concurrent_loads: usize,
    max_concurrent_decodes: usize,
    include_default_providers: bool,
    include_default_raster_decoder: bool,
}

impl Default for VirtualImagePipelineBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl VirtualImagePipelineBuilder {
    /// Creates a builder with default 64 MiB / 256-entry LRU memory cache, built-in
    /// `data:` / asset / local-file providers, built-in raster decoder, and 6/4 concurrency limits.
    pub fn new() -> Self {
        Self {
            memory_options: Some(MemoryCacheOptions::default()),
            custom_memory_store: None,
            byte_cache: None,
            source_providers: Vec::new(),
            decoders: Vec::new(),
            max_concurrent_loads: DEFAULT_MAX_CONCURRENT_LOADS,
            max_concurrent_decodes: DEFAULT_MAX_CONCURRENT_DECODES,
            include_default_providers: true,
            include_default_raster_decoder: true,
        }
    }

    /// Configures the bounded LRU [`MemoryImageStore`] options.
    pub fn use_memory_cache(mut self, options: MemoryCacheOptions) -> Self {
        self.memory_options = Some(options);
        self.custom_memory_store = None;
        self
    }

    /// Supplies a custom [`IImageMemoryStore`] implementation.
    pub fn use_memory_store(mut self, store: Rc<dyn IImageMemoryStore>) -> Self {
        self.custom_memory_store = Some(store);
        self.memory_options = None;
        self
    }

    /// Disables strong memory caching completely (images drop immediately when no handle is active).
    pub fn disable_memory_cache(mut self) -> Self {
        self.memory_options = None;
        self.custom_memory_store = Some(NoOpMemoryStore::new());
        self
    }

    /// Enables the persistent SHA-256 [`DiskByteCache`] with `options`.
    pub fn use_disk_cache(mut self, options: DiskByteCacheOptions) -> Self {
        self.byte_cache = Some(DiskByteCache::new(options));
        self
    }

    /// Supplies a custom [`IByteCache`] implementation.
    pub fn use_byte_cache(mut self, cache: Arc<dyn IByteCache>) -> Self {
        self.byte_cache = Some(cache);
        self
    }

    /// Enables HTTP/HTTPS image fetching on desktop/mobile (`http` feature).
    #[cfg(all(feature = "http", not(target_family = "wasm")))]
    pub fn use_http(mut self, options: crate::sources::HttpImageOptions) -> Self {
        self.source_providers
            .push(Rc::new(crate::sources::HttpSourceProvider::new(options)));
        self
    }

    /// Enables Browser `fetch()` image loading on WebAssembly (`browser` feature).
    #[cfg(all(feature = "browser", target_family = "wasm"))]
    pub fn use_browser_fetch(mut self, max_size: usize) -> Self {
        self.source_providers
            .push(Rc::new(crate::sources::BrowserFetchSourceProvider::new(max_size)));
        self
    }

    /// Enables vector SVG decoding via `ferroui-svg` (`svg` feature).
    #[cfg(feature = "svg")]
    pub fn use_svg(mut self, limits: ferroui_svg::SvgLimits) -> Self {
        self.decoders
            .push(Rc::new(crate::decoders::SvgImageDecoder::new(limits)));
        self
    }

    /// Bridges an explicit universal [`ferroui_base::platform::IWebResourceLoader`] into the
    /// pipeline (note: the default pipeline already delegates automatically to
    /// `WebResourceLoader::try_current()` when registered).
    pub fn use_web_resources(
        mut self,
        loader: Option<Rc<dyn ferroui_base::platform::IWebResourceLoader>>,
        max_size: usize,
    ) -> Self {
        self.source_providers
            .push(Rc::new(WebResourceSourceProvider::new(loader, max_size)));
        self
    }

    /// Registers an additional custom [`IImageSourceProvider`].
    pub fn add_source_provider(mut self, provider: Rc<dyn IImageSourceProvider>) -> Self {
        self.source_providers.push(provider);
        self
    }

    /// Registers an additional custom [`IImageFormatDecoder`].
    pub fn add_format_decoder(mut self, decoder: Rc<dyn IImageFormatDecoder>) -> Self {
        self.decoders.push(decoder);
        self
    }

    /// Disables the built-in default source providers (`data:`, assets, local files).
    pub fn without_default_providers(mut self) -> Self {
        self.include_default_providers = false;
        self
    }

    /// Disables the built-in [`RasterImageDecoder`].
    pub fn without_default_raster_decoder(mut self) -> Self {
        self.include_default_raster_decoder = false;
        self
    }

    /// Configures fetch and decode concurrency limits (clamped to `>= 1`).
    pub fn with_concurrency(mut self, max_concurrent_loads: usize, max_concurrent_decodes: usize) -> Self {
        self.max_concurrent_loads = max_concurrent_loads.max(1);
        self.max_concurrent_decodes = max_concurrent_decodes.max(1);
        self
    }

    /// Builds the configured [`VirtualImagePipeline`].
    pub fn build(self) -> Rc<VirtualImagePipeline> {
        let mut providers = self.source_providers;
        if self.include_default_providers {
            providers.push(Rc::new(DataUriSourceProvider::default()));
            providers.push(Rc::new(AssetSourceProvider::default()));
            providers.push(Rc::new(LocalFileSourceProvider::default()));
            providers.push(Rc::new(WebResourceSourceProvider::default()));
        }
        providers.sort_by_key(|p| p.order());

        let mut registry = ImageDecoderRegistry::new();
        if self.include_default_raster_decoder {
            registry.register(Rc::new(RasterImageDecoder::default()));
        }
        for decoder in self.decoders {
            registry.register(decoder);
        }

        let memory_store: Rc<dyn IImageMemoryStore> = match self.custom_memory_store {
            Some(store) => store,
            None => match self.memory_options {
                Some(opts) => MemoryImageStore::new(opts),
                None => NoOpMemoryStore::new(),
            },
        };

        let pipeline = Rc::new(VirtualImagePipeline {
            source_providers: providers,
            decoder_registry: registry,
            memory_store,
            byte_cache: self.byte_cache,
            fetch_limiter: PriorityLimiter::new(self.max_concurrent_loads),
            decode_limiter: PriorityLimiter::new(self.max_concurrent_decodes),
            disposed: Cell::new(false),
            _trim_subscription: RefCell::new(None),
        });
        let weak = Rc::downgrade(&pipeline);
        let sub = ferroui_base::rendering::composition::Compositor::register_memory_trim_callback(
            move |level| {
                if let Some(strong) = weak.upgrade() {
                    strong.trim_memory_level(level);
                }
            },
        );
        *pipeline._trim_subscription.borrow_mut() = Some(sub);
        pipeline
    }
}

/// Convenience extension on [`AppBuilder`] to register virtual image types and optionally
/// install a configured default [`VirtualImagePipeline`].
pub trait AppBuilderVirtualImageExtensions {
    /// Registers [`crate::VirtualImage`], [`crate::VirtualImageLoader`], and
    /// [`crate::VirtualImageBrushLoader`] types for XAML and installs `pipeline` as the default.
    fn use_virtual_image_pipeline(self, configure: impl FnOnce(VirtualImagePipelineBuilder) -> VirtualImagePipelineBuilder + 'static) -> Self;
}

impl AppBuilderVirtualImageExtensions for AppBuilder {
    fn use_virtual_image_pipeline(
        self,
        configure: impl FnOnce(VirtualImagePipelineBuilder) -> VirtualImagePipelineBuilder + 'static,
    ) -> Self {
        crate::register_types();
        let configure = RefCell::new(Some(configure));
        self.after_setup(move |_| {
            if let Some(build_fn) = configure.borrow_mut().take() {
                let pipeline = build_fn(VirtualImagePipelineBuilder::new()).build();
                VirtualImagePipeline::set_default(pipeline, true);
            }
        })
    }
}
