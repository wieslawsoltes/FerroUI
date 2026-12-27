//! Steam Deck Gamescope HDR + Vulkan profile, Steam Input action/glyph bridge, and
//! `ISteamUtils::ShowGamepadTextInput` virtual keyboard adapter (Epic E9.2).

use ferroui_gaming_console::ConsoleSafeAreaPreset;
use ferroui_gaming_input::{ControllerGlyphFamily, GamepadButtons, UiAction};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Steam Deck hardware revision (LCD 60 Hz SDR vs OLED 90 Hz HDR1000).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum SteamDeckHardwareRevision {
    #[default]
    Lcd60Hz = 0,
    Oled90HzHdr = 1,
}

/// SteamOS / Steam Deck Gamescope + Vulkan display preset (`1280×800` native).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SteamDeckDisplayProfile {
    pub revision: SteamDeckHardwareRevision,
    pub width_px: u32,
    pub height_px: u32,
    pub refresh_hz: u32,
    pub dpi_scale: f32,
    pub gamescope_hdr_enabled: bool,
    pub hdr_paper_white_nits: f32,
    pub vulkan_inline_command_buffer: bool,
    pub safe_area: ConsoleSafeAreaPreset,
}

impl SteamDeckDisplayProfile {
    pub fn for_revision(revision: SteamDeckHardwareRevision) -> Self {
        match revision {
            SteamDeckHardwareRevision::Lcd60Hz => Self {
                revision,
                width_px: 1280,
                height_px: 800,
                refresh_hz: 60,
                dpi_scale: 1.25,
                gamescope_hdr_enabled: false,
                hdr_paper_white_nits: 200.0,
                vulkan_inline_command_buffer: true,
                safe_area: ConsoleSafeAreaPreset::HandheldCompact,
            },
            SteamDeckHardwareRevision::Oled90HzHdr => Self {
                revision,
                width_px: 1280,
                height_px: 800,
                refresh_hz: 90,
                dpi_scale: 1.25,
                gamescope_hdr_enabled: true,
                hdr_paper_white_nits: 250.0,
                vulkan_inline_command_buffer: true,
                safe_area: ConsoleSafeAreaPreset::HandheldCompact,
            },
        }
    }

    /// Detects whether the current process is running under SteamOS Gamescope (`STEAM_DECK=1` or
    /// `GAMESCOPE_WAYLAND_DISPLAY` set).
    pub fn is_gamescope_session() -> bool {
        std::env::var("STEAM_DECK").ok().as_deref() == Some("1")
            || std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some()
    }
}

/// Steam Input glyph origin descriptor including Steam Deck rear grip paddles (`L4`/`L5`/`R4`/`R5`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum SteamInputOriginGlyph {
    SouthA = 0,
    EastB = 1,
    WestX = 2,
    NorthY = 3,
    LeftBumperL1 = 4,
    RightBumperR1 = 5,
    SteamDeckL4 = 6,
    SteamDeckL5 = 7,
    SteamDeckR4 = 8,
    SteamDeckR5 = 9,
}

impl SteamInputOriginGlyph {
    pub const fn label(self) -> &'static str {
        match self {
            Self::SouthA => "A",
            Self::EastB => "B",
            Self::WestX => "X",
            Self::NorthY => "Y",
            Self::LeftBumperL1 => "L1",
            Self::RightBumperR1 => "R1",
            Self::SteamDeckL4 => "L4",
            Self::SteamDeckL5 => "L5",
            Self::SteamDeckR4 => "R4",
            Self::SteamDeckR5 => "R5",
        }
    }

    pub const fn to_gamepad_button(self) -> GamepadButtons {
        match self {
            Self::SouthA => GamepadButtons::SOUTH,
            Self::EastB => GamepadButtons::EAST,
            Self::WestX => GamepadButtons::WEST,
            Self::NorthY => GamepadButtons::NORTH,
            Self::LeftBumperL1 => GamepadButtons::LEFT_SHOULDER,
            Self::RightBumperR1 => GamepadButtons::RIGHT_SHOULDER,
            Self::SteamDeckL4 => GamepadButtons::PADDLE_1,
            Self::SteamDeckR4 => GamepadButtons::PADDLE_2,
            Self::SteamDeckL5 => GamepadButtons::PADDLE_3,
            Self::SteamDeckR5 => GamepadButtons::PADDLE_4,
        }
    }
}

/// Maps Steam Input action sets and per-action origins onto FerroUI semantic actions and glyphs.
#[derive(Clone, Debug)]
pub struct SteamInputActionBridge {
    active_action_set: String,
    glyph_family: ControllerGlyphFamily,
    action_origins: HashMap<UiAction, SteamInputOriginGlyph>,
}

