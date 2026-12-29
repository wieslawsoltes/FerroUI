//! Native platform gamepad drivers (`LinuxEvdev` + SDL GameControllerDB, `AppleGCController`,
//! and runtime platform selector). Windows/Xbox `GameInput` + `XInput` lives in
//! `ferroui-win32::input::game_input`.

pub mod apple_gc;
pub mod linux_evdev;

pub use apple_gc::{
    AppleGcControllerBackend, CoreHapticsLocalityCommand, GcExtendedGamepadSnapshot,
};
pub use linux_evdev::{
    map_evdev_key_code, to_linux_ff_rumble, EvdevAxisCalibrator, LinuxEvdevGamepadBackend,
    SdlBindingToken, SdlControllerMapping, SdlMappingDb,
};

use crate::haptics::IGamepadBackend;

/// Returns the default native [`IGamepadBackend`] for the current host OS.
pub fn create_default_platform_gamepad_backend() -> Box<dyn IGamepadBackend> {
    #[cfg(target_os = "linux")]
    {
        Box::new(LinuxEvdevGamepadBackend::new())
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        Box::new(AppleGcControllerBackend::new())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "ios")))]
    {
        Box::new(crate::haptics::MockGamepadBackend::default())
    }
}
