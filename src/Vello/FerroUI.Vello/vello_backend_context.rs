use crate::framebuffer_render_target::FramebufferRenderTarget;
use crate::surface_render_target::{SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};
use crate::vello_options::VelloRenderingMode;
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{
    IDrawingContextLayerImpl, IExternalObjectsHandleWrapRenderInterfaceContextFeature,
    IExternalObjectsRenderInterfaceContextFeature, IOptionalFeatureProvider, IPlatformRenderInterfaceContext, IRenderTarget,
    MemoryTrimLevel,
};
use ferroui_rendering_contracts::{PixelSize, Vector};
use std::any::{Any, TypeId};
use std::rc::Rc;

/// The Vello render backend bound to software rendering (scenes are
/// rendered into memory) or to the graphics device of a platform, whose
/// surfaces the hybrid and the GPU mode draw to: it holds the GPU as the
/// context of the Skia backend holds its GPU.
pub struct VelloContext {
    rendering_modes: Vec<VelloRenderingMode>,
    use_opacity_save_layer: Option<bool>,
    #[cfg(any(feature = "hybrid", feature = "gpu"))]
    gpu: Option<Rc<dyn crate::gpu::IVelloGpu>>,
    /// The WebGL2 context of a canvas of a web page, whose surface the
    /// hybrid mode draws to.
    #[cfg(feature = "hybrid-webgl")]
    web_gl: Option<Rc<crate::web_gl::VelloWebGlGpu>>,
    /// The context of OpenGL of the platform, through which the windows
    /// the GPU modes do not draw are presented ([`crate::gl_window`]).
    #[cfg(all(feature = "opengl", not(target_family = "wasm")))]
    gl_windows: Option<Rc<crate::gl_window::VelloGlWindows>>,
}

impl VelloContext {
    /// Creates the backend context of software rendering. Scenes are drawn
    /// in the first of `rendering_modes` that is available.
    pub fn new(rendering_modes: Vec<VelloRenderingMode>) -> Self {
        Self {
            rendering_modes,
            use_opacity_save_layer: None,
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            gpu: None,
            #[cfg(feature = "hybrid-webgl")]
            web_gl: None,
            #[cfg(all(feature = "opengl", not(target_family = "wasm")))]
            gl_windows: None,
        }
    }

    /// Explicitly configures `use_opacity_save_layer` for render targets created by this context.
    pub fn with_use_opacity_save_layer(mut self, use_opacity_save_layer: bool) -> Self {
        self.use_opacity_save_layer = Some(use_opacity_save_layer);
        self
    }

    /// The context, with the context of OpenGL of the platform to present
    /// the windows the GPU modes do not draw through.
    #[cfg(all(feature = "opengl", not(target_family = "wasm")))]
    pub fn with_gl_windows(self, gl_windows: Option<Rc<crate::gl_window::VelloGlWindows>>) -> Self {
        Self { gl_windows, ..self }
    }

    /// Creates the backend context of the WebGL2 context of a canvas: the
    /// canvas is drawn in the hybrid mode by the renderer of that context,
    /// everything else in memory.
    #[cfg(feature = "hybrid-webgl")]
    pub fn with_web_gl(web_gl: Rc<crate::web_gl::VelloWebGlGpu>, rendering_modes: Vec<VelloRenderingMode>) -> Self {
        Self { web_gl: Some(web_gl), ..Self::new(rendering_modes) }
    }

    /// Creates the backend context of a graphics device: the surfaces of
    /// the platform the GPU knows are drawn on the device, in the first of
    /// `rendering_modes` it runs.
    #[cfg(any(feature = "hybrid", feature = "gpu"))]
    pub fn with_gpu(gpu: Rc<dyn crate::gpu::IVelloGpu>, rendering_modes: Vec<VelloRenderingMode>) -> Self {
        Self { gpu: Some(gpu), ..Self::new(rendering_modes) }
    }

