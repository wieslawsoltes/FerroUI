use crate::GaneshGrContext;
use ferroui_skia_core::gpu::{ISkiaGpuRenderSession, ISkiaGpuRenderTarget, ISkiaGrContext, SkiaSurfaceOrigin};
use ferroui_rendering_contracts::platform::{
    IPartialPresentationBuffer, IPartialPresentationFeature, PlatformRenderTargetState, RenderTargetError,
    RenderTargetProperties, RenderTargetSceneInfo,
};
use ferroui_rendering_contracts::PixelRect;
#[cfg(not(target_os = "emscripten"))]
use ferroui_opengl::gl_consts::GL_FRAMEBUFFER_BINDING;
use ferroui_opengl::gl_consts::GL_RGBA8;
use ferroui_opengl::surfaces::{
    IGlPlatformSurface, IGlPlatformSurfaceRenderTarget, IGlPlatformSurfaceRenderingSession,
};
use ferroui_opengl::GlProfileType;
use ferroui_opengl::IGlContext;
use skia_safe::gpu::gl::BackendState;
use skia_safe::gpu::gl::FramebufferInfo;
use skia_safe::gpu::{backend_render_targets, surfaces, BackendRenderTarget, SurfaceOrigin};
use skia_safe::{ColorType, PixelGeometry, Surface, SurfaceProps, SurfacePropsFlags};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_GL_TARGET_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GlSurfaceKey {
    fboid: u32,
    width: i32,
    height: i32,
    samples: usize,
    stencil: usize,
    is_y_flipped: bool,
    pixel_geometry: PixelGeometry,
    surface_flags: SurfacePropsFlags,
    text_contrast_bits: u32,
    text_gamma_bits: u32,
}

impl GlSurfaceKey {
    fn new(
        fboid: u32,
        width: i32,
        height: i32,
        samples: usize,
        stencil: usize,
        is_y_flipped: bool,
        surface_props: &SurfaceProps,
    ) -> Self {
        Self {
            fboid,
            width,
            height,
            samples,
            stencil,
            is_y_flipped,
            pixel_geometry: surface_props.pixel_geometry(),
            surface_flags: surface_props.flags(),
            text_contrast_bits: surface_props.text_contrast().to_bits(),
            text_gamma_bits: surface_props.text_gamma().to_bits(),
        }
    }
}

struct CachedGlSurface {
    key: GlSurfaceKey,
    backend_render_target: BackendRenderTarget,
    surface: Surface,
}

/// The Skia render target of an OpenGL surface.
pub struct GlRenderTarget {
    target_id: u64,
    gr_context: Rc<GaneshGrContext>,
    surface: Rc<dyn IGlPlatformSurfaceRenderTarget>,
    cached_surface: Rc<RefCell<Option<CachedGlSurface>>>,
    max_samples: usize,
}

impl GlRenderTarget {
    /// Creates the render target of `gl_surface` for `gl_context`.
    pub fn new(gr_context: Rc<GaneshGrContext>, gl_context: &Rc<dyn IGlContext>, gl_surface: &dyn IGlPlatformSurface) -> Self {
        let current = gl_context.ensure_current();
        let surface = gl_surface.create_gl_render_target(gl_context);
        let max_samples =
            gr_context.with_context(|context| context.max_surface_sample_count_for_color_type(ColorType::RGBA8888));
        current.dispose();
        Self {
            target_id: NEXT_GL_TARGET_ID.fetch_add(1, Ordering::Relaxed),
            gr_context,
            surface,
            cached_surface: Rc::new(RefCell::new(None)),
            max_samples,
        }
    }
}

/// One frame rendered with Skia to an OpenGL framebuffer.
/// The partial presentation of the OpenGL session, which says the drawing succeeded only
/// once the flush of the frame did (upstream: the flush can fail during the disposal).
struct GlPartialPresentation {
    inner: Rc<dyn IPartialPresentationFeature>,
    succeeded: Cell<bool>,
}

impl IPartialPresentationFeature for GlPartialPresentation {
    fn buffer(&self) -> Option<Rc<dyn IPartialPresentationBuffer>> {
        self.inner.buffer()
    }

    fn set_dirty_rects(&self, frame_dirty_rects: &[PixelRect], buffer_dirty_rects: &[PixelRect]) -> bool {
        self.inner.set_dirty_rects(frame_dirty_rects, buffer_dirty_rects)
    }

    fn succeeded(&self) {
        self.succeeded.set(true);
    }
}

