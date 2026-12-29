//! Vulkan render surface and swapchain render target for Wayland toplevels and popups (#2407).
//!
//! Integrates `VK_KHR_wayland_surface` with the Wayland worker lifecycle:
//! - Declines to present as a Vulkan surface unless [`WaylandVulkanPlatformGraphics`] is the
//!   active backend on the worker thread.
//! - Registers its [`WaylandVulkanRenderTarget`] with `WSurface` (`IWaylandSurfaceRenderTarget`)
//!   so display disconnects tear down the swapchain and `VkSurfaceKHR` *before* `wl_surface.destroy`.
//! - Stages per-frame double-buffered Wayland state (`ack_configure`, `set_window_geometry`,
//!   `wp_viewport.set_destination` / `set_buffer_scale`, `wl_surface.frame`) in `on_before_present`
//!   immediately before `vkQueuePresentKHR` performs the implicit `wl_surface.commit`, and rolls
//!   back pending frame callbacks in `on_present_aborted` if presentation is out-of-date or fails.

use super::i_wayland_framebuffer_surface::{IWaylandSurfaceRenderTarget, WaylandRenderSurfaceTarget};
use super::wayland_framebuffer::target_state;
use super::wayland_vulkan_platform_graphics::{WaylandVulkanPlatformGraphics, WaylandVulkanSurfaceMetrics};
use crate::server::persistent::w_surface::WSurfaceId;
use crate::server::wayland_platform_graphics::WaylandPlatformGraphics;
use crate::server::wayland_worker::with_worker_thread;
use ferroui_graphics_contracts::platform::surfaces::{IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget};
use ferroui_graphics_contracts::platform::PlatformRenderTargetState;
use ferroui_geometry::PixelSize;
use ferroui_vulkan::{
    create_khr_render_target, IVulkanKhrSurfacePlatformSurface, IVulkanKhrSurfacePlatformSurfaceFactory,
    IVulkanPlatformGraphicsContext, IVulkanRenderSession, IVulkanRenderTarget, IVulkanRenderTargetPlatformSurface,
};
use std::any::{Any, TypeId};
use std::cell::Cell;
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use wayland_client::Proxy;

/// Thread-safe handle representing a Wayland toplevel or popup as a Vulkan render surface.
#[derive(Clone)]
pub struct WaylandVulkanSurface {
    surface: WSurfaceId,
    graphics: Arc<WaylandPlatformGraphics>,
    metrics: Arc<WaylandVulkanSurfaceMetrics>,
}

impl WaylandVulkanSurface {
    pub fn new(
        surface: WSurfaceId,
        graphics: Arc<WaylandPlatformGraphics>,
        metrics: Arc<WaylandVulkanSurfaceMetrics>,
    ) -> Self {
        Self { surface, graphics, metrics }
    }

    pub fn surface_id(&self) -> WSurfaceId {
        self.surface
    }

    pub fn metrics(&self) -> &Arc<WaylandVulkanSurfaceMetrics> {
        &self.metrics
    }

    fn is_surface_ready(&self) -> bool {
        let size = self.metrics.pixel_size();
        size.width > 0 && size.height > 0 && target_state(WaylandRenderSurfaceTarget::Surface(self.surface)).is_ready
    }
}