    /// The GPU of the context, when it has one.
    #[cfg(any(feature = "hybrid", feature = "gpu"))]
    pub fn gpu(&self) -> Option<&Rc<dyn crate::gpu::IVelloGpu>> {
        self.gpu.as_ref()
    }
}

impl IOptionalFeatureProvider for VelloContext {
    /// The features of the GPU of the context (the import of images of other devices).
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if let Some(gpu) = &self.gpu {
            return gpu.try_get_feature(feature_type);
        }
        #[cfg(feature = "hybrid-webgl")]
        if let Some(web_gl) = &self.web_gl {
            if feature_type == TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>() {
                let feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature> = web_gl.external_objects()?;
                return Some(Rc::new(feature));
            }
        }
        let _ = feature_type;
        None
    }
}

impl IPlatformRenderInterfaceContext for VelloContext {
    fn public_features(&self) -> std::collections::HashMap<TypeId, Rc<dyn Any>> {
        if self.rendering_modes.iter().all(|mode| *mode == VelloRenderingMode::Cpu) {
            return Default::default();
        }
        // Composition obtains interop from this render-thread snapshot. Direct
        // GPU feature lookup alone is insufficient for a media presenter.
        [
            TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>(),
            TypeId::of::<dyn IExternalObjectsHandleWrapRenderInterfaceContextFeature>(),
        ]
        .into_iter()
        .filter_map(|kind| self.try_get_feature(kind).map(|feature| (kind, feature)))
        .collect()
    }

    /// Advances the release of the frames of producers the device reads, and the work of the
    /// platform's context their frames wait for (on a device over that context), without
    /// waiting: whether some is still pending.
    fn poll_pending_gpu_work(&self) -> bool {
        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if let Some(gpu) = &self.gpu {
            let reads = gpu.device().poll_frame_reads();
            let platform = gpu.poll_pending_platform_gpu_work();
            return reads || platform;
        }
        false
    }

    fn create_render_target(&self, surfaces: &[std::sync::Arc<dyn IPlatformRenderSurface>]) -> Rc<dyn IRenderTarget> {
        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if let Some(gpu) = &self.gpu {
            if let Some(target) = gpu.clone().try_create_render_target_with_opacity_save_layer(
                surfaces,
                &self.rendering_modes,
                self.use_opacity_save_layer,
            ) {
                return target;
            }
        }

        #[cfg(feature = "hybrid-webgl")]
        if let Some(web_gl) = &self.web_gl {
            if let Some(target) = web_gl.try_create_render_target_with_opacity_save_layer(
                surfaces,
                &self.rendering_modes,
                self.use_opacity_save_layer,
            ) {
                return target;
            }
        }

        #[cfg(all(feature = "opengl", not(target_family = "wasm")))]
        if let Some(gl_windows) = &self.gl_windows {
            if let Some(target) = gl_windows.try_create_render_target_with_opacity_save_layer(
                surfaces,
                &self.rendering_modes,
                self.use_opacity_save_layer,
            ) {
                return target;
            }
        }

        for surface in surfaces {
            if let Some(framebuffer_surface) = surface.as_framebuffer_surface() {
                let mut rt = FramebufferRenderTarget::new(framebuffer_surface, false, self.rendering_modes.clone());
                if let Some(use_opacity_save_layer) = self.use_opacity_save_layer {
                    rt = rt.with_use_opacity_save_layer(use_opacity_save_layer);
                }
                return Rc::new(rt);
            }
        }

        panic!("Don't know how to create a Vello render target from any of provided surfaces");
    }

