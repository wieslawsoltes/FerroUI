use super::{ColorContrastPreference, PlatformColorValues, PlatformContrast};
use crate::input::platform::PlatformHotkeyConfiguration;
use crate::input::PointerType;
use crate::reactive::{Disposable, IDisposable};
use crate::{FerroLocator, LocatorExtensions, Size};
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
    /// It is also raised when a value of
    /// [`IPlatformAccessibilitySettings::get_accessibility_values`] changes (the text scale
    /// factor or its curve, bold text, the contrast, the scroll bar setting; WinUI's
    /// `UISettings.TextScaleFactorChanged` and `AutoHideScrollBarsChanged`, #1829, #1832): one
    /// event, so that each consumer reads what it follows and acts only when that changed.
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

/// The accessibility settings of the system that change how FerroUI draws text and scroll bars:
/// the text scale factor, bold text, the contrast and whether scroll bars hide
/// ([`PlatformAccessibilityValues`]). A FerroUI addition (#1829, #1832).
///
/// Not a member of [`IPlatformSettings`], the settings object every application creates at
/// start-up: few applications read these values (text scaling, the platform scroll bar setting of
/// a scroll bar), and a member of that trait would be in every application with the code it
/// reaches (docs/binary-size.md, section 10, rule 10). The service is registered by the call that
/// asks for it: `with_accessibility_settings` of the builder extension of the platform
/// (`ferroui-desktop`, `ferroui-browser`, the `ferroui` prelude), which `with_text_scaling` of the
/// same extension includes and which names the implementation of the platform, so an application
/// that calls neither links none of it; Android and iOS register theirs for every application
/// ([`current`](Self::current)). Where none is registered the values are
/// [`PlatformAccessibilityValues::DEFAULT`]. A change of any of them raises
/// [`IPlatformSettings::accessibility_settings_changed`]; consumers read the values again and
/// compare them with those they applied.
pub trait IPlatformAccessibilitySettings: IPlatformSettings {
    /// The accessibility values the user chose in the system settings, as they are now. One query
    /// for all of them. Backends query the current values rather than cache them for the process
    /// lifetime.
    fn get_accessibility_values(&self) -> PlatformAccessibilityValues;

    /// The size text of `font_size` device-independent pixels is drawn with at the text scale
    /// of the user: a function of the size, so that the curve of the platform is exact
    /// (Android 14 and later scale large text less than small text, iOS scales each text style
    /// on a curve of its own, WinUI scales on the curve of [`scaled_font_size`]).
    ///
    /// Asked only while the text scale factor
    /// ([`PlatformAccessibilityValues::text_scale_factor`]) is not 1. The default is WinUI's
    /// curve for the reported factor, so a platform that reports only a factor scales as WinUI
    /// does.
    fn text_scale(&self, font_size: f64) -> f64 {
        scaled_font_size(font_size, self.get_accessibility_values().text_scale_factor)
    }
}

impl<'a> dyn IPlatformAccessibilitySettings + 'a {
    /// The accessibility settings of the platform: the service the platform registered, `None`
    /// where it registered none (its values are then [`PlatformAccessibilityValues::DEFAULT`]).
    pub fn current() -> Option<Rc<dyn IPlatformAccessibilitySettings>> {
        FerroLocator::current().get_service::<dyn IPlatformAccessibilitySettings>()
    }

    /// The contrast the user asks for in the system settings: normal, more contrast, or forced
    /// colors. What the platform reports ([`PlatformAccessibilityValues::contrast`]), and forced
    /// colors where it reports none while its colour values ask for high contrast
    /// ([`ColorContrastPreference::High`]).
    pub fn contrast(&self) -> PlatformContrast {
        contrast_of(self.get_accessibility_values().contrast, &self.get_color_values())
    }
}

impl<'a> dyn IPlatformSettings + 'a {
    /// The contrast the user asks for in the system settings: normal, more contrast, or forced
    /// colors. What the platform reports through its accessibility settings
    /// ([`IPlatformAccessibilitySettings::current`]), and forced colors where it reports none
    /// while its colour values ask for high contrast ([`ColorContrastPreference::High`]), so a
    /// platform that reports only a high contrast theme answers as before. A change raises
    /// [`accessibility_settings_changed`](IPlatformSettings::accessibility_settings_changed) (and
    /// [`color_values_changed`](IPlatformSettings::color_values_changed) when the colours change
    /// with it).
    ///
    /// A method of the contract object rather than a member of the contract, so that settings
    /// objects carry nothing for it. A FerroUI addition (#1829).
    pub fn contrast(&self) -> PlatformContrast {
        let reported = <dyn IPlatformAccessibilitySettings>::current()
            .map_or(PlatformContrast::Normal, |settings| settings.get_accessibility_values().contrast);
        contrast_of(reported, &self.get_color_values())
    }
}

