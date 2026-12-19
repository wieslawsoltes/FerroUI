use super::PlatformColorValues;
use crate::input::platform::PlatformHotkeyConfiguration;
use crate::input::PointerType;
use crate::reactive::{Disposable, IDisposable};
use crate::Size;
use std::rc::Rc;
use std::time::Duration;

/// Coarse operating-system thermal pressure state used by adaptive frame pacing
/// and power-aware rendering policies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ThermalState {
    /// Normal operating temperature; full refresh rate and effects permitted.
    #[default]
    Nominal = 0,
    /// Slightly elevated temperature; full interactivity retained.
    Fair = 1,
    /// High thermal pressure; frame pacing caps non-critical refresh at 60 Hz.
    Serious = 2,
    /// Critical thermal pressure; frame pacing throttles to 30 Hz.
    Critical = 3,
}

impl ThermalState {
    /// Converts a raw `u8` discriminant back into [`ThermalState`].
    #[inline]
    pub const fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Nominal,
            1 => Self::Fair,
            2 => Self::Serious,
            _ => Self::Critical,
        }
    }
}

/// A platform-specific settings contract.
///
/// This interface is not meant to be implemented by applications.
pub trait IPlatformSettings {
    /// The size of the rectangle around the location of a pointer down that
    /// a pointer up must occur within in order to register a tap gesture, in
    /// device-independent pixels.
    fn get_tap_size(&self, type_: PointerType) -> Size;

    /// The size of the rectangle around the location of a pointer down that
    /// a pointer up must occur within in order to register a double-tap
    /// gesture, in device-independent pixels.
    fn get_double_tap_size(&self, type_: PointerType) -> Size;

    /// The maximum time that may occur between the first and second click
    /// of a double-tap gesture.
    fn get_double_tap_time(&self, type_: PointerType) -> Duration;

    /// The time a pointer must be held down for in order to register a
    /// holding gesture.
    fn hold_wait_duration(&self) -> Duration;

    /// The key gestures of the platform for common commands.
    fn hotkey_configuration(&self) -> Rc<PlatformHotkeyConfiguration>;

    /// The preferred application language of the user: the tag of the
    /// language (such as `en-US`) the platform reports for the application.
    fn preferred_application_language(&self) -> String;

    /// Whether the user lets the system play animations that are not essential (WinUI
    /// `SharedHelpers::IsAnimationsEnabled`, which reads `UISettings.AnimationsEnabled`).
    ///
    /// The setting is asked for each animation, not kept: a change of it applies to the next
    /// animation. A platform that does not report it lets animations play (the default).
    /// A FerroUI addition for the ports of WinUI controls (DEVIATIONS.md, Platform settings).
    fn animations_enabled(&self) -> bool {
        true
    }

    /// Whether the system permits translucent materials and backdrop effects.
    ///
    /// A backend that does not expose a transparency preference preserves the
    /// application's normal materials. Backends should query the current
    /// preference rather than cache it for the process lifetime.
    fn transparency_enabled(&self) -> bool {
        true
    }

    /// Raised when motion, transparency, or other display accessibility
    /// preferences change. The callback runs on the UI thread; consumers read
    /// the current values and invalidate any derived resources.
    ///
    /// The default is an empty subscription so existing platform backends and
    /// external implementations remain source-compatible.
    fn accessibility_settings_changed(&self, _handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }

    /// Gets current system color values including dark mode and accent
    /// colors.
    fn get_color_values(&self) -> PlatformColorValues;

    /// Raises when current system color values are changed, including
    /// changing of a dark mode and accent colors. Disposing the returned
    /// handle unsubscribes.
    fn color_values_changed(&self, handler: Rc<dyn Fn(&PlatformColorValues)>) -> Rc<dyn IDisposable>;

    /// Raised when the system language preferences change. Disposing the
    /// returned handle unsubscribes.
    fn preferred_application_language_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable>;

    /// Whether the energy saver of the system (battery saver, low power mode) is on: WinUI's
    /// material policy (`MaterialHelper`) draws no acrylic while it is, from
    /// `PowerManager.EnergySaverStatus`. A platform that does not report it answers `false`.
    /// Backends should query the current state rather than cache it for the process lifetime.
    /// A FerroUI addition (docs/porting/winui-materials.md).
    fn energy_saver_enabled(&self) -> bool {
        false
    }

    /// Raised when the energy saver is turned on or off. The callback runs on the UI thread;
    /// consumers read [`energy_saver_enabled`](Self::energy_saver_enabled). The default is an
    /// empty subscription, for platforms that do not report it.
    fn energy_saver_changed(&self, _handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }

    /// Current operating-system thermal pressure state. Platforms that do not expose thermal
    /// telemetry report [`ThermalState::Nominal`].
    fn thermal_state(&self) -> ThermalState {
        ThermalState::Nominal
    }

    /// Raised when the operating-system thermal pressure state changes. The callback runs on the
    /// UI thread. The default is an empty subscription.
    fn thermal_state_changed(&self, _handler: Rc<dyn Fn(ThermalState)>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }
}
