//! FerroUI Gaming Input Subsystem (Issue #1731, Epics E5.1, E5.3, E5.4).
//!
//! Provides analog gamepad snapshots with configurable radial/axial deadzones, 8-player
//! `PlayerSlot` attribution, 4-channel dual-rumble + Xbox Impulse Trigger haptics, extensible
//! `IGamepadBackend` SPI, serializable `InputActionMap` with conflict detection, dynamic
//! `<InputGlyph>` vector prompt packs (Xbox / PlayStation / Switch / Steam Deck / KBM),
//! `ConsoleRevealFocusProfile`, magnetic `VirtualGamepadCursor`, and `PointerLockController`.

pub mod action_map;
pub mod drivers;
pub mod focus_and_cursor;
pub mod glyphs;
pub mod haptics;
pub mod state;

pub use action_map::{
    ActionBindingEntry, ActionTriggerKind, BindingConflict, GamepadAxisId, InputActionMap,
    InputBinding, UiAction,
};
pub use drivers::{
    create_default_platform_gamepad_backend, AppleGcControllerBackend, LinuxEvdevGamepadBackend,
    SdlControllerMapping, SdlMappingDb,
};
pub use focus_and_cursor::{
    ConsoleRevealFocusProfile, CursorSnapTarget, PointerLockController, PointerLockState,
    RawMouseDelta, VirtualGamepadCursor,
};
pub use glyphs::{
    glyph_for_button, resolve_action_glyph, ActiveInputDeviceTracker, GlyphAsset,
    InputGlyphControl,
};
pub use haptics::{
    AdaptiveTriggerEffect, HapticMotorCommand, HapticTimeoutScheduler, IGamepadBackend,
    IGamepadHaptics, MockGamepadBackend, TriggerSide,
};
pub use state::{
    classify_glyph_family, ControllerGlyphFamily, DeadzoneConfig, GamepadButtons,
    GamepadConnectionEvent, GamepadDeviceInfo, GamepadState, GamepadStick, PlayerSlot,
    MAX_PLAYER_SLOTS,
};
