//! SteamOS & Steam Deck Integration for FerroUI (Issue #1731, Epic E9.2).
//!
//! Provides:
//! - [`SteamDeckDisplayProfile`] (`1280×800`, LCD 60 Hz / OLED 90 Hz HDR, Gamescope HDR10 +
//!   Vulkan native command-buffer config, safe-area & DPI preset).
//! - [`SteamInputActionBridge`] mapping Steam Input action sets, digital/analog handles, and
//!   Steam Deck back-paddle glyphs (`L4`/`L5`/`R4`/`R5`) onto [`ferroui_gaming_input`].
//! - [`SteamGamepadTextInputAdapter`] (`ISteamUtils::ShowGamepadTextInput` virtual keyboard).

pub mod steam_deck;

pub use steam_deck::{
    SteamDeckDisplayProfile, SteamDeckHardwareRevision, SteamGamepadTextInputAdapter,
    SteamInputActionBridge, SteamInputOriginGlyph, SteamTextInputLineMode, SteamTextInputMode,
    SteamTextInputRequest,
};
