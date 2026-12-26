//! Backend-neutral Skia GPU contracts and factory registry.
//!
//! [`ISkiaGpu`] turns a platform graphics context into Skia render targets
//! and surfaces. Its Skia GPU context is exposed through [`ISkiaGrContext`],
//! which hides whether Skia runs on Graphite or Ganesh. Driver crates register
//! [`ISkiaGpuFactory`] implementations so [`crate::PlatformRenderInterface`] can
//! construct GPU backends without compile-time coupling to any GPU crate.

mod i_gl_skia_specific_options_feature;
mod i_skia_gpu;
mod i_skia_gpu_factory;
mod i_skia_gpu_render_session;
mod i_skia_gpu_render_target;
mod i_skia_gr_context;
pub(crate) mod skia_gpu_render_target;

pub use i_gl_skia_specific_options_feature::IGlSkiaSpecificOptionsFeature;
pub use i_skia_gpu::{ISkiaGpu, ISkiaSurface, ScopedGrContext};
pub(crate) use i_skia_gpu_factory::sort_factories_in_place;
pub use i_skia_gpu_factory::{
    has_gpu_factory, register_gpu_factory, registered_gpu_factories, ISkiaGpuFactory,
    SkiaGpuCreateOptions, SkiaGpuFactoryCapabilities,
};
pub use i_skia_gpu_render_session::{ISkiaGpuRenderSession, SkiaSurfaceOrigin};
pub use i_skia_gpu_render_target::ISkiaGpuRenderTarget;
#[doc(hidden)]
pub use i_skia_gr_context::{
    collect_retired_image_ids, next_frame_context_id, retire_image_id, retired_image_generation,
};
pub use i_skia_gr_context::{drawable_image, needs_mipmaps, ISkiaGrContext, SkiaGpuBackend, SkiaPrewarm, Undisturbed};
pub(crate) use i_skia_gr_context::{flush_standalone, OpenFrame};
pub use skia_gpu_render_target::SkiaGpuRenderTarget;

/// Resolves a GPU-cached texture for `(cache_id, token)` without invoking `materialize` on a
/// cache hit. Returns `(image, freshly_uploaded_to_gpu)` so callers can safely release CPU pixel
/// buffers ONLY after an actual GPU upload and never on software Raster contexts.
pub(crate) fn draw_cached_image_with_token(
    gr_context: Option<&dyn ISkiaGrContext>,
    cache_id: u32,
    token: &std::sync::Arc<()>,
    mipmapped: bool,
    materialize: impl FnOnce() -> skia_safe::Image,
) -> (skia_safe::Image, bool) {
    let Some(ctx) = gr_context else {
        return (materialize(), false);
    };
    let mut materialize = Some(materialize);
    ctx.drawable_image_with_token(cache_id, token, mipmapped, &mut || {
        materialize
            .take()
            .expect("drawable_image_with_token materialize callback invoked more than once")()
    })
}
