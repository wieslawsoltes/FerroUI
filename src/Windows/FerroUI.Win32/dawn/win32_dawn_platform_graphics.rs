//! Windows Dawn platform graphics and initialization support (`D3D12 -> D3D11 -> Vulkan`, #2417).

use super::win32_dawn_surface::{
    select_win32_dawn_composition_mode, Win32DawnSurfaceFactory, Win32DawnSurfaceHooks,
};
use crate::platform_constants::{PlatformConstants, Version};
use crate::win32_platform_options::{Win32CompositionMode, Win32PlatformOptions};
use ferroui_platform_core::logging::{LogEventLevel, Logger};
use ferroui_graphics_contracts::platform::{IPlatformGraphics, IPlatformGraphicsContext};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_dawn::{
    DawnBackendType, DawnCompositeAlphaMode, DawnOptions, DawnPlatformGraphics, DawnPlatformSpecificOptions,
    IDawnDeviceFactory,
};
use std::rc::Rc;
use std::sync::Arc;

/// Resolves the ordered Windows Dawn backend fallback priority (`D3D12 -> D3D11 -> Vulkan` for
/// [`DawnBackendType::Auto`], preserving any explicit override list in `options`).
pub fn resolve_windows_dawn_backends(options: &DawnOptions) -> Vec<DawnBackendType> {
    options.resolved_backend_priority_for_os("windows")
}

/// Prepares [`DawnOptions`] for Windows with `D3D12 -> D3D11 -> Vulkan` backend resolution,
/// yielding event processing enabled, and compositor alpha mode aligned with `composition_mode`.
pub fn prepare_win32_dawn_options(
    base: Option<DawnOptions>,
    composition_mode: Win32CompositionMode,
) -> DawnOptions {
    let mut options = base.unwrap_or_default().with_env_overrides();
    options.preferred_backends = resolve_windows_dawn_backends(&options);
    options.yielding = true;
    if options.alpha_mode == DawnCompositeAlphaMode::Auto {
        options.alpha_mode = match composition_mode {
            Win32CompositionMode::WinUIComposition | Win32CompositionMode::DirectComposition => {
                DawnCompositeAlphaMode::Premultiplied
            }
            Win32CompositionMode::LowLatencyDxgiSwapChain | Win32CompositionMode::RedirectionSurface => {
                DawnCompositeAlphaMode::Opaque
            }
        };
    }
    options
}

/// Windows platform graphics backed by [`DawnPlatformGraphics`] (D3D12 -> D3D11 -> Vulkan).
pub struct Win32DawnPlatformGraphics {
    inner: Arc<DawnPlatformGraphics>,
    options: DawnOptions,
    backend_priority: Vec<DawnBackendType>,
    composition_mode: Win32CompositionMode,
}

impl Win32DawnPlatformGraphics {
    /// Wraps a constructed [`DawnPlatformGraphics`] together with its resolved Windows backend
    /// fallback list and active composition mode.
    pub fn new(
        inner: Arc<DawnPlatformGraphics>,
        options: DawnOptions,
        composition_mode: Win32CompositionMode,
    ) -> Self {
        let backend_priority = resolve_windows_dawn_backends(&options);
        Self { inner, options, backend_priority, composition_mode }
    }

    /// Underlying [`DawnPlatformGraphics`].
    pub fn dawn_graphics(&self) -> &Arc<DawnPlatformGraphics> {
        &self.inner
    }

    /// Resolved [`DawnOptions`] applied to this Windows Dawn graphics instance.
    pub fn options(&self) -> &DawnOptions {
        &self.options
    }

    /// Ordered Windows Dawn backend priority (`D3D12 -> D3D11 -> Vulkan` by default).
    pub fn backend_priority(&self) -> &[DawnBackendType] {
        &self.backend_priority
    }

    /// Selected Win32 composition mode (`WinUIComposition`, `DirectComposition`,
    /// `LowLatencyDxgiSwapChain`, or `RedirectionSurface`).
    pub fn composition_mode(&self) -> Win32CompositionMode {
        self.composition_mode
    }
}

impl IPlatformGraphics for Win32DawnPlatformGraphics {
    fn uses_shared_context(&self) -> bool {
        self.inner.uses_shared_context()
    }

    fn create_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        self.inner.create_context()
    }

    fn get_shared_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        self.inner.get_shared_context()
    }
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Win32DawnPlatformGraphics>();
};

/// Initialization entry point for Windows Dawn rendering (`Win32RenderingMode::Dawn`, #2417).
pub struct Win32DawnSupport;

