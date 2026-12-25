//! Core analog gamepad state, deadzones/response curves, multi-player slot attribution,
//! controller VID/PID glyph classification, and connect/disconnect events (Issue #1731, Epic E5.1).

use bitflags::bitflags;
use serde::{Deserialize, Serialize};

/// Maximum simultaneous local co-op player slots (Xbox Series X|S & PC GameInput support 8).
pub const MAX_PLAYER_SLOTS: u8 = 8;

bitflags! {
    /// 64-bit button bitmask unifying Xbox, PlayStation DualSense, Nintendo Switch, Steam Deck,
    /// and pro-controller back-paddles.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct GamepadButtons: u64 {
        const NONE           = 0;
        const SOUTH          = 1 << 0;  // Xbox A / PS Cross / Switch B
        const EAST           = 1 << 1;  // Xbox B / PS Circle / Switch A
        const WEST           = 1 << 2;  // Xbox X / PS Square / Switch Y
        const NORTH          = 1 << 3;  // Xbox Y / PS Triangle / Switch X
        const DPAD_UP        = 1 << 4;
        const DPAD_DOWN      = 1 << 5;
        const DPAD_LEFT      = 1 << 6;
        const DPAD_RIGHT     = 1 << 7;
        const LEFT_SHOULDER  = 1 << 8;  // LB / L1 / L
        const RIGHT_SHOULDER = 1 << 9;  // RB / R1 / R
        const LEFT_THUMB     = 1 << 10; // L3 / LS
        const RIGHT_THUMB    = 1 << 11; // R3 / RS
        const MENU           = 1 << 12; // Menu / Options / +
        const VIEW           = 1 << 13; // View / Create / -
        const GUIDE          = 1 << 14; // Xbox / PS / Home
        const SHARE          = 1 << 15; // Share / Capture / Mute
        const PADDLE_1       = 1 << 16; // Elite / Steam Deck L4
        const PADDLE_2       = 1 << 17; // Elite / Steam Deck R4
        const PADDLE_3       = 1 << 18; // Elite / Steam Deck L5
        const PADDLE_4       = 1 << 19; // Elite / Steam Deck R5
        const TOUCHPAD_CLICK = 1 << 20; // DualSense / Steam Deck trackpad click
    }
}

impl Serialize for GamepadButtons {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u64(self.bits())
    }
}

impl<'de> Deserialize<'de> for GamepadButtons {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        u64::deserialize(deserializer).map(GamepadButtons::from_bits_truncate)
    }
}

/// Logical player and platform-user attribution carried on every gaming input event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayerSlot {
    /// Zero-based local player index (`0..MAX_PLAYER_SLOTS`).
    pub player_index: u8,
    /// Opaque platform user identifier (`XUserLocalId` on Xbox GDK, `0` when anonymous).
    pub platform_user_id: u64,
    /// Stable runtime hardware device identifier assigned by the active `IGamepadBackend`.
    pub device_id: u64,
}

impl PlayerSlot {
    /// Creates a validated player slot, clamping `player_index` into `0..MAX_PLAYER_SLOTS`.
    pub const fn new(player_index: u8, platform_user_id: u64, device_id: u64) -> Self {
        let idx = if player_index >= MAX_PLAYER_SLOTS {
            MAX_PLAYER_SLOTS - 1
        } else {
            player_index
        };
        Self {
            player_index: idx,
            platform_user_id,
            device_id,
        }
    }

    /// Returns true if `player_index` is strictly within `0..MAX_PLAYER_SLOTS`.
    pub const fn is_valid(self) -> bool {
        self.player_index < MAX_PLAYER_SLOTS
    }
}

/// Visual button prompt family automatically matched to the active input device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControllerGlyphFamily {
    /// Microsoft Xbox Series / Xbox One / Xbox Elite controllers (`A/B/X/Y`, `LB/RB`, `LT/RT`).
    #[default]
    Xbox,
    /// Sony DualSense / DualShock controllers (`Cross/Circle/Square/Triangle`, `L1/R1`, `L2/R2`).
    PlayStation,
    /// Nintendo Switch Pro / Joy-Con controllers (`B/A/Y/X`, `L/R`, `ZL/ZR`).
    NintendoSwitch,
    /// Valve Steam Deck & Steam Controller (`A/B/X/Y`, `L4/R4/L5/R5`, trackpads).
    SteamDeck,
    /// PC Keyboard & Mouse (`Enter`, `Esc`, `LMB`, `RMB`, `WASD`).
    KeyboardMouse,
    /// Generic HID / Web Gamepad fallback.
    GenericGamepad,
}

