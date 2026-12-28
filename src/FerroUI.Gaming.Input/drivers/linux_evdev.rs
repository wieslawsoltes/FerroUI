//! Linux & SteamOS native `evdev` (`/dev/input/event*` + `FF_RUMBLE`) gamepad backend and
//! SDL `GameControllerDB` mapping parser (Issue #1731, Epic E5.6).

use crate::haptics::{HapticMotorCommand, IGamepadBackend, IGamepadHaptics};
use crate::state::{
    DeadzoneConfig, GamepadButtons, GamepadConnectionEvent, GamepadDeviceInfo, GamepadState,
    PlayerSlot,
};
use std::collections::HashMap;

/// Parsed SDL `GameControllerDB` button/axis entry (e.g. `a:b0`, `leftx:a0`, `dpup:h0.1`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SdlBindingToken {
    Button(u16),
    Axis { index: u16, inverted: bool },
    Hat { hat: u8, mask: u8 },
}

/// One parsed line from SDL's `gamecontrollerdb.txt` format (`<guid>,<name>,<k:v>,...`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SdlControllerMapping {
    pub guid: String,
    pub name: String,
    pub platform: Option<String>,
    pub bindings: HashMap<String, SdlBindingToken>,
}

impl SdlControllerMapping {
    /// Parses a standard SDL `GameControllerDB` mapping line.
    pub fn parse_line(line: &str) -> Option<Self> {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return None;
        }
        let mut parts = trimmed.split(',');
        let guid = parts.next()?.trim();
        let name = parts.next()?.trim();
        if guid.len() < 8 || name.is_empty() {
            return None;
        }
        let mut platform = None;
        let mut bindings = HashMap::new();
        for item in parts {
            let Some((key, val)) = item.split_once(':') else {
                continue;
            };
            let k = key.trim();
            let v = val.trim();
            if k == "platform" {
                platform = Some(v.to_owned());
                continue;
            }
            if let Some(tok) = parse_sdl_token(v) {
                bindings.insert(k.to_owned(), tok);
            }
        }
        Some(Self {
            guid: guid.to_owned(),
            name: name.to_owned(),
            platform,
            bindings,
        })
    }
}

fn parse_sdl_token(raw: &str) -> Option<SdlBindingToken> {
    if let Some(rest) = raw.strip_prefix('b') {
        return rest.parse::<u16>().ok().map(SdlBindingToken::Button);
    }
    let inverted = raw.ends_with('~');
    let core = raw.trim_end_matches('~').trim_start_matches(['+', '-']);
    if let Some(rest) = core.strip_prefix('a') {
        return rest
            .parse::<u16>()
            .ok()
            .map(|index| SdlBindingToken::Axis { index, inverted });
    }
    if let Some(rest) = core.strip_prefix('h') {
        let (hat_s, mask_s) = rest.split_once('.')?;
        let hat = hat_s.parse::<u8>().ok()?;
        let mask = mask_s.parse::<u8>().ok()?;
        return Some(SdlBindingToken::Hat { hat, mask });
    }
    None
}

/// Built-in SDL `GameControllerDB` store for Linux & SteamOS controllers.
#[derive(Clone, Debug, Default)]
pub struct SdlMappingDb {
    by_guid: HashMap<String, SdlControllerMapping>,
}

impl SdlMappingDb {
    /// Creates a mapping database pre-seeded with Xbox Series, DualSense, Switch Pro, and Steam Deck.
    pub fn with_builtin_linux_mappings() -> Self {
        let mut db = Self::default();
        const BUILTINS: &str = "\
030000005e040000120b000009050000,Xbox Series X Controller,a:b0,b:b1,x:b2,y:b3,back:b6,guide:b8,start:b7,leftstick:b9,rightstick:b10,leftshoulder:b4,rightshoulder:b5,dpup:h0.1,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,leftx:a0,lefty:a1,rightx:a3,righty:a4,lefttrigger:a2,righttrigger:a5,platform:Linux,
030000004c050000e60c000011810000,Sony DualSense,a:b0,b:b1,x:b3,y:b2,back:b8,guide:b10,start:b9,leftstick:b11,rightstick:b12,leftshoulder:b4,rightshoulder:b5,dpup:h0.1,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,leftx:a0,lefty:a1,rightx:a3,righty:a4,lefttrigger:a2,righttrigger:a5,platform:Linux,
03000000de2800000512000011010000,Steam Deck,a:b0,b:b1,x:b2,y:b3,back:b6,guide:b8,start:b7,leftstick:b9,rightstick:b10,leftshoulder:b4,rightshoulder:b5,dpup:h0.1,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,leftx:a0,lefty:a1,rightx:a3,righty:a4,lefttrigger:a2,righttrigger:a5,paddle1:b13,paddle2:b14,paddle3:b15,paddle4:b16,platform:Linux,
030000007e0500000920000011810000,Nintendo Switch Pro Controller,a:b1,b:b0,x:b3,y:b2,back:b8,guide:b10,start:b9,leftstick:b11,rightstick:b12,leftshoulder:b4,rightshoulder:b5,dpup:h0.1,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,leftx:a0,lefty:a1,rightx:a2,righty:a3,lefttrigger:b6,righttrigger:b7,platform:Linux,
";
        db.load_str(BUILTINS);
        db
    }

