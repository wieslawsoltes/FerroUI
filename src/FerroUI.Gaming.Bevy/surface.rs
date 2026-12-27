//! Split-world FerroUI surface, Render-World extract handoff, diegetic 3D panel, and input router.

use crate::plugin::{FerroUiBevyConfig, FerroUiUpscaleMode, SharedWgpuDeviceHandle};
use ferroui_gaming_input::GamepadState;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// Bitmask returned by [`FerroUiInputRouter`] telling Bevy gameplay systems what FerroUI consumed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct InputConsumption(pub u32);

impl InputConsumption {
    pub const NONE: Self = Self(0);
    pub const POINTER: Self = Self(1);
    pub const KEYBOARD: Self = Self(1 << 1);
    pub const GAMEPAD: Self = Self(1 << 2);
    pub const MODAL: Self = Self(1 << 3);

    pub const fn is_consumed(self) -> bool {
        self.0 != 0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Immutable per-frame extract transferred from Bevy Main World into Render World.
#[derive(Clone, Debug, PartialEq)]
pub struct FerroUiFrameExtract {
    pub frame_index: u64,
    pub scene_revision: u64,
    pub width_px: u32,
    pub height_px: u32,
    pub dpi_scale: f32,
    pub dirty: bool,
    pub upscale_mode: FerroUiUpscaleMode,
    pub hdr_enabled: bool,
    pub paper_white_nits: f32,
}

/// Interactive FerroUI HUD surface living inside a Bevy Main World / Render World split pipeline.
pub struct FerroUiSurface {
    config: FerroUiBevyConfig,
    device: SharedWgpuDeviceHandle,
    frame_index: u64,
    scene_revision: u64,
    dirty: bool,
    modal_capture: bool,
    has_interactive_hud: bool,
    last_extract: RwLock<Arc<FerroUiFrameExtract>>,
    rendered_frames: AtomicU64,
    skipped_clean_frames: AtomicU64,
}

impl FerroUiSurface {
    pub fn new(config: FerroUiBevyConfig, device: SharedWgpuDeviceHandle) -> Self {
        let initial = Arc::new(FerroUiFrameExtract {
            frame_index: 0,
            scene_revision: 1,
            width_px: config.initial_width_px.max(1),
            height_px: config.initial_height_px.max(1),
            dpi_scale: if config.dpi_scale.is_finite() {
                config.dpi_scale.clamp(0.25, 16.0)
            } else {
                1.0
            },
            dirty: true,
            upscale_mode: config.upscale_mode,
            hdr_enabled: config.hdr.enabled,
            paper_white_nits: config.hdr.sanitized().paper_white_nits,
        });
        Self {
            config,
            device,
            frame_index: 0,
            scene_revision: 1,
            dirty: true,
            modal_capture: false,
            has_interactive_hud: true,
            last_extract: RwLock::new(initial),
            rendered_frames: AtomicU64::new(0),
            skipped_clean_frames: AtomicU64::new(0),
        }
    }

    pub fn device(&self) -> SharedWgpuDeviceHandle {
        self.device
    }

    pub fn set_modal_capture(&mut self, active: bool) {
        if self.modal_capture != active {
            self.modal_capture = active;
            self.mark_dirty();
        }
    }

    pub fn set_interactive_hud(&mut self, enabled: bool) {
        if self.has_interactive_hud != enabled {
            self.has_interactive_hud = enabled;
            self.mark_dirty();
        }
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpi_scale: f32) {
        let w = width_px.max(1);
        let h = height_px.max(1);
        let s = if dpi_scale.is_finite() { dpi_scale.clamp(0.25, 16.0) } else { 1.0 };
        if self.config.initial_width_px != w
            || self.config.initial_height_px != h
            || (self.config.dpi_scale - s).abs() > 1e-5
        {
            self.config.initial_width_px = w;
            self.config.initial_height_px = h;
            self.config.dpi_scale = s;
            self.mark_dirty();
        }
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.scene_revision = self.scene_revision.saturating_add(1);
    }

    /// Runs in Bevy `PostUpdate` + `ExtractSchedule`, publishing an immutable [`FerroUiFrameExtract`].
    pub fn update_and_extract(&mut self, _dt_seconds: f32) -> Arc<FerroUiFrameExtract> {
        self.frame_index = self.frame_index.saturating_add(1);
        let extract = Arc::new(FerroUiFrameExtract {
            frame_index: self.frame_index,
            scene_revision: self.scene_revision,
            width_px: self.config.initial_width_px.max(1),
            height_px: self.config.initial_height_px.max(1),
            dpi_scale: self.config.dpi_scale,
            dirty: self.dirty,
            upscale_mode: self.config.upscale_mode,
            hdr_enabled: self.config.hdr.enabled,
            paper_white_nits: self.config.hdr.sanitized().paper_white_nits,
        });
        self.dirty = false;
        if let Ok(mut slot) = self.last_extract.write() {
            *slot = Arc::clone(&extract);
        }
        extract
    }

    /// Runs in Bevy Render World concurrently with Main World. Returns `true` if a GPU pass ran,
    /// or `false` if skipped cleanly (`skip_clean_frames && !dirty`).
    pub fn execute_render_pass(&self) -> bool {
        if !self.device.is_valid() {
            return false;
        }
        let extract = match self.last_extract.read() {
            Ok(guard) => Arc::clone(&guard),
            Err(_) => return false,
        };
        if self.config.skip_clean_frames && !extract.dirty {
            self.skipped_clean_frames.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        self.rendered_frames.fetch_add(1, Ordering::Relaxed);
        true
    }

    pub fn rendered_frames(&self) -> u64 {
        self.rendered_frames.load(Ordering::Acquire)
    }

    pub fn skipped_clean_frames(&self) -> u64 {
        self.skipped_clean_frames.load(Ordering::Acquire)
    }
}

/// Arbitrates Bevy pointer, keyboard, and gamepad events between FerroUI and 3D gameplay.
#[derive(Default)]
pub struct FerroUiInputRouter;

impl FerroUiInputRouter {
    pub fn route_pointer(surface: &mut FerroUiSurface, x: f32, y: f32) -> InputConsumption {
        if surface.modal_capture {
            surface.mark_dirty();
            return InputConsumption::MODAL.union(InputConsumption::POINTER);
        }
        if !surface.has_interactive_hud {
            return InputConsumption::NONE;
        }
        let in_bounds = x >= 0.0
            && y >= 0.0
            && x <= surface.config.initial_width_px as f32
            && y <= surface.config.initial_height_px as f32;
        if in_bounds {
            surface.mark_dirty();
            InputConsumption::POINTER
        } else {
            InputConsumption::NONE
        }
    }

    pub fn route_gamepad(surface: &mut FerroUiSurface, state: &GamepadState) -> InputConsumption {
        let active = !state.buttons.is_empty()
            || state.left_stick.x.abs() > 0.15
            || state.left_stick.y.abs() > 0.15
            || state.left_trigger > 0.1
            || state.right_trigger > 0.1;
        if surface.modal_capture {
            if active {
                surface.mark_dirty();
            }
            return InputConsumption::MODAL.union(InputConsumption::GAMEPAD);
        }
        if surface.has_interactive_hud && active {
            surface.mark_dirty();
            InputConsumption::GAMEPAD
        } else {
            InputConsumption::NONE
        }
    }
}

/// Diegetic 3D world-space panel bridging a Bevy 3D mesh UV raycast hit to a [`FerroUiSurface`].
#[derive(Clone, Debug, PartialEq)]
pub struct FerroUiDiegeticSurface {
    pub entity_id: u64,
    pub texture_width_px: u32,
    pub texture_height_px: u32,
}

impl FerroUiDiegeticSurface {
    pub fn new(entity_id: u64, texture_width_px: u32, texture_height_px: u32) -> Self {
        Self {
            entity_id,
            texture_width_px: texture_width_px.max(1),
            texture_height_px: texture_height_px.max(1),
        }
    }

    /// Maps normalized mesh hit UV `(u, v) ∈ [0, 1]²` into 2D pixel coordinates on the UI texture.
    pub fn uv_to_pixel(&self, u: f32, v: f32) -> Option<(f32, f32)> {
        if !u.is_finite() || !v.is_finite() || !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
        Some((u * self.texture_width_px as f32, v * self.texture_height_px as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_gaming_input::{GamepadButtons, PlayerSlot};

    #[test]
    fn split_world_extract_skips_clean_frames_and_routes_inputs() {
        let dev = SharedWgpuDeviceHandle::new(101, 202, true);
        let mut surface = FerroUiSurface::new(FerroUiBevyConfig::default(), dev);

        let ex1 = surface.update_and_extract(1.0 / 120.0);
        assert!(ex1.dirty);
        assert!(surface.execute_render_pass());
        assert_eq!(surface.rendered_frames(), 1);

        // Second tick with no UI changes skips redundant GPU submission.
        let ex2 = surface.update_and_extract(1.0 / 120.0);
        assert!(!ex2.dirty);
        assert!(!surface.execute_render_pass());
        assert_eq!(surface.skipped_clean_frames(), 1);

        // Pointer inside bounds consumes and dirties the frame.
        assert_eq!(FerroUiInputRouter::route_pointer(&mut surface, 200.0, 150.0), InputConsumption::POINTER);
        assert_eq!(FerroUiInputRouter::route_pointer(&mut surface, 9999.0, 150.0), InputConsumption::NONE);

        // Modal capture consumes everything including gamepad.
        surface.set_modal_capture(true);
        let mut gs = GamepadState::default();
        gs.player = PlayerSlot::new(0, 0, 1);
        gs.buttons = GamepadButtons::SOUTH;
        assert_eq!(
            FerroUiInputRouter::route_gamepad(&mut surface, &gs),
            InputConsumption::MODAL.union(InputConsumption::GAMEPAD)
        );

        // Diegetic UV projection validates [0, 1]^2.
        let panel = FerroUiDiegeticSurface::new(7, 1024, 512);
        assert_eq!(panel.uv_to_pixel(0.5, 0.25), Some((512.0, 128.0)));
        assert_eq!(panel.uv_to_pixel(-0.1, 0.5), None);
    }
}
