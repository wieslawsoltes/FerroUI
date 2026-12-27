//! C ABI parameter types and constants for the windowless game-engine host API
//! (`engine_host.rs`, Issue #1731 Epics E4.1 & E4.2).
//!
//! Kept in an always-compiled module (zero runtime code) so `FerroApi` (`api_table.rs`) and
//! `include/ferroui.h` remain layout-identical across every Cargo feature combination.

use std::ffi::c_void;

/// External graphics backend kind for a windowless engine-hosted FerroUI view.
pub const FERRO_ENGINE_BACKEND_OFFSCREEN_RGBA: u32 = 0;
/// DirectX 12 (`ID3D12Device` / `ID3D12CommandQueue` / `ID3D12GraphicsCommandList`).
pub const FERRO_ENGINE_BACKEND_DX12: u32 = 1;
/// Vulkan (`VkDevice` / `VkQueue` / `VkCommandBuffer`).
pub const FERRO_ENGINE_BACKEND_VULKAN: u32 = 2;
/// Apple Metal (`MTLDevice` / `MTLCommandQueue` / `MTLCommandBuffer`).
pub const FERRO_ENGINE_BACKEND_METAL: u32 = 3;
/// Shared `wgpu::Device` / `wgpu::Queue` (e.g. Bevy / Rust engines).
pub const FERRO_ENGINE_BACKEND_WGPU: u32 = 4;

/// Host input injection result bitmask: the UI did not consume the input (route to gameplay).
pub const FERRO_INPUT_IGNORED: i32 = 0;
/// Host input injection bitmask: pointer event was consumed by a UI hit target.
pub const FERRO_INPUT_CONSUMED_POINTER: i32 = 1;
/// Host input injection bitmask: key event was consumed by focused UI.
pub const FERRO_INPUT_CONSUMED_KEY: i32 = 1 << 1;
/// Host input injection bitmask: text event was consumed by an active text input control.
pub const FERRO_INPUT_CONSUMED_TEXT: i32 = 1 << 2;
/// Host input injection bitmask: gamepad input was consumed by UI navigation/focus.
pub const FERRO_INPUT_CONSUMED_GAMEPAD: i32 = 1 << 3;
/// Host input injection bitmask: a modal UI overlay captured all host input.
pub const FERRO_INPUT_CONSUMED_MODAL: i32 = 1 << 4;

/// Pointer event kind for [`ferro_view_inject_pointer`](crate::ferro_view_inject_pointer) and
/// [`ferro_view_inject_ray3d`](crate::ferro_view_inject_ray3d).
pub const FERRO_ENGINE_POINTER_MOVE: i32 = 0;
pub const FERRO_ENGINE_POINTER_DOWN: i32 = 1;
pub const FERRO_ENGINE_POINTER_UP: i32 = 2;
pub const FERRO_ENGINE_POINTER_WHEEL: i32 = 3;
pub const FERRO_ENGINE_POINTER_EXIT: i32 = 4;

/// HDR compositing configuration passed to windowless engine views and render passes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FerroEngineHdrConfig {
    /// Whether HDR output is enabled (`0` = SDR sRGB/RGBA8, non-zero = HDR).
    pub enabled: u8,
    /// Target UI paper-white luminance in nits (clamped to `[80.0, 1000.0]`, default `200.0`).
    pub paper_white_nits: f64,
    /// Peak emissive luminance in nits (default `1000.0`).
    pub max_luminance_nits: f64,
    /// `0` = Post-tonemap HUD (default); non-zero = Pre-tonemap linear scene-referred emissive.
    pub pre_tonemap_emissive: u8,
    /// Target texture format (`0` = RGBA8Unorm, `1` = RGBA16Float scRGB, `2` = RGB10A2Unorm HDR10 PQ).
    pub format: u32,
}

impl Default for FerroEngineHdrConfig {
    fn default() -> Self {
        Self {
            enabled: 0,
            paper_white_nits: 200.0,
            max_luminance_nits: 1000.0,
            pre_tonemap_emissive: 0,
            format: 0,
        }
    }
}

