//! Ergonomic builder and [`AppBuilderExtension::with_web_resources`] integration.

use crate::options::{BrowserFetchOptions, DiskCacheOptions, HttpResourceOptions};
use ferroui_base::platform::{
    IWebResourceLoader, IWebResourceProvider, StandardWebResourceLoader, WebResourceLoader,
    WebResourcePolicy,
};
use ferroui_controls::AppBuilder;
use std::rc::Rc;
use std::time::Duration;

/// Builder for configuring the application's shared [`IWebResourceLoader`] across all platforms.
pub struct WebResourcesBuilder {
    policy: WebResourcePolicy,
    http_options: Option<HttpResourceOptions>,
    browser_options: Option<BrowserFetchOptions>,
    #[cfg(not(target_family = "wasm"))]
    disk_cache: Option<DiskCacheOptions>,
    #[cfg(target_family = "wasm")]
    _disk_cache: Option<DiskCacheOptions>,
    extra_providers: Vec<Rc<dyn IWebResourceProvider>>,
    default_headers: Vec<(String, String)>,
}

impl Default for WebResourcesBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl WebResourcesBuilder {
    /// Creates a builder with platform-tiered default budgets and HTTPS-only security policy.
    pub fn new() -> Self {
        Self {
            policy: WebResourcePolicy::default(),
            http_options: None,
            browser_options: None,
            #[cfg(not(target_family = "wasm"))]
            disk_cache: None,
            #[cfg(target_family = "wasm")]
            _disk_cache: None,
            extra_providers: Vec::new(),
            default_headers: Vec::new(),
        }
    }

    /// Enables the active platform's built-in network transport (`http` on desktop/mobile when the
    /// `http` feature is enabled, `fetch()` in the browser when the `browser` feature is enabled).
    pub fn use_default_transports(&mut self) -> &mut Self {
        self.http_options.get_or_insert_with(HttpResourceOptions::default);
        self.browser_options.get_or_insert_with(BrowserFetchOptions::default);
        self
    }

    /// Configures native desktop & mobile HTTP/HTTPS transport options (`http` feature).
    pub fn with_http(&mut self, options: HttpResourceOptions) -> &mut Self {
        self.http_options = Some(options);
        self
    }

    /// Configures WebAssembly browser `fetch()` options (`browser` feature).
    pub fn with_browser_fetch(&mut self, options: BrowserFetchOptions) -> &mut Self {
        self.browser_options = Some(options);
        self
    }

    /// Enables persistent SHA-256 on-disk caching for network transports on native platforms
    /// (`disk-cache` feature; no-op in the browser where the browser HTTP cache handles persistence).
    pub fn with_disk_cache(&mut self, options: DiskCacheOptions) -> &mut Self {
        #[cfg(not(target_family = "wasm"))]
        {
            self.disk_cache = Some(options);
        }
        #[cfg(target_family = "wasm")]
        {
            self._disk_cache = Some(options);
        }
        self
    }

    /// Registers a custom [`IWebResourceProvider`] (e.g. auth middleware, custom URI scheme,
    /// encrypted offline vault, or test double).
    pub fn with_provider(&mut self, provider: Rc<dyn IWebResourceProvider>) -> &mut Self {
        self.extra_providers.push(provider);
        self
    }

    /// Sets the complete [`WebResourcePolicy`].
    pub fn with_policy(&mut self, policy: WebResourcePolicy) -> &mut Self {
        self.policy = policy;
        self
    }

    /// Sets the in-memory LRU resource cache budget in bytes.
    pub fn with_max_cache_bytes(&mut self, bytes: usize) -> &mut Self {
        self.policy.max_cache_bytes = bytes;
        self
    }

    /// Sets the maximum number of entries in the in-memory LRU cache.
    pub fn with_max_cache_entries(&mut self, entries: usize) -> &mut Self {
        self.policy.max_cache_entries = entries;
        self
    }

    /// Sets the maximum allowed resource payload size in bytes.
    pub fn with_max_resource_bytes(&mut self, bytes: usize) -> &mut Self {
        self.policy.max_size = bytes.max(1);
        self
    }

    /// Sets the sliding cache expiration (`None` disables time-based expiration).
    pub fn with_sliding_expiration(&mut self, ttl: Option<Duration>) -> &mut Self {
        self.policy.sliding_expiration = ttl;
        self
    }

