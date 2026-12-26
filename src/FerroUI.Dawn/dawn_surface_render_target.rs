use crate::{
    DawnCompositeAlphaMode, DawnError, DawnPresentMode, DawnStatus, DawnSurfaceAcquireError,
    DawnSurfaceConfiguration, DawnTextureInfo, DawnTextureUsage, IDawnPlatformGraphicsContext,
    IDawnPlatformSurface, IDawnRenderSession, IDawnRenderTarget,
};
use ferroui_rendering_contracts::logging::{LogEventLevel, Logger};
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurfaceRenderTarget;
use ferroui_rendering_contracts::platform::PlatformRenderTargetState;
use ferroui_rendering_contracts::reactive::IDisposable;
use ferroui_rendering_contracts::PixelSize;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Guard releasing a Dawn device lock when dropped.
struct LockGuard(Rc<dyn IDisposable>);

impl Drop for LockGuard {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

/// Shared render target implementation over any [`IDawnPlatformSurface`] (`wgpu::Surface`).
///
/// Mirrors `VulkanKhrRenderTarget`: lazily configures and reconfigures the platform surface on
/// size changes, usage flag expansions (`request_texture_usage`), or `Outdated` acquisition
/// results, and propagates surface/device loss through [`IPlatformRenderSurfaceRenderTarget::state`].
pub struct DawnSurfaceRenderTarget {
    context: Rc<dyn IDawnPlatformGraphicsContext>,
    platform_surface: Rc<dyn IDawnPlatformSurface>,
    configured: RefCell<Option<DawnSurfaceConfiguration>>,
    extra_usage: Cell<DawnTextureUsage>,
    present_mode: DawnPresentMode,
    alpha_mode: DawnCompositeAlphaMode,
    disposed: Cell<bool>,
    corrupted: Rc<Cell<bool>>,
}

impl DawnSurfaceRenderTarget {
    /// Creates a new render target over `surface` and `context`.
    pub fn new(
        surface: Rc<dyn IDawnPlatformSurface>,
        context: Rc<dyn IDawnPlatformGraphicsContext>,
        present_mode: DawnPresentMode,
        alpha_mode: DawnCompositeAlphaMode,
    ) -> Self {
        Self {
            context,
            platform_surface: surface,
            configured: RefCell::new(None),
            extra_usage: Cell::new(DawnTextureUsage::NONE),
            present_mode,
            alpha_mode,
            disposed: Cell::new(false),
            corrupted: Rc::new(Cell::new(false)),
        }
    }

    /// Returns the most recently applied surface configuration, if any.
    pub fn current_configuration(&self) -> Option<DawnSurfaceConfiguration> {
        *self.configured.borrow()
    }

    fn desired_configuration(&self, size: PixelSize) -> DawnSurfaceConfiguration {
        DawnSurfaceConfiguration {
            size,
            format: self.platform_surface.preferred_format().to_unorm(),
            usage: DawnTextureUsage::GRAPHITE_DEFAULT | self.extra_usage.get(),
            present_mode: self.present_mode,
            alpha_mode: self.alpha_mode,
        }
    }

    fn ensure_configured(&self, force: bool) -> Result<DawnSurfaceConfiguration, DawnError> {
        let size = self.platform_surface.size();
        if size.width <= 0 || size.height <= 0 {
            return Err(DawnError::new(format!(
                "Cannot configure Dawn surface with empty size {size}"
            )));
        }
        let desired = self.desired_configuration(size);
        let needs_configure = force || *self.configured.borrow() != Some(desired);
        if needs_configure {
            if let Err(err) = self.platform_surface.configure(&*self.context, &desired) {
                if matches!(err.status(), Some(DawnStatus::DeviceLost | DawnStatus::SurfaceLost)) {
                    self.corrupted.set(true);
                }
                return Err(err);
            }
            *self.configured.borrow_mut() = Some(desired);
        }
        Ok(desired)
    }

