//! Handheld form-factor detection, FSR 4.1.2 Lite / PSDB tuning, and static-UI idle power governor.

use ferroui_gaming_console::ConsoleSafeAreaPreset;
use serde::{Deserialize, Serialize};

/// Detected handheld / console / desktop hardware form factor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum HandheldFormFactor {
    #[default]
    Desktop = 0,
    RogXboxAlly = 1,
    LenovoLegionGo = 2,
    MsiClaw = 3,
    SteamDeck = 4,
    GenericWindowsHandheld = 5,
}

impl HandheldFormFactor {
    pub const fn is_handheld(self) -> bool {
        !matches!(self, Self::Desktop)
    }
}

/// Recommended upscaler / shader delivery preset for the detected form factor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum UpscalerPreset {
    NativePostUpscale = 0,
    Fsr412Full = 1,
    Fsr412Lite = 2,
}

/// Complete tuning preset for 7–8" 1080p/120 Hz Windows gaming handhelds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HandheldOptimizationProfile {
    pub form_factor: HandheldFormFactor,
    pub recommended_dpi_scale: f32,
    pub target_refresh_hz: u32,
    pub touch_and_gamepad_hybrid: bool,
    pub upscaler_preset: UpscalerPreset,
    pub prefer_asd_psdb_cache: bool,
    pub safe_area: ConsoleSafeAreaPreset,
    /// Minimum consecutive static frames before [`IdlePowerGovernor`] enters GPU-skip power saving.
    pub idle_skip_after_frames: u32,
}

/// Auto-detects a handheld optimization profile from screen diagonal (inches), resolution, refresh
/// rate, and SMBIOS / device model string.
pub fn detect_handheld_profile(
    screen_diagonal_in: f32,
    width_px: u32,
    height_px: u32,
    refresh_hz: u32,
    model_hint: &str,
) -> HandheldOptimizationProfile {
    let lower = model_hint.to_ascii_lowercase();
    let form_factor = if lower.contains("rog") || lower.contains("ally") {
        HandheldFormFactor::RogXboxAlly
    } else if lower.contains("legion go") {
        HandheldFormFactor::LenovoLegionGo
    } else if lower.contains("claw") {
        HandheldFormFactor::MsiClaw
    } else if lower.contains("steam deck") || lower.contains("jupiter") || lower.contains("galileo") {
        HandheldFormFactor::SteamDeck
    } else if screen_diagonal_in.is_finite() && (5.5..=9.2).contains(&screen_diagonal_in) {
        HandheldFormFactor::GenericWindowsHandheld
    } else {
        HandheldFormFactor::Desktop
    };

    let hz = refresh_hz.clamp(30, 240);
    if !form_factor.is_handheld() {
        return HandheldOptimizationProfile {
            form_factor,
            recommended_dpi_scale: if height_px >= 2160 { 2.0 } else { 1.0 },
            target_refresh_hz: hz,
            touch_and_gamepad_hybrid: false,
            upscaler_preset: UpscalerPreset::Fsr412Full,
            prefer_asd_psdb_cache: true,
            safe_area: ConsoleSafeAreaPreset::TitleSafe90,
            idle_skip_after_frames: 4,
        };
    }

    let dpi_scale = if width_px >= 2560 {
        2.0
    } else if width_px >= 1920 {
        1.5
    } else {
        1.25
    };
    HandheldOptimizationProfile {
        form_factor,
        recommended_dpi_scale: dpi_scale,
        target_refresh_hz: hz.min(120),
        touch_and_gamepad_hybrid: true,
        upscaler_preset: UpscalerPreset::Fsr412Lite,
        prefer_asd_psdb_cache: true,
        safe_area: ConsoleSafeAreaPreset::HandheldCompact,
        idle_skip_after_frames: 2,
    }
}

/// Battery-preserving idle governor that skips redundant ProGPU UI submits when static.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdlePowerGovernor {
    threshold_frames: u32,
    consecutive_clean_frames: u32,
    total_submitted_frames: u64,
    total_skipped_frames: u64,
}

impl IdlePowerGovernor {
    pub fn new(threshold_frames: u32) -> Self {
        Self {
            threshold_frames: threshold_frames.clamp(1, 30),
            consecutive_clean_frames: 0,
            total_submitted_frames: 0,
            total_skipped_frames: 0,
        }
    }

    /// Evaluates whether the UI GPU render pass should execute (`true`) or be skipped to save power (`false`).
    pub fn should_submit_frame(&mut self, scene_dirty: bool) -> bool {
        if scene_dirty {
            self.consecutive_clean_frames = 0;
            self.total_submitted_frames = self.total_submitted_frames.saturating_add(1);
            return true;
        }
        self.consecutive_clean_frames = self.consecutive_clean_frames.saturating_add(1);
        if self.consecutive_clean_frames >= self.threshold_frames {
            self.total_skipped_frames = self.total_skipped_frames.saturating_add(1);
            false
        } else {
            self.total_submitted_frames = self.total_submitted_frames.saturating_add(1);
            true
        }
    }

    pub const fn total_submitted_frames(&self) -> u64 {
        self.total_submitted_frames
    }

    pub const fn total_skipped_frames(&self) -> u64 {
        self.total_skipped_frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rog_xbox_ally_and_legion_go_profiles_select_fsr412_lite_and_idle_governor() {
        let ally = detect_handheld_profile(7.0, 1920, 1080, 120, "ASUS ROG Xbox Ally X");
        assert_eq!(ally.form_factor, HandheldFormFactor::RogXboxAlly);
        assert_eq!(ally.upscaler_preset, UpscalerPreset::Fsr412Lite);
        assert_eq!(ally.recommended_dpi_scale, 1.5);
        assert!(ally.prefer_asd_psdb_cache);
        assert!(ally.touch_and_gamepad_hybrid);

        let go = detect_handheld_profile(8.8, 2560, 1600, 144, "Lenovo Legion Go");
        assert_eq!(go.form_factor, HandheldFormFactor::LenovoLegionGo);
        assert_eq!(go.recommended_dpi_scale, 2.0);
        assert_eq!(go.target_refresh_hz, 120);

        let mut gov = IdlePowerGovernor::new(ally.idle_skip_after_frames);
        assert!(gov.should_submit_frame(true));
        assert!(gov.should_submit_frame(false)); // 1st clean frame (settle triple buffer)
        assert!(!gov.should_submit_frame(false)); // 2nd clean frame -> power-saving skip!
        assert!(!gov.should_submit_frame(false));
        assert!(gov.should_submit_frame(true)); // dirty immediately wakes GPU
        assert_eq!(gov.total_submitted_frames(), 3);
        assert_eq!(gov.total_skipped_frames(), 2);
    }
}