/// AMD FSR 4.1.2 / Lite & frame-generation HUD compositing configuration.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FerroEngineUpscaleConfig {
    /// `0` = Post-upscale native-res HUD (default), `1` = Frame-gen HUD-less transparent overlay,
    /// `2` = Pre-upscale diegetic with optional reactive mask.
    pub mode: u32,
    /// Emit companion `R8_UNORM` reactive mask via MRT when rendering pre-upscale diegetic UI (`0` = off, non-zero = on).
    pub emit_reactive_mask: u8,
    /// Reactive mask alpha multiplier clamped to `[0.0, 1.0]`.
    pub reactive_scale: f64,
    /// Clear target to transparent `(0,0,0,0)` for frame-generation HUD-less composition (`0` = off, non-zero = on).
    pub hud_less_overlay: u8,
}

impl Default for FerroEngineUpscaleConfig {
    fn default() -> Self {
        Self {
            mode: 0,
            emit_reactive_mask: 0,
            reactive_scale: 0.9,
            hud_less_overlay: 0,
        }
    }
}

/// ProGPU accessibility color-vision daltonization / simulation configuration.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FerroEngineColorVisionConfig {
    /// `0` = None, `1` = Protanopia, `2` = Deuteranopia, `3` = Tritanopia.
    pub mode: u32,
    /// Correction/simulation intensity clamped to `[0.0, 1.0]`.
    pub strength: f64,
    /// `0` = daltonize (correct); non-zero = simulate (developer preview).
    pub simulate_only: u8,
}

impl Default for FerroEngineColorVisionConfig {
    fn default() -> Self {
        Self {
            mode: 0,
            strength: 1.0,
            simulate_only: 0,
        }
    }
}

/// Output frame token written by [`ferro_view_update`](crate::ferro_view_update) on the Game/UI thread
/// and passed to the Render thread to decide whether UI re-rendering can be skipped.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FerroEngineFrameToken {
    /// Monotonically increasing frame counter for this view.
    pub frame_index: u64,
    /// Non-zero (`1`) if visual state, layout, animations, or viewport changed since the previous render.
    pub dirty: u8,
    /// Dirty rectangle X in physical pixels.
    pub dirty_x: f64,
    /// Dirty rectangle Y in physical pixels.
    pub dirty_y: f64,
    /// Dirty rectangle width in physical pixels.
    pub dirty_width: f64,
    /// Dirty rectangle height in physical pixels.
    pub dirty_height: f64,
    /// Current viewport width in physical pixels.
    pub width_px: u32,
    /// Current viewport height in physical pixels.
    pub height_px: u32,
    /// Current DPI scaling factor (`>= 0.25`).
    pub dpi_scale: f64,
    /// Monotonic retained scene snapshot revision consumed by the render thread.
    pub scene_revision: u64,
}

/// DirectX 12 per-frame inline command-list render parameters.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FerroDx12RenderParams {
    /// Host `ID3D12GraphicsCommandList *` (non-null).
    pub command_list: *mut c_void,
    /// CPU descriptor handle (`D3D12_CPU_DESCRIPTOR_HANDLE.ptr`) of the color render target view.
    pub render_target_view: u64,
    /// Optional host `ID3D12Resource *` backing the color render target.
    pub render_target_resource: *mut c_void,
    /// Optional CPU descriptor handle (`ptr`) of an `R8_UNORM` FSR reactive mask RTV (`0` = disabled).
    pub reactive_mask_rtv: u64,
    /// Optional CPU descriptor handle (`ptr`) of a host depth-stencil view for diegetic occlusion (`0` = disabled).
    pub depth_stencil_view: u64,
    /// Non-zero = clear color target to transparent `(0,0,0,0)`; `0` = `LoadOp::Load` preserve 3D scene.
    pub clear_before_draw: u8,
    /// HDR compositing overrides for this pass.
    pub hdr: FerroEngineHdrConfig,
    /// Upscaler / frame-gen compositing overrides for this pass.
    pub upscale: FerroEngineUpscaleConfig,
    /// Accessibility color-vision filter overrides for this pass.
    pub color_vision: FerroEngineColorVisionConfig,
}