    fn acquire_with_recovery(&self) -> Result<DawnTextureInfo, DawnError> {
        self.ensure_configured(false)?;

        match self.platform_surface.acquire_next_texture(&*self.context) {
            Ok(info) => Ok(info),
            Err(DawnSurfaceAcquireError::Outdated) => {
                // Reconfigure once against the latest surface dimensions and retry.
                self.ensure_configured(true)?;
                match self.platform_surface.acquire_next_texture(&*self.context) {
                    Ok(info) => Ok(info),
                    Err(DawnSurfaceAcquireError::Lost) => {
                        self.corrupted.set(true);
                        Err(DawnError::from_status(
                            "wgpuSurfaceGetCurrentTexture",
                            DawnStatus::SurfaceLost,
                        ))
                    }
                    Err(DawnSurfaceAcquireError::DeviceLost) => {
                        self.corrupted.set(true);
                        Err(DawnError::from_status(
                            "wgpuSurfaceGetCurrentTexture",
                            DawnStatus::DeviceLost,
                        ))
                    }
                    Err(DawnSurfaceAcquireError::Outdated) => Err(DawnError::from_status(
                        "wgpuSurfaceGetCurrentTexture",
                        DawnStatus::SurfaceOutdated,
                    )),
                    Err(DawnSurfaceAcquireError::NotReady) => {
                        Err(DawnError::new("Dawn surface is not ready after reconfigure"))
                    }
                    Err(DawnSurfaceAcquireError::OutOfMemory) => Err(DawnError::from_status(
                        "wgpuSurfaceGetCurrentTexture",
                        DawnStatus::Error,
                    )),
                    Err(DawnSurfaceAcquireError::Other(err)) => Err(err),
                }
            }
            Err(DawnSurfaceAcquireError::Lost) => {
                self.corrupted.set(true);
                Err(DawnError::from_status(
                    "wgpuSurfaceGetCurrentTexture",
                    DawnStatus::SurfaceLost,
                ))
            }
            Err(DawnSurfaceAcquireError::DeviceLost) => {
                self.corrupted.set(true);
                Err(DawnError::from_status(
                    "wgpuSurfaceGetCurrentTexture",
                    DawnStatus::DeviceLost,
                ))
            }
            Err(DawnSurfaceAcquireError::NotReady) => {
                Err(DawnError::new("Dawn surface is not ready"))
            }
            Err(DawnSurfaceAcquireError::OutOfMemory) => Err(DawnError::from_status(
                "wgpuSurfaceGetCurrentTexture",
                DawnStatus::Error,
            )),
            Err(DawnSurfaceAcquireError::Other(err)) => Err(err),
        }
    }
}

impl IPlatformRenderSurfaceRenderTarget for DawnSurfaceRenderTarget {
    fn state(&self) -> PlatformRenderTargetState {
        if self.disposed.get() {
            return PlatformRenderTargetState::DISPOSED;
        }
        if self.corrupted.get() || self.context.is_lost() {
            return PlatformRenderTargetState::CORRUPTED;
        }
        let size = self.platform_surface.size();
        if !self.platform_surface.is_ready() || size.width <= 0 || size.height <= 0 {
            return PlatformRenderTargetState::NOT_READY_TRY_LATER;
        }
        PlatformRenderTargetState::READY
    }
}

impl IDawnRenderTarget for DawnSurfaceRenderTarget {
    fn try_begin_draw(&self) -> Result<Rc<dyn IDawnRenderSession>, DawnError> {
        if self.disposed.get() {
            return Err(DawnError::new("The Dawn render target has been disposed"));
        }
        if self.context.is_lost() {
            self.corrupted.set(true);
            return Err(DawnError::from_status(
                "DawnSurfaceRenderTarget::try_begin_draw",
                DawnStatus::DeviceLost,
            ));
        }
        let size = self.platform_surface.size();
        if !self.platform_surface.is_ready() || size.width <= 0 || size.height <= 0 {
            return Err(DawnError::new("The Dawn platform surface is not ready"));
        }

        let lock = LockGuard(self.context.ensure_current());
        let texture_info = self.acquire_with_recovery()?;
        let scaling = self.platform_surface.scaling();
        let is_y_flipped = self.platform_surface.is_y_flipped();

        Ok(Rc::new(DawnSurfaceRenderSession {
            context: self.context.clone(),
            platform_surface: self.platform_surface.clone(),
            texture_info,
            scaling,
            is_y_flipped,
            corrupted: self.corrupted.clone(),
            lock: RefCell::new(Some(lock)),
            disposed: Cell::new(false),
        }))
    }

    fn request_texture_usage(&self, usage: DawnTextureUsage) {
        self.extra_usage.set(self.extra_usage.get() | usage);
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.configured.borrow_mut().take();
        self.platform_surface.dispose();
    }
}

struct DawnSurfaceRenderSession {
    context: Rc<dyn IDawnPlatformGraphicsContext>,
    platform_surface: Rc<dyn IDawnPlatformSurface>,
    texture_info: DawnTextureInfo,
    scaling: f64,
    is_y_flipped: bool,
    corrupted: Rc<Cell<bool>>,
    lock: RefCell<Option<LockGuard>>,
    disposed: Cell<bool>,
}

impl IDawnRenderSession for DawnSurfaceRenderSession {
    fn scaling(&self) -> f64 {
        self.scaling
    }

    fn size(&self) -> PixelSize {
        self.texture_info.pixel_size
    }

    fn is_y_flipped(&self) -> bool {
        self.is_y_flipped
    }

    fn texture_info(&self) -> DawnTextureInfo {
        self.texture_info
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        // Keep the device lock alive across present(), and always release it on exit.
        let _lock = self.lock.borrow_mut().take();
        if let Err(error) = self.platform_surface.present(&*self.context) {
            if matches!(error.status(), Some(DawnStatus::DeviceLost | DawnStatus::SurfaceLost)) {
                self.corrupted.set(true);
            }
            if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "Dawn") {
                logger.log(None, &format!("Dawn surface present failed: {error}"));
            }
        }
    }
}