impl Default for SteamInputActionBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl SteamInputActionBridge {
    pub fn new() -> Self {
        let mut action_origins = HashMap::new();
        action_origins.insert(UiAction::UiConfirm, SteamInputOriginGlyph::SouthA);
        action_origins.insert(UiAction::UiCancel, SteamInputOriginGlyph::EastB);
        action_origins.insert(UiAction::UiSecondary, SteamInputOriginGlyph::WestX);
        action_origins.insert(UiAction::UiTertiary, SteamInputOriginGlyph::NorthY);
        action_origins.insert(UiAction::UiTabPrev, SteamInputOriginGlyph::LeftBumperL1);
        action_origins.insert(UiAction::UiTabNext, SteamInputOriginGlyph::RightBumperR1);
        Self {
            active_action_set: "MenuControls".to_owned(),
            glyph_family: ControllerGlyphFamily::SteamDeck,
            action_origins,
        }
    }

    pub fn activate_action_set(&mut self, name: impl Into<String>) {
        self.active_action_set = name.into();
    }

    pub fn active_action_set(&self) -> &str {
        &self.active_action_set
    }

    pub fn glyph_family(&self) -> ControllerGlyphFamily {
        self.glyph_family
    }

    pub fn bind_origin(&mut self, action: UiAction, origin: SteamInputOriginGlyph) {
        self.action_origins.insert(action, origin);
    }

    pub fn glyph_for_action(&self, action: &UiAction) -> Option<SteamInputOriginGlyph> {
        self.action_origins.get(action).copied()
    }
}

/// Mirrors Steamworks `EGamepadTextInputMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum SteamTextInputMode {
    #[default]
    Normal = 0,
    Password = 1,
}

/// Mirrors Steamworks `EGamepadTextInputLineMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum SteamTextInputLineMode {
    #[default]
    SingleLine = 0,
    MultipleLines = 1,
}

/// Request payload forwarded to `ISteamUtils::ShowGamepadTextInput`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SteamTextInputRequest {
    pub mode: SteamTextInputMode,
    pub line_mode: SteamTextInputLineMode,
    pub description: String,
    pub max_chars: u32,
    pub existing_text: String,
}

/// Adapter managing `ISteamUtils::ShowGamepadTextInput` lifecycle for FerroUI text controls.
#[derive(Clone, Debug, Default)]
pub struct SteamGamepadTextInputAdapter {
    active_request: Option<SteamTextInputRequest>,
    last_submitted_text: Option<String>,
    dismissed_count: u64,
}

impl SteamGamepadTextInputAdapter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn show_gamepad_text_input(&mut self, mut req: SteamTextInputRequest) -> bool {
        req.max_chars = req.max_chars.clamp(1, 4096);
        self.active_request = Some(req);
        true
    }

    pub fn is_open(&self) -> bool {
        self.active_request.is_some()
    }

    /// Completes the Steam OSK callback (`GamepadTextInputDismissed_t`).
    pub fn on_dismissed(&mut self, submitted: bool, text: Option<String>) -> Option<String> {
        let req = self.active_request.take()?;
        self.dismissed_count = self.dismissed_count.saturating_add(1);
        if !submitted {
            return None;
        }
        let cleaned: String = text
            .unwrap_or_default()
            .chars()
            .take(req.max_chars as usize)
            .collect();
        self.last_submitted_text = Some(cleaned.clone());
        Some(cleaned)
    }

    pub fn last_submitted_text(&self) -> Option<&str> {
        self.last_submitted_text.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_deck_oled_profile_steam_input_and_osk_work() {
        let oled = SteamDeckDisplayProfile::for_revision(SteamDeckHardwareRevision::Oled90HzHdr);
        assert_eq!((oled.width_px, oled.height_px, oled.refresh_hz), (1280, 800, 90));
        assert!(oled.gamescope_hdr_enabled);
        assert!(oled.vulkan_inline_command_buffer);

        let mut bridge = SteamInputActionBridge::new();
        assert_eq!(bridge.glyph_family(), ControllerGlyphFamily::SteamDeck);
        bridge.bind_origin(UiAction::UiMenu, SteamInputOriginGlyph::SteamDeckR4);
        assert_eq!(bridge.glyph_for_action(&UiAction::UiMenu).unwrap().label(), "R4");
        for origin in [
            SteamInputOriginGlyph::SteamDeckL4,
            SteamInputOriginGlyph::SteamDeckR4,
            SteamInputOriginGlyph::SteamDeckL5,
            SteamInputOriginGlyph::SteamDeckR5,
        ] {
            let glyph = ferroui_gaming_input::glyph_for_button(
                ControllerGlyphFamily::SteamDeck,
                origin.to_gamepad_button(),
            );
            assert_eq!(glyph.label, origin.label());
        }

        let mut osk = SteamGamepadTextInputAdapter::new();
        assert!(osk.show_gamepad_text_input(SteamTextInputRequest {
            mode: SteamTextInputMode::Normal,
            line_mode: SteamTextInputLineMode::SingleLine,
            description: "Enter Pilot Callsign".into(),
            max_chars: 8,
            existing_text: String::new(),
        }));
        assert!(osk.is_open());
        let accepted = osk.on_dismissed(true, Some("FerroPilot999".into())).unwrap();
        assert_eq!(accepted, "FerroPil"); // strictly clamped to max_chars = 8
        assert!(!osk.is_open());
    }
}
