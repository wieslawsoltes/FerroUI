//! The scroll bar setting of the system (#1832), with a fake platform settings implementation.

use super::*;
use crate::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use crate::{Control, Window};
use ferroui_base::input::platform::PlatformHotkeyConfiguration;
use ferroui_base::input::PointerType;
use ferroui_base::platform::{DefaultPlatformSettings, PlatformColorValues};
use ferroui_base::reactive::IDisposable;

/// Platform settings whose scroll bar setting a test sets, raising
/// `auto_hide_scroll_bars_changed` as a platform does.
struct FakeScrollBarSettings {
    base: DefaultPlatformSettings,
    auto_hide: Cell<bool>,
}

impl FakeScrollBarSettings {
    fn new(auto_hide: bool) -> Rc<Self> {
        Rc::new(Self { base: DefaultPlatformSettings::new(), auto_hide: Cell::new(auto_hide) })
    }

    fn set(&self, auto_hide: bool) {
        self.auto_hide.set(auto_hide);
        self.base.on_auto_hide_scroll_bars_changed();
    }
}

impl IPlatformSettings for FakeScrollBarSettings {
    fn get_tap_size(&self, type_: PointerType) -> Size {
        self.base.get_tap_size(type_)
    }
    fn get_double_tap_size(&self, type_: PointerType) -> Size {
        self.base.get_double_tap_size(type_)
    }
    fn get_double_tap_time(&self, type_: PointerType) -> Duration {
        self.base.get_double_tap_time(type_)
    }
    fn hold_wait_duration(&self) -> Duration {
        self.base.hold_wait_duration()
    }
    fn hotkey_configuration(&self) -> Rc<PlatformHotkeyConfiguration> {
        self.base.hotkey_configuration()
    }
    fn preferred_application_language(&self) -> String {
        self.base.preferred_application_language()
    }
    fn get_color_values(&self) -> PlatformColorValues {
        self.base.get_color_values()
    }
    fn color_values_changed(&self, handler: Rc<dyn Fn(&PlatformColorValues)>) -> Rc<dyn IDisposable> {
        self.base.color_values_changed(handler)
    }
    fn preferred_application_language_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.base.preferred_application_language_changed(handler)
    }
    fn auto_hide_scroll_bars(&self) -> bool {
        self.auto_hide.get()
    }
    fn auto_hide_scroll_bars_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.base.auto_hide_scroll_bars_changed(handler)
    }
}

fn start(settings: &Rc<FakeScrollBarSettings>) -> UnitTestApplicationScope {
    UnitTestApplication::start(TestServices::styled_window().with_platform_settings(settings.clone()))
}

fn show(content: Ref<ScrollBar>) -> Ref<Window> {
    let window = Window::new();
    window.set_content(Some(Control::boxed(content)));
    window.show();
    window.update_layout();
    window
}

#[test]
fn scroll_bars_collapse_while_the_platform_hides_them() {
    let settings = FakeScrollBarSettings::new(true);
    let _app = start(&settings);
    let target = ScrollBar::new();
    let _window = show(target.clone());
    assert!(!platform_shows_scroll_bars());
    assert!(target.auto_hides());
    assert!(!target.is_expanded());
}

#[test]
fn scroll_bars_the_platform_always_shows_are_expanded_and_follow_its_changes() {
    let settings = FakeScrollBarSettings::new(false);
    let _app = start(&settings);
    let target = ScrollBar::new();
    let _window = show(target.clone());
    assert!(platform_shows_scroll_bars());
    assert!(!target.auto_hides());
    assert!(target.is_expanded());

    // The user turns the overlay scroll bars back on: the scroll bar collapses (the pointer is
    // not over it).
    settings.set(true);
    assert!(!platform_shows_scroll_bars());
    assert!(!target.is_expanded());

    // And off again.
    settings.set(false);
    assert!(target.is_expanded());

    // `AllowAutoHide="False"` keeps it expanded whatever the platform says.
    target.set_allow_auto_hide(false);
    settings.set(true);
    assert!(target.is_expanded());
}

#[test]
fn every_top_level_follows_a_change_of_the_setting() {
    let settings = FakeScrollBarSettings::new(false);
    let _app = start(&settings);
    let first = ScrollBar::new();
    let second = ScrollBar::new();
    let _first_window = show(first.clone());
    let _second_window = show(second.clone());
    assert!(first.is_expanded());
    assert!(second.is_expanded());

    // The first top level to hear of the change reads it for the thread; the second updates its
    // scroll bar too.
    settings.set(true);
    assert!(!first.is_expanded());
    assert!(!second.is_expanded());
}