/// The contrast of a reported one and the colour values: forced colors where none is reported
/// while the colour values ask for high contrast.
fn contrast_of(reported: PlatformContrast, color_values: &PlatformColorValues) -> PlatformContrast {
    match reported {
        PlatformContrast::Normal if color_values.contrast_preference() == ColorContrastPreference::High => {
            PlatformContrast::ForcedColors
        }
        contrast => contrast,
    }
}

/// The accessibility settings of the system that change how FerroUI draws text and scroll bars
/// ([`IPlatformAccessibilitySettings::get_accessibility_values`]). A FerroUI addition (#1829,
/// #1832).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlatformAccessibilityValues {
    /// The text scale factor the user chose in the system settings (WinUI's
    /// `UISettings.TextScaleFactor`): 1 for the normal text size, more for larger text (1 to
    /// 2.25 on Windows, the font scale on Android, the scale of the body style of the Dynamic
    /// Type size on iOS).
    ///
    /// Text is scaled with [`IPlatformAccessibilitySettings::text_scale`], not with this factor:
    /// the factor says whether text is scaled at all (text at a factor of 1 is drawn at its size,
    /// with no call to `text_scale`) and is what an application shows or compares.
    pub text_scale_factor: f64,
    /// Whether the user asks for bold text in the system settings (iOS and macOS "bold text",
    /// Android's font weight adjustment): FerroUI then draws text one weight heavier where text
    /// scaling is enabled (`IsTextScaleFactorEnabled`).
    pub bold_text_enabled: bool,
    /// The contrast the platform reports: more contrast, or forced colors. `Normal` where the
    /// platform reports no contrast setting of its own; `contrast` of `dyn IPlatformSettings`
    /// then derives forced colors from the colour values.
    pub contrast: PlatformContrast,
    /// Whether scroll bars hide while the user does not use them, as the system settings ask
    /// (WinUI's `UISettings.AutoHideScrollBars`): `false` when the user asks for scroll bars
    /// that are always shown ("Always show scrollbars" on Windows, "Show scroll bars: Always",
    /// the legacy scroller style, on macOS). With `false`, scroll bars that would hide
    /// (`ScrollBar.AllowAutoHide`) stay expanded as with `ScrollViewer.AllowAutoHide="False"`,
    /// as WinUI's `ScrollViewer` keeps its indicators expanded in the mouse mode.
    pub auto_hide_scroll_bars: bool,
}

impl PlatformAccessibilityValues {
    /// The values of a platform that reports none of the settings: a text scale factor of 1, no
    /// bold text, no contrast setting of its own, scroll bars that hide.
    pub const DEFAULT: Self = Self {
        text_scale_factor: 1.0,
        bold_text_enabled: false,
        contrast: PlatformContrast::Normal,
        auto_hide_scroll_bars: true,
    };
}

impl Default for PlatformAccessibilityValues {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// WinUI's text scale curve (`TextFormatting::GetScaledFontSize`, microsoft-ui-xaml commit
/// `7e4b0c2096be402f51cc8f7d203ebf67cff183d0`; MIT, Copyright (c) Microsoft Corporation, see
/// NOTICE.md): the size text of `font_size` is drawn with at `text_scale_factor`.
///
/// Small text grows more than large text: the size grows by `max(18 - e ln s, 0)` times the
/// factor above 1, from a size of at least 1, and text from about 750 pixels up keeps its size.
/// A factor of 1, or a size of 0 or less, gives the size back. The default of
/// [`IPlatformAccessibilitySettings::text_scale`].
pub fn scaled_font_size(font_size: f64, text_scale_factor: f64) -> f64 {
    if text_scale_factor == 1.0 || font_size <= 0.0 {
        return font_size;
    }
    // Below 1 the curve grows without bound towards 0; WinUI scales such text as text of 1.
    let input = font_size.max(1.0);
    input + (-std::f64::consts::E * input.ln() + 18.0).max(0.0) * (text_scale_factor - 1.0)
}
