//! Console RevealFocus visual profile, Destiny/Apex-style magnetic Virtual Gamepad Cursor,
//! and Raw Mouse Delta + Pointer Lock controller (Issue #1731, Epic E5.4).

use crate::state::GamepadStick;
use ferroui_base::media::ScRgbColor;
use serde::{Deserialize, Serialize};

/// High-visibility console RevealFocus styling profile complementing `ferroui_controls::media::RevealFocus`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsoleRevealFocusProfile {
    /// Focus border thickness in DIPs (default `3.0` for 10-foot TV legibility).
    pub border_thickness: f32,
    /// Animated corner glow radius in DIPs.
    pub glow_radius: f32,
    /// HDR emissive intensity multiplier (`> 1.0` produces subtle bloom on HDR displays).
    pub hdr_emissive_boost: f32,
    /// Scale pulse factor when focus lands (`1.04` = 4% subtle pop).
    pub focus_scale_pulse: f32,
    /// Pulse period in milliseconds.
    pub pulse_period_ms: u32,
}

impl Default for ConsoleRevealFocusProfile {
    fn default() -> Self {
        Self {
            border_thickness: 3.0,
            glow_radius: 14.0,
            hdr_emissive_boost: 1.6,
            focus_scale_pulse: 1.04,
            pulse_period_ms: 1400,
        }
    }
}

impl ConsoleRevealFocusProfile {
    /// Evaluates the HDR glow color at animation phase `elapsed_ms`.
    pub fn glow_color_at(&self, base: ScRgbColor, elapsed_ms: u64) -> ScRgbColor {
        let period = f64::from(self.pulse_period_ms.max(1));
        let phase = ((elapsed_ms as f64 % period) / period) * std::f64::consts::TAU;
        let pulse = 0.8 + 0.2 * (phase.sin() as f32);
        let gain = self.hdr_emissive_boost.clamp(1.0, 4.0) * pulse;
        ScRgbColor::new(base.a, base.r * gain, base.g * gain, base.b * gain)
    }
}

/// Interactive UI bounding rectangle that attracts the [`VirtualGamepadCursor`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CursorSnapTarget {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl CursorSnapTarget {
    /// Center point of the snap target.
    pub const fn center(self) -> (f32, f32) {
        (self.x + self.width * 0.5, self.y + self.height * 0.5)
    }

    /// Returns true if `(px, py)` falls inside this target rectangle.
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && py <= self.y + self.height
    }
}

/// Analog-stick driven virtual cursor with velocity damping and hover magnetism.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VirtualGamepadCursor {
    pub enabled: bool,
    pub x: f32,
    pub y: f32,
    pub viewport_width: f32,
    pub viewport_height: f32,
    /// Peak speed in DIPs/second when stick is at full deflection.
    pub max_speed_dps: f32,
    /// Velocity multiplier when hovering over an interactive [`CursorSnapTarget`] (`0.2..=1.0`).
    pub hover_friction: f32,
    /// Gentle center pull factor (`0.0..=1.0`) when hovering with low stick input.
    pub magnetism_strength: f32,
    /// Currently hovered interactive target ID, if any.
    pub hovered_target_id: Option<u64>,
}

impl VirtualGamepadCursor {
    /// Creates a centered virtual cursor within `(viewport_width, viewport_height)`.
    pub fn new(viewport_width: f32, viewport_height: f32) -> Self {
        let w = viewport_width.max(1.0);
        let h = viewport_height.max(1.0);
        Self {
            enabled: false,
            x: w * 0.5,
            y: h * 0.5,
            viewport_width: w,
            viewport_height: h,
            max_speed_dps: 1100.0,
            hover_friction: 0.45,
            magnetism_strength: 0.18,
            hovered_target_id: None,
        }
    }

    /// Updates viewport dimensions and clamps the cursor position inside the new bounds.
    pub fn resize(&mut self, viewport_width: f32, viewport_height: f32) {
        self.viewport_width = viewport_width.max(1.0);
        self.viewport_height = viewport_height.max(1.0);
        self.x = self.x.clamp(0.0, self.viewport_width);
        self.y = self.y.clamp(0.0, self.viewport_height);
    }

    /// Steps the cursor forward by `dt_seconds` using `stick` and interactive `targets`.
    /// Returns `(x, y, hovered_target_id)`.
    pub fn step(
        &mut self,
        stick: GamepadStick,
        dt_seconds: f32,
        targets: &[CursorSnapTarget],
    ) -> (f32, f32, Option<u64>) {
        if !self.enabled || !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return (self.x, self.y, self.hovered_target_id);
        }
        let dt = dt_seconds.min(0.1);
        let hovered = targets.iter().copied().find(|t| t.contains(self.x, self.y));
        let speed_scale = if hovered.is_some() {
            self.hover_friction.clamp(0.15, 1.0)
        } else {
            1.0
        };
        self.x += stick.x * self.max_speed_dps * speed_scale * dt;
        self.y += stick.y * self.max_speed_dps * speed_scale * dt;

        if let Some(target) = hovered {
            if stick.magnitude < 0.35 {
                let (cx, cy) = target.center();
                let pull = (self.magnetism_strength.clamp(0.0, 1.0) * dt * 15.0).clamp(0.0, 1.0);
                self.x += (cx - self.x) * pull;
                self.y += (cy - self.y) * pull;
            }
        }

