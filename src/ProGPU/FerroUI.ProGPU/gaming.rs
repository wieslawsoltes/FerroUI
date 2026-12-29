//! Gaming & console ProGPU extensions (Issue #1731, Epics E1.6, E2.3, E3.1-E3.5, E6.3):
//! HDR10/scRGB compositing, AMD FSR 4.1.2 / Lite & Frame-Gen HUD-less overlay coordination,
//! color-vision Daltonization/simulation, zero-alloc ring mode, VRAM budget governance,
//! Xbox Suspend trim, and zero-copy NV12/P010 video surface descriptors.

use crate::device::ProGpuEngine;
use progpu_native_sys::gaming::*;
use progpu_native_sys::progpu::PROGPU_NATIVE_STATUS_SUCCESS;

/// HDR target color space selector matching `progpu_native_hdr_color_space`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum HdrColorSpace {
    /// Standard 8-bit sRGB / SDR target.
    #[default]
    SdrSrgb = PROGPU_NATIVE_HDR_COLOR_SPACE_SDR_SRGB,
    /// Linear extended-range scRGB (`RGBA16Float`, where `1.0` = 80 nits).
    ScRgbLinear = PROGPU_NATIVE_HDR_COLOR_SPACE_SCRGB_LINEAR,
    /// HDR10 SMPTE ST.2084 PQ with ITU-R BT.2020 primaries (`RGB10A2Unorm`).
    Hdr10PqBt2020 = PROGPU_NATIVE_HDR_COLOR_SPACE_HDR10_PQ_BT2020,
}

impl HdrColorSpace {
    fn from_raw(raw: u32) -> Self {
        match raw {
            PROGPU_NATIVE_HDR_COLOR_SPACE_SCRGB_LINEAR => Self::ScRgbLinear,
            PROGPU_NATIVE_HDR_COLOR_SPACE_HDR10_PQ_BT2020 => Self::Hdr10PqBt2020,
            _ => Self::SdrSrgb,
        }
    }
}

/// UI compositing placement relative to a host game engine's HDR tonemapper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum HdrCompositeMode {
    /// Composite crisp HUD/menus after game tonemapping using `paper_white_nits`.
    #[default]
    PostTonemapOverlay = PROGPU_NATIVE_HDR_COMPOSITE_POST_TONEMAP,
    /// Render diegetic/in-world UI before tonemapping into the scene linear buffer.
    PreTonemapDiegetic = PROGPU_NATIVE_HDR_COMPOSITE_PRE_TONEMAP_DIEGETIC,
}

impl HdrCompositeMode {
    fn from_raw(raw: u32) -> Self {
        match raw {
            PROGPU_NATIVE_HDR_COMPOSITE_PRE_TONEMAP_DIEGETIC => Self::PreTonemapDiegetic,
            _ => Self::PostTonemapOverlay,
        }
    }
}

/// HDR UI compositing parameters (`paper_white_nits`, gamut conversion, pre/post tonemap).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HdrOptions {
    /// Active HDR color space.
    pub color_space: HdrColorSpace,
    /// Post-tonemap HUD vs pre-tonemap diegetic mode.
    pub composite_mode: HdrCompositeMode,
    /// SDR UI paper-white luminance in nits (`80.0..=1000.0`, default `200.0`).
    pub paper_white_nits: f32,
    /// Mastering/display peak luminance in nits (`80.0..=10000.0`, default `1000.0`).
    pub max_luminance_nits: f32,
    /// Display minimum black level in nits (`>= 0.0`, default `0.005`).
    pub min_luminance_nits: f32,
    /// Optional explicit scRGB white multiplier override (`0.0` derives `paper_white_nits / 80.0`).
    pub sdr_white_scale_override: f32,
}

impl Default for HdrOptions {
    fn default() -> Self {
        Self {
            color_space: HdrColorSpace::SdrSrgb,
            composite_mode: HdrCompositeMode::PostTonemapOverlay,
            paper_white_nits: 200.0,
            max_luminance_nits: 1000.0,
            min_luminance_nits: 0.005,
            sdr_white_scale_override: 0.0,
        }
    }
}

