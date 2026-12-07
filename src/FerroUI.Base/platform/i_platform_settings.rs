use super::{ColorContrastPreference, PlatformColorValues, PlatformContrast};
use crate::input::platform::PlatformHotkeyConfiguration;
use crate::input::PointerType;
use crate::reactive::{Disposable, IDisposable};
use crate::Size;
use std::rc::Rc;
use std::time::Duration;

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

    /// The text scale factor the user chose in the system settings (WinUI's
    /// `UISettings.TextScaleFactor`): 1 for the normal text size, more for larger text (1 to
    /// 2.25 on Windows, the font scale on Android, the scale of the body style of the Dynamic
    /// Type size on iOS).
    ///
    /// Text is scaled with [`text_scale`](Self::text_scale), not with this factor: the factor
    /// says whether text is scaled at all (text at a factor of 1 is drawn at its size, with no
    /// call to `text_scale`) and is what an application shows or compares. A platform that does
    /// not report it answers 1 (the default). Backends query the current value rather than
    /// cache it for the process lifetime. A FerroUI addition (#1829).
    fn text_scale_factor(&self) -> f64 {
        1.0
    }

    /// The size text of `font_size` device-independent pixels is drawn with at the text scale
    /// of the user: a function of the size, so that the curve of the platform is exact
    /// (Android 14 and later scale large text less than small text, iOS scales each text style
    /// on a curve of its own, WinUI scales on the curve of [`scaled_font_size`]).
    ///
    /// Asked only while [`text_scale_factor`](Self::text_scale_factor) is not 1. The default
    /// is WinUI's curve for the reported factor, so a platform that reports only a factor
    /// scales as WinUI does. A FerroUI addition (#1829).
    fn text_scale(&self, font_size: f64) -> f64 {
        scaled_font_size(font_size, self.text_scale_factor())
    }

    /// Raised when the text scale factor, the curve of [`text_scale`](Self::text_scale) or
    /// [`bold_text_enabled`](Self::bold_text_enabled) changes: the settings that change the
    /// size or the weight of text (WinUI's `UISettings.TextScaleFactorChanged`, which FerroUI
    /// also raises for bold text). The callback runs on the UI thread; consumers read the
    /// current values. Disposing the returned handle unsubscribes. The default is an empty
    /// subscription, for platforms that report neither. A FerroUI addition (#1829).
    fn text_scale_changed(&self, _handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }

    /// Whether the user asks for bold text in the system settings (iOS and macOS "bold text",
    /// Android's font weight adjustment): FerroUI then draws text one weight heavier where
    /// text scaling is enabled (`IsTextScaleFactorEnabled`). A change raises
    /// [`text_scale_changed`](Self::text_scale_changed). A platform that does not report it
    /// answers `false` (the default). A FerroUI addition (#1829).
    fn bold_text_enabled(&self) -> bool {
        false
    }

    /// The contrast the user asks for in the system settings: normal, more contrast, or forced
    /// colors. A change raises [`accessibility_settings_changed`](Self::accessibility_settings_changed)
    /// (and [`color_values_changed`](Self::color_values_changed) when the colours change with it).
    ///
    /// The default derives it from the colour values: forced colors while their contrast
    /// preference is [`High`](ColorContrastPreference::High), else normal, so a platform that
    /// reports only a high contrast theme answers as before. A FerroUI addition (#1829).
    fn contrast(&self) -> PlatformContrast {
        match self.get_color_values().contrast_preference() {
            ColorContrastPreference::High => PlatformContrast::ForcedColors,
            ColorContrastPreference::NoPreference => PlatformContrast::Normal,
        }
    }

    /// Whether scroll bars hide while the user does not use them, as the system settings ask
    /// (WinUI's `UISettings.AutoHideScrollBars`): `false` when the user asks for scroll bars
    /// that are always shown ("Always show scrollbars" on Windows, "Show scroll bars: Always",
    /// the legacy scroller style, on macOS). With `false`, scroll bars that would hide
    /// (`ScrollBar.AllowAutoHide`) stay expanded as with `ScrollViewer.AllowAutoHide="False"`,
    /// as WinUI's `ScrollViewer` keeps its indicators expanded in the mouse mode. A change
    /// raises [`auto_hide_scroll_bars_changed`](Self::auto_hide_scroll_bars_changed).
    ///
    /// A platform that does not report it answers `true` (the default): scroll bars hide as
    /// before. Backends query the current value rather than cache it for the process lifetime.
    /// A FerroUI addition (#1832).
    fn auto_hide_scroll_bars(&self) -> bool {
        true
    }

    /// Raised when [`auto_hide_scroll_bars`](Self::auto_hide_scroll_bars) changes (WinUI's
    /// `UISettings.AutoHideScrollBarsChanged`). The callback runs on the UI thread; consumers
    /// read the current value. Disposing the returned handle unsubscribes. The default is an
    /// empty subscription, for platforms that do not report it. A FerroUI addition (#1832).
    fn auto_hide_scroll_bars_changed(&self, _handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }
}

/// WinUI's text scale curve (`TextFormatting::GetScaledFontSize`, microsoft-ui-xaml commit
/// `7e4b0c2096be402f51cc8f7d203ebf67cff183d0`; MIT, Copyright (c) Microsoft Corporation, see
/// NOTICE.md): the size text of `font_size` is drawn with at `text_scale_factor`.
///
/// Small text grows more than large text: the size grows by `max(18 - e ln s, 0)` times the
/// factor above 1, from a size of at least 1, and text from about 750 pixels up keeps its size.
/// A factor of 1, or a size of 0 or less, gives the size back. The default of
/// [`IPlatformSettings::text_scale`].
pub fn scaled_font_size(font_size: f64, text_scale_factor: f64) -> f64 {
    if text_scale_factor == 1.0 || font_size <= 0.0 {
        return font_size;
    }
    // Below 1 the curve grows without bound towards 0; WinUI scales such text as text of 1.
    let input = font_size.max(1.0);
    input + (-std::f64::consts::E * input.ln() + 18.0).max(0.0) * (text_scale_factor - 1.0)
}
