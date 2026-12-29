use crate::{
    DawnCompositeAlphaMode, DawnContext, DawnError, DawnOptions, DawnPlatformSpecificOptions,
    DawnPresentMode, IDawnDevice,
};
use ferroui_rendering_contracts::logging::{LogEventLevel, Logger};
use ferroui_rendering_contracts::platform::{IPlatformGraphics, IPlatformGraphicsContext};
use std::rc::Rc;
use std::sync::Arc;

/// Factory supplying [`IDawnDevice`] instances for [`DawnPlatformGraphics`].
///
/// Mirrors `IVulkanDeviceFactory` in `ferroui-vulkan`.
pub trait IDawnDeviceFactory: Send + Sync {
    /// Whether all graphics contexts created by this factory share one Dawn device.
    fn uses_shared_device(&self) -> bool;

    /// Returns the shared Dawn device.
    ///
    /// # Panics
    /// Panics when [`uses_shared_device`](Self::uses_shared_device) is `false`.
    fn get_shared_device(&self, platform_options: &DawnPlatformSpecificOptions) -> Arc<dyn IDawnDevice>;

    /// Creates a new Dawn device for a dedicated graphics context.
    ///
    /// # Panics
    /// Panics when [`uses_shared_device`](Self::uses_shared_device) is `true`.
    fn create_device(
        &self,
        platform_options: &DawnPlatformSpecificOptions,
    ) -> Result<Arc<dyn IDawnDevice>, DawnError>;
}

struct CustomSharedDeviceFactory {
    device: Arc<dyn IDawnDevice>,
}

impl IDawnDeviceFactory for CustomSharedDeviceFactory {
    fn uses_shared_device(&self) -> bool {
        true
    }

    fn get_shared_device(
        &self,
        _platform_options: &DawnPlatformSpecificOptions,
    ) -> Arc<dyn IDawnDevice> {
        self.device.clone()
    }

    fn create_device(
        &self,
        _platform_options: &DawnPlatformSpecificOptions,
    ) -> Result<Arc<dyn IDawnDevice>, DawnError> {
        panic!("Specified method is not supported.");
    }
}

/// Shared [`IPlatformGraphics`] implementation for Dawn (WebGPU), mirroring
/// `VulkanPlatformGraphics`.
pub struct DawnPlatformGraphics {
    factory: Arc<dyn IDawnDeviceFactory>,
    platform_options: DawnPlatformSpecificOptions,
    present_mode: DawnPresentMode,
    alpha_mode: DawnCompositeAlphaMode,
}

impl DawnPlatformGraphics {
    /// Creates Dawn platform graphics backed by `factory` and `platform_options`.
    pub fn new(
        factory: Arc<dyn IDawnDeviceFactory>,
        platform_options: DawnPlatformSpecificOptions,
    ) -> Self {
        Self {
            factory,
            platform_options,
            present_mode: DawnPresentMode::Fifo,
            alpha_mode: DawnCompositeAlphaMode::Auto,
        }
    }

    /// Creates Dawn platform graphics with surface defaults sourced from `options`.
    pub fn with_options(
        factory: Arc<dyn IDawnDeviceFactory>,
        options: &DawnOptions,
        platform_options: DawnPlatformSpecificOptions,
    ) -> Self {
        Self {
            factory,
            platform_options,
            present_mode: options.present_mode,
            alpha_mode: options.alpha_mode,
        }
    }

    /// Creates Dawn platform graphics sharing a single pre-existing [`IDawnDevice`].
    pub fn with_shared_device(
        device: Arc<dyn IDawnDevice>,
        platform_options: DawnPlatformSpecificOptions,
    ) -> Self {
        Self::new(Arc::new(CustomSharedDeviceFactory { device }), platform_options)
    }

    /// Attempts to initialize Dawn platform graphics from `options`, `platform_options`, and an
    /// optional platform-supplied [`IDawnDeviceFactory`].
    ///
    /// - If `options.custom_shared_device` is set, wraps that device directly.
    /// - Otherwise, uses `factory` when supplied (verifying that a non-shared factory can create
    ///   at least one valid device or that a shared factory's device is not lost).
    /// - Logs initialization errors in the `"Dawn"` log area and returns `None` on failure.
    pub fn try_create(
        options: &DawnOptions,
        platform_options: DawnPlatformSpecificOptions,
        factory: Option<Arc<dyn IDawnDeviceFactory>>,
    ) -> Option<Arc<Self>> {
        if let Some(custom_shared_device) = &options.custom_shared_device {
            if custom_shared_device.is_lost() {
                if let Some(logger) = Logger::try_get(LogEventLevel::Error, "Dawn") {
                    logger.log(
                        None,
                        "Unable to initialize Dawn rendering: custom shared device is lost",
                    );
                }
                return None;
            }
            return Some(Arc::new(Self::with_options(
                Arc::new(CustomSharedDeviceFactory { device: custom_shared_device.clone() }),
                options,
                platform_options,
            )));
        }

        let Some(factory) = factory else {
            if let Some(logger) = Logger::try_get(LogEventLevel::Error, "Dawn") {
                logger.log(
                    None,
                    "Unable to initialize Dawn rendering: no Dawn device factory was provided",
                );
            }
            return None;
        };

        if factory.uses_shared_device() {
            let shared = factory.get_shared_device(&platform_options);
            if shared.is_lost() {
                if let Some(logger) = Logger::try_get(LogEventLevel::Error, "Dawn") {
                    logger.log(
                        None,
                        "Unable to initialize Dawn rendering: shared Dawn device is lost",
                    );
                }
                return None;
            }
            return Some(Arc::new(Self::with_options(factory, options, platform_options)));
        }

        Some(Arc::new(Self::with_options(factory, options, platform_options)))
    }

    /// Returns the platform-specific Dawn options.
    pub fn platform_options(&self) -> &DawnPlatformSpecificOptions {
        &self.platform_options
    }
}

impl IPlatformGraphics for DawnPlatformGraphics {
    fn uses_shared_context(&self) -> bool {
        self.factory.uses_shared_device()
    }

    fn create_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        let context = self
            .factory
            .create_device(&self.platform_options)
            .and_then(|device| {
                DawnContext::with_surface_options(
                    device,
                    &self.platform_options,
                    self.present_mode,
                    self.alpha_mode,
                )
            });
        match context {
            Ok(context) => context,
            Err(error) => panic!("{error}"),
        }
    }

    fn get_shared_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        let device = self.factory.get_shared_device(&self.platform_options);
        match DawnContext::with_surface_options(
            device,
            &self.platform_options,
            self.present_mode,
            self.alpha_mode,
        ) {
            Ok(context) => context,
            Err(error) => panic!("{error}"),
        }
    }
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<DawnPlatformGraphics>();
    assert_send_sync::<Arc<dyn IDawnDevice>>();
    assert_send_sync::<Arc<dyn IDawnDeviceFactory>>();
};
