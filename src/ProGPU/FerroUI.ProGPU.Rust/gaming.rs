//! Gaming & console ProGPU.Rust extensions (Issue #1731, Epics E1.6, E2.3, E3.1-E3.5, E6.3):
//! pure-Rust parity for HDR10/scRGB compositing, AMD FSR 4.1.2 / Lite & Frame-Gen HUD-less
//! overlay coordination, color-vision Daltonization/simulation, zero-alloc ring arenas,
//! VRAM budget governance, Xbox Suspend trim, and zero-copy NV12/P010 video surfaces.

use crate::device::ProGpuEngine;
pub use progpu::native_scene::engine::asd::{
    AcoShaderAudit, CookedShaderFormat, SodbPsoEntry, ASD_SODB_MAGIC, CLOSED_PSO_FAMILY_COUNT,
    COOKED_PACK_MAGIC, DX12_PIPELINE_LIB_MAGIC,
};
pub use progpu::native_scene::engine::hdr::{
    ColorVisionMode, ColorVisionOptions, FsrUpscaleMode, HdrColorSpace, HdrCompositeMode,
    HdrOptions, UpscaleOptions,
};
pub use progpu::native_scene::engine::rhi::{
    FrameAllocStats, MemoryBudgetOptions, ProfilerBackend, ProfilerMarkerEvent, RingSlice,
    UploadRingArena, RHI_DEFAULT_RING_BYTES_PER_FRAME, RHI_MAX_FRAMES_IN_FLIGHT,
};
pub use progpu::native_scene::engine::video::{
    VideoColorMatrix, VideoPixelFormat, VideoSurfaceDescriptor, VideoTransferFunction,
};

/// Engine-owned pure-Rust gaming pipeline state attached to [`ProGpuEngine`].
#[derive(Clone, Debug, Default)]
pub(crate) struct GamingPipelineState {
    pub hdr: HdrOptions,
    pub upscale: UpscaleOptions,
    pub color_vision: ColorVisionOptions,
    pub memory_budget: MemoryBudgetOptions,
    pub zero_alloc_enabled: bool,
    pub upload_ring: UploadRingArena,
    pub last_rendered_hud_generation: u64,
    pub bound_video_surfaces: Vec<VideoSurfaceDescriptor>,
}

impl ProGpuEngine {
    /// Configures HDR10 / scRGB compositing options on this pure-Rust ProGPU engine.
    pub fn set_hdr_options(&self, options: HdrOptions) -> Result<(), String> {
        if !options.is_valid() {
            return Err("invalid HDR options".to_owned());
        }
        self.gaming_state().borrow_mut().hdr = options;
        Ok(())
    }

    /// Queries the active HDR compositing options.
    pub fn hdr_options(&self) -> HdrOptions {
        self.gaming_state().borrow().hdr
    }

    /// Configures AMD FSR 4.1.2 / Lite & Frame-Gen HUD-less overlay options.
    pub fn set_upscale_options(&self, options: UpscaleOptions) -> Result<(), String> {
        if !options.is_valid() {
            return Err("invalid upscale options".to_owned());
        }
        self.gaming_state().borrow_mut().upscale = options;
        Ok(())
    }

    /// Queries the active FSR / Frame-Gen upscale options.
    pub fn upscale_options(&self) -> UpscaleOptions {
        self.gaming_state().borrow().upscale
    }

    /// Returns true if a Frame-Gen HUD-less overlay frame can skip re-rendering because the HUD
    /// generation has not changed since the last rendered frame.
    pub fn should_skip_hudless_frame(&self, hud_layer_generation: u64) -> bool {
        let mut state = self.gaming_state().borrow_mut();
        state.upscale.hud_layer_generation = hud_layer_generation;
        state
            .upscale
            .should_skip_hudless_frame(state.last_rendered_hud_generation)
    }

    /// Configures accessibility color-vision Daltonization / simulation options.
    pub fn set_color_vision_options(&self, options: ColorVisionOptions) -> Result<(), String> {
        if !options.is_valid() {
            return Err("invalid color-vision options".to_owned());
        }
        self.gaming_state().borrow_mut().color_vision = options;
        Ok(())
    }

    /// Queries the active color-vision post-processing options.
    pub fn color_vision_options(&self) -> ColorVisionOptions {
        self.gaming_state().borrow().color_vision
    }

    /// Sets the soft VRAM budget & Xbox Suspend trim policy.
    pub fn set_memory_budget(&self, options: MemoryBudgetOptions) -> Result<(), String> {
        if !options.is_valid() {
            return Err("invalid memory budget options".to_owned());
        }
        self.gaming_state().borrow_mut().memory_budget = options;
        Ok(())
    }

    /// Immediately trims transient GPU & upload-ring caches for Xbox Suspend/Constrained mode,
    /// returning the total bytes reclaimed.
    pub fn trim_for_suspend(&self) -> u64 {
        let mut state = self.gaming_state().borrow_mut();
        let freed = state.upload_ring.trim_for_suspend();
        state.bound_video_surfaces.clear();
        freed
    }

    /// Enables or disables steady-state zero-allocation ring mode with `ring_capacity_bytes`.
    pub fn set_zero_alloc_mode(&self, enabled: bool, ring_capacity_bytes: u64) -> Result<(), String> {
        let mut state = self.gaming_state().borrow_mut();
        state.zero_alloc_enabled = enabled;
        if enabled {
            let per_slot = (ring_capacity_bytes / u64::from(RHI_MAX_FRAMES_IN_FLIGHT))
                .max(RHI_DEFAULT_RING_BYTES_PER_FRAME / 4);
            if !state.upload_ring.configure(RHI_MAX_FRAMES_IN_FLIGHT, per_slot) {
                return Err("failed to configure zero-alloc upload ring".to_owned());
            }
        }
        Ok(())
    }

    /// Reads steady-state frame allocation & ring-buffer telemetry.
    pub fn frame_alloc_stats(&self) -> FrameAllocStats {
        let state = self.gaming_state().borrow();
        state.upload_ring.stats(state.zero_alloc_enabled)
    }

    /// Registers a zero-copy NV12 or P010 HDR10 video surface descriptor for scene sampling.
    pub fn bind_video_surface(&self, descriptor: VideoSurfaceDescriptor) -> Result<(), String> {
        if !descriptor.is_valid() {
            return Err("invalid NV12/P010 video surface descriptor".to_owned());
        }
        let mut state = self.gaming_state().borrow_mut();
        if let Some(existing) = state
            .bound_video_surfaces
            .iter_mut()
            .find(|entry| entry.resource_id == descriptor.resource_id)
        {
            *existing = descriptor;
        } else {
            state.bound_video_surfaces.push(descriptor);
        }
        Ok(())
    }

    /// Unbinds a previously registered zero-copy video surface descriptor.
    pub fn unbind_video_surface(&self, resource_id: u64) {
        self.gaming_state()
            .borrow_mut()
            .bound_video_surfaces
            .retain(|entry| entry.resource_id != resource_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaming_pipeline_state_round_trip() {
        let mut state = GamingPipelineState::default();
        assert!(state.hdr.is_valid());
        assert!(state.upscale.is_valid());
        assert!(state.color_vision.is_valid());
        assert!(state.memory_budget.is_valid());
        assert!(state.upload_ring.configure(3, 65_536));
        state.upload_ring.begin_frame(1);
        let slice = state.upload_ring.allocate(1024, 256).expect("ring slice");
        assert_eq!(slice.slot, 1);
        let freed = state.upload_ring.trim_for_suspend();
        assert!(freed >= 3 * 65_536);
    }
}