/// Vulkan per-frame inline command-buffer render parameters.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FerroVulkanRenderParams {
    /// Host `VkCommandBuffer` (non-null).
    pub command_buffer: *mut c_void,
    /// Host `VkImageView` for color target.
    pub image_view: *mut c_void,
    /// Optional host `VkImage` handle.
    pub image: *mut c_void,
    /// Optional `VkImageView` for `R8_UNORM` reactive mask (`NULL` = disabled).
    pub reactive_mask_view: *mut c_void,
    /// Non-zero = clear to transparent; `0` = preserve existing 3D scene contents.
    pub clear_before_draw: u8,
    /// HDR compositing overrides for this pass.
    pub hdr: FerroEngineHdrConfig,
    /// Upscaler / frame-gen compositing overrides for this pass.
    pub upscale: FerroEngineUpscaleConfig,
    /// Accessibility color-vision filter overrides for this pass.
    pub color_vision: FerroEngineColorVisionConfig,
}

/// Metal per-frame inline command-buffer render parameters.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FerroMetalRenderParams {
    /// Host `id<MTLCommandBuffer>` (non-null).
    pub command_buffer: *mut c_void,
    /// Host `id<MTLTexture>` color render target.
    pub drawable_texture: *mut c_void,
    /// Optional `id<MTLTexture>` reactive mask (`NULL` = disabled).
    pub reactive_mask_texture: *mut c_void,
    /// Non-zero = clear to transparent; `0` = preserve existing 3D scene contents.
    pub clear_before_draw: u8,
    /// HDR compositing overrides for this pass.
    pub hdr: FerroEngineHdrConfig,
    /// Upscaler / frame-gen compositing overrides for this pass.
    pub upscale: FerroEngineUpscaleConfig,
    /// Accessibility color-vision filter overrides for this pass.
    pub color_vision: FerroEngineColorVisionConfig,
}

/// Shared `wgpu` per-frame render parameters.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FerroWgpuRenderParams {
    /// Host `WGPUDevice` / `wgpu::Device` pointer (non-null).
    pub device: *mut c_void,
    /// Host `WGPUQueue` / `wgpu::Queue` pointer.
    pub queue: *mut c_void,
    /// Host `WGPUTextureView` color target pointer.
    pub target_view: *mut c_void,
    /// Optional `WGPUTextureView` reactive mask pointer (`NULL` = disabled).
    pub reactive_mask_view: *mut c_void,
    /// Non-zero = clear to transparent; `0` = preserve existing 3D scene contents.
    pub clear_before_draw: u8,
    /// HDR compositing overrides for this pass.
    pub hdr: FerroEngineHdrConfig,
    /// Upscaler / frame-gen compositing overrides for this pass.
    pub upscale: FerroEngineUpscaleConfig,
    /// Accessibility color-vision filter overrides for this pass.
    pub color_vision: FerroEngineColorVisionConfig,
}

/// Normalized host gamepad snapshot injected into a windowless engine view via
/// [`ferro_view_inject_gamepad_state`](crate::ferro_view_inject_gamepad_state).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FerroGamepadInputPacket {
    /// Local player slot `[0, 7]`.
    pub player_index: u32,
    /// Opaque stable controller device ID.
    pub device_id: u64,
    /// 64-bit button bitmask (`GamepadButtons` layout).
    pub buttons_mask: u64,
    /// Left analog stick X in `[-1.0, 1.0]`.
    pub left_stick_x: f64,
    /// Left analog stick Y in `[-1.0, 1.0]`.
    pub left_stick_y: f64,
    /// Right analog stick X in `[-1.0, 1.0]`.
    pub right_stick_x: f64,
    /// Right analog stick Y in `[-1.0, 1.0]`.
    pub right_stick_y: f64,
    /// Left analog trigger in `[0.0, 1.0]`.
    pub left_trigger: f64,
    /// Right analog trigger in `[0.0, 1.0]`.
    pub right_trigger: f64,
}
