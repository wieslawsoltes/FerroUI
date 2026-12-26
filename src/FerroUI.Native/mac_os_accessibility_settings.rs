//! The accessibility settings of macOS (`IPlatformAccessibilitySettings`, #1832): "increase
//! contrast" and the scroller style ("Show scroll bars"), which the scroll bars follow. macOS has
//! no system text size for applications and no bold text setting, so the text scale factor stays 1.
//!
//! Registered by `register_accessibility_settings`, which `with_accessibility_settings` (and
//! `with_text_scaling`, which includes it) of the builder extension of `ferroui-desktop` calls once
//! the platform is set up: nothing else names this module, so an application that makes neither
//! call links none of it. The settings are read
//! from AppKit through the Objective-C runtime (`NSWorkspace`, `NSScroller`), so the native
//! library, which every application links whole, carries nothing for them.

use ferroui_windowing_contracts::input::platform::PlatformHotkeyConfiguration;
use ferroui_windowing_contracts::input::PointerType;
use ferroui_windowing_contracts::platform::{
    ColorContrastPreference, IPlatformAccessibilitySettings, IPlatformSettings, PlatformAccessibilityValues,
    PlatformColorValues, PlatformContrast,
};
use ferroui_platform_core::{Disposable, IDisposable};
use ferroui_platform_core::utilities::HandlerList;
use ferroui_geometry::{Size};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::msg_send;
use std::cell::RefCell;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::Duration;

/// `NSScrollerStyleOverlay`: scrollers that hide while they are not used.
const NS_SCROLLER_STYLE_OVERLAY: isize = 1;

#[link(name = "AppKit", kind = "framework")]
extern "C" {
    /// Posted when the preferred scroller style changes ("Show scroll bars", or the pointing
    /// devices connected while it is "Automatically based on mouse or trackpad").
    static NSPreferredScrollerStyleDidChangeNotification: *const AnyObject;
}

/// Registers the accessibility settings of macOS as the `IPlatformAccessibilitySettings` service,
/// over the platform settings already registered; nothing without them. Called once the platform
/// is set up, by `with_accessibility_settings` of the builder extension of `ferroui-desktop`.
pub fn register_accessibility_settings() {
    let Some(platform) = FerroLocator::current().get_service::<dyn IPlatformSettings>() else { return };
    let settings: Rc<dyn IPlatformAccessibilitySettings> = MacAccessibilitySettings::new(platform);
    FerroLocator::current_mutable().bind::<dyn IPlatformAccessibilitySettings>().to_constant(settings);
}

/// The accessibility settings of macOS over the platform settings, whose members it forwards.
struct MacAccessibilitySettings {
    platform: Rc<dyn IPlatformSettings>,
    /// The handlers of `accessibility_settings_changed` that also hear the scroller style.
    scroller_style_changed: Rc<HandlerList<dyn Fn()>>,
    /// The observer of `NSPreferredScrollerStyleDidChangeNotification`.
    observer: RefCell<Option<Retained<AnyObject>>>,
}

impl MacAccessibilitySettings {
    fn new(platform: Rc<dyn IPlatformSettings>) -> Rc<Self> {
        let settings = Rc::new(Self {
            platform,
            scroller_style_changed: Rc::new(HandlerList::new()),
            observer: RefCell::new(None),
        });
        settings.observe_scroller_style();
        settings
    }

    /// Raises the scroller style handlers on each change of the style, on the main thread.
    fn observe_scroller_style(&self) {
        let handlers = self.scroller_style_changed.clone();
        let block = RcBlock::new(move |_notification: NonNull<AnyObject>| {
            for (_, handler) in handlers.snapshot().iter() {
                handler();
            }
        });
        let (Some(center), Some(queue)) = (AnyClass::get(c"NSNotificationCenter"), AnyClass::get(c"NSOperationQueue"))
        else {
            return;
        };
        // SAFETY: class methods of Foundation that answer shared objects; the notification name
        // is a constant of AppKit; the block is of the type the method takes and is copied by it.
        let observer: Option<Retained<AnyObject>> = unsafe {
            let center: *mut AnyObject = msg_send![center, defaultCenter];
            let queue: *mut AnyObject = msg_send![queue, mainQueue];
            msg_send![
                center,
                addObserverForName: NSPreferredScrollerStyleDidChangeNotification,
                object: std::ptr::null::<AnyObject>(),
                queue: queue,
                usingBlock: &*block
            ]
        };
        *self.observer.borrow_mut() = observer;
    }

    /// Whether the user asks for more contrast ("Increase contrast" of the display settings).
    fn increase_contrast() -> bool {
        let Some(workspace) = AnyClass::get(c"NSWorkspace") else { return false };
        // SAFETY: class and instance methods of AppKit without arguments.
        unsafe {
            let workspace: *mut AnyObject = msg_send![workspace, sharedWorkspace];
            if workspace.is_null() {
                return false;
            }
            let increase: Bool = msg_send![workspace, accessibilityDisplayShouldIncreaseContrast];
            increase.as_bool()
        }
    }