impl HdrOptions {
    /// Returns true if all luminance parameters are finite and within hardware bounds.
    pub fn is_valid(&self) -> bool {
        self.paper_white_nits.is_finite()
            && self.max_luminance_nits.is_finite()
            && self.min_luminance_nits.is_finite()
            && self.sdr_white_scale_override.is_finite()
            && (80.0..=1000.0).contains(&self.paper_white_nits)
            && (80.0..=10_000.0).contains(&self.max_luminance_nits)
            && self.min_luminance_nits >= 0.0
            && self.min_luminance_nits < self.max_luminance_nits
            && self.sdr_white_scale_override >= 0.0
    }

    /// Computes the effective linear scRGB white scale (`paper_white_nits / 80.0`).
    pub fn effective_scrgb_white_scale(&self) -> f32 {
        if self.sdr_white_scale_override > 0.0 {
            self.sdr_white_scale_override
        } else {
            self.paper_white_nits.clamp(80.0, 1000.0) / 80.0
        }
    }

    fn to_raw(self) -> progpu_native_hdr_options {
        progpu_native_hdr_options {
            struct_size: std::mem::size_of::<progpu_native_hdr_options>() as u32,
            color_space: self.color_space as u32,
            composite_mode: self.composite_mode as u32,
            paper_white_nits: self.paper_white_nits,
            max_luminance_nits: self.max_luminance_nits,
            min_luminance_nits: self.min_luminance_nits,
            sdr_white_scale_override: self.sdr_white_scale_override,
            flags: 0,
        }
    }

    fn from_raw(raw: progpu_native_hdr_options) -> Self {
        Self {
            color_space: HdrColorSpace::from_raw(raw.color_space),
            composite_mode: HdrCompositeMode::from_raw(raw.composite_mode),
            paper_white_nits: raw.paper_white_nits,
            max_luminance_nits: raw.max_luminance_nits,
            min_luminance_nits: raw.min_luminance_nits,
            sdr_white_scale_override: raw.sdr_white_scale_override,
        }
    }
}

/// AMD FSR 4.1.2 / Lite & Frame-Generation UI overlay mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum FsrUpscaleMode {
    /// Standard direct compositing without temporal upscaler coordination.
    #[default]
    Off = PROGPU_NATIVE_FSR_MODE_OFF,
    /// Post-upscale full-resolution HUD overlay (`LoadOp::Load` over FSR 4.1.2 output).
    Fsr412PostUpscale = PROGPU_NATIVE_FSR_MODE_4_1_2_POST_UPSCALE,
    /// Handheld RDNA 3.5 / Xbox Ally preset (FSR 4.1.2 Lite + aggressive reactive mask).
    Fsr412LiteHandheld = PROGPU_NATIVE_FSR_MODE_4_1_2_LITE_HANDHELD,
    /// Frame-Generation HUD-less overlay with dirty-generation skip on interpolated frames.
    FrameGenHudlessOverlay = PROGPU_NATIVE_FSR_MODE_FRAME_GEN_HUDLESS,
}

impl FsrUpscaleMode {
    fn from_raw(raw: u32) -> Self {
        match raw {
            PROGPU_NATIVE_FSR_MODE_4_1_2_POST_UPSCALE => Self::Fsr412PostUpscale,
            PROGPU_NATIVE_FSR_MODE_4_1_2_LITE_HANDHELD => Self::Fsr412LiteHandheld,
            PROGPU_NATIVE_FSR_MODE_FRAME_GEN_HUDLESS => Self::FrameGenHudlessOverlay,
            _ => Self::Off,
        }
    }
}

/// Upscaling & Frame-Generation UI coordination options.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UpscaleOptions {
    /// Active FSR / Frame-Gen compositing mode.
    pub mode: FsrUpscaleMode,
    /// Emit optional MRT `R8_UNORM` reactive mask via `NativeFsrReactiveMask.wgsl`.
    pub emit_reactive_mask: bool,
    /// Skip re-recording UI commands on interpolated frames when `hud_layer_generation` is unchanged.
    pub skip_clean_frames: bool,
    /// Preserve the host upscaled 3D target with `LoadOp::Load` (never clear).
    pub preserve_upscaled_target: bool,
    /// Reactive mask alpha multiplier in `0.0..=1.0`.
    pub reactive_mask_strength: f32,
    /// Monotonic generation token of the retained UI HUD surface.
    pub hud_layer_generation: u64,
}

