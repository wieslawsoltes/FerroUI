//! The output a top-level is drawn onto (the port of `IOutputBackend.cs`).

use super::IGlOutputBackend;
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{IPlatformGraphics, ISurfaceOrientation};
use ferroui_base::PixelSize;
use std::sync::Arc;

pub trait IOutputBackend: IPlatformRenderSurface {
    fn pixel_size(&self) -> PixelSize;

    fn scaling(&self) -> f64;

    fn set_scaling(&self, value: f64);

    /// The output as the render surface of the top-level.
    fn as_render_surface(self: Arc<Self>) -> Arc<dyn IPlatformRenderSurface>;

    /// Backend-neutral GPU platform graphics provider for outputs that render with a GPU API
    /// (OpenGL/EGL via [`IGlOutputBackend`], Vulkan via `VulkanDrmOutput`, Dawn via `DawnDrmOutput`).
    ///
    /// Defaults to delegating to [`as_gl_output_backend`](Self::as_gl_output_backend) so existing
    /// OpenGL output backends work automatically without changes; CPU framebuffer outputs return
    /// `None`.
    fn as_platform_graphics(&self) -> Option<Arc<dyn IPlatformGraphics>> {
        self.as_gl_output_backend().map(IGlOutputBackend::platform_graphics)
    }

    /// The output as one that renders with OpenGL (the reference tests
    /// the type).
    fn as_gl_output_backend(&self) -> Option<&dyn IGlOutputBackend> {
        None
    }

    /// The output as one that has an orientation (the reference tests the
    /// type).
    fn as_surface_orientation(&self) -> Option<&dyn ISurfaceOrientation> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::platform::IPlatformGraphicsContext;
    use std::any::Any;
    use std::rc::Rc;

    struct DummyGraphics;

    impl IPlatformGraphics for DummyGraphics {
        fn uses_shared_context(&self) -> bool {
            false
        }

        fn create_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
            unreachable!()
        }

        fn get_shared_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
            unreachable!()
        }
    }

    struct SoftwareOutput;

    impl IPlatformRenderSurface for SoftwareOutput {
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IOutputBackend for SoftwareOutput {
        fn pixel_size(&self) -> PixelSize {
            PixelSize::new(640, 480)
        }
        fn scaling(&self) -> f64 {
            1.0
        }
        fn set_scaling(&self, _value: f64) {}
        fn as_render_surface(self: Arc<Self>) -> Arc<dyn IPlatformRenderSurface> {
            self
        }
    }

    struct GlOutput {
        graphics: Arc<dyn IPlatformGraphics>,
    }

    impl IPlatformRenderSurface for GlOutput {
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IOutputBackend for GlOutput {
        fn pixel_size(&self) -> PixelSize {
            PixelSize::new(1280, 720)
        }
        fn scaling(&self) -> f64 {
            1.0
        }
        fn set_scaling(&self, _value: f64) {}
        fn as_render_surface(self: Arc<Self>) -> Arc<dyn IPlatformRenderSurface> {
            self
        }
        fn as_gl_output_backend(&self) -> Option<&dyn IGlOutputBackend> {
            Some(self)
        }
    }

    impl IGlOutputBackend for GlOutput {
        fn platform_graphics(&self) -> Arc<dyn IPlatformGraphics> {
            self.graphics.clone()
        }
    }

    struct NonGlGpuOutput {
        graphics: Arc<dyn IPlatformGraphics>,
    }

    impl IPlatformRenderSurface for NonGlGpuOutput {
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IOutputBackend for NonGlGpuOutput {
        fn pixel_size(&self) -> PixelSize {
            PixelSize::new(1920, 1080)
        }
        fn scaling(&self) -> f64 {
            2.0
        }
        fn set_scaling(&self, _value: f64) {}
        fn as_render_surface(self: Arc<Self>) -> Arc<dyn IPlatformRenderSurface> {
            self
        }
        fn as_platform_graphics(&self) -> Option<Arc<dyn IPlatformGraphics>> {
            Some(self.graphics.clone())
        }
    }

    #[test]
    fn as_platform_graphics_delegates_gl_and_supports_backend_neutral_gpu_outputs() {
        let software = SoftwareOutput;
        assert!(software.as_platform_graphics().is_none());
        assert!(software.as_gl_output_backend().is_none());

        let gl_graphics: Arc<dyn IPlatformGraphics> = Arc::new(DummyGraphics);
        let gl_output = GlOutput { graphics: gl_graphics.clone() };
        let resolved = gl_output.as_platform_graphics().expect("delegates to IGlOutputBackend");
        assert!(Arc::ptr_eq(&resolved, &gl_graphics));

        let vk_graphics: Arc<dyn IPlatformGraphics> = Arc::new(DummyGraphics);
        let vk_output = NonGlGpuOutput { graphics: vk_graphics.clone() };
        assert!(vk_output.as_gl_output_backend().is_none());
        let resolved = vk_output.as_platform_graphics().expect("direct GPU platform graphics");
        assert!(Arc::ptr_eq(&resolved, &vk_graphics));
    }
}
