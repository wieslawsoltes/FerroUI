//! Zero-FFI Bevy Engine Adapter for FerroUI (Issue #1731, Epic E4.5).
//!
//! Bridges Bevy's ECS update schedule and Render World (`wgpu::Device` / `wgpu::Queue`) with
//! FerroUI's retained visual tree and `FerroUI.ProGPU` with zero C FFI overhead:
//! - [`FerroUiPlugin`] / [`FerroUiBevyConfig`]: plugin lifecycle, HDR10/scRGB paper-white nits,
//!   AMD FSR 4.1.2 post-upscale / HUD-less overlay mode, and static-UI skip hints.
//! - [`FerroUiSurface`] / [`FerroUiSplitFrameState`]: split Game-World `update(dt)` → atomic
//!   `FerroUiFrameExtract` handoff → Render-World `render_pass()` sharing Bevy's `RenderDevice`.
//! - [`FerroUiInputRouter`] / [`FerroUiDiegeticSurface`]: pointer, key, gamepad, and 3D raycast
//!   UV input arbitration returning exact [`InputConsumption`] bitmasks.

pub mod plugin;
pub mod surface;

pub use plugin::{
    FerroUiBevyConfig, FerroUiEcsSchedule, FerroUiHdrPreset, FerroUiPlugin, FerroUiUpscaleMode,
    SharedWgpuDeviceHandle,
};
pub use surface::{
    FerroUiDiegeticSurface, FerroUiFrameExtract, FerroUiInputRouter, FerroUiSurface,
    InputConsumption,
};
