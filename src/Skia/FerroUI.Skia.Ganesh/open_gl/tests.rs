//! The layers of Ganesh on the OpenGL implementation of the machine, without a window system: on the platform of EGL that has no surfaces.
//!
//! Where there is no EGL library with that platform (Mesa has it) the test prints why it does nothing and passes; with
//! `FERROUI_OPENGL_TEST_REQUIRE=1` it fails instead.

use super::{FboSkiaSurface, GlSkiaGpu};
use ferroui_base::platform::{IBitmapImpl, IPlatformGraphicsContext};
use ferroui_base::reactive::IDisposable;
use ferroui_base::PixelSize;
use ferroui_opengl::egl::egl_consts::EGL_PLATFORM_SURFACELESS_MESA;
use ferroui_opengl::egl::{EglDisplay, EglDisplayCreationOptions, EglDisplayOptions, EglInterface};
use ferroui_opengl::gl_consts::{GL_RENDERER, GL_VERSION};
use ferroui_opengl::{GlProfileType, GlVersion, IGlContext, OpenGlError};
use ferroui_skia_core::gpu::{ISkiaGpu, SkiaSurfaceOrigin};
use ferroui_skia_core::{ImmutableBitmap, SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};
use std::rc::Rc;

#[path = "../../FerroUI.Skia.Core/unit_tests/moved_scenes.rs"]
mod moved_scenes;

fn display(version: GlVersion) -> Result<Rc<EglDisplay>, OpenGlError> {
    EglDisplay::new_with_creation_options(EglDisplayCreationOptions {
        base: EglDisplayOptions {
            egl: Some(Rc::new(EglInterface::new_default()?)),
            allow_pbuffer_only_configs: true,
            gl_versions: Some(vec![version]),
            ..Default::default()
        },
        platform_type: Some(EGL_PLATFORM_SURFACELESS_MESA),
        ..Default::default()
    })
}

/// The surface Skia makes itself, and the frame buffer the layer of a window on Windows is, whichever way up. One after the other: all of the
/// process have one display.
#[test]
fn moved_pixels_of_a_layer_on_open_gl_are_the_bytes_that_were_there() {
    let versions = [
        GlVersion::new(GlProfileType::OpenGL, 3, 3),
        GlVersion::new(GlProfileType::OpenGLES, 3, 0),
    ];
    for version in versions {
        let context = display(version).and_then(|display| Ok((display.create_context(None)?, display)));
        let (context, display) = match context {
            Ok(context) => context,
            Err(error) => {
                assert!(std::env::var("FERROUI_OPENGL_TEST_REQUIRE").as_deref() != Ok("1"), "{error} (FERROUI_OPENGL_TEST_REQUIRE=1)");
                eprintln!("passed over: {error}");
                return;
            }
        };
        let current = context.ensure_current();
        let gl = context.gl_interface();
        let (renderer, name) = (gl.get_string(GL_RENDERER).unwrap_or_default(), gl.get_string(GL_VERSION).unwrap_or_default());
        eprintln!("drawn by {renderer}, {name}");

        let gpu = GlSkiaGpu::new(context.clone(), None, None);
        let info = || {
            moved_scenes::sized(SurfaceRenderTargetCreateInfo {
                gr_context: Some(gpu.gr_context()),
                gpu: Some(gpu.clone() as Rc<dyn ISkiaGpu>),
                disable_manual_fbo: true,
                ..SurfaceRenderTargetCreateInfo::default()
            })
        };
        let mut layers = vec![SurfaceRenderTarget::new(info())];
        for origin in [SkiaSurfaceOrigin::TopLeft, SkiaSurfaceOrigin::BottomLeft] {
            let info = info();
            let size = PixelSize::new(info.width, info.height);
            let props = info.text_rendering.surface_props();
            let surface = FboSkiaSurface::new(gpu.clone(), gpu.gr_context(), context.clone(), size, origin, &props);
            layers.push(SurfaceRenderTarget::with_surface(info, Rc::new(surface.expect("a frame buffer"))));
        }
        for layer in &layers {
            moved_scenes::check_moved_pixels(layer);
            layer.dispose();
        }
        drop(layers);
        gpu.dispose();
        current.dispose();
        context.dispose();
        display.dispose();
    }
}
