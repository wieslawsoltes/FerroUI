//! The renderer of FerroUI's 3D scenes (#608, `docs/porting/media3d.md`): what every backend
//! shares to draw the [`Scene3DSnapshot`](ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot) of a
//! `Viewport3D`.
//!
//! - [`cpu`]: the CPU reference rasterizer, deterministic and in safe Rust: the reference of the
//!   comparison tests, the renderer of the surfaces without a GPU (Skia raster, headless, the CPU
//!   mode of Vello) and, until a backend has a GPU executor, the counted last resort on its GPU
//!   surfaces ([`report_scene_drawn_on_cpu`]).
//! - [`uniforms`]: the constants of a render (the camera, the lights, the matrices and colours of
//!   each draw) as `#[repr(C)]`, std140-compatible structures, the one layout the CPU reference and
//!   the shaders of the GPU executors (step D4) share.
//! - [`lighting`]: the lighting of WPF's lights and materials per pixel, ported from ProGPU's
//!   `ComputeWpfLighting`.
//! - [`brush`]: the brushes of the material layers as the renderers sample them (gradients and
//!   images, with WPF's mapping of texture coordinates to a brush; step D6).
//! - [`output_cache`]: the output of a scene kept while the scene, the size and the scale are
//!   unchanged.
//! - [`shader`]: `scene3d.wgsl`, the one shader of the GPU executors, restricted to what WebGL2
//!   and OpenGL ES 3.0 run.
//! - `wgpu_executor` (feature `wgpu`): the executor of the GPU modes of the Vello backend, which
//!   draws a scene with wgpu into a texture of the device (step D4).
//! - `shader::msl` (feature `msl`): the shader in the Metal Shading Language, translated by naga
//!   at build time, for the Metal executor of `ferroui-metal` (step D5), whose `unsafe` calls of
//!   Metal live there.
//!
//! The crate depends on the base library and std only, and on wgpu with its feature `wgpu`; its
//! other GPU executors come with their steps (D5: Metal, D8: GL, D9: Vulkan).

#![forbid(unsafe_code)]

pub mod brush;
pub mod cpu;
pub mod lighting;
mod math;
pub mod output_cache;
pub mod shader;
pub mod uniforms;
#[cfg(feature = "wgpu")]
pub mod wgpu_executor;
#[cfg(feature = "wgpu31")]
pub mod wgpu31_executor;

#[cfg(test)]
mod test_scenes;

pub use cpu::{CpuRasterizer, CpuRenderOptions, Scene3DImage};
pub use output_cache::Scene3DOutputCache;

use ferroui_rendering_contracts::logging::{LogArea, LogEventLevel, Logger};
use ferroui_rendering_contracts::{PixelSize, Rect};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The scenes drawn by the CPU reference on a GPU surface.
static SCENES_DRAWN_ON_CPU: AtomicU64 = AtomicU64::new(0);
static SCENES_DRAWN_ON_CPU_REPORTED: AtomicBool = AtomicBool::new(false);
/// The lights left out of renders, past [`uniforms::MAX_LIGHTS`].
static LIGHTS_LEFT_OUT: AtomicU64 = AtomicU64::new(0);
static LIGHTS_LEFT_OUT_REPORTED: AtomicBool = AtomicBool::new(false);
/// The layers drawn with their colour because their brush cannot be sampled yet.
static UNSAMPLED_BRUSHES: AtomicU64 = AtomicU64::new(0);
static UNSAMPLED_BRUSHES_REPORTED: AtomicBool = AtomicBool::new(false);

/// Execution tier of a 3D scene renderer (#608, #2484).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scene3DExecutionTier {
    /// Tier 1: Hardware GPU (Discrete, Integrated, or Virtual GPU).
    Tier1HardwareGpu,
    /// Tier 2: Software GPU executing `scene3d.wgsl` through Vulkan/DX12/wgpu SIMD pipelines
    /// (Google VROOOM Cranelift AVX2/NEON, WARP, Mesa llvmpipe/lavapipe, SwiftShader).
    Tier2SoftwareGpu,
    /// Tier 3: Safe-Rust CPU reference rasterizer fallback (`report_scene_drawn_on_cpu`).
    Tier3CpuReference,
}

/// Software GPU driver family admitted to [`Scene3DExecutionTier::Tier2SoftwareGpu`] (#2484).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scene3DSoftwareGpuDriver {
    GoogleVrooom,
    MesaLavapipe,
    SwiftShader,
    MicrosoftWarp,
    OtherSoftwareGpu,
}

/// Classifies a GPU adapter (e.g. Vulkan `VkPhysicalDeviceProperties` or `wgpu::AdapterInfo`)
/// into FerroUI's 3-tier `Viewport3D` execution policy (#608, #2484).
///
/// Google VROOOM, WARP, Mesa llvmpipe/lavapipe, and SwiftShader all execute `scene3d.wgsl`
/// via GPU shader pipelines (`Tier2SoftwareGpu`) and must NEVER increment [`scenes_drawn_on_cpu`].
pub fn classify_scene3d_adapter(
    is_cpu_device: bool,
    adapter_name: &str,
    driver_name: &str,
) -> (Scene3DExecutionTier, Option<Scene3DSoftwareGpuDriver>) {
    if !is_cpu_device {
        return (Scene3DExecutionTier::Tier1HardwareGpu, None);
    }
    let combined = format!("{adapter_name} {driver_name}").to_ascii_lowercase();
    let driver = if combined.contains("vrooom") {
        Scene3DSoftwareGpuDriver::GoogleVrooom
    } else if combined.contains("llvmpipe") || combined.contains("lavapipe") {
        Scene3DSoftwareGpuDriver::MesaLavapipe
    } else if combined.contains("swiftshader") {
        Scene3DSoftwareGpuDriver::SwiftShader
    } else if combined.contains("microsoft basic render") || combined.contains("warp") {
        Scene3DSoftwareGpuDriver::MicrosoftWarp
    } else {
        Scene3DSoftwareGpuDriver::OtherSoftwareGpu
    };
    (Scene3DExecutionTier::Tier2SoftwareGpu, Some(driver))
}