/// Classifies USB Vendor ID / Product ID into a [`ControllerGlyphFamily`].
pub const fn classify_glyph_family(vendor_id: u16, product_id: u16) -> ControllerGlyphFamily {
    match vendor_id {
        0x045E => ControllerGlyphFamily::Xbox,         // Microsoft
        0x054C => ControllerGlyphFamily::PlayStation,  // Sony Interactive Entertainment
        0x057E => ControllerGlyphFamily::NintendoSwitch, // Nintendo
        0x28DE => {
            if product_id == 0x1205 || product_id == 0x1206 {
                ControllerGlyphFamily::SteamDeck
            } else {
                ControllerGlyphFamily::SteamDeck
            }
        }
        _ => ControllerGlyphFamily::GenericGamepad,
    }
}

/// Hardware metadata describing a connected controller.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GamepadDeviceInfo {
    /// Stable runtime device identifier.
    pub device_id: u64,
    /// USB/Bluetooth Vendor ID (e.g. `0x045E` for Microsoft).
    pub vendor_id: u16,
    /// USB/Bluetooth Product ID.
    pub product_id: u16,
    /// Human-readable controller name.
    pub name: String,
    /// Glyph family used by `<InputGlyph>`.
    pub glyph_family: ControllerGlyphFamily,
    /// True when the controller supports independent L/R Xbox Impulse Trigger motors.
    pub supports_impulse_triggers: bool,
    /// True when the controller supports DualSense adaptive trigger resistance profiles.
    pub supports_adaptive_triggers: bool,
    /// Optional battery percentage (`0..=100`).
    pub battery_percent: Option<u8>,
    /// True when connected wirelessly (Bluetooth / Xbox Wireless).
    pub is_wireless: bool,
}

impl GamepadDeviceInfo {
    /// Constructs device metadata with automatic VID/PID glyph & haptic capability detection.
    pub fn from_usb_ids(device_id: u64, vendor_id: u16, product_id: u16, name: impl Into<String>) -> Self {
        let glyph_family = classify_glyph_family(vendor_id, product_id);
        let supports_impulse_triggers = glyph_family == ControllerGlyphFamily::Xbox;
        let supports_adaptive_triggers =
            vendor_id == 0x054C && matches!(product_id, 0x0CE6 | 0x0DF2);
        Self {
            device_id,
            vendor_id,
            product_id,
            name: name.into(),
            glyph_family,
            supports_impulse_triggers,
            supports_adaptive_triggers,
            battery_percent: None,
            is_wireless: false,
        }
    }
}

/// Configurable radial/axial deadzone & response curve parameters for analog sticks and triggers.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeadzoneConfig {
    /// Inner radial deadzone threshold in `[0.0, 0.9]`.
    pub radial_inner: f32,
    /// Outer radial saturation threshold in `[0.1, 1.0]`.
    pub radial_outer: f32,
    /// Optional axial deadzone per axis in `[0.0, 0.5]`.
    pub axial_inner: f32,
    /// Analog trigger press threshold in `[0.0, 0.9]`.
    pub trigger_threshold: f32,
    /// Response curve exponent (`1.0` = linear, `2.0` = quadratic precision near center).
    pub response_exponent: f32,
}

impl Default for DeadzoneConfig {
    fn default() -> Self {
        Self {
            radial_inner: 0.15,
            radial_outer: 0.98,
            axial_inner: 0.0,
            trigger_threshold: 0.05,
            response_exponent: 1.5,
        }
    }
}

impl DeadzoneConfig {
    /// Applies radial/axial deadzone and response exponent to raw stick coordinates `[-1.0, 1.0]`.
    pub fn shape_stick(&self, raw_x: f32, raw_y: f32) -> GamepadStick {
        let rx = if raw_x.is_finite() { raw_x.clamp(-1.0, 1.0) } else { 0.0 };
        let ry = if raw_y.is_finite() { raw_y.clamp(-1.0, 1.0) } else { 0.0 };
        let ax = if rx.abs() < self.axial_inner { 0.0 } else { rx };
        let ay = if ry.abs() < self.axial_inner { 0.0 } else { ry };
        let mag = (ax * ax + ay * ay).sqrt();
        let inner = self.radial_inner.clamp(0.0, 0.95);
        let outer = self.radial_outer.clamp(inner + 0.01, 1.0);
        if mag <= inner || mag <= f32::EPSILON {
            return GamepadStick {
                raw_x: rx,
                raw_y: ry,
                x: 0.0,
                y: 0.0,
                magnitude: 0.0,
            };
        }
        let normalized = ((mag - inner) / (outer - inner)).clamp(0.0, 1.0);
        let exp = if self.response_exponent.is_finite() && self.response_exponent > 0.0 {
            self.response_exponent
        } else {
            1.0
        };
        let curved = normalized.powf(exp);
        let scale = curved / mag;
        GamepadStick {
            raw_x: rx,
            raw_y: ry,
            x: (ax * scale).clamp(-1.0, 1.0),
            y: (ay * scale).clamp(-1.0, 1.0),
            magnitude: curved,
        }
    }