impl Default for UpscaleOptions {
    fn default() -> Self {
        Self {
            mode: FsrUpscaleMode::Off,
            emit_reactive_mask: false,
            skip_clean_frames: false,
            preserve_upscaled_target: true,
            reactive_mask_strength: 1.0,
            hud_layer_generation: 0,
        }
    }
}

impl UpscaleOptions {
    /// Returns true if `reactive_mask_strength` is finite and within `[0.0, 1.0]`.
    pub fn is_valid(&self) -> bool {
        self.reactive_mask_strength.is_finite()
            && (0.0..=1.0).contains(&self.reactive_mask_strength)
    }

    /// Returns true when a Frame-Gen HUD-less overlay frame can reuse the cached HUD surface.
    pub const fn should_skip_hudless_frame(&self, last_rendered_generation: u64) -> bool {
        matches!(self.mode, FsrUpscaleMode::FrameGenHudlessOverlay)
            && self.skip_clean_frames
            && self.hud_layer_generation != 0
            && self.hud_layer_generation == last_rendered_generation
    }

    fn to_raw(self) -> progpu_native_upscale_options {
        progpu_native_upscale_options {
            struct_size: std::mem::size_of::<progpu_native_upscale_options>() as u32,
            mode: self.mode as u32,
            emit_reactive_mask: u32::from(self.emit_reactive_mask),
            skip_clean_frames: u32::from(self.skip_clean_frames),
            preserve_upscaled_target: u32::from(self.preserve_upscaled_target),
            reactive_mask_strength: self.reactive_mask_strength,
            hud_layer_generation: self.hud_layer_generation,
            reserved: 0,
        }
    }

    fn from_raw(raw: progpu_native_upscale_options) -> Self {
        Self {
            mode: FsrUpscaleMode::from_raw(raw.mode),
            emit_reactive_mask: raw.emit_reactive_mask != 0,
            skip_clean_frames: raw.skip_clean_frames != 0,
            preserve_upscaled_target: raw.preserve_upscaled_target != 0,
            reactive_mask_strength: raw.reactive_mask_strength,
            hud_layer_generation: raw.hud_layer_generation,
        }
    }
}

/// Color-vision deficiency accessibility filter mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ColorVisionMode {
    /// Disabled (zero GPU overhead).
    #[default]
    None = PROGPU_NATIVE_COLOR_VISION_NONE,
    /// Red-cone deficiency (Protanopia).
    Protanopia = PROGPU_NATIVE_COLOR_VISION_PROTANOPIA,
    /// Green-cone deficiency (Deuteranopia).
    Deuteranopia = PROGPU_NATIVE_COLOR_VISION_DEUTERANOPIA,
    /// Blue-cone deficiency (Tritanopia).
    Tritanopia = PROGPU_NATIVE_COLOR_VISION_TRITANOPIA,
    /// Full rod monochromacy (Achromatopsia).
    Achromatopsia = PROGPU_NATIVE_COLOR_VISION_ACHROMATOPSIA,
}

impl ColorVisionMode {
    fn from_raw(raw: u32) -> Self {
        match raw {
            PROGPU_NATIVE_COLOR_VISION_PROTANOPIA => Self::Protanopia,
            PROGPU_NATIVE_COLOR_VISION_DEUTERANOPIA => Self::Deuteranopia,
            PROGPU_NATIVE_COLOR_VISION_TRITANOPIA => Self::Tritanopia,
            PROGPU_NATIVE_COLOR_VISION_ACHROMATOPSIA => Self::Achromatopsia,
            _ => Self::None,
        }
    }
}