struct GlGpuSession {
    /// Taken from the OpenGL session when the drawing context is asked for it.
    partial_presentation: RefCell<Option<Rc<GlPartialPresentation>>>,
    gr_context: Rc<GaneshGrContext>,
    cached_surface: Rc<RefCell<Option<CachedGlSurface>>>,
    surface_key: GlSurfaceKey,
    backend_render_target: RefCell<Option<BackendRenderTarget>>,
    surface: RefCell<Option<Surface>>,
    gl_session: Rc<dyn IGlPlatformSurfaceRenderingSession>,
    surface_origin: SkiaSurfaceOrigin,
    disposed: Cell<bool>,
}

impl GlGpuSession {
    fn new(
        gr_context: Rc<GaneshGrContext>,
        cached_surface: Rc<RefCell<Option<CachedGlSurface>>>,
        surface_key: GlSurfaceKey,
        backend_render_target: BackendRenderTarget,
        surface: Surface,
        gl_session: Rc<dyn IGlPlatformSurfaceRenderingSession>,
    ) -> Self {
        let surface_origin =
            if gl_session.is_y_flipped() { SkiaSurfaceOrigin::TopLeft } else { SkiaSurfaceOrigin::BottomLeft };
        Self {
            partial_presentation: RefCell::new(None),
            gr_context,
            cached_surface,
            surface_key,
            backend_render_target: RefCell::new(Some(backend_render_target)),
            surface: RefCell::new(Some(surface)),
            gl_session,
            surface_origin,
            disposed: Cell::new(false),
        }
    }
}

impl ISkiaGpuRenderSession for GlGpuSession {
    fn gr_context(&self) -> Rc<dyn ISkiaGrContext> {
        self.gr_context.clone()
    }

    fn sk_surface(&self) -> Surface {
        self.surface.borrow().clone().expect("the OpenGL render session has been disposed")
    }

    fn scale_factor(&self) -> f64 {
        self.gl_session.scaling()
    }

    fn surface_origin(&self) -> SkiaSurfaceOrigin {
        self.surface_origin
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }

        let mut flushed_surface = self.surface.borrow_mut().take();
        let backend_render_target = self.backend_render_target.borrow_mut().take();
        if let Some(surface) = flushed_surface.as_mut() {
            if !self.gr_context.is_disposed() {
                self.gr_context.flush_surface(surface);
            }
        } else {
            self.gr_context.flush();
        }
        // The frame is complete once it is flushed.
        if let Some(partial) = self.partial_presentation.borrow().as_ref().filter(|partial| partial.succeeded.get()) {
            partial.inner.succeeded();
        }
        if !self.gr_context.is_disposed() {
            if let (Some(surface), Some(backend_render_target)) = (flushed_surface, backend_render_target) {
                *self.cached_surface.borrow_mut() = Some(CachedGlSurface {
                    key: self.surface_key,
                    backend_render_target,
                    surface,
                });
            }
        }
        self.gl_session.dispose();
    }

    fn partial_presentation(&self) -> Option<Rc<dyn IPartialPresentationFeature>> {
        if let Some(partial) = self.partial_presentation.borrow().as_ref() {
            return Some(partial.clone());
        }
        let inner = self.gl_session.partial_presentation()?;
        let partial = Rc::new(GlPartialPresentation { inner, succeeded: Cell::new(false) });
        *self.partial_presentation.borrow_mut() = Some(partial.clone());
        Some(partial)
    }
}

/// Disposes a platform session unless the Skia session took it over; what
/// the `finally` block of a managed implementation does.
struct SessionGuard {
    gl_session: Rc<dyn IGlPlatformSurfaceRenderingSession>,
    success: Cell<bool>,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        if !self.success.get() {
            self.gl_session.dispose();
        }
    }
}

impl ISkiaGpuRenderTarget for GlRenderTarget {
    fn properties(&self) -> RenderTargetProperties {
        self.surface.properties()
    }

    fn supports_partial_presentation(&self) -> bool {
        self.surface.supports_partial_presentation()
    }

    fn required_rotation_for_orientation(&self) -> ferroui_rendering_contracts::platform::SurfaceOrientation {
        self.surface.required_rotation_for_orientation()
    }

    fn begin_rendering_session(
        &self,
        scene_info: &RenderTargetSceneInfo,
        surface_props: &SurfaceProps,
    ) -> Rc<dyn ISkiaGpuRenderSession> {
        match self.try_begin_rendering_session(scene_info, surface_props) {
            Ok(session) => session,
            Err(error) => panic!("{error}"),
        }
    }

