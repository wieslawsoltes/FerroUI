//! Bevy plugin configuration, ECS schedule registration, and shared `wgpu` device bridge.

use serde::{Deserialize, Serialize};

/// HDR target configuration for the FerroUI Bevy overlay pass.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FerroUiHdrPreset {
    pub enabled: bool,
    /// UI paper-white luminance in nits (clamped to `[80.0, 1000.0]`).
    pub paper_white_nits: f32,
    /// Emissive ceiling in nits (default `1000.0`).
    pub max_luminance_nits: f32,
    /// `true` for pre-tonemap scene-referred diegetic UI; `false` for post-tonemap crisp HUD.
    pub pre_tonemap_emissive: bool,
}

impl Default for FerroUiHdrPreset {
    fn default() -> Self {
        Self {
            enabled: false,
            paper_white_nits: 200.0,
            max_luminance_nits: 1000.0,
            pre_tonemap_emissive: false,
        }
    }
}

impl FerroUiHdrPreset {
    /// Clamps paper-white and max luminance into valid HDR10/scRGB ranges.
    pub fn sanitized(self) -> Self {
        let paper = if self.paper_white_nits.is_finite() {
            self.paper_white_nits.clamp(80.0, 1000.0)
        } else {
            200.0
        };
        let peak = if self.max_luminance_nits.is_finite() {
            self.max_luminance_nits.clamp(paper, 10000.0)
        } else {
            1000.0
        };
        Self {
            paper_white_nits: paper,
            max_luminance_nits: peak,
            ..self
        }
    }
}

/// Upscaler / frame-generation HUD compositing mode inside Bevy's render graph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u32)]
pub enum FerroUiUpscaleMode {
    /// Post-upscale native resolution (`LoadOp::Load` over final 4K/1440p frame).
    #[default]
    PostUpscaleNative = 0,
    /// Separate transparent HUD-less overlay texture for Frame Generation.
    FrameGenHudLess = 1,
    /// Pre-upscale diegetic pass emitting an optional `R8Unorm` reactive mask.
    PreUpscaleDiegetic = 2,
}

/// Top-level configuration for [`FerroUiPlugin`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FerroUiBevyConfig {
    pub initial_width_px: u32,
    pub initial_height_px: u32,
    pub dpi_scale: f32,
    pub hdr: FerroUiHdrPreset,
    pub upscale_mode: FerroUiUpscaleMode,
    /// Skip ProGPU render submission when the FerroUI retained scene has not dirtied.
    pub skip_clean_frames: bool,
    /// Target maximum UI CPU+GPU budget in microseconds (default 500 us = 0.5 ms).
    pub frame_budget_us: u32,
}

impl Default for FerroUiBevyConfig {
    fn default() -> Self {
        Self {
            initial_width_px: 1920,
            initial_height_px: 1080,
            dpi_scale: 1.0,
            hdr: FerroUiHdrPreset::default(),
            upscale_mode: FerroUiUpscaleMode::PostUpscaleNative,
            skip_clean_frames: true,
            frame_budget_us: 500,
        }
    }
}

/// Opaque zero-FFI handle referencing Bevy's `RenderDevice` (`wgpu::Device` + `wgpu::Queue`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SharedWgpuDeviceHandle {
    pub device_id: u64,
    pub queue_id: u64,
    pub adapter_supports_hdr16f: bool,
}

impl SharedWgpuDeviceHandle {
    pub const fn new(device_id: u64, queue_id: u64, adapter_supports_hdr16f: bool) -> Self {
        Self {
            device_id,
            queue_id,
            adapter_supports_hdr16f,
        }
    }

    pub const fn is_valid(&self) -> bool {
        self.device_id != 0 && self.queue_id != 0
    }
}

/// Ordered ECS stages registered by [`FerroUiPlugin`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum FerroUiEcsSchedule {
    /// Runs before gameplay input systems so FerroUI can arbitrate and consume UI inputs.
    PreUpdateInput = 0,
    /// Runs in `PostUpdate` to step animations, layout, and dirty-track the retained scene.
    PostUpdateLayout = 1,
    /// Runs in `ExtractSchedule` to atomically clone the immutable `FerroUiFrameExtract` into Render World.
    ExtractToRenderWorld = 2,
    /// Runs as a `Core2d`/`Core3d` post-tonemap / post-upscale render-graph node.
    RenderGraphOverlayNode = 3,
}

/// Bevy plugin descriptor exposing deterministic zero-FFI schedule setup and shared `wgpu` handoff.
#[derive(Clone, Debug)]
pub struct FerroUiPlugin {
    config: FerroUiBevyConfig,
    schedules: [FerroUiEcsSchedule; 4],
}

impl Default for FerroUiPlugin {
    fn default() -> Self {
        Self::new(FerroUiBevyConfig::default())
    }
}

impl FerroUiPlugin {
    pub fn new(mut config: FerroUiBevyConfig) -> Self {
        config.initial_width_px = config.initial_width_px.max(1);
        config.initial_height_px = config.initial_height_px.max(1);
        config.dpi_scale = if config.dpi_scale.is_finite() {
            config.dpi_scale.clamp(0.25, 16.0)
        } else {
            1.0
        };
        config.hdr = config.hdr.sanitized();
        Self {
            config,
            schedules: [
                FerroUiEcsSchedule::PreUpdateInput,
                FerroUiEcsSchedule::PostUpdateLayout,
                FerroUiEcsSchedule::ExtractToRenderWorld,
                FerroUiEcsSchedule::RenderGraphOverlayNode,
            ],
        }
    }

    pub fn config(&self) -> &FerroUiBevyConfig {
        &self.config
    }

    pub fn registered_schedules(&self) -> &[FerroUiEcsSchedule; 4] {
        &self.schedules
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_sanitizes_hdr_and_dimensions_and_registers_ordered_schedules() {
        let plugin = FerroUiPlugin::new(FerroUiBevyConfig {
            initial_width_px: 0,
            initial_height_px: 0,
            dpi_scale: f32::NAN,
            hdr: FerroUiHdrPreset {
                enabled: true,
                paper_white_nits: 25.0,
                max_luminance_nits: 99999.0,
                pre_tonemap_emissive: false,
            },
            upscale_mode: FerroUiUpscaleMode::FrameGenHudLess,
            skip_clean_frames: true,
            frame_budget_us: 400,
        });
        assert_eq!(plugin.config().initial_width_px, 1);
        assert_eq!(plugin.config().initial_height_px, 1);
        assert_eq!(plugin.config().dpi_scale, 1.0);
        assert_eq!(plugin.config().hdr.paper_white_nits, 80.0);
        assert_eq!(plugin.config().hdr.max_luminance_nits, 10000.0);
        assert_eq!(plugin.registered_schedules().len(), 4);
        assert_eq!(plugin.registered_schedules()[0], FerroUiEcsSchedule::PreUpdateInput);
        assert_eq!(plugin.registered_schedules()[3], FerroUiEcsSchedule::RenderGraphOverlayNode);
    }
}