    /// Sets the maximum concurrent in-flight resource loads.
    pub fn with_max_concurrent_loads(&mut self, limit: usize) -> &mut Self {
        self.policy.max_concurrent_loads = limit.max(1);
        self
    }

    /// Sets the default per-request timeout.
    pub fn with_timeout(&mut self, timeout: Duration) -> &mut Self {
        self.policy.default_timeout = timeout;
        self
    }

    /// Allows plaintext `http://` URLs in addition to `https://` across configured transports.
    pub fn allow_insecure_http(&mut self, allow: bool) -> &mut Self {
        self.policy.allow_insecure_http = allow;
        self
    }

    /// Appends a default request header applied to configured network transports.
    pub fn with_header(&mut self, name: impl Into<String>, value: impl Into<String>) -> &mut Self {
        self.default_headers.push((name.into(), value.into()));
        self
    }

    /// Builds a configured [`StandardWebResourceLoader`].
    pub fn build(&self) -> Rc<StandardWebResourceLoader> {
        let loader = Rc::new(StandardWebResourceLoader::new(self.policy.clone()));

        #[cfg(all(feature = "http", not(target_family = "wasm")))]
        if let Some(mut http_opts) = self.http_options.clone() {
            http_opts.allow_insecure_http |= self.policy.allow_insecure_http;
            if http_opts.max_size == ferroui_base::platform::web_resources::DEFAULT_MAX_RESOURCE_BYTES {
                http_opts.max_size = self.policy.max_size;
            }
            if http_opts.timeout == ferroui_base::platform::web_resources::DEFAULT_RESOURCE_TIMEOUT {
                http_opts.timeout = self.policy.default_timeout;
            }
            http_opts.default_headers.extend(self.default_headers.iter().cloned());
            let mut provider: Rc<dyn IWebResourceProvider> =
                Rc::new(crate::http_provider::HttpWebResourceProvider::new(http_opts));
            #[cfg(feature = "disk-cache")]
            if let Some(disk_opts) = self.disk_cache.clone() {
                let cache = crate::disk_cache::DiskWebResourceCache::new(disk_opts);
                provider = Rc::new(crate::disk_cache::DiskCachedResourceProvider::new(provider, cache));
            }
            loader.register_provider(provider);
        }

        #[cfg(all(feature = "browser", target_family = "wasm"))]
        if let Some(mut browser_opts) = self.browser_options.clone() {
            browser_opts.allow_insecure_http |= self.policy.allow_insecure_http;
            if browser_opts.max_size == ferroui_base::platform::web_resources::DEFAULT_MAX_RESOURCE_BYTES {
                browser_opts.max_size = self.policy.max_size;
            }
            if browser_opts.timeout == ferroui_base::platform::web_resources::DEFAULT_RESOURCE_TIMEOUT {
                browser_opts.timeout = self.policy.default_timeout;
            }
            browser_opts.default_headers.extend(self.default_headers.iter().cloned());
            loader.register_provider(Rc::new(crate::browser_provider::BrowserWebResourceProvider::new(
                browser_opts,
            )));
        }

        for provider in &self.extra_providers {
            loader.register_provider(Rc::clone(provider));
        }

        loader
    }

    /// Builds the loader and installs it into [`ferroui_base::FerroLocator`] via
    /// [`WebResourceLoader::set_current`].
    pub fn install(&self) -> Rc<dyn IWebResourceLoader> {
        let loader: Rc<dyn IWebResourceLoader> = self.build();
        WebResourceLoader::set_current(Rc::clone(&loader));
        loader
    }
}

/// Application builder extension for configuring universal asynchronous web resources.
pub trait AppBuilderExtension {
    /// Configures and installs the shared [`IWebResourceLoader`] for images, web fonts, SVGs,
    /// icons, documents, and arbitrary assets across all platforms.
    fn with_web_resources(&self, configure: impl Fn(&mut WebResourcesBuilder) + 'static) -> AppBuilder;
}

impl AppBuilderExtension for AppBuilder {
    fn with_web_resources(&self, configure: impl Fn(&mut WebResourcesBuilder) + 'static) -> AppBuilder {
        let configure = Rc::new(configure);
        self.after_setup(move |_| {
            let mut builder = WebResourcesBuilder::new();
            configure(&mut builder);
            let _ = builder.install();
        })
    }
}
