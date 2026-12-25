//! Public NDA-free closed-console Partner SPI traits (`IConsoleRhiPartner` &
//! `IConsolePlatformServices`, Issue #1731 Epic E9.3).

use ferroui_gaming_console::{ConsoleAppState, ConsoleSafeAreaPreset};
use ferroui_gaming_input::{AdaptiveTriggerEffect, ControllerGlyphFamily, HapticMotorCommand};
use serde::{Deserialize, Serialize};

/// Semantic ABI version of the Partner SPI contract (mirrors `PROGPU_RHI_CUSTOM_ABI_VERSION`).
pub const PARTNER_SPI_ABI_VERSION: u32 = 1;

/// Generic console target family tag (strictly NDA-free public identifiers).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u32)]
pub enum ConsoleTargetKind {
    MockReference = 0,
    PartnerConsoleA = 1,
    PartnerConsoleB = 2,
    CustomPartner = 3,
}

/// Capabilities reported by a partner RHI backend (mirrors `progpu_rhi_custom` vtable caps).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsoleRhiCapabilities {
    pub spi_abi_version: u32,
    pub target_kind: ConsoleTargetKind,
    pub supports_inline_command_buffer: bool,
    pub supports_hdr16f_scrgb: bool,
    pub supports_hdr10_pq: bool,
    pub supports_reactive_mask_mrt: bool,
    pub supports_offline_shader_cache_export: bool,
    pub max_vram_budget_bytes: u64,
}

/// Per-frame inline GPU submission descriptor handed from FerroUI/ProGPU to a partner RHI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsoleRhiFrameSubmission {
    pub frame_index: u64,
    pub width_px: u32,
    pub height_px: u32,
    pub hdr_enabled: bool,
    pub preserve_existing_scene: bool,
    pub host_command_buffer_handle: u64,
    pub host_color_target_handle: u64,
}

/// Signed-in console user slot reported over [`IConsolePlatformServices`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartnerUserSlotInfo {
    pub player_index: u8,
    pub platform_user_id: u64,
    pub display_name: String,
    pub preferred_glyph_family: ControllerGlyphFamily,
}

/// Platform-neutral virtual keyboard request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartnerOskRequest {
    pub title: String,
    pub initial_text: String,
    pub max_length: u32,
    pub is_password: bool,
}

/// Error returned across the closed-console Partner SPI boundary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartnerSpiError {
    AbiVersionMismatch { expected: u32, actual: u32 },
    InvalidDimensions,
    NullHostHandle,
    BudgetExceeded { requested: u64, limit: u64 },
    Suspended,
    UnsupportedFeature(&'static str),
}

/// NDA-free GPU RHI Partner Service Provider Interface (Rust mirror of ProGPU `progpu_rhi_custom`).
pub trait IConsoleRhiPartner {
    fn capabilities(&self) -> ConsoleRhiCapabilities;

    fn set_memory_budget(&mut self, max_bytes: u64) -> Result<(), PartnerSpiError>;

    /// Records ProGPU UI draws inline into the partner's native command buffer with zero CPU stalls.
    fn record_inline_frame(&mut self, submission: &ConsoleRhiFrameSubmission) -> Result<(), PartnerSpiError>;

    /// Trims transient GPU caches during console `Suspended` transitions (must complete `< 50 ms`).
    fn trim_for_suspend(&mut self) -> Result<u64, PartnerSpiError>;

    /// Exports deterministic offline shader/PSO cache manifest bytes.
    fn export_shader_cache_manifest(&self) -> Result<Vec<u8>, PartnerSpiError>;
}

/// NDA-free Console OS Platform Services Partner SPI.
pub trait IConsolePlatformServices {
    fn backend_name(&self) -> &'static str;

    fn app_state(&self) -> ConsoleAppState;

    fn safe_area_preset(&self) -> ConsoleSafeAreaPreset;

    fn active_users(&self) -> Vec<PartnerUserSlotInfo>;

    fn dispatch_haptics(&mut self, player_index: u8, command: HapticMotorCommand) -> Result<(), PartnerSpiError>;

    fn dispatch_adaptive_triggers(
        &mut self,
        player_index: u8,
        left: AdaptiveTriggerEffect,
        right: AdaptiveTriggerEffect,
    ) -> Result<(), PartnerSpiError>;

    fn request_virtual_keyboard(&mut self, req: &PartnerOskRequest) -> Result<String, PartnerSpiError>;
}
