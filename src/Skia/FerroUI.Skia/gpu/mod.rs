//! The GPU abstraction of the backend.
//!
//! [`ISkiaGpu`] turns a platform graphics context into Skia render targets
//! and surfaces. Its Skia GPU context is exposed through [`ISkiaGrContext`],
//! which hides whether Skia runs on Graphite or Ganesh.

#[cfg(any(ferro_skia_ganesh_gl, ferro_skia_vulkan))]
pub mod ganesh;
#[cfg(ferro_skia_graphite)]
pub mod graphite;
#[cfg(all(target_vendor = "apple", feature = "metal"))]
pub mod metal;
#[cfg(feature = "opengl")]
pub mod open_gl;
#[cfg(ferro_skia_vulkan)]
pub mod vulkan;

mod i_skia_gpu;
mod i_skia_gpu_render_session;
mod i_skia_gpu_render_target;
mod i_skia_gr_context;
mod skia_gpu_render_target;

pub use i_skia_gpu::{ISkiaGpu, ISkiaSurface, ScopedGrContext};
pub use i_skia_gpu_render_session::{ISkiaGpuRenderSession, SkiaSurfaceOrigin};
pub use i_skia_gpu_render_target::ISkiaGpuRenderTarget;
#[allow(unused_imports)]
pub(crate) use i_skia_gr_context::{
    collect_retired_image_ids, next_frame_context_id, retire_image_id, retired_image_generation,
};
pub use i_skia_gr_context::{drawable_image, needs_mipmaps, ISkiaGrContext, SkiaGpuBackend, SkiaPrewarm};
pub use skia_gpu_render_target::SkiaGpuRenderTarget;
