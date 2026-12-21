use crate::framebuffer_render_target::FramebufferRenderTarget;
use crate::gpu::{ISkiaGpu, SkiaGpuRenderTarget};
use crate::surface_render_target::{SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};
use crate::text_rendering_override::text_rendering_override;
use crate::text_rendering_settings::{TextRenderingSettings, TextRenderingSource};
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{
    IDrawingContextLayerImpl, IExternalObjectsRenderInterfaceContextFeature, IOptionalFeatureProvider,
    IPlatformRenderInterfaceContext, IRenderTarget,
};
use ferroui_base::{PixelSize, Vector};
#[cfg(feature = "opengl")]
use ferroui_opengl::IOpenGlTextureSharingRenderInterfaceContextFeature;
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The Skia render backend bound to a GPU (or to software rendering).
pub struct SkiaContext {
    gpu: RefCell<Option<Rc<dyn ISkiaGpu>>>,
    max_offscreen_render_target_pixel_size: Option<PixelSize>,
    /// The features of the GPU that callers of the compositor may ask for,
    /// by the type they are asked for; each is held as the GPU announces it
    /// (an `Rc` of the trait object).
    public_features: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
}

impl SkiaContext {
    /// Creates the backend context. `None` selects software rendering.
    pub fn new(gpu: Option<Rc<dyn ISkiaGpu>>) -> Self {
        let mut max_offscreen_render_target_pixel_size = None;
        let mut public_features = HashMap::new();

        if let Some(gpu) = &gpu {
            let mut try_feature = |feature_type: TypeId| {
                if let Some(feature) = gpu.try_get_feature(feature_type) {
                    public_features.insert(feature_type, feature);
                }
            };
            #[cfg(feature = "opengl")]
            try_feature(TypeId::of::<dyn IOpenGlTextureSharingRenderInterfaceContextFeature>());
            try_feature(TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>());
            if let Some(gr) = gpu.try_get_gr_context() {
                if let Some(render_target_size) = gr.value().max_render_target_size() {
                    max_offscreen_render_target_pixel_size =
                        Some(PixelSize::new(render_target_size, render_target_size));
                }
                gr.dispose();
            }
        }

        Self {
            gpu: RefCell::new(gpu),
            max_offscreen_render_target_pixel_size,
            public_features: RefCell::new(public_features),
        }
    }

    fn gpu(&self) -> Option<Rc<dyn ISkiaGpu>> {
        self.gpu.borrow().clone()
    }
}

impl IOptionalFeatureProvider for SkiaContext {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        self.gpu()?.try_get_feature(feature_type)
    }
}

impl IPlatformRenderInterfaceContext for SkiaContext {
    fn poll_pending_gpu_work(&self) -> bool {
        self.gpu().is_some_and(|gpu| gpu.poll_pending_gpu_work())
    }
    fn create_render_target(&self, surfaces: &[std::sync::Arc<dyn IPlatformRenderSurface>]) -> Rc<dyn IRenderTarget> {
        // The text rendering parameters of the platform are read from the
        // surfaces of the top-level every frame (docs/porting/text-rendering.md).
        let text_rendering = TextRenderingSource::new(surfaces);

        if let Some(gpu) = self.gpu() {
            if let Some(gpu_render_target) = gpu.try_create_render_target(surfaces) {
                return Rc::new(SkiaGpuRenderTarget::with_text_rendering(gpu, gpu_render_target, text_rendering));
            }
        }

        for surface in surfaces {
            if let Some(framebuffer_surface) = surface.as_framebuffer_surface() {
                return Rc::new(
                    FramebufferRenderTarget::new(framebuffer_surface, false).with_text_rendering(text_rendering),
                );
            }
        }

        panic!("Don't know how to create a Skia render target from any of provided surfaces");
    }

    fn create_offscreen_render_target(
        &self,
        pixel_size: PixelSize,
        scaling: Vector,
        enable_text_antialiasing: bool,
    ) -> Rc<dyn IDrawingContextLayerImpl> {
        let gpu = self.gpu();
        let gr = gpu.as_ref().and_then(|gpu| gpu.try_get_gr_context());

        let create_info = SurfaceRenderTargetCreateInfo {
            width: pixel_size.width,
            height: pixel_size.height,
            dpi: scaling * 96.0,
            format: None,
            disable_text_lcd_rendering: !enable_text_antialiasing,
            // An offscreen target knows no display: greyscale text by default
            // (and the development override of the process, if any).
            text_rendering: text_rendering_override().apply(TextRenderingSettings::default()),
            gr_context: gr.as_ref().map(|gr| gr.value().clone()),
            gpu,
            frame_text_rendering: None,
            disable_manual_fbo: true,
            session: None,
            use_scaled_drawing: false,
        };

        let render_target = SurfaceRenderTarget::new(create_info).with_flush_on_frame_end(true);

        if let Some(gr) = gr {
            gr.dispose();
        }

        Rc::new(render_target)
    }

    fn is_lost(&self) -> bool {
        self.gpu().is_some_and(|gpu| gpu.is_lost())
    }

    fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
        self.max_offscreen_render_target_pixel_size
    }

    fn public_features(&self) -> HashMap<TypeId, Rc<dyn Any>> {
        self.public_features.borrow().clone()
    }

    fn is_ready_to_create_render_target(&self, surfaces: &[std::sync::Arc<dyn IPlatformRenderSurface>]) -> bool {
        if let Some(gpu) = self.gpu() {
            return gpu.is_ready_to_create_render_target(surfaces);
        }

        for surface in surfaces {
            if surface.as_framebuffer_surface().is_some() {
                return surface.is_ready();
            }
        }

        false
    }

    fn trim_memory(&self, level: ferroui_base::platform::MemoryTrimLevel) {
        if matches!(
            level,
            ferroui_base::platform::MemoryTrimLevel::Background | ferroui_base::platform::MemoryTrimLevel::Critical
        ) {
            crate::custom_shader_effects::clear_effect_images();
            crate::runtime_effects::trim_cache();
            #[cfg(feature = "media3d")]
            crate::scene3d::clear_outputs();
        } else {
            crate::custom_shader_effects::release_dropped_images();
        }
        if let Some(gpu) = self.gpu() {
            gpu.trim_memory(level);
        }
    }

    fn dispose(&self) {
        self.public_features.borrow_mut().clear();
        if let Some(gpu) = self.gpu.borrow_mut().take() {
            gpu.dispose();
        }
    }
}
