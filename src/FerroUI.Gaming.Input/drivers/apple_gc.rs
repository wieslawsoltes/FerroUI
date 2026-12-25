//! Apple macOS & iOS `GCController` + `CHHapticEngine` gamepad adapter (Issue #1731, Epic E5.6).

use crate::haptics::{HapticMotorCommand, IGamepadBackend, IGamepadHaptics};
use crate::state::{
    DeadzoneConfig, GamepadButtons, GamepadConnectionEvent, GamepadDeviceInfo, GamepadState,
    PlayerSlot,
};
use std::collections::HashMap;

/// Normalized snapshot delivered by `GCExtendedGamepad` on macOS / iOS / tvOS.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GcExtendedGamepadSnapshot {
    pub device_id: u64,
    pub player_index: u8,
    pub timestamp_us: u64,
    pub button_a: bool,
    pub button_b: bool,
    pub button_x: bool,
    pub button_y: bool,
    pub dpad_up: bool,
    pub dpad_down: bool,
    pub dpad_left: bool,
    pub dpad_right: bool,
    pub left_shoulder: bool,
    pub right_shoulder: bool,
    pub left_thumbstick_btn: bool,
    pub right_thumbstick_btn: bool,
    pub button_menu: bool,
    pub button_options: bool,
    pub button_home: bool,
    pub left_stick_x: f32,
    pub left_stick_y: f32,
    pub right_stick_x: f32,
    pub right_stick_y: f32,
    pub left_trigger: f32,
    pub right_trigger: f32,
}

/// CoreHaptics (`CHHapticEngine`) locality command mapped from [`HapticMotorCommand`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoreHapticsLocalityCommand {
    pub left_handle_intensity: f32,
    pub right_handle_intensity: f32,
    pub left_trigger_intensity: f32,
    pub right_trigger_intensity: f32,
    pub duration_seconds: f32,
}

impl From<HapticMotorCommand> for CoreHapticsLocalityCommand {
    fn from(cmd: HapticMotorCommand) -> Self {
        let s = cmd.sanitized();
        Self {
            left_handle_intensity: s.low_frequency,
            right_handle_intensity: s.high_frequency,
            left_trigger_intensity: s.left_trigger_impulse,
            right_trigger_intensity: s.right_trigger_impulse,
            duration_seconds: s.duration_ms as f32 / 1000.0,
        }
    }
}

/// macOS / iOS `GCController` backend implementing [`IGamepadBackend`].
#[derive(Clone, Debug, Default)]
pub struct AppleGcControllerBackend {
    pub deadzone: DeadzoneConfig,
    devices: Vec<GamepadDeviceInfo>,
    states: HashMap<u64, GamepadState>,
    events: Vec<GamepadConnectionEvent>,
    last_haptics: HashMap<u64, CoreHapticsLocalityCommand>,
}

impl AppleGcControllerBackend {
    /// Creates an empty `GCController` adapter ready to receive Apple controller notifications.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a `GCControllerDidConnectNotification` device.
    pub fn on_controller_connected(&mut self, info: GamepadDeviceInfo, player: PlayerSlot) {
        let id = info.device_id;
        self.devices.retain(|d| d.device_id != id);
        self.devices.push(info.clone());
        self.states.insert(id, GamepadState { player, ..Default::default() });
        self.events.push(GamepadConnectionEvent::Connected { info, player });
    }

    /// Processes a `GCControllerDidDisconnectNotification`.
    pub fn on_controller_disconnected(&mut self, device_id: u64) {
        if let Some(state) = self.states.remove(&device_id) {
            self.devices.retain(|d| d.device_id != device_id);
            self.events.push(GamepadConnectionEvent::Disconnected {
                device_id,
                player: state.player,
            });
        }
    }

    /// Converts a `GCExtendedGamepad` value snapshot into FerroUI's shaped [`GamepadState`].
    pub fn ingest_snapshot(&mut self, snap: GcExtendedGamepadSnapshot) {
        let mut buttons = GamepadButtons::NONE;
        if snap.button_a { buttons |= GamepadButtons::SOUTH; }
        if snap.button_b { buttons |= GamepadButtons::EAST; }
        if snap.button_x { buttons |= GamepadButtons::WEST; }
        if snap.button_y { buttons |= GamepadButtons::NORTH; }
        if snap.dpad_up { buttons |= GamepadButtons::DPAD_UP; }
        if snap.dpad_down { buttons |= GamepadButtons::DPAD_DOWN; }
        if snap.dpad_left { buttons |= GamepadButtons::DPAD_LEFT; }
        if snap.dpad_right { buttons |= GamepadButtons::DPAD_RIGHT; }
        if snap.left_shoulder { buttons |= GamepadButtons::LEFT_SHOULDER; }
        if snap.right_shoulder { buttons |= GamepadButtons::RIGHT_SHOULDER; }
        if snap.left_thumbstick_btn { buttons |= GamepadButtons::LEFT_THUMB; }
        if snap.right_thumbstick_btn { buttons |= GamepadButtons::RIGHT_THUMB; }
        if snap.button_menu { buttons |= GamepadButtons::MENU; }
        if snap.button_options { buttons |= GamepadButtons::VIEW; }
        if snap.button_home { buttons |= GamepadButtons::GUIDE; }

        let state = GamepadState {
            timestamp_us: snap.timestamp_us,
            player: PlayerSlot::new(snap.player_index, 0, snap.device_id),
            buttons,
            left_stick: self.deadzone.shape_stick(snap.left_stick_x, snap.left_stick_y),
            right_stick: self.deadzone.shape_stick(snap.right_stick_x, snap.right_stick_y),
            left_trigger: self.deadzone.shape_trigger(snap.left_trigger),
            right_trigger: self.deadzone.shape_trigger(snap.right_trigger),
            gyro: [0.0; 3],
            accel: [0.0; 3],
        };
        self.states.insert(snap.device_id, state);
    }

    /// Returns the last CoreHaptics command dispatched to `device_id`.
    pub fn last_haptics(&self, device_id: u64) -> Option<CoreHapticsLocalityCommand> {
        self.last_haptics.get(&device_id).copied()
    }
}

impl IGamepadHaptics for AppleGcControllerBackend {
    fn set_rumble(&mut self, device_id: u64, command: HapticMotorCommand) -> bool {
        if !self.devices.iter().any(|d| d.device_id == device_id) {
            return false;
        }
        self.last_haptics
            .insert(device_id, CoreHapticsLocalityCommand::from(command));
        true
    }
}

impl IGamepadBackend for AppleGcControllerBackend {
    fn backend_name(&self) -> &'static str {
        "AppleGCController"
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
    fn apple_gc_controller_translates_snapshot_and_core_haptics() {
        let mut gc = AppleGcControllerBackend::new();
        let ds = GamepadDeviceInfo::from_usb_ids(7, 0x054C, 0x0CE6, "DualSense");
        gc.on_controller_connected(ds, PlayerSlot::new(0, 0, 7));
        gc.ingest_snapshot(GcExtendedGamepadSnapshot {
            device_id: 7,
            player_index: 0,
            timestamp_us: 42_000,
            button_a: true,
            left_stick_x: 0.9,
            left_trigger: 0.8,
            ..Default::default()
        });
        let polled = gc.poll_states();
        assert_eq!(polled.len(), 1);
        assert!(polled[0].is_pressed(GamepadButtons::SOUTH));
        assert!(polled[0].left_stick.x > 0.7);
        assert!(gc.set_rumble(7, HapticMotorCommand::ui_click_pulse()));
        assert!((gc.last_haptics(7).unwrap().duration_seconds - 0.035).abs() < 1e-4);
    }
}
