//! Windows Handheld Gaming Optimization Profile (Issue #1731, Epic E9.1).
//!
//! Auto-detects Windows gaming handhelds (**ROG Xbox Ally**, **Lenovo Legion Go**, **MSI Claw**,
//! and Steam Deck Windows/SteamOS profiles), pairs **AMD FSR 4.1.2 Lite** with **Advanced Shader
//! Delivery (PSDB)**, configures touch+gamepad hybrid DPI & compact safe-area insets, and provides
//! [`IdlePowerGovernor`] to skip ProGPU GPU frame submissions when the HUD is static.

pub mod profile;

pub use profile::{
    detect_handheld_profile, HandheldFormFactor, HandheldOptimizationProfile, IdlePowerGovernor,
    UpscalerPreset,
};
