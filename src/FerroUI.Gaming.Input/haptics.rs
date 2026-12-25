//! 4-channel gamepad haptics (dual-rumble + Xbox Impulse Triggers), DualSense adaptive trigger
//! profiles, auto-timeout scheduler, and the cross-platform `IGamepadBackend` SPI (E5.1).

use crate::state::{GamepadConnectionEvent, GamepadDeviceInfo, GamepadState, PlayerSlot};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 4-channel rumble & Xbox Impulse Trigger motor intensities (`0.0..=1.0`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HapticMotorCommand {
    /// Low-frequency (left grip) rumble motor in `[0.0, 1.0]`.
    pub low_frequency: f32,
    /// High-frequency (right grip) rumble motor in `[0.0, 1.0]`.
    pub high_frequency: f32,
    /// Left Xbox Impulse Trigger motor in `[0.0, 1.0]`.
    pub left_trigger_impulse: f32,
    /// Right Xbox Impulse Trigger motor in `[0.0, 1.0]`.
    pub right_trigger_impulse: f32,
    /// Auto-stop duration in milliseconds (`0` stops motors immediately).
    pub duration_ms: u32,
}

impl HapticMotorCommand {
    /// Clamps every motor intensity to `[0.0, 1.0]`, replacing NaN with `0.0`.
    pub fn sanitized(self) -> Self {
        let clamp = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        Self {
            low_frequency: clamp(self.low_frequency),
            high_frequency: clamp(self.high_frequency),
            left_trigger_impulse: clamp(self.left_trigger_impulse),
            right_trigger_impulse: clamp(self.right_trigger_impulse),
            duration_ms: self.duration_ms,
        }
    }

    /// Zero-intensity command that stops all 4 motors.
    pub const fn stop() -> Self {
        Self {
            low_frequency: 0.0,
            high_frequency: 0.0,
            left_trigger_impulse: 0.0,
            right_trigger_impulse: 0.0,
            duration_ms: 0,
        }
    }

    /// Short tactile click pulse suitable for console UI focus/confirm feedback.
    pub const fn ui_click_pulse() -> Self {
        Self {
            low_frequency: 0.0,
            high_frequency: 0.22,
            left_trigger_impulse: 0.0,
            right_trigger_impulse: 0.18,
            duration_ms: 35,
        }
    }
}

/// Extensible adaptive trigger resistance profile (Sony DualSense / GameInput v2+ raw output).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum AdaptiveTriggerEffect {
    /// No resistance.
    #[default]
    Off,
    /// Continuous resistance starting at normalized `position` (`0.0..=1.0`) with `strength` (`0.0..=1.0`).
    Feedback { position: f32, strength: f32 },
    /// Weapon break-point resistance between `start` and `end` (`0.0..=1.0`).
    Weapon { start: f32, end: f32, strength: f32 },
    /// Oscillating vibration resistance at `frequency_hz`.
    Vibration { position: f32, amplitude: f32, frequency_hz: u8 },
}

/// Which trigger an adaptive profile applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TriggerSide {
    Left,
    Right,
    Both,
}

/// Hardware haptics interface implemented by `GameInput`, `GCController`, `evdev`, Browser, and Partner SPIs.
pub trait IGamepadHaptics {
    /// Applies a 4-channel rumble + Impulse Trigger command to `device_id`.
    fn set_rumble(&mut self, device_id: u64, command: HapticMotorCommand) -> bool;

    /// Immediately stops all motors on `device_id`.
    fn stop_rumble(&mut self, device_id: u64) -> bool {
        self.set_rumble(device_id, HapticMotorCommand::stop())
    }

    /// Applies an optional adaptive trigger resistance profile (returns `false` if unsupported).
    fn set_adaptive_trigger_profile(
        &mut self,
        _device_id: u64,
        _side: TriggerSide,
        _effect: AdaptiveTriggerEffect,
    ) -> bool {
        false
    }
}

/// Cross-platform gaming input provider SPI (`GameInput`, `XInput`, `GCController`, `evdev`, Browser, Console SDK).
pub trait IGamepadBackend: IGamepadHaptics {
    /// Backend identifier (e.g. `"GameInput"`, `"XInput"`, `"LinuxEvdev"`, `"AppleGCController"`).
    fn backend_name(&self) -> &'static str;

    /// Returns currently connected devices.
    fn connected_devices(&self) -> Vec<GamepadDeviceInfo>;

    /// Polls latest timestamped state snapshots across all connected controllers.
    fn poll_states(&mut self) -> Vec<GamepadState>;

    /// Drains pending controller connect/disconnect notifications.
    fn poll_connection_events(&mut self) -> Vec<GamepadConnectionEvent>;
}

/// Tracks active motor timeouts per device so rumble automatically stops after `duration_ms`.
#[derive(Clone, Debug, Default)]
pub struct HapticTimeoutScheduler {
    active: HashMap<u64, (HapticMotorCommand, u64)>,
}