    /// Whether scrollers hide while they are not used (the overlay style).
    fn overlay_scrollers() -> bool {
        let Some(scroller) = AnyClass::get(c"NSScroller") else { return true };
        // SAFETY: a class method of AppKit without arguments that answers an `NSInteger`.
        let style: isize = unsafe { msg_send![scroller, preferredScrollerStyle] };
        style == NS_SCROLLER_STYLE_OVERLAY
    }
}

impl Drop for MacAccessibilitySettings {
    fn drop(&mut self) {
        let (Some(observer), Some(center)) = (self.observer.get_mut().take(), AnyClass::get(c"NSNotificationCenter"))
        else {
            return;
        };
        // SAFETY: the observer the center gave.
        unsafe {
            let center: *mut AnyObject = msg_send![center, defaultCenter];
            let _: () = msg_send![center, removeObserver: &*observer];
        }
    }
}

/// The contrast of macOS: "increase contrast" is more contrast; a high contrast appearance of the
/// application, which the colour values report as a high contrast preference, is forced colours.
fn contrast_of(increase_contrast: bool, color_values: &PlatformColorValues) -> PlatformContrast {
    if increase_contrast {
        PlatformContrast::More
    } else if color_values.contrast_preference() == ColorContrastPreference::High {
        PlatformContrast::ForcedColors
    } else {
        PlatformContrast::Normal
    }
}

impl IPlatformAccessibilitySettings for MacAccessibilitySettings {
    /// "Increase contrast" is more contrast; a high contrast appearance of the application is
    /// forced colours (the colour values keep reporting both as high contrast, #560). The overlay
    /// scrollers of macOS hide while they are not used; the legacy ones are always shown. Both are
    /// read when the values are read. macOS reports no text scale factor or bold text.
    fn get_accessibility_values(&self) -> PlatformAccessibilityValues {
        PlatformAccessibilityValues {
            contrast: contrast_of(Self::increase_contrast(), &self.platform.get_color_values()),
            auto_hide_scroll_bars: Self::overlay_scrollers(),
            ..PlatformAccessibilityValues::DEFAULT
        }
    }
}

impl IPlatformSettings for MacAccessibilitySettings {
    fn get_tap_size(&self, type_: PointerType) -> Size {
        self.platform.get_tap_size(type_)
    }

    fn get_double_tap_size(&self, type_: PointerType) -> Size {
        self.platform.get_double_tap_size(type_)
    }

    fn get_double_tap_time(&self, type_: PointerType) -> Duration {
        self.platform.get_double_tap_time(type_)
    }

    fn hold_wait_duration(&self) -> Duration {
        self.platform.hold_wait_duration()
    }

    fn hotkey_configuration(&self) -> Rc<PlatformHotkeyConfiguration> {
        self.platform.hotkey_configuration()
    }

    fn preferred_application_language(&self) -> String {
        self.platform.preferred_application_language()
    }

    fn animations_enabled(&self) -> bool {
        self.platform.animations_enabled()
    }

    fn transparency_enabled(&self) -> bool {
        self.platform.transparency_enabled()
    }

    /// The accessibility changes of the platform settings (motion, transparency, contrast), and
    /// the changes of the scroller style.
    fn accessibility_settings_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let platform = self.platform.accessibility_settings_changed(handler.clone());
        let token = self.scroller_style_changed.add(handler);
        let handlers = self.scroller_style_changed.clone();
        Disposable::create(move || {
            platform.dispose();
            handlers.remove(token);
        })
    }

    fn get_color_values(&self) -> PlatformColorValues {
        self.platform.get_color_values()
    }

    fn color_values_changed(&self, handler: Rc<dyn Fn(&PlatformColorValues)>) -> Rc<dyn IDisposable> {
        self.platform.color_values_changed(handler)
    }

    fn preferred_application_language_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.platform.preferred_application_language_changed(handler)
    }

    fn energy_saver_enabled(&self) -> bool {
        self.platform.energy_saver_enabled()
    }

    fn energy_saver_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.platform.energy_saver_changed(handler)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn increase_contrast_is_more_contrast_and_a_high_contrast_appearance_forced_colours() {
        let normal = PlatformColorValues::new();
        let high = PlatformColorValues::new().with_contrast_preference(ColorContrastPreference::High);
        assert_eq!(contrast_of(false, &normal), PlatformContrast::Normal);
        assert_eq!(contrast_of(false, &high), PlatformContrast::ForcedColors);
        // Increase contrast also reports a high contrast preference in the colour values (#560).
        assert_eq!(contrast_of(true, &high), PlatformContrast::More);
        assert_eq!(contrast_of(true, &normal), PlatformContrast::More);
    }
}