        self.x = self.x.clamp(0.0, self.viewport_width);
        self.y = self.y.clamp(0.0, self.viewport_height);
        self.hovered_target_id = targets
            .iter()
            .find(|t| t.contains(self.x, self.y))
            .map(|t| t.id);
        (self.x, self.y, self.hovered_target_id)
    }
}

/// Unaccelerated raw mouse motion delta for FPS camera menus and 3D character/weapon inspection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RawMouseDelta {
    pub dx: f64,
    pub dy: f64,
    pub wheel_x: f64,
    pub wheel_y: f64,
    pub timestamp_us: u64,
}

/// Pointer capture / lock mode for gaming menus and 3D inspection viewports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum PointerLockState {
    /// Normal OS pointer movement.
    #[default]
    Unlocked,
    /// Pointer hidden and locked at `(anchor_x, anchor_y)`; emits [`RawMouseDelta`].
    Locked { anchor_x: f64, anchor_y: f64 },
    /// Pointer visible but confined inside a viewport rectangle `(x, y, width, height)`.
    Confined { x: f64, y: f64, width: f64, height: f64 },
}

/// Manages pointer lock state transitions and accumulated raw mouse deltas.
#[derive(Clone, Debug, Default)]
pub struct PointerLockController {
    state: PointerLockState,
    accumulated: RawMouseDelta,
}

impl PointerLockController {
    /// Returns the active [`PointerLockState`].
    pub const fn state(&self) -> PointerLockState {
        self.state
    }

    /// Engages raw-delta pointer lock anchored at `(anchor_x, anchor_y)`.
    pub fn lock(&mut self, anchor_x: f64, anchor_y: f64) {
        self.state = PointerLockState::Locked { anchor_x, anchor_y };
        self.accumulated = RawMouseDelta::default();
    }

    /// Confines the pointer to the given viewport rectangle.
    pub fn confine(&mut self, x: f64, y: f64, width: f64, height: f64) {
        self.state = PointerLockState::Confined {
            x,
            y,
            width: width.max(1.0),
            height: height.max(1.0),
        };
    }

    /// Releases pointer lock or confinement.
    pub fn unlock(&mut self) {
        self.state = PointerLockState::Unlocked;
        self.accumulated = RawMouseDelta::default();
    }

    /// Feeds raw hardware deltas; returns `true` when consumed by an active pointer lock.
    pub fn push_raw_delta(&mut self, delta: RawMouseDelta) -> bool {
        if !matches!(self.state, PointerLockState::Locked { .. }) {
            return false;
        }
        if delta.dx.is_finite() {
            self.accumulated.dx += delta.dx;
        }
        if delta.dy.is_finite() {
            self.accumulated.dy += delta.dy;
        }
        if delta.wheel_x.is_finite() {
            self.accumulated.wheel_x += delta.wheel_x;
        }
        if delta.wheel_y.is_finite() {
            self.accumulated.wheel_y += delta.wheel_y;
        }
        self.accumulated.timestamp_us = delta.timestamp_us;
        true
    }

    /// Drains and resets the accumulated raw mouse delta for the current frame.
    pub fn take_accumulated_delta(&mut self) -> RawMouseDelta {
        std::mem::take(&mut self.accumulated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_gamepad_cursor_clamps_and_magnetizes() {
        let mut cursor = VirtualGamepadCursor::new(1920.0, 1080.0);
        cursor.enabled = true;
        let target = CursorSnapTarget {
            id: 7,
            x: 940.0,
            y: 520.0,
            width: 100.0,
            height: 60.0,
        };
        // Starts at (960, 540), inside target whose center is (990, 550).
        let (x1, y1, hit) = cursor.step(GamepadStick::default(), 0.016, &[target]);
        assert_eq!(hit, Some(7));
        assert!(x1 > 960.0 && y1 > 540.0);

        // Hard push clamps strictly within viewport.
        let hard = GamepadStick { raw_x: 1.0, raw_y: 1.0, x: 1.0, y: 1.0, magnitude: 1.0 };
        for _ in 0..50 {
            cursor.step(hard, 0.05, &[]);
        }
        assert_eq!((cursor.x, cursor.y), (1920.0, 1080.0));
    }

    #[test]
    fn pointer_lock_accumulates_raw_deltas_only_when_locked() {
        let mut lock = PointerLockController::default();
        assert!(!lock.push_raw_delta(RawMouseDelta { dx: 10.0, dy: -5.0, ..Default::default() }));
        lock.lock(960.0, 540.0);
        assert!(lock.push_raw_delta(RawMouseDelta { dx: 12.5, dy: -4.0, timestamp_us: 100, ..Default::default() }));
        assert!(lock.push_raw_delta(RawMouseDelta { dx: 7.5, dy: 1.0, timestamp_us: 200, ..Default::default() }));
        let drained = lock.take_accumulated_delta();
        assert_eq!((drained.dx, drained.dy, drained.timestamp_us), (20.0, -3.0, 200));
        assert_eq!(lock.take_accumulated_delta().dx, 0.0);
    }
}