/// Accessibility color-vision simulation/Daltonization post-process options.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorVisionOptions {
    /// Deficiency type (`None` disables the pass).
    pub mode: ColorVisionMode,
    /// `true` for developer simulation preview; `false` for player Daltonization correction.
    pub simulate: bool,
    /// Blend intensity in `0.0..=1.0`.
    pub severity: f32,
}

impl Default for ColorVisionOptions {
    fn default() -> Self {
        Self {
            mode: ColorVisionMode::None,
            simulate: false,
            severity: 1.0,
        }
    }
}

impl ColorVisionOptions {
    /// Returns true if severity is finite and in `[0.0, 1.0]`.
    pub fn is_valid(&self) -> bool {
        self.severity.is_finite() && (0.0..=1.0).contains(&self.severity)
    }

    fn to_raw(self) -> progpu_native_color_vision_options {
        progpu_native_color_vision_options {
            struct_size: std::mem::size_of::<progpu_native_color_vision_options>() as u32,
            mode: self.mode as u32,
            simulate: u32::from(self.simulate),
            severity: self.severity,
            flags: 0,
        }
    }

    fn from_raw(raw: progpu_native_color_vision_options) -> Self {
        Self {
            mode: ColorVisionMode::from_raw(raw.mode),
            simulate: raw.simulate != 0,
            severity: raw.severity,
        }
    }
}

/// VRAM memory budget and Xbox Suspend/Constrained trim policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryBudgetOptions {
    /// Policy flags.
    pub flags: u32,
    /// Soft maximum resident GPU memory budget in bytes (`0` = unbounded).
    pub max_gpu_bytes: u64,
    /// Soft maximum staging upload memory budget in bytes (`0` = unbounded).
    pub max_staging_bytes: u64,
    /// Target resident GPU bytes after `trim_for_suspend`.
    pub suspend_target_bytes: u64,
}

impl MemoryBudgetOptions {
    /// Returns true if `suspend_target_bytes <= max_gpu_bytes` when both are non-zero.
    pub const fn is_valid(&self) -> bool {
        !(self.suspend_target_bytes > 0
            && self.max_gpu_bytes > 0
            && self.suspend_target_bytes > self.max_gpu_bytes)
    }
}

/// Steady-state frame allocation & ring-buffer telemetry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameAllocStats {
    /// Whether zero-allocation ring mode is enabled.
    pub zero_alloc_enabled: bool,
    /// Number of steady-state frames observed.
    pub steady_state_frames: u64,
    /// Heap allocations observed during the most recent frame (`0` in steady state).
    pub heap_allocs_last_frame: u64,
    /// Total heap allocations since ring creation.
    pub heap_allocs_total: u64,
    /// Total ring-buffer capacity across all rotating slots.
    pub ring_buffer_capacity_bytes: u64,
    /// Peak bytes consumed in any single frame slot.
    pub ring_buffer_peak_bytes: u64,
    /// Number of rotating frame slots (`1..=3`).
    pub ring_slot_count: u32,
    /// Active rotating frame slot index.
    pub active_ring_slot: u32,
}

/// Dual-plane zero-copy hardware video pixel format (`NV12` or 10-bit HDR10 `P010`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum VideoPixelFormat {
    /// 8-bit 4:2:0 semi-planar Y (`R8_UNORM`) + interleaved UV (`RG8_UNORM`).
    Nv12 = PROGPU_NATIVE_VIDEO_FORMAT_NV12,
    /// 10-bit-in-16-bit HDR10 4:2:0 semi-planar Y (`R16_UNORM`) + interleaved UV (`RG16_UNORM`).
    P010 = PROGPU_NATIVE_VIDEO_FORMAT_P010,
}

/// YCbCr-to-RGB color matrix selector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum VideoColorMatrix {
    /// ITU-R BT.601 (SD).
    Bt601 = PROGPU_NATIVE_VIDEO_MATRIX_BT601,
    /// ITU-R BT.709 (HD / SDR).
    #[default]
    Bt709 = PROGPU_NATIVE_VIDEO_MATRIX_BT709,
    /// ITU-R BT.2020 (UHD / HDR10).
    Bt2020 = PROGPU_NATIVE_VIDEO_MATRIX_BT2020,
}