/// Returns `true` iff a scene executed at `tier` must increment [`scenes_drawn_on_cpu`].
/// Only Tier-3 CPU reference fallbacks are counted; Tier-2 software GPUs (including VROOOM)
/// execute the canonical `scene3d.wgsl` GPU pipeline.
pub const fn counts_as_cpu_fallback(tier: Scene3DExecutionTier) -> bool {
    matches!(tier, Scene3DExecutionTier::Tier3CpuReference)
}

/// How many times a scene was drawn by the CPU reference on a GPU surface since the process
/// started: the gap of the backends without a GPU executor (`docs/porting/gpu-rendering.md`), which
/// the GPU executors of steps D4 and later close. A surface without a GPU (Skia raster, the CPU
/// mode of Vello) draws the CPU reference by definition and is not counted.
pub fn scenes_drawn_on_cpu() -> u64 {
    SCENES_DRAWN_ON_CPU.load(Ordering::Relaxed)
}

/// Counts a scene drawn by the CPU reference on a GPU surface of `backend` (a name for the
/// log, such as "Skia (GPU)"), and reports the first one in the log (area `Visual`, level
/// warning).
pub fn report_scene_drawn_on_cpu(backend: &str) {
    SCENES_DRAWN_ON_CPU.fetch_add(1, Ordering::Relaxed);
    if SCENES_DRAWN_ON_CPU_REPORTED.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::VISUAL) {
        logger.log(
            None,
            &format!(
                "A 3D scene (Viewport3D) is drawn by the CPU reference on a GPU surface of {backend}: the backend has no \
                 GPU executor for 3D scenes there yet, or its executor failed (docs/porting/media3d.md, \
                 docs/porting/gpu-rendering.md)."
            ),
        );
    }
}

/// How many lights were left out of renders since the process started: a render takes the
/// first [`uniforms::MAX_LIGHTS`] lights of a scene in tree order (`docs/porting/media3d.md`,
/// section 6.1).
pub fn lights_left_out() -> u64 {
    LIGHTS_LEFT_OUT.load(Ordering::Relaxed)
}

pub(crate) fn note_lights_left_out(count: usize) {
    LIGHTS_LEFT_OUT.fetch_add(count as u64, Ordering::Relaxed);
    if LIGHTS_LEFT_OUT_REPORTED.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::VISUAL) {
        logger.log(
            None,
            "A 3D scene has more than 16 lights: the lights after the 16th in tree order are left out \
             (docs/porting/media3d.md, section 6.1).",
        );
    }
}

/// How many material layers were drawn with their `Color` alone because the renderer cannot
/// sample their brush (a conic gradient, an image whose pixels cannot be read, a visual or
/// drawing brush without a shared form; [`brush::MaterialBrush`]), since the process started.
pub fn layers_with_unsampled_brushes() -> u64 {
    UNSAMPLED_BRUSHES.load(Ordering::Relaxed)
}

/// Counts a material layer drawn with its `Color` alone because a renderer cannot sample its
/// brush, and reports the first one in the log ([`layers_with_unsampled_brushes`]): for the GPU
/// executors outside this crate (the Metal executor of `ferroui-metal`, step D5), which count
/// such layers as the executors of this crate do.
pub fn report_layer_with_unsampled_brush() {
    note_unsampled_brush();
}

pub(crate) fn note_unsampled_brush() {
    UNSAMPLED_BRUSHES.fetch_add(1, Ordering::Relaxed);
    if UNSAMPLED_BRUSHES_REPORTED.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::VISUAL) {
        logger.log(
            None,
            "A material of a 3D scene paints with a brush the 3D renderer cannot sample (solid colours, linear and \
             radial gradients and readable images are sampled): the layer is drawn with its Color \
             (docs/porting/media3d.md, section 3.18).",
        );
    }
}

/// The size in device pixels of the image of a viewport drawn over `bounds` (in the coordinates of
/// a drawing context) whose transform to the device maps the unit x axis to `x_axis` and the
/// unit y axis to `y_axis`, and the scale (device pixels per unit, the larger of the two axes):
/// the bounds at the resolution of the device, also under a rotation or a skew
/// (`docs/porting/media3d.md`, section 3.6). The perspective of a 2D transform is not taken into
/// account. Each side is at least one pixel and at most [`cpu::MAX_SIDE`].
pub fn scene_pixel_size(bounds: Rect, x_axis: (f64, f64), y_axis: (f64, f64)) -> (PixelSize, f64) {
    let x_scale = x_axis.0.hypot(x_axis.1);
    let y_scale = y_axis.0.hypot(y_axis.1);
    let side = |length: f64| {
        if length.is_finite() {
            // A tolerance below a pixel, so that 100 units at a scale of 1.5 are 150 pixels.
            (length - 1e-6).ceil().clamp(1.0, f64::from(cpu::MAX_SIDE)) as i32
        } else {
            1
        }
    };
    let size = PixelSize::new(side(bounds.width * x_scale), side(bounds.height * y_scale));
    let scale = x_scale.max(y_scale);
    (size, if scale.is_finite() && scale > 0.0 { scale } else { 1.0 })
}
