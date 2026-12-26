//! Readiness contracts and WGSL shader access for Dawn 3D scene execution (`Viewport3D`).
//!
//! Dawn accepts WGSL directly (compiled natively via Tint or by the browser's WebGPU engine), so
//! the Dawn 3D executor consumes [`ferroui_render3d::shader::SCENE3D_WGSL`] with zero intermediate
//! shader translation.

use crate::{DawnError, DawnTextureFormat, DawnTextureInfo, DawnTextureUsage};
use ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot;
use ferroui_rendering_contracts::PixelSize;

/// Returns the shared WGSL shader source for `Viewport3D` rendering on Dawn.
pub const fn scene3d_wgsl_source() -> &'static str {
    ferroui_render3d::shader::SCENE3D_WGSL
}

/// Target texture description for rendering a 3D scene into a Dawn texture for zero-copy Skia
/// Graphite composition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DawnScene3DTargetDesc {
    pub size: PixelSize,
    pub format: DawnTextureFormat,
    pub sample_count: u32,
    pub usage: DawnTextureUsage,
}

impl DawnScene3DTargetDesc {
    /// Standard Graphite-compatible color target descriptor for 3D scene output.
    pub const fn new(size: PixelSize, format: DawnTextureFormat, sample_count: u32) -> Self {
        Self {
            size,
            format,
            sample_count,
            usage: DawnTextureUsage::GRAPHITE_DEFAULT,
        }
    }
}

/// Contract implemented by a Dawn GPU 3D scene executor wired into `GraphiteDawnSkiaGpu`
/// (tracked under issue #2416).
pub trait IDawnScene3DExecutor {
    /// Renders `scene` into a Dawn texture matching `target` and returns the resulting texture
    /// descriptor suitable for wrapping into Skia Graphite (`BackendTextures::MakeDawn`).
    fn render_scene(
        &self,
        scene: &Scene3DSnapshot,
        target: DawnScene3DTargetDesc,
    ) -> Result<DawnTextureInfo, DawnError>;

    /// Releases cached 3D pipelines and target textures.
    fn dispose(&self);
}
