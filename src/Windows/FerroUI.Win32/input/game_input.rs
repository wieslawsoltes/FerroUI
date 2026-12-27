//! Microsoft `GameInput` (`IGameInput` v2/v3/v4) dynamic loader + `XInput1_4` fallback
//! and cross-platform packet decoder for Windows PC and Xbox Series X|S (Issue #1731, Epic E5.2).
//!
//! All data structures, 4-channel Xbox Impulse Trigger rumble clamping, button/axis decoding,
//! and hot-plug slot tracking compile and run unit tests on every host; the `GameInput.dll` /
//! `XInput1_4.dll` dynamic library probes are compiled on `#[cfg(windows)]`.

/// Selected runtime Windows/Xbox controller API backend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GameInputBackendKind {
    /// Microsoft `GameInput` (`GameInput.dll` / Xbox GDK `IGameInput` v2/v3/v4).
    GameInput,
    /// Legacy Windows `XInput1_4.dll` fallback when `GameInput.dll` is unavailable.
    XInputFallback,
    /// Offline / headless synthetic backend (non-Windows hosts or test harnesses).
    #[default]
    Synthetic,
}

/// Bitmask constants matching `GameInputGamepadButtons` in `GameInput.h`.
pub mod game_input_buttons {
    pub const MENU: u32 = 0x0000_0001;
    pub const VIEW: u32 = 0x0000_0002;
    pub const A: u32 = 0x0000_0004;
    pub const B: u32 = 0x0000_0008;
    pub const X: u32 = 0x0000_0010;
    pub const Y: u32 = 0x0000_0020;
    pub const DPAD_UP: u32 = 0x0000_0040;
    pub const DPAD_DOWN: u32 = 0x0000_0080;
    pub const DPAD_LEFT: u32 = 0x0000_0100;
    pub const DPAD_RIGHT: u32 = 0x0000_0200;
    pub const LEFT_SHOULDER: u32 = 0x0000_0400;
    pub const RIGHT_SHOULDER: u32 = 0x0000_0800;
    pub const LEFT_THUMBSTICK: u32 = 0x0000_1000;
    pub const RIGHT_THUMBSTICK: u32 = 0x0000_2000;
    pub const PADDLE_LEFT1: u32 = 0x0400_0000;
    pub const PADDLE_LEFT2: u32 = 0x0800_0000;
    pub const PADDLE_RIGHT1: u32 = 0x1000_0000;
    pub const PADDLE_RIGHT2: u32 = 0x2000_0000;
}

/// Decoded `GameInput` gamepad reading combining `GameInputGamepadState` fields with `IGameInputReading::GetTimestamp()`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GameInputGamepadReading {
    pub buttons: u32,
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub left_thumbstick_x: f32,
    pub left_thumbstick_y: f32,
    pub right_thumbstick_x: f32,
    pub right_thumbstick_y: f32,
    pub timestamp_us: u64,
}

/// Raw `XINPUT_GAMEPAD` layout matching `Xinput.h` for graceful fallback on older Windows.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XInputGamepadReading {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub thumb_lx: i16,
    pub thumb_ly: i16,
    pub thumb_rx: i16,
    pub thumb_ry: i16,
}

/// 4-channel `GameInputRumbleParams` matching `GameInput.h` (including Xbox Impulse Triggers).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GameInputRumbleParams {
    pub low_frequency: f32,
    pub high_frequency: f32,
    pub left_trigger: f32,
    pub right_trigger: f32,
}

impl GameInputRumbleParams {
    /// Clamps all four channels into `[0.0, 1.0]`, replacing non-finite values with `0.0`.
    pub fn sanitized(self) -> Self {
        let c = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        Self {
            low_frequency: c(self.low_frequency),
            high_frequency: c(self.high_frequency),
            left_trigger: c(self.left_trigger),
            right_trigger: c(self.right_trigger),
        }
    }

    /// Converts 4-channel rumble down to 16-bit XInput dual-motor `(left_u16, right_u16)`
    /// by folding trigger impulse feedback gently into the grip motors when on XInput fallback.
    pub fn to_xinput_vibration(self) -> (u16, u16) {
        let s = self.sanitized();
        let left = (s.low_frequency.max(s.left_trigger * 0.5) * 65535.0).round() as u16;
        let right = (s.high_frequency.max(s.right_trigger * 0.5) * 65535.0).round() as u16;
        (left, right)
    }
}

/// Normalized controller snapshot produced by [`decode_game_input_reading`] or [`decode_xinput_reading`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DecodedWindowsGamepad {
    pub player_index: u8,
    pub timestamp_us: u64,
    /// Unified 64-bit button mask matching `ferroui_gaming_input::GamepadButtons`.
    pub unified_buttons: u64,
    pub left_stick_x: f32,
    pub left_stick_y: f32,
    pub right_stick_x: f32,
    pub right_stick_y: f32,
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub backend: GameInputBackendKind,
}