    fn create_offscreen_render_target(
        &self,
        pixel_size: PixelSize,
        scaling: Vector,
        _enable_text_antialiasing: bool,
    ) -> Rc<dyn IDrawingContextLayerImpl> {
        // With a graphics device whose window is drawn in a mode that
        // composes over a texture, an offscreen target is a texture of the
        // device too: what is drawn into it is drawn from without leaving
        // the device.
        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if let Some(gpu) = &self.gpu {
            let window_mode = self.rendering_modes.iter().copied().find(|mode| match mode {
                VelloRenderingMode::Cpu => true,
                VelloRenderingMode::Hybrid => cfg!(feature = "hybrid"),
                VelloRenderingMode::Gpu => cfg!(feature = "gpu") && gpu.device().supports_compute(),
            });
            if let Some(mode) = window_mode
                .filter(|mode| crate::gpu::DeviceSurfaceRenderTarget::is_available(*mode, gpu.device()))
            {
                let mut rt = crate::gpu::DeviceSurfaceRenderTarget::new(
                    gpu.device().clone(),
                    mode,
                    pixel_size,
                    scaling * 96.0,
                    self.rendering_modes.clone(),
                    false,
                );
                if let Some(use_opacity_save_layer) = self.use_opacity_save_layer {
                    rt = rt.with_use_opacity_save_layer(use_opacity_save_layer);
                }
                return Rc::new(rt);
            }
        }

        let mut rt = SurfaceRenderTarget::new(SurfaceRenderTargetCreateInfo {
            width: pixel_size.width,
            height: pixel_size.height,
            dpi: scaling * 96.0,
            rendering_modes: self.rendering_modes.clone(),
            use_scaled_drawing: false,
        });
        if let Some(use_opacity_save_layer) = self.use_opacity_save_layer {
            rt = rt.with_use_opacity_save_layer(use_opacity_save_layer);
        }
        Rc::new(rt)
    }

    fn is_lost(&self) -> bool {
        // A lost device draws nothing: the compositor makes a new context
        // and new render targets.
        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if let Some(gpu) = &self.gpu {
            return gpu.device().is_lost();
        }
        #[cfg(feature = "hybrid-webgl")]
        if let Some(web_gl) = &self.web_gl {
            return web_gl.is_context_lost();
        }

        false
    }

    fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
        // The renderers of the Vello project count pixels in 16 bits.
        Some(PixelSize::new(u16::MAX as i32, u16::MAX as i32))
    }

    fn is_ready_to_create_render_target(&self, surfaces: &[std::sync::Arc<dyn IPlatformRenderSurface>]) -> bool {
        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if let Some(gpu) = &self.gpu {
            if gpu.is_ready_to_create_render_target(surfaces) {
                return true;
            }
        }

        #[cfg(feature = "hybrid-webgl")]
        if let Some(web_gl) = &self.web_gl {
            if web_gl.is_ready_to_create_render_target(surfaces) {
                return true;
            }
        }

        for surface in surfaces {
            if surface.as_framebuffer_surface().is_some() {
                return surface.is_ready();
            }
        }

        false
    }

    fn trim_memory(&self, level: MemoryTrimLevel) {
        crate::helpers::flattened_cache::trim_memory(level);
        if matches!(level, MemoryTrimLevel::Background | MemoryTrimLevel::Critical) {
            crate::helpers::mipmap_helper::clear_cache();
        }
        crate::scene::trim_cpu_renderer_pool(level);

        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        {
            crate::gpu::effect_passes::trim_pools(level);
            let device = self
                .gpu
                .as_ref()
                .map(|gpu| gpu.device().clone())
                .or_else(|| crate::gpu::VelloWgpuDevice::shared().ok());
            if let Some(device) = device {
                #[cfg(not(target_arch = "wasm32"))]
                device.persist_pipeline_cache();
                #[cfg(feature = "gpu")]
                crate::scene::trim_gpu_renderer_state(&device, level);
                #[cfg(feature = "hybrid")]
                crate::scene::trim_hybrid_renderer_state(&device, level);
            }
        }

        #[cfg(feature = "hybrid-webgl")]
        if let Some(web_gl) = &self.web_gl {
            web_gl.trim_memory(level);
        }
    }

    fn dispose(&self) {
        crate::perf::print_summary();
        self.trim_memory(MemoryTrimLevel::Critical);

        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if let Some(gpu) = &self.gpu {
            gpu.dispose();
        }

        #[cfg(feature = "hybrid-webgl")]
        if let Some(web_gl) = &self.web_gl {
            web_gl.dispose();
        }
    }
}