    /// Applies deadzone threshold to an analog trigger in `[0.0, 1.0]`.
    pub fn shape_trigger(&self, raw: f32) -> f32 {
        let r = if raw.is_finite() { raw.clamp(0.0, 1.0) } else { 0.0 };
        let thresh = self.trigger_threshold.clamp(0.0, 0.95);
        if r <= thresh {
            0.0
        } else {
            ((r - thresh) / (1.0 - thresh)).clamp(0.0, 1.0)
        }
    }
}

/// Shaped 2D analog stick reading (`x`, `y` in `[-1.0, 1.0]`, `magnitude` in `[0.0, 1.0]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GamepadStick {
    pub raw_x: f32,
    pub raw_y: f32,
    pub x: f32,
    pub y: f32,
    pub magnitude: f32,
}

/// Complete timestamped snapshot of one gamepad's digital, analog, and motion sensors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GamepadState {
    /// Monotonic DMA/input timestamp in microseconds.
    pub timestamp_us: u64,
    /// Owning local player and platform user attribution.
    pub player: PlayerSlot,
    /// 64-bit pressed button mask.
    pub buttons: GamepadButtons,
    /// Shaped left analog stick.
    pub left_stick: GamepadStick,
    /// Shaped right analog stick.
    pub right_stick: GamepadStick,
    /// Shaped left analog trigger (`0.0..=1.0`).
    pub left_trigger: f32,
    /// Shaped right analog trigger (`0.0..=1.0`).
    pub right_trigger: f32,
    /// Optional 3-axis gyroscope reading in rad/s.
    pub gyro: [f32; 3],
    /// Optional 3-axis accelerometer reading in m/s^2.
    pub accel: [f32; 3],
}

impl GamepadState {
    /// Returns true if `button` is pressed in this snapshot.
    pub const fn is_pressed(&self, button: GamepadButtons) -> bool {
        self.buttons.contains(button)
    }

    /// Returns buttons newly pressed compared to `previous`.
    pub const fn newly_pressed(&self, previous: &Self) -> GamepadButtons {
        self.buttons.difference(previous.buttons)
    }

    /// Returns buttons newly released compared to `previous`.
    pub const fn newly_released(&self, previous: &Self) -> GamepadButtons {
        previous.buttons.difference(self.buttons)
    }
}

/// Controller hot-plug & disconnect notification (mandatory for Xbox XR disconnect handling).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GamepadConnectionEvent {
    Connected {
        info: GamepadDeviceInfo,
        player: PlayerSlot,
    },
    Disconnected {
        device_id: u64,
        player: PlayerSlot,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadzone_and_response_curve_behavior() {
        let cfg = DeadzoneConfig::default();
        let inside = cfg.shape_stick(0.08, -0.05);
        assert_eq!(inside.magnitude, 0.0);
        assert_eq!((inside.x, inside.y), (0.0, 0.0));

        let full = cfg.shape_stick(1.0, 0.0);
        assert!((full.x - 1.0).abs() < 1e-5);
        assert!((full.magnitude - 1.0).abs() < 1e-5);

        let mid = cfg.shape_stick(0.565, 0.0);
        assert!(mid.x > 0.2 && mid.x < 0.6);

        assert_eq!(cfg.shape_trigger(0.03), 0.0);
        assert!((cfg.shape_trigger(1.0) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn vid_pid_classification_and_player_slot_bounds() {
        let xbox = GamepadDeviceInfo::from_usb_ids(1, 0x045E, 0x0B12, "Xbox Wireless");
        assert_eq!(xbox.glyph_family, ControllerGlyphFamily::Xbox);
        assert!(xbox.supports_impulse_triggers);
        assert!(!xbox.supports_adaptive_triggers);

        let dualsense = GamepadDeviceInfo::from_usb_ids(2, 0x054C, 0x0CE6, "DualSense");
        assert_eq!(dualsense.glyph_family, ControllerGlyphFamily::PlayStation);
        assert!(dualsense.supports_adaptive_triggers);

        let deck = GamepadDeviceInfo::from_usb_ids(3, 0x28DE, 0x1205, "Steam Deck");
        assert_eq!(deck.glyph_family, ControllerGlyphFamily::SteamDeck);

        let clamped = PlayerSlot::new(99, 777, 1);
        assert_eq!(clamped.player_index, MAX_PLAYER_SLOTS - 1);
        assert!(clamped.is_valid());
    }
}
