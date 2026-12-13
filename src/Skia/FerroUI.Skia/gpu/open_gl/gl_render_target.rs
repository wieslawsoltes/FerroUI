use crate::gpu::ganesh::GaneshGrContext;
use crate::gpu::{ISkiaGpuRenderSession, ISkiaGpuRenderTarget, ISkiaGrContext, SkiaSurfaceOrigin};
use ferroui_base::platform::{PlatformRenderTargetState, RenderTargetError, RenderTargetSceneInfo};
#[cfg(not(target_os = "emscripten"))]
use ferroui_opengl::gl_consts::GL_FRAMEBUFFER_BINDING;
use ferroui_opengl::gl_consts::GL_RGBA8;
use ferroui_opengl::surfaces::{
    IGlPlatformSurface, IGlPlatformSurfaceRenderTarget, IGlPlatformSurfaceRenderingSession,
};
use ferroui_opengl::IGlContext;
use skia_safe::gpu::gl::FramebufferInfo;
use skia_safe::gpu::{backend_render_targets, surfaces, BackendRenderTarget, SurfaceOrigin};
use skia_safe::{ColorType, PixelGeometry, Surface, SurfaceProps, SurfacePropsFlags};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
struct GlSurfaceKey {
    fboid: u32,
    width: i32,
    height: i32,
    samples: usize,
    stencil: usize,
    is_y_flipped: bool,
    pixel_geometry: PixelGeometry,
    surface_flags: SurfacePropsFlags,
}

struct CachedGlSurface {
    key: GlSurfaceKey,
    backend_render_target: BackendRenderTarget,
    surface: Surface,
}

/// The Skia render target of an OpenGL surface.
pub struct GlRenderTarget {
    gr_context: Rc<GaneshGrContext>,
    surface: Rc<dyn IGlPlatformSurfaceRenderTarget>,
    cached_surface: Rc<RefCell<Option<CachedGlSurface>>>,
}

impl GlRenderTarget {
    /// Creates the render target of `gl_surface` for `gl_context`.
    pub fn new(gr_context: Rc<GaneshGrContext>, gl_context: &Rc<dyn IGlContext>, gl_surface: &dyn IGlPlatformSurface) -> Self {
        let current = gl_context.ensure_current();
        let surface = gl_surface.create_gl_render_target(gl_context);
        current.dispose();
        Self { gr_context, surface, cached_surface: Rc::new(RefCell::new(None)) }
    }
}

/// One frame rendered with Skia to an OpenGL framebuffer.
struct GlGpuSession {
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
                self.gr_context.with_context(|context| {
                    context.flush_and_submit_surface(surface, None);
                });
                self.gr_context.note_surface_flush();
            }
        } else {
            self.gr_context.flush();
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
            return Err(ferroui_base::RenderTargetNotReadyError::new().into());
        }

        let samples = self.gr_context.with_context(|context| {
            let max_samples = context.max_surface_sample_count_for_color_type(color_type);
            (disp.sample_count().max(0) as usize).min(max_samples)
        });
        let stencil = disp.stencil_size().max(0) as usize;
        let is_y_flipped = gl_session.is_y_flipped();
        let key = GlSurfaceKey {
            fboid: fb,
            width: size.width,
            height: size.height,
            samples,
            stencil,
            is_y_flipped,
            pixel_geometry: surface_props.pixel_geometry(),
            surface_flags: surface_props.flags(),
        };

        let cached = self.cached_surface.borrow_mut().take().filter(|entry| entry.key == key);

        // On desktop OpenGL, external windowing/swap hooks may alter GL state between frames.
        // On browser WebGL2, the canvas context belongs exclusively to Ganesh (external leases
        // and 3D passes call `reset_context` themselves), so skipping the unconditional reset
        // on cache hits preserves Ganesh's shadow GL state across frames.
        #[cfg(not(target_os = "emscripten"))]
        self.gr_context.reset_context();
        #[cfg(target_os = "emscripten")]
        if cached.is_none() {
            self.gr_context.reset_context();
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