impl HapticTimeoutScheduler {
    /// Schedules a haptic command at `now_ms` and forwards it to `haptics`.
    pub fn trigger(
        &mut self,
        haptics: &mut dyn IGamepadHaptics,
        device_id: u64,
        command: HapticMotorCommand,
        now_ms: u64,
    ) -> bool {
        let cmd = command.sanitized();
        if cmd.duration_ms == 0 {
            self.active.remove(&device_id);
            return haptics.stop_rumble(device_id);
        }
        let ok = haptics.set_rumble(device_id, cmd);
        if ok {
            let expires_at = now_ms.saturating_add(u64::from(cmd.duration_ms));
            self.active.insert(device_id, (cmd, expires_at));
        }
        ok
    }

    /// Advances the clock to `now_ms`, automatically stopping any expired motor effects.
    /// Returns the number of expired devices stopped.
    pub fn tick(&mut self, haptics: &mut dyn IGamepadHaptics, now_ms: u64) -> usize {
        let expired: Vec<u64> = self
            .active
            .iter()
            .filter_map(|(&id, &(_, exp))| (now_ms >= exp).then_some(id))
            .collect();
        for id in &expired {
            self.active.remove(id);
            let _ = haptics.stop_rumble(*id);
        }
        expired.len()
    }

    /// Stops all active motors immediately (e.g. on Xbox Suspend / Constrained transition).
    pub fn stop_all(&mut self, haptics: &mut dyn IGamepadHaptics) {
        let ids: Vec<u64> = self.active.keys().copied().collect();
        self.active.clear();
        for id in ids {
            let _ = haptics.stop_rumble(id);
        }
    }

    /// Number of devices with active timed haptics.
    pub fn active_count(&self) -> usize {
        self.active.len()
    }
}

/// Deterministic in-memory gamepad backend for unit tests, ControlCatalog, and Partner SPI verification.
#[derive(Clone, Debug, Default)]
pub struct MockGamepadBackend {
    devices: Vec<GamepadDeviceInfo>,
    states: HashMap<u64, GamepadState>,
    events: Vec<GamepadConnectionEvent>,
    pub last_rumble: HashMap<u64, HapticMotorCommand>,
    pub last_adaptive: HashMap<(u64, TriggerSide), AdaptiveTriggerEffect>,
}

impl MockGamepadBackend {
    /// Connects a simulated controller in `player`.
    pub fn connect(&mut self, info: GamepadDeviceInfo, player: PlayerSlot) {
        let device_id = info.device_id;
        self.devices.retain(|d| d.device_id != device_id);
        self.devices.push(info.clone());
        self.states.insert(
            device_id,
            GamepadState {
                player,
                ..Default::default()
            },
        );
        self.events.push(GamepadConnectionEvent::Connected { info, player });
    }

    /// Disconnects a simulated controller.
    pub fn disconnect(&mut self, device_id: u64) {
        if let Some(state) = self.states.remove(&device_id) {
            self.devices.retain(|d| d.device_id != device_id);
            self.events.push(GamepadConnectionEvent::Disconnected {
                device_id,
                player: state.player,
            });
        }
    }

    /// Updates the current state snapshot for `device_id`.
    pub fn set_state(&mut self, device_id: u64, state: GamepadState) {
        self.states.insert(device_id, state);
    }
}

impl IGamepadHaptics for MockGamepadBackend {
    fn set_rumble(&mut self, device_id: u64, command: HapticMotorCommand) -> bool {
        if !self.devices.iter().any(|d| d.device_id == device_id) {
            return false;
        }
        self.last_rumble.insert(device_id, command.sanitized());
        true
    }

    fn set_adaptive_trigger_profile(
        &mut self,
        device_id: u64,
        side: TriggerSide,
        effect: AdaptiveTriggerEffect,
    ) -> bool {
        let supports = self
            .devices
            .iter()
            .find(|d| d.device_id == device_id)
            .is_some_and(|d| d.supports_adaptive_triggers);
        if supports {
            self.last_adaptive.insert((device_id, side), effect);
        }
        supports
    }
}

impl IGamepadBackend for MockGamepadBackend {
    fn backend_name(&self) -> &'static str {
        "MockGamepadBackend"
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
    fn impulse_trigger_haptics_timeout_and_suspend_stop() {
        let mut backend = MockGamepadBackend::default();
        let xbox = GamepadDeviceInfo::from_usb_ids(10, 0x045E, 0x0B12, "Xbox Series");
        backend.connect(xbox, PlayerSlot::new(0, 1001, 10));

        let mut sched = HapticTimeoutScheduler::default();
        let cmd = HapticMotorCommand {
            low_frequency: 0.7,
            high_frequency: 0.5,
            left_trigger_impulse: 0.9,
            right_trigger_impulse: 1.5, // clamped to 1.0
            duration_ms: 120,
        };
        assert!(sched.trigger(&mut backend, 10, cmd, 1000));
        assert_eq!(sched.active_count(), 1);
        assert_eq!(backend.last_rumble[&10].right_trigger_impulse, 1.0);
        assert_eq!(sched.tick(&mut backend, 1100), 0);
        assert_eq!(sched.tick(&mut backend, 1120), 1);
        assert_eq!(sched.active_count(), 0);
        assert_eq!(backend.last_rumble[&10], HapticMotorCommand::stop());
    }
}
