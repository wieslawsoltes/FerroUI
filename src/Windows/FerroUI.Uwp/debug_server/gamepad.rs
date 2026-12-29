//! The virtual gamepad belongs to the view's WinRT apartment.

use crate::interop::win_rt::factory;
use crate::interop::{
    GamepadReading, IInjectedInputGamepadInfoFactory, IInputInjector2, IInputInjectorStatics,
    IInspectable,
};
use ferroui_microcom::{ComPtr, HResult};
use std::sync::atomic::{AtomicBool, Ordering};

// The panic hook can run off the UI thread. It only needs to post a release
// when a request might have left the virtual pad in a non-neutral state.
pub(super) static MAY_BE_HELD: AtomicBool = AtomicBool::new(false);

pub(super) const NEUTRAL: GamepadReading = GamepadReading {
    timestamp: 0,
    buttons: 0,
    left_trigger: 0.0,
    right_trigger: 0.0,
    left_thumbstick_x: 0.0,
    left_thumbstick_y: 0.0,
    right_thumbstick_x: 0.0,
    right_thumbstick_y: 0.0,
};

pub(super) struct Gamepad {
    injector: ComPtr<IInputInjector2>,
    info_factory: ComPtr<IInjectedInputGamepadInfoFactory>,
    neutral: ComPtr<IInspectable>,
}

impl Gamepad {
    pub(super) fn initialize() -> Result<Self, HResult> {
        let injector =
            factory::<IInputInjectorStatics>("Windows.UI.Input.Preview.Injection.InputInjector")?
                .try_create()?
                .ok_or(HResult::POINTER)?
                .cast::<IInputInjector2>()?;
        let info_factory = factory::<IInjectedInputGamepadInfoFactory>(
            "Windows.UI.Input.Preview.Injection.InjectedInputGamepadInfo",
        )?;
        let neutral = info_factory
            .create_instance_from_gamepad_reading(NEUTRAL)?
            .ok_or(HResult::POINTER)?;

        // Initialize once, before accepting requests. A neutral reading primes
        // the virtual device in case Windows discards the first reading.
        injector.initialize_gamepad_injection()?;
        let gamepad = Self {
            injector,
            info_factory,
            neutral,
        };
        gamepad.release()?;
        Ok(gamepad)
    }

    pub(super) fn inject(&self, reading: GamepadReading) -> Result<(), HResult> {
        let info = self
            .info_factory
            .create_instance_from_gamepad_reading(reading)?
            .ok_or(HResult::POINTER)?;
        MAY_BE_HELD.store(true, Ordering::Release);
        self.injector.inject_gamepad_input(Some(&info))
    }

    pub(super) fn release(&self) -> Result<(), HResult> {
        self.injector.inject_gamepad_input(Some(&self.neutral))?;
        MAY_BE_HELD.store(false, Ordering::Release);
        Ok(())
    }
}

impl Drop for Gamepad {
    fn drop(&mut self) {
        let _ = self.release();
        let _ = self.injector.uninitialize_gamepad_injection();
        MAY_BE_HELD.store(false, Ordering::Release);
    }
}