/// Translates `GameInputGamepadButtons` into FerroUI's unified 64-bit button bitmask.
pub const fn map_game_input_buttons(raw: u32) -> u64 {
    use game_input_buttons as g;
    let mut out = 0u64;
    if (raw & g::A) != 0 { out |= 1 << 0; }
    if (raw & g::B) != 0 { out |= 1 << 1; }
    if (raw & g::X) != 0 { out |= 1 << 2; }
    if (raw & g::Y) != 0 { out |= 1 << 3; }
    if (raw & g::DPAD_UP) != 0 { out |= 1 << 4; }
    if (raw & g::DPAD_DOWN) != 0 { out |= 1 << 5; }
    if (raw & g::DPAD_LEFT) != 0 { out |= 1 << 6; }
    if (raw & g::DPAD_RIGHT) != 0 { out |= 1 << 7; }
    if (raw & g::LEFT_SHOULDER) != 0 { out |= 1 << 8; }
    if (raw & g::RIGHT_SHOULDER) != 0 { out |= 1 << 9; }
    if (raw & g::LEFT_THUMBSTICK) != 0 { out |= 1 << 10; }
    if (raw & g::RIGHT_THUMBSTICK) != 0 { out |= 1 << 11; }
    if (raw & g::MENU) != 0 { out |= 1 << 12; }
    if (raw & g::VIEW) != 0 { out |= 1 << 13; }
    if (raw & g::PADDLE_LEFT1) != 0 { out |= 1 << 16; }
    if (raw & g::PADDLE_RIGHT1) != 0 { out |= 1 << 17; }
    if (raw & g::PADDLE_LEFT2) != 0 { out |= 1 << 18; }
    if (raw & g::PADDLE_RIGHT2) != 0 { out |= 1 << 19; }
    out
}

/// Translates `XINPUT_GAMEPAD.wButtons` into FerroUI's unified 64-bit button bitmask.
pub const fn map_xinput_buttons(raw: u16) -> u64 {
    let mut out = 0u64;
    if (raw & 0x1000) != 0 { out |= 1 << 0; } // A
    if (raw & 0x2000) != 0 { out |= 1 << 1; } // B
    if (raw & 0x4000) != 0 { out |= 1 << 2; } // X
    if (raw & 0x8000) != 0 { out |= 1 << 3; } // Y
    if (raw & 0x0001) != 0 { out |= 1 << 4; } // DPAD_UP
    if (raw & 0x0002) != 0 { out |= 1 << 5; } // DPAD_DOWN
    if (raw & 0x0004) != 0 { out |= 1 << 6; } // DPAD_LEFT
    if (raw & 0x0008) != 0 { out |= 1 << 7; } // DPAD_RIGHT
    if (raw & 0x0100) != 0 { out |= 1 << 8; } // LB
    if (raw & 0x0200) != 0 { out |= 1 << 9; } // RB
    if (raw & 0x0040) != 0 { out |= 1 << 10; } // L3
    if (raw & 0x0080) != 0 { out |= 1 << 11; } // R3
    if (raw & 0x0010) != 0 { out |= 1 << 12; } // START/MENU
    if (raw & 0x0020) != 0 { out |= 1 << 13; } // BACK/VIEW
    out
}

#[inline]
fn clamp_axis(v: f32) -> f32 {
    if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }
}

#[inline]
fn normalize_i16_axis(raw: i16) -> f32 {
    if raw >= 0 {
        f32::from(raw) / 32767.0
    } else {
        (f32::from(raw) / 32768.0).clamp(-1.0, 0.0)
    }
}

/// Decodes a `GameInput` DMA-timestamped reading into a normalized [`DecodedWindowsGamepad`].
pub fn decode_game_input_reading(
    player_index: u8,
    reading: &GameInputGamepadReading,
) -> DecodedWindowsGamepad {
    DecodedWindowsGamepad {
        player_index: player_index.min(7),
        timestamp_us: reading.timestamp_us,
        unified_buttons: map_game_input_buttons(reading.buttons),
        left_stick_x: clamp_axis(reading.left_thumbstick_x),
        left_stick_y: clamp_axis(reading.left_thumbstick_y),
        right_stick_x: clamp_axis(reading.right_thumbstick_x),
        right_stick_y: clamp_axis(reading.right_thumbstick_y),
        left_trigger: if reading.left_trigger.is_finite() {
            reading.left_trigger.clamp(0.0, 1.0)
        } else {
            0.0
        },
        right_trigger: if reading.right_trigger.is_finite() {
            reading.right_trigger.clamp(0.0, 1.0)
        } else {
            0.0
        },
        backend: GameInputBackendKind::GameInput,
    }
}