    fn try_begin_rendering_session(
        &self,
        scene_info: &RenderTargetSceneInfo,
        surface_props: &SurfaceProps,
    ) -> Result<Rc<dyn ISkiaGpuRenderSession>, RenderTargetError> {
        let gl_session = self.surface.try_begin_draw(scene_info)?;

        let guard = SessionGuard { gl_session: gl_session.clone(), success: Cell::new(false) };

        let disp = gl_session.context();
        #[cfg(target_os = "emscripten")]
        let fb = 0u32;
        #[cfg(not(target_os = "emscripten"))]
        let fb = disp.gl_interface().get_integerv(GL_FRAMEBUFFER_BINDING) as u32;

        let size = gl_session.size();
        let color_type = ColorType::RGBA8888;
        let scaling = gl_session.scaling();
        if size.width <= 0 || size.height <= 0 || scaling <= 0.0 {
            return Err(ferroui_rendering_contracts::RenderTargetNotReadyError::new().into());
        }

        let samples = (disp.sample_count().max(0) as usize).min(self.max_samples);
        let stencil = disp.stencil_size().max(0) as usize;
        let is_y_flipped = gl_session.is_y_flipped();
        let key = GlSurfaceKey::new(fb, size.width, size.height, samples, stencil, is_y_flipped, surface_props);

        let cached = self.cached_surface.borrow_mut().take().filter(|entry| entry.key == key);
        let same_target = self.gr_context.note_gl_target_frame(self.target_id);

        // External GL leases and 3D passes call `reset_context` themselves. On a cache hit for the
        // same render target, avoid invalidating all of Ganesh's shadow GL state:
        // - OpenGL ES (Browser WebGL2, Android EGL, Windows ANGLE): platform begin_draw only
        //   rebinds the default framebuffer (`RENDER_TARGET`).
        // - Desktop OpenGL (Linux GLX/EGL, Windows WGL): platform begin_draw also sets viewport
        //   and draw/read buffers (`RENDER_TARGET | VIEW`).
        if cached.is_none() || !same_target {
            self.gr_context.reset_context();
        } else {
            let dirty_bits = if disp.version().type_() == GlProfileType::OpenGLES {
                BackendState::RENDER_TARGET.bits()
            } else {
                (BackendState::RENDER_TARGET | BackendState::VIEW).bits()
            };
            self.gr_context.reset_gl_state(dirty_bits);
        }

        let (render_target, surface) = if let Some(entry) = cached {
            (entry.backend_render_target, entry.surface)
        } else {
            let (render_target, surface) = self.gr_context.with_context(|context| {
                let gl_info = FramebufferInfo { fboid: fb, format: GL_RGBA8 as u32, ..Default::default() };
                let render_target = backend_render_targets::make_gl(
                    (size.width, size.height),
                    samples,
                    stencil,
                    gl_info,
                );
                let surface = surfaces::wrap_backend_render_target(
                    context,
                    &render_target,
                    if is_y_flipped { SurfaceOrigin::TopLeft } else { SurfaceOrigin::BottomLeft },
                    color_type,
                    None,
                    Some(surface_props),
                );
                (render_target, surface)
            });
            let surface = surface.unwrap_or_else(|| panic!("Unable to create a Skia surface for the OpenGL framebuffer."));
            (render_target, surface)
        };

        guard.success.set(true);

        Ok(Rc::new(GlGpuSession::new(
            self.gr_context.clone(),
            self.cached_surface.clone(),
            key,
            render_target,
            surface,
            gl_session,
        )))
    }

    fn state(&self) -> PlatformRenderTargetState {
        self.surface.state()
    }

    fn dispose(&self) {
        self.cached_surface.borrow_mut().take();
        self.surface.dispose();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_key_invalidates_when_text_contrast_or_gamma_changes() {
        let base_props = SurfaceProps::new_with_text_properties(SurfacePropsFlags::default(), PixelGeometry::RGBH, 0.5, 0.0);
        let browser_props = SurfaceProps::new_with_text_properties(SurfacePropsFlags::default(), PixelGeometry::RGBH, 0.2, 1.2);
        let gamma_only = SurfaceProps::new_with_text_properties(SurfacePropsFlags::default(), PixelGeometry::RGBH, 0.5, 1.2);
        let contrast_only = SurfaceProps::new_with_text_properties(SurfacePropsFlags::default(), PixelGeometry::RGBH, 0.2, 0.0);

        let k_base = GlSurfaceKey::new(0, 800, 600, 0, 8, false, &base_props);
        let k_same = GlSurfaceKey::new(0, 800, 600, 0, 8, false, &base_props);
        let k_browser = GlSurfaceKey::new(0, 800, 600, 0, 8, false, &browser_props);
        let k_gamma = GlSurfaceKey::new(0, 800, 600, 0, 8, false, &gamma_only);
        let k_contrast = GlSurfaceKey::new(0, 800, 600, 0, 8, false, &contrast_only);

        assert_eq!(k_base, k_same);
        assert_ne!(k_base, k_browser);
        assert_ne!(k_base, k_gamma);
        assert_ne!(k_base, k_contrast);
    }
}