impl IPlatformRenderSurface for WaylandVulkanSurface {
    fn is_ready(&self) -> bool {
        self.is_surface_ready()
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IVulkanRenderTargetPlatformSurface>()
            && WaylandVulkanPlatformGraphics::is_current(&self.graphics)
        {
            let this: Rc<dyn IVulkanRenderTargetPlatformSurface> = Rc::new(self.clone());
            return Some(Rc::new(this));
        }
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IVulkanRenderTargetPlatformSurface for WaylandVulkanSurface {
    fn create_render_target(&self, context: &Rc<dyn IVulkanPlatformGraphicsContext>) -> Rc<dyn IVulkanRenderTarget> {
        let display_ptr = WaylandVulkanPlatformGraphics::current_display_ptr(&self.graphics)
            .expect("WaylandVulkanPlatformGraphics is bound when creating a Wayland Vulkan render target");
        let khr_surface: Rc<dyn IVulkanKhrSurfacePlatformSurface> = Rc::new(WaylandKhrSurface {
            surface: self.surface,
            display_ptr: display_ptr as usize,
            metrics: self.metrics.clone(),
        });
        let inner = match create_khr_render_target(khr_surface, context.clone()) {
            Ok(target) => target,
            Err(error) => panic!("{error}"),
        };
        let render_target = Rc::new_cyclic(|this| WaylandVulkanRenderTarget {
            this: this.clone(),
            surface: self.surface,
            inner,
            disposed: Cell::new(false),
        });
        let registered: Weak<dyn IWaylandSurfaceRenderTarget> = render_target.this.clone();
        with_worker_thread(|worker| {
            if let Some((_, surface)) =
                worker.state.framebuffer_surface(WaylandRenderSurfaceTarget::Surface(self.surface))
            {
                surface.register_render_target(registered);
            }
        });
        render_target
    }
}

/// Swapchain-backed Vulkan render target registered with a worker `WSurface` so disconnects
/// release Vulkan swapchain/surface handles before `wl_surface.destroy`.
struct WaylandVulkanRenderTarget {
    this: Weak<WaylandVulkanRenderTarget>,
    surface: WSurfaceId,
    inner: Rc<dyn IVulkanRenderTarget>,
    disposed: Cell<bool>,
}

impl IWaylandSurfaceRenderTarget for WaylandVulkanRenderTarget {
    fn dispose_from_surface(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.inner.dispose();
    }
}

impl IPlatformRenderSurfaceRenderTarget for WaylandVulkanRenderTarget {
    fn state(&self) -> PlatformRenderTargetState {
        if self.disposed.get() {
            return PlatformRenderTargetState::DISPOSED;
        }
        let wayland_state = target_state(WaylandRenderSurfaceTarget::Surface(self.surface));
        if !wayland_state.is_ready {
            return wayland_state;
        }
        self.inner.state()
    }
}

impl IVulkanRenderTarget for WaylandVulkanRenderTarget {
    fn begin_draw(&self) -> Rc<dyn IVulkanRenderSession> {
        self.inner.begin_draw()
    }

    fn request_image_usage(&self, usage: u32) {
        self.inner.request_image_usage(usage);
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        if let Some(this) = self.this.upgrade() {
            let this: Rc<dyn IWaylandSurfaceRenderTarget> = this;
            with_worker_thread(|worker| {
                if let Some((_, surface)) =
                    worker.state.framebuffer_surface(WaylandRenderSurfaceTarget::Surface(self.surface))
                {
                    surface.unregister_render_target(&this);
                }
            });
        }
        self.inner.dispose();
    }
}

/// `IVulkanKhrSurfacePlatformSurface` view of a Wayland `wl_surface` on the worker thread.
pub(crate) struct WaylandKhrSurface {
    surface: WSurfaceId,
    display_ptr: usize,
    metrics: Arc<WaylandVulkanSurfaceMetrics>,
}

impl IPlatformRenderSurface for WaylandKhrSurface {
    fn is_ready(&self) -> bool {
        let size = self.metrics.pixel_size();
        size.width > 0 && size.height > 0 && target_state(WaylandRenderSurfaceTarget::Surface(self.surface)).is_ready
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IVulkanKhrSurfacePlatformSurface for WaylandKhrSurface {
    fn scaling(&self) -> f64 {
        self.metrics.scaling()
    }

    fn size(&self) -> PixelSize {
        self.metrics.pixel_size()
    }

    fn create_surface(&self, context: &dyn IVulkanPlatformGraphicsContext) -> u64 {
        let wl_surface_ptr = with_worker_thread(|worker| {
            worker
                .state
                .framebuffer_surface(WaylandRenderSurfaceTarget::Surface(self.surface))
                .and_then(|(_, surface)| surface.wl_surface().map(|wl| wl.id().as_ptr().cast::<c_void>()))
        })
        .flatten()
        .unwrap_or(std::ptr::null_mut());

        match WaylandVulkanPlatformGraphics::create_wayland_surface(
            self.display_ptr as *mut c_void,
            wl_surface_ptr,
            &*context.instance(),
        ) {
            Ok(surface) => surface,
            Err(error) => panic!("{error}"),
        }
    }

    fn dispose(&self) {}

    fn on_before_present(&self) {
        let scene_info = self.metrics.scene_info();
        with_worker_thread(|worker| {
            worker
                .state
                .on_before_new_buffer_attached(WaylandRenderSurfaceTarget::Surface(self.surface), &scene_info);
        });
    }

    fn on_present_aborted(&self) {
        with_worker_thread(|worker| {
            worker.state.on_buffer_attach_aborted(WaylandRenderSurfaceTarget::Surface(self.surface));
        });
    }
}

/// [`IVulkanKhrSurfacePlatformSurfaceFactory`] for Wayland surfaces, registered as a
/// platform feature on [`ferroui_vulkan::VulkanPlatformSpecificOptions`].
pub(crate) struct WaylandVulkanSurfaceFactory {
    display_ptr: usize,
}

impl WaylandVulkanSurfaceFactory {
    pub fn new(display_ptr: *mut c_void) -> Self {
        Self { display_ptr: display_ptr as usize }
    }
}

impl IVulkanKhrSurfacePlatformSurfaceFactory for WaylandVulkanSurfaceFactory {
    fn can_render_to_surface(
        &self,
        _context: &dyn IVulkanPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool {
        surface.as_any().is::<WaylandVulkanSurface>()
    }

    fn create_surface(
        &self,
        _context: &dyn IVulkanPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IVulkanKhrSurfacePlatformSurface> {
        let wayland = surface
            .as_any()
            .downcast_ref::<WaylandVulkanSurface>()
            .expect("WaylandVulkanSurfaceFactory creates surfaces for WaylandVulkanSurface only");
        Rc::new(WaylandKhrSurface {
            surface: wayland.surface_id(),
            display_ptr: self.display_ptr,
            metrics: wayland.metrics().clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_geometry::Size;

    struct OtherSurface;

    impl IPlatformRenderSurface for OtherSurface {
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    #[test]
    fn vulkan_surface_declines_kind_without_active_vulkan_backend_and_requires_positive_size() {
        let graphics = WaylandPlatformGraphics::new();
        let metrics = Arc::new(WaylandVulkanSurfaceMetrics::new());
        let surface = WaylandVulkanSurface::new(WSurfaceId::new(), graphics.clone(), metrics.clone());

        assert!(!surface.is_ready());
        assert!(surface.try_get_surface_kind(TypeId::of::<dyn IVulkanRenderTargetPlatformSurface>()).is_none());

        // Software initialization still leaves Vulkan surface inactive.
        graphics.initialize(None);
        assert!(surface.try_get_surface_kind(TypeId::of::<dyn IVulkanRenderTargetPlatformSurface>()).is_none());

        // Even with non-zero logical size, surface is not ready off the worker thread.
        metrics.set_logical_size(Size::new(640.0, 480.0));
        metrics.set_scaling(1.5);
        assert_eq!(surface.metrics().pixel_size(), PixelSize::new(960, 720));
        assert!(!surface.is_ready());
    }

    #[test]
    fn vulkan_surface_factory_recognizes_only_wayland_vulkan_surface() {
        let graphics = WaylandPlatformGraphics::new();
        let metrics = Arc::new(WaylandVulkanSurfaceMetrics::new());
        let wayland_surface: Arc<dyn IPlatformRenderSurface> =
            Arc::new(WaylandVulkanSurface::new(WSurfaceId::new(), graphics, metrics));
        let other: Arc<dyn IPlatformRenderSurface> = Arc::new(OtherSurface);

        assert!(wayland_surface.as_any().is::<WaylandVulkanSurface>());
        assert!(!other.as_any().is::<WaylandVulkanSurface>());
        let _factory = WaylandVulkanSurfaceFactory::new(std::ptr::null_mut());
    }
}