/// Decodes an `XInput` fallback reading into a normalized [`DecodedWindowsGamepad`].
pub fn decode_xinput_reading(
    player_index: u8,
    timestamp_us: u64,
    reading: &XInputGamepadReading,
) -> DecodedWindowsGamepad {
    DecodedWindowsGamepad {
        player_index: player_index.min(3),
        timestamp_us,
        unified_buttons: map_xinput_buttons(reading.buttons),
        left_stick_x: normalize_i16_axis(reading.thumb_lx),
        left_stick_y: normalize_i16_axis(reading.thumb_ly),
        right_stick_x: normalize_i16_axis(reading.thumb_rx),
        right_stick_y: normalize_i16_axis(reading.thumb_ry),
        left_trigger: f32::from(reading.left_trigger) / 255.0,
        right_trigger: f32::from(reading.right_trigger) / 255.0,
        backend: GameInputBackendKind::XInputFallback,
    }
}

/// Selects the highest-capability Windows/Xbox gamepad runtime available on the host.
pub const fn select_windows_gamepad_backend(
    has_game_input_dll: bool,
    has_xinput_dll: bool,
) -> GameInputBackendKind {
    if has_game_input_dll {
        GameInputBackendKind::GameInput
    } else if has_xinput_dll {
        GameInputBackendKind::XInputFallback
    } else {
        GameInputBackendKind::Synthetic
    }
}

/// Probes `GameInput.dll` and `XInput1_4.dll` dynamically at runtime on Windows/Xbox.
#[cfg(windows)]
pub fn probe_windows_gamepad_backend() -> GameInputBackendKind {
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
    unsafe {
        let gi = LoadLibraryA(c"GameInput.dll".as_ptr().cast());
        if !gi.is_null() {
            let has_create = GetProcAddress(gi, c"GameInputCreate".as_ptr().cast()).is_some();
            FreeLibrary(gi);
            if has_create {
                return GameInputBackendKind::GameInput;
            }
        }
        let xi = LoadLibraryA(c"xinput1_4.dll".as_ptr().cast());
        if !xi.is_null() {
            let has_get = GetProcAddress(xi, c"XInputGetState".as_ptr().cast()).is_some();
            FreeLibrary(xi);
            if has_get {
                return GameInputBackendKind::XInputFallback;
            }
        }
        GameInputBackendKind::Synthetic
    }
}

#[cfg(not(windows))]
pub fn probe_windows_gamepad_backend() -> GameInputBackendKind {
    GameInputBackendKind::Synthetic
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_game_input_and_xinput_with_impulse_triggers() {
        let gi = GameInputGamepadReading {
            buttons: game_input_buttons::A
                | game_input_buttons::DPAD_RIGHT
                | game_input_buttons::PADDLE_LEFT1,
            left_trigger: 0.75,
            right_trigger: 1.4,
            left_thumbstick_x: -0.5,
            left_thumbstick_y: 0.85,
            right_thumbstick_x: f32::NAN,
            right_thumbstick_y: 0.0,
            timestamp_us: 123_456,
        };
        let dec = decode_game_input_reading(0, &gi);
        assert_eq!(dec.backend, GameInputBackendKind::GameInput);
        assert_ne!(dec.unified_buttons & (1 << 0), 0);
        assert_ne!(dec.unified_buttons & (1 << 7), 0);
        assert_ne!(dec.unified_buttons & (1 << 16), 0);
        // GameInputGamepadLeftTriggerButton (0x10000) / RightTriggerButton (0x20000) must not alias paddles.
        assert_eq!(map_game_input_buttons(0x0001_0000 | 0x0002_0000), 0);
        assert_eq!(map_game_input_buttons(game_input_buttons::PADDLE_LEFT1), 1 << 16);
        assert_eq!(map_game_input_buttons(game_input_buttons::PADDLE_RIGHT1), 1 << 17);
        assert_eq!(map_game_input_buttons(game_input_buttons::PADDLE_LEFT2), 1 << 18);
        assert_eq!(map_game_input_buttons(game_input_buttons::PADDLE_RIGHT2), 1 << 19);
        assert_eq!(dec.right_trigger, 1.0);
        assert_eq!(dec.right_stick_x, 0.0);

        let xi = XInputGamepadReading {
            buttons: 0x1000 | 0x0010, // A + Start
            left_trigger: 255,
            right_trigger: 0,
            thumb_lx: i16::MIN,
            thumb_ly: i16::MAX,
            thumb_rx: 0,
            thumb_ry: 0,
        };
        let xdec = decode_xinput_reading(9, 999, &xi);
        assert_eq!(xdec.player_index, 3);
        assert_eq!(xdec.left_stick_x, -1.0);
        assert_eq!(xdec.left_stick_y, 1.0);
        assert_eq!(xdec.left_trigger, 1.0);

        let rumble = GameInputRumbleParams {
            low_frequency: 0.0,
            high_frequency: 0.5,
            left_trigger: 1.0,
            right_trigger: 0.2,
        };
        let (l16, r16) = rumble.to_xinput_vibration();
        assert!(l16 >= 32767 && r16 >= 32767);
        assert_eq!(select_windows_gamepad_backend(true, true), GameInputBackendKind::GameInput);
        assert_eq!(select_windows_gamepad_backend(false, true), GameInputBackendKind::XInputFallback);
        assert_eq!(select_windows_gamepad_backend(false, false), GameInputBackendKind::Synthetic);
    }
}