/// Hardware video transfer function.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum VideoTransferFunction {
    /// Standard SDR BT.709 / sRGB.
    #[default]
    SdrBt709 = PROGPU_NATIVE_VIDEO_TRANSFER_SDR_BT709,
    /// SMPTE ST.2084 PQ (HDR10).
    St2084Pq = PROGPU_NATIVE_VIDEO_TRANSFER_ST2084_PQ,
    /// Hybrid Log-Gamma (HLG).
    Hlg = PROGPU_NATIVE_VIDEO_TRANSFER_HLG,
}

/// Zero-copy external hardware video surface descriptor (Media Foundation NT handle / DMA-BUF / IOSurface).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoSurfaceDesc {
    /// Host resource identifier for binding/unbinding in the scene stream.
    pub resource_id: u64,
    /// Monotonic generation incremented when a new decoded video frame arrives.
    pub generation: u64,
    /// NV12 or P010 pixel format.
    pub pixel_format: VideoPixelFormat,
    /// YCbCr color matrix (BT.601, BT.709, or BT.2020).
    pub color_matrix: VideoColorMatrix,
    /// Transfer function (SDR BT.709, ST.2084 PQ, or HLG).
    pub transfer_function: VideoTransferFunction,
    /// True for full-range `[0, 1]`, false for studio limited range.
    pub full_range: bool,
    /// Luma plane width in pixels (must be non-zero and even).
    pub width: u32,
    /// Luma plane height in pixels (must be non-zero and even).
    pub height: u32,
    /// Mastering MaxCLL in nits (`0.0` defaults to `1000.0`).
    pub max_cll_nits: f32,
    /// Mastering MaxFALL in nits (`0.0` defaults to `400.0`).
    pub max_fall_nits: f32,
    /// Platform shared handle (Win32 NT HANDLE / DMA-BUF fd / IOSurfaceRef).
    pub shared_handle_or_fd: u64,
    /// Native Y-plane texture/view handle.
    pub y_plane_handle: u64,
    /// Native UV-plane texture/view handle.
    pub uv_plane_handle: u64,
}

impl VideoSurfaceDesc {
    /// Validates 4:2:0 geometry, mastering metadata, and handle presence.
    pub fn is_valid(&self) -> bool {
        self.resource_id != 0
            && self.width >= 2
            && self.height >= 2
            && (self.width & 1) == 0
            && (self.height & 1) == 0
            && self.max_cll_nits.is_finite()
            && self.max_fall_nits.is_finite()
            && self.max_cll_nits >= 0.0
            && self.max_fall_nits >= 0.0
            && (self.shared_handle_or_fd != 0
                || (self.y_plane_handle != 0 && self.uv_plane_handle != 0))
    }

    /// Converts to the raw C ABI `progpu_native_video_surface_desc`.
    pub fn to_raw(self) -> progpu_native_video_surface_desc {
        progpu_native_video_surface_desc {
            struct_size: std::mem::size_of::<progpu_native_video_surface_desc>() as u32,
            pixel_format: self.pixel_format as u32,
            color_matrix: self.color_matrix as u32,
            transfer_function: self.transfer_function as u32,
            full_range: u32::from(self.full_range),
            width: self.width,
            height: self.height,
            flags: 0,
            max_cll_nits: self.max_cll_nits,
            max_fall_nits: self.max_fall_nits,
            resource_id: self.resource_id,
            generation: self.generation,
            shared_handle_or_fd: self.shared_handle_or_fd,
            y_plane_handle: self.y_plane_handle,
            uv_plane_handle: self.uv_plane_handle,
        }
    }
}