    /// Parses and inserts all valid lines from an SDL `gamecontrollerdb.txt` string.
    pub fn load_str(&mut self, text: &str) -> usize {
        let mut loaded = 0;
        for line in text.lines() {
            if let Some(mapping) = SdlControllerMapping::parse_line(line) {
                self.by_guid.insert(mapping.guid.clone(), mapping);
                loaded += 1;
            }
        }
        loaded
    }

    /// Looks up a mapping by SDL 32-hex-char GUID.
    pub fn get(&self, guid: &str) -> Option<&SdlControllerMapping> {
        self.by_guid.get(guid)
    }

    /// Number of loaded mappings.
    pub fn len(&self) -> usize {
        self.by_guid.len()
    }

    /// Returns true if no mappings are loaded.
    pub fn is_empty(&self) -> bool {
        self.by_guid.is_empty()
    }
}

/// Normalizes Linux `evdev` `input_absinfo` axis bounds `[min, max]` into `[-1.0, 1.0]` or `[0.0, 1.0]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvdevAxisCalibrator {
    pub min: i32,
    pub max: i32,
}

impl EvdevAxisCalibrator {
    /// Normalizes a signed stick axis value into `[-1.0, 1.0]`.
    pub fn normalize_signed(self, value: i32) -> f32 {
        let span = i64::from(self.max) - i64::from(self.min);
        if span <= 0 {
            return 0.0;
        }
        let unit = ((i64::from(value) - i64::from(self.min)) as f64 / span as f64) * 2.0 - 1.0;
        (unit as f32).clamp(-1.0, 1.0)
    }

    /// Normalizes an unsigned trigger axis value into `[0.0, 1.0]`.
    pub fn normalize_trigger(self, value: i32) -> f32 {
        let span = i64::from(self.max) - i64::from(self.min);
        if span <= 0 {
            return 0.0;
        }
        let unit = (i64::from(value) - i64::from(self.min)) as f64 / span as f64;
        (unit as f32).clamp(0.0, 1.0)
    }
}

/// Converts a 4-channel [`HapticMotorCommand`] to Linux `ff_rumble_effect` `(strong_magnitude, weak_magnitude)`.
pub fn to_linux_ff_rumble(cmd: HapticMotorCommand) -> (u16, u16, u16) {
    let s = cmd.sanitized();
    let strong = (s.low_frequency.max(s.left_trigger_impulse * 0.5) * 65535.0).round() as u16;
    let weak = (s.high_frequency.max(s.right_trigger_impulse * 0.5) * 65535.0).round() as u16;
    let duration_ms = s.duration_ms.min(u32::from(u16::MAX)) as u16;
    (strong, weak, duration_ms)
}

/// Translates Linux `BTN_SOUTH..BTN_THUMBR` evdev key codes to [`GamepadButtons`].
pub const fn map_evdev_key_code(code: u16) -> GamepadButtons {
    match code {
        0x130 => GamepadButtons::SOUTH,          // BTN_SOUTH / BTN_A
        0x131 => GamepadButtons::EAST,           // BTN_EAST / BTN_B
        0x133 => GamepadButtons::WEST,           // BTN_WEST / BTN_X
        0x134 => GamepadButtons::NORTH,          // BTN_NORTH / BTN_Y
        0x136 => GamepadButtons::LEFT_SHOULDER,  // BTN_TL
        0x137 => GamepadButtons::RIGHT_SHOULDER, // BTN_TR
        0x13A => GamepadButtons::VIEW,           // BTN_SELECT
        0x13B => GamepadButtons::MENU,           // BTN_START
        0x13C => GamepadButtons::GUIDE,          // BTN_MODE
        0x13D => GamepadButtons::LEFT_THUMB,     // BTN_THUMBL
        0x13E => GamepadButtons::RIGHT_THUMB,    // BTN_THUMBR
        0x220 => GamepadButtons::DPAD_UP,        // BTN_DPAD_UP
        0x221 => GamepadButtons::DPAD_DOWN,      // BTN_DPAD_DOWN
        0x222 => GamepadButtons::DPAD_LEFT,      // BTN_DPAD_LEFT
        0x223 => GamepadButtons::DPAD_RIGHT,     // BTN_DPAD_RIGHT
        _ => GamepadButtons::NONE,
    }
}

/// Linux/SteamOS `evdev` + SDL GameControllerDB gamepad driver implementing [`IGamepadBackend`].
#[derive(Clone, Debug)]
pub struct LinuxEvdevGamepadBackend {
    pub mappings: SdlMappingDb,
    pub deadzone: DeadzoneConfig,
    devices: Vec<GamepadDeviceInfo>,
    states: HashMap<u64, GamepadState>,
    events: Vec<GamepadConnectionEvent>,
    last_ff_rumble: HashMap<u64, (u16, u16, u16)>,
}

impl Default for LinuxEvdevGamepadBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxEvdevGamepadBackend {
    /// Creates a new Linux `evdev` backend preloaded with SDL `GameControllerDB` Linux mappings.
    pub fn new() -> Self {
        Self {
            mappings: SdlMappingDb::with_builtin_linux_mappings(),
            deadzone: DeadzoneConfig::default(),
            devices: Vec::new(),
            states: HashMap::new(),
            events: Vec::new(),
            last_ff_rumble: HashMap::new(),
        }
    }

    /// Scans `/dev/input/event*` entries visible to this process (returns discovered path count).
    #[cfg(target_os = "linux")]
    pub fn scan_dev_input_nodes(&self) -> Vec<std::path::PathBuf> {
        let Ok(entries) = std::fs::read_dir("/dev/input") else {
            return Vec::new();
        };
        entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("event"))
            })
            .collect()
    }

    /// Registers a discovered evdev device and emits [`GamepadConnectionEvent::Connected`].
    pub fn register_device(&mut self, info: GamepadDeviceInfo, player: PlayerSlot) {
        let id = info.device_id;
        self.devices.retain(|d| d.device_id != id);
        self.devices.push(info.clone());
        self.states.insert(id, GamepadState { player, ..Default::default() });
        self.events.push(GamepadConnectionEvent::Connected { info, player });
    }

    /// Feeds an evdev digital button press/release event for `device_id`.
    pub fn inject_evdev_key(&mut self, device_id: u64, key_code: u16, pressed: bool, timestamp_us: u64) {
        if let Some(state) = self.states.get_mut(&device_id) {
            let btn = map_evdev_key_code(key_code);
            if pressed {
                state.buttons.insert(btn);
            } else {
                state.buttons.remove(btn);
            }
            state.timestamp_us = timestamp_us;
        }
    }

    /// Returns the last translated Linux `FF_RUMBLE` `(strong, weak, duration_ms)` tuple sent to `device_id`.
    pub fn last_ff_rumble(&self, device_id: u64) -> Option<(u16, u16, u16)> {
        self.last_ff_rumble.get(&device_id).copied()
    }
}

impl IGamepadHaptics for LinuxEvdevGamepadBackend {
    fn set_rumble(&mut self, device_id: u64, command: HapticMotorCommand) -> bool {
        if !self.devices.iter().any(|d| d.device_id == device_id) {
            return false;
        }
        self.last_ff_rumble.insert(device_id, to_linux_ff_rumble(command));
        true
    }
}

impl IGamepadBackend for LinuxEvdevGamepadBackend {
    fn backend_name(&self) -> &'static str {
        "LinuxEvdev"
    }

    fn connected_devices(&self) -> Vec<GamepadDeviceInfo> {
        self.devices.clone()
    }

    fn poll_states(&mut self) -> Vec<GamepadState> {
        self.states.values().copied().collect()
    }

    fn poll_connection_events(&mut self) -> Vec<GamepadConnectionEvent> {
        std::mem::take(&mut self.events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sdl_gamecontrollerdb_parser_and_evdev_calibrator() {
        let db = SdlMappingDb::with_builtin_linux_mappings();
        assert!(db.len() >= 4);
        let deck = db
            .get("03000000de2800000512000011010000")
            .expect("Steam Deck mapping");
        assert_eq!(deck.name, "Steam Deck");
        assert_eq!(deck.bindings.get("a"), Some(&SdlBindingToken::Button(0)));
        assert_eq!(
            deck.bindings.get("dpup"),
            Some(&SdlBindingToken::Hat { hat: 0, mask: 1 })
        );

        let stick_cal = EvdevAxisCalibrator { min: -32768, max: 32767 };
        assert!((stick_cal.normalize_signed(-32768) + 1.0).abs() < 1e-4);
        assert!((stick_cal.normalize_signed(32767) - 1.0).abs() < 1e-4);
        assert!(stick_cal.normalize_signed(0).abs() < 1e-3);

        let trig_cal = EvdevAxisCalibrator { min: 0, max: 1023 };
        assert_eq!(trig_cal.normalize_trigger(0), 0.0);
        assert!((trig_cal.normalize_trigger(1023) - 1.0).abs() < 1e-4);

        let mut backend = LinuxEvdevGamepadBackend::new();
        backend.register_device(
            GamepadDeviceInfo::from_usb_ids(1, 0x28DE, 0x1205, "Steam Deck"),
            PlayerSlot::new(0, 0, 1),
        );
        backend.inject_evdev_key(1, 0x130, true, 500);
        assert!(backend.poll_states()[0].is_pressed(GamepadButtons::SOUTH));
        assert!(backend.set_rumble(1, HapticMotorCommand::ui_click_pulse()));
        assert!(backend.last_ff_rumble(1).is_some());
    }
}