impl Win32DawnSupport {
    /// Initializes Windows Dawn platform graphics from `win32_opts`, optional [`DawnOptions`],
    /// and an optional [`IDawnDeviceFactory`] (falling back to `FerroLocator` services when
    /// `None`).
    ///
    /// Returns `None` (logging in the `"Dawn"` area) if no compatible composition mode or Dawn
    /// device factory/shared device is available so callers can fall back to ANGLE/Software.
    pub fn try_initialize(
        win32_opts: &Win32PlatformOptions,
        dawn_options: Option<DawnOptions>,
        device_factory: Option<Arc<dyn IDawnDeviceFactory>>,
    ) -> Option<Arc<Win32DawnPlatformGraphics>> {
        let locator = FerroLocator::current();
        let dawn_options = dawn_options.or_else(|| locator.get_service::<DawnOptions>().map(|o| (*o).clone()));
        let device_factory = device_factory.or_else(|| {
            locator
                .get_service::<Arc<dyn IDawnDeviceFactory>>()
                .map(|factory| (*factory).clone())
        });
        let surface_hooks = locator
            .get_service::<Arc<dyn Win32DawnSurfaceHooks>>()
            .map(|hooks| (*hooks).clone());

        let windows_version = Self::host_windows_version();
        let supports_winui_comp = windows_version >= super::win32_dawn_surface::MIN_WINUI_COMPOSITION_VERSION;
        let supports_dcomp = windows_version >= PlatformConstants::WINDOWS8;
        let composition_mode = select_win32_dawn_composition_mode(
            &win32_opts.composition_mode,
            Some(windows_version),
            supports_winui_comp,
            supports_dcomp,
        )
        .unwrap_or(Win32CompositionMode::RedirectionSurface);

        let prepared = prepare_win32_dawn_options(dawn_options, composition_mode);
        let mut platform_options = DawnPlatformSpecificOptions::default();
        platform_options.set_surface_factory(Arc::new(Win32DawnSurfaceFactory::new(
            composition_mode,
            surface_hooks,
        )));

        let Some(inner) = DawnPlatformGraphics::try_create(&prepared, platform_options, device_factory) else {
            if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "Dawn") {
                logger.log(
                    None,
                    "Unable to initialize Win32 Dawn graphics; falling back to next Win32RenderingMode",
                );
            }
            return None;
        };

        Some(Arc::new(Win32DawnPlatformGraphics::new(inner, prepared, composition_mode)))
    }

    fn host_windows_version() -> Version {
        #[cfg(windows)]
        {
            crate::win32_platform::Win32Platform::windows_version()
        }
        #[cfg(not(windows))]
        {
            PlatformConstants::WINDOWS10
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_platform_core::IOptionalFeatureProvider;
    use ferroui_platform_core::{Disposable, IDisposable};
    use ferroui_dawn::{DawnError, IDawnDevice};
    use std::any::{Any, TypeId};
    use std::ffi::c_void;

    struct StubDevice(DawnBackendType);

    impl IOptionalFeatureProvider for StubDevice {
        fn try_get_feature(&self, _: TypeId) -> Option<Rc<dyn Any>> { None }
    }

    impl IDawnDevice for StubDevice {
        fn instance_handle(&self) -> *mut c_void { 0x1 as *mut c_void }
        fn adapter_handle(&self) -> *mut c_void { 0x2 as *mut c_void }
        fn device_handle(&self) -> *mut c_void { 0x3 as *mut c_void }
        fn queue_handle(&self) -> *mut c_void { 0x4 as *mut c_void }
        fn backend_type(&self) -> DawnBackendType { self.0 }
        fn is_lost(&self) -> bool { false }
        fn lock(&self) -> Rc<dyn IDisposable> { Disposable::empty() }
        fn dispose(&self) {}
    }

    struct StubFactory(Arc<StubDevice>);
    impl IDawnDeviceFactory for StubFactory {
        fn uses_shared_device(&self) -> bool { true }
        fn get_shared_device(&self, _: &DawnPlatformSpecificOptions) -> Arc<dyn IDawnDevice> { self.0.clone() }
        fn create_device(&self, _: &DawnPlatformSpecificOptions) -> Result<Arc<dyn IDawnDevice>, DawnError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn windows_dawn_backend_fallback_order_is_d3d12_d3d11_vulkan() {
        let default_opts = DawnOptions::default();
        assert_eq!(
            resolve_windows_dawn_backends(&default_opts),
            vec![DawnBackendType::D3D12, DawnBackendType::D3D11, DawnBackendType::Vulkan]
        );

        let custom_opts = DawnOptions::default().with_backends([DawnBackendType::D3D11, DawnBackendType::Auto]);
        assert_eq!(
            resolve_windows_dawn_backends(&custom_opts),
            vec![DawnBackendType::D3D11, DawnBackendType::D3D12, DawnBackendType::Vulkan]
        );
    }

    #[test]
    fn prepare_win32_dawn_options_sets_alpha_mode_per_composition_mode() {
        let winui_opts = prepare_win32_dawn_options(None, Win32CompositionMode::WinUIComposition);
        assert_eq!(winui_opts.alpha_mode, DawnCompositeAlphaMode::Premultiplied);
        assert!(winui_opts.yielding);

        let dcomp_opts = prepare_win32_dawn_options(None, Win32CompositionMode::DirectComposition);
        assert_eq!(dcomp_opts.alpha_mode, DawnCompositeAlphaMode::Premultiplied);

        let redir_opts = prepare_win32_dawn_options(None, Win32CompositionMode::RedirectionSurface);
        assert_eq!(redir_opts.alpha_mode, DawnCompositeAlphaMode::Opaque);
    }

    #[test]
    fn try_initialize_uses_device_factory_and_returns_none_without_one() {
        let _scope = FerroLocator::enter_scope();
        let win32_opts = Win32PlatformOptions::default();
        assert!(Win32DawnSupport::try_initialize(&win32_opts, None, None).is_none());

        let factory: Arc<dyn IDawnDeviceFactory> = Arc::new(StubFactory(Arc::new(StubDevice(DawnBackendType::D3D12))));
        let graphics = Win32DawnSupport::try_initialize(&win32_opts, None, Some(factory))
            .expect("Dawn graphics initialized with factory");
        assert_eq!(
            graphics.backend_priority(),
            &[DawnBackendType::D3D12, DawnBackendType::D3D11, DawnBackendType::Vulkan]
        );
        assert!(graphics.uses_shared_context());
        let ctx = graphics.get_shared_context();
        assert!(!ctx.is_lost());
    }
}