impl ProGpuEngine {
    /// Configures HDR10 / scRGB compositing options on this native ProGPU engine.
    pub fn set_hdr_options(&self, options: HdrOptions) -> Result<(), String> {
        if !options.is_valid() {
            return Err("invalid HDR options".to_owned());
        }
        let raw = options.to_raw();
        // SAFETY: `self.enter()` returns a live owner-thread-adopted engine handle.
        let status = unsafe { progpu_native_engine_set_hdr_options(self.enter(), &raw) };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(format!("progpu_native_engine_set_hdr_options failed (status {status})"))
        }
    }

    /// Queries the active HDR compositing options from this native ProGPU engine.
    pub fn hdr_options(&self) -> Option<HdrOptions> {
        let mut raw = progpu_native_hdr_options {
            struct_size: std::mem::size_of::<progpu_native_hdr_options>() as u32,
            ..Default::default()
        };
        // SAFETY: `self.enter()` returns a live owner-thread-adopted engine handle.
        let status = unsafe { progpu_native_engine_get_hdr_options(self.enter(), &mut raw) };
        (status == PROGPU_NATIVE_STATUS_SUCCESS).then(|| HdrOptions::from_raw(raw))
    }

    /// Configures AMD FSR 4.1.2 / Lite & Frame-Gen HUD-less overlay options.
    pub fn set_upscale_options(&self, options: UpscaleOptions) -> Result<(), String> {
        if !options.is_valid() {
            return Err("invalid upscale options".to_owned());
        }
        let raw = options.to_raw();
        // SAFETY: `self.enter()` returns a live owner-thread-adopted engine handle.
        let status = unsafe { progpu_native_engine_set_upscale_options(self.enter(), &raw) };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(format!("progpu_native_engine_set_upscale_options failed (status {status})"))
        }
    }

    /// Queries the active FSR / Frame-Gen upscale options from this engine.
    pub fn upscale_options(&self) -> Option<UpscaleOptions> {
        let mut raw = progpu_native_upscale_options {
            struct_size: std::mem::size_of::<progpu_native_upscale_options>() as u32,
            ..Default::default()
        };
        // SAFETY: `self.enter()` returns a live owner-thread-adopted engine handle.
        let status = unsafe { progpu_native_engine_get_upscale_options(self.enter(), &mut raw) };
        (status == PROGPU_NATIVE_STATUS_SUCCESS).then(|| UpscaleOptions::from_raw(raw))
    }

    /// Configures color-vision Daltonization / simulation post-processing.
    pub fn set_color_vision_options(&self, options: ColorVisionOptions) -> Result<(), String> {
        if !options.is_valid() {
            return Err("invalid color-vision options".to_owned());
        }
        let raw = options.to_raw();
        // SAFETY: `self.enter()` returns a live owner-thread-adopted engine handle.
        let status = unsafe { progpu_native_engine_set_color_vision_options(self.enter(), &raw) };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(format!("progpu_native_engine_set_color_vision_options failed (status {status})"))
        }
    }

    /// Queries the active color-vision post-processing options.
    pub fn color_vision_options(&self) -> Option<ColorVisionOptions> {
        let mut raw = progpu_native_color_vision_options {
            struct_size: std::mem::size_of::<progpu_native_color_vision_options>() as u32,
            ..Default::default()
        };
        // SAFETY: `self.enter()` returns a live owner-thread-adopted engine handle.
        let status = unsafe { progpu_native_engine_get_color_vision_options(self.enter(), &mut raw) };
        (status == PROGPU_NATIVE_STATUS_SUCCESS).then(|| ColorVisionOptions::from_raw(raw))
    }

    /// Sets the soft VRAM budget & Xbox Suspend trim policy on this engine.
    pub fn set_memory_budget(&self, options: MemoryBudgetOptions) -> Result<(), String> {
        if !options.is_valid() {
            return Err("invalid memory budget options".to_owned());
        }
        let raw = progpu_native_memory_budget_options {
            struct_size: std::mem::size_of::<progpu_native_memory_budget_options>() as u32,
            flags: options.flags,
            max_gpu_bytes: options.max_gpu_bytes,
            max_staging_bytes: options.max_staging_bytes,
            suspend_target_bytes: options.suspend_target_bytes,
        };
        // SAFETY: `self.enter()` returns a live owner-thread-adopted engine handle.
        let status = unsafe { progpu_native_engine_set_memory_budget(self.enter(), &raw) };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(format!("progpu_native_engine_set_memory_budget failed (status {status})"))
        }
    }

    /// Immediately trims transient GPU & staging caches for Xbox Suspend/Constrained mode,
    /// returning the number of bytes reclaimed.
    pub fn trim_for_suspend(&self) -> Result<u64, String> {
        let mut freed = 0u64;
        // SAFETY: `self.enter()` returns a live owner-thread-adopted engine handle.
        let status = unsafe { progpu_native_engine_trim_for_suspend(self.enter(), &mut freed) };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(freed)
        } else {
            Err(format!("progpu_native_engine_trim_for_suspend failed (status {status})"))
        }
    }

    /// Enables or disables steady-state zero-allocation ring mode with `ring_capacity_bytes`.
    pub fn set_zero_alloc_mode(&self, enabled: bool, ring_capacity_bytes: u64) -> Result<(), String> {
        // SAFETY: `self.enter()` returns a live owner-thread-adopted engine handle.
        let status = unsafe {
            progpu_native_engine_set_zero_alloc_mode(self.enter(), u8::from(enabled), ring_capacity_bytes)
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(format!("progpu_native_engine_set_zero_alloc_mode failed (status {status})"))
        }
    }

    /// Reads steady-state frame allocation & ring-buffer telemetry from this engine.
    pub fn frame_alloc_stats(&self) -> Option<FrameAllocStats> {
        let mut raw = progpu_native_frame_alloc_stats {
            struct_size: std::mem::size_of::<progpu_native_frame_alloc_stats>() as u32,
            ..Default::default()
        };
        // SAFETY: `self.enter()` returns a live owner-thread-adopted engine handle.
        let status = unsafe { progpu_native_engine_get_frame_alloc_stats(self.enter(), &mut raw) };
        (status == PROGPU_NATIVE_STATUS_SUCCESS).then_some(FrameAllocStats {
            zero_alloc_enabled: raw.zero_alloc_enabled != 0,
            steady_state_frames: raw.steady_state_frames,
            heap_allocs_last_frame: raw.heap_allocs_last_frame,
            heap_allocs_total: raw.heap_allocs_total,
            ring_buffer_capacity_bytes: raw.ring_buffer_capacity_bytes,
            ring_buffer_peak_bytes: raw.ring_buffer_peak_bytes,
            ring_slot_count: raw.ring_slot_count,
            active_ring_slot: raw.active_ring_slot,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_upscale_color_vision_and_video_validation() {
        let hdr = HdrOptions {
            color_space: HdrColorSpace::ScRgbLinear,
            paper_white_nits: 240.0,
            ..Default::default()
        };
        assert!(hdr.is_valid());
        assert!((hdr.effective_scrgb_white_scale() - 3.0).abs() < 1e-6);

        let upscale = UpscaleOptions {
            mode: FsrUpscaleMode::FrameGenHudlessOverlay,
            skip_clean_frames: true,
            hud_layer_generation: 7,
            ..Default::default()
        };
        assert!(upscale.is_valid());
        assert!(upscale.should_skip_hudless_frame(7));
        assert!(!upscale.should_skip_hudless_frame(6));

        let cv = ColorVisionOptions {
            mode: ColorVisionMode::Deuteranopia,
            simulate: false,
            severity: 0.85,
        };
        assert!(cv.is_valid());

        let video = VideoSurfaceDesc {
            resource_id: 42,
            generation: 1,
            pixel_format: VideoPixelFormat::P010,
            color_matrix: VideoColorMatrix::Bt2020,
            transfer_function: VideoTransferFunction::St2084Pq,
            full_range: false,
            width: 3840,
            height: 2160,
            max_cll_nits: 1000.0,
            max_fall_nits: 400.0,
            shared_handle_or_fd: 0xDEAD_BEEF,
            y_plane_handle: 0,
            uv_plane_handle: 0,
        };
        assert!(video.is_valid());
        let raw = video.to_raw();
        assert_eq!(raw.pixel_format, PROGPU_NATIVE_VIDEO_FORMAT_P010);
        assert_eq!(raw.color_matrix, PROGPU_NATIVE_VIDEO_MATRIX_BT2020);
        assert_eq!(raw.transfer_function, PROGPU_NATIVE_VIDEO_TRANSFER_ST2084_PQ);
    }
}
