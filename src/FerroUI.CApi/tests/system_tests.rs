//! Screens, windows and system information (#2076): the checks of every call without a window, and
//! the system settings read through the platform settings of the framework.

use super::support::*;
use crate::*;
use ferroui_base::platform::{DefaultPlatformSettings, IPlatformSettings};
use ferroui_base::{FerroLocator, LocatorExtensions};
use std::rc::Rc;

unsafe extern "C" fn ignore(_token: i64, _sender: FerroHandle, _arg: i64) -> i64 {
    0
}

#[test]
fn window_and_screen_calls_need_a_window() {
    ui(|| {
        let button = create("Button");
        let (mut x, mut y, mut width, mut height) = (0i64, 0i64, 0i64, 0i64);
        let (mut w, mut h) = (0.0, 0.0);
        // SAFETY: pointers to locals.
        unsafe {
            assert_eq!(ferro_window_position(button, &mut x, &mut y), FERRO_TYPE_MISMATCH);
            assert_eq!(ferro_window_position(button, std::ptr::null_mut(), &mut y), FERRO_NULL_POINTER);
            assert_eq!(ferro_window_client_size(button, &mut w, &mut h, std::ptr::null_mut()), FERRO_INVALID_STATE);
            assert_eq!(
                ferro_screen_rect(button, 0, FERRO_SCREEN_BOUNDS, &mut x, &mut y, &mut width, &mut height),
                FERRO_INVALID_STATE
            );
            let mut edges = [0.0f64; 4];
            let [left, top, right, bottom] = &mut edges;
            assert_eq!(ferro_window_safe_area(button, left, top, right, bottom), FERRO_INVALID_STATE);
        }
        assert_eq!(ferro_window_set_position(button, 10, 20), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_window_set_position(button, i64::MAX, 0), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_window_activate(button), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_window_set_title_bar(button, true, 32.0), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_screen_count(button), i64::from(FERRO_INVALID_STATE));
        assert_eq!(ferro_screen_primary(button), i64::from(FERRO_INVALID_STATE));
        assert_eq!(ferro_screen_of(button), i64::from(FERRO_INVALID_STATE));
        assert!(ferro_screen_scaling(button, 0).is_nan());
        assert_eq!(ferro_screens_on_changed(button, Some(ignore), 0), i64::from(FERRO_INVALID_STATE));
        assert_eq!(ferro_window_on_event(button, Some(ignore), 0), i64::from(FERRO_INVALID_STATE));
        assert_eq!(ferro_window_on_closing(button, Some(ignore), 0), i64::from(FERRO_TYPE_MISMATCH));
        assert_eq!(ferro_window_on_closing(button, None, 0), i64::from(FERRO_NULL_POINTER));
        assert_eq!(ferro_release(button), FERRO_OK);
    });
}

#[test]
fn system_settings_are_read_and_watched() {
    ui(|| {
        if FerroLocator::current().get_service::<dyn IPlatformSettings>().is_none() {
            let settings: Rc<dyn IPlatformSettings> = Rc::new(DefaultPlatformSettings::new());
            FerroLocator::current_mutable().bind::<dyn IPlatformSettings>().to_constant(settings);
        }
        for setting in [
            FERRO_SETTING_DARK_MODE,
            FERRO_SETTING_HIGH_CONTRAST,
            FERRO_SETTING_REDUCED_MOTION,
            FERRO_SETTING_TRANSPARENCY,
            FERRO_SETTING_ENERGY_SAVER,
        ] {
            let value = ferro_system_setting(setting);
            assert!(value == 0 || value == 1, "setting {setting}: {value} ({})", last_error());
        }
        let accent = ferro_system_setting(FERRO_SETTING_ACCENT_COLOR);
        assert!(accent > 0 && accent <= 0xFFFF_FFFF, "{accent:#x}");
        assert_eq!(ferro_system_setting(99), i64::from(FERRO_INVALID_ARGUMENT));
        let subscription = ferro_system_on_changed(Some(ignore), 0);
        assert!(subscription > 0, "{}", last_error());
        assert_eq!(ferro_unsubscribe(subscription), FERRO_OK);
        assert_eq!(ferro_system_on_changed(None, 0), i64::from(FERRO_NULL_POINTER));
    });
    // Another thread: the thread rule.
    assert_eq!(ferro_system_setting(FERRO_SETTING_DARK_MODE), i64::from(FERRO_WRONG_THREAD));
}
