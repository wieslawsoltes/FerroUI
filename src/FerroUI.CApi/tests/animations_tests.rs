//! Animations (docs/c-abi.md, section 36; #2078): key frames with easing and timing, runs that are
//! paused, resumed, sought, completed and stopped on the manual clock, transitions, composition
//! animations, and the checks of the calls.

use super::support::*;
use crate::*;
#[cfg(feature = "animations")]
use ferroui_base::animation::IGlobalClock;
#[cfg(feature = "animations")]
use ferroui_base::{FerroLocator, LocatorExtensions};
#[cfg(feature = "animations")]
use std::sync::atomic::{AtomicI64, Ordering};

#[cfg(feature = "animations")]
static COMPLETED: AtomicI64 = AtomicI64::new(0);

#[cfg(feature = "animations")]
unsafe extern "C" fn completed(token: i64, run: i64) -> i64 {
    assert!(run > 0);
    COMPLETED.fetch_add(token, Ordering::Relaxed);
    0
}

#[cfg(feature = "animations")]
fn opacity(object: FerroHandle) -> f64 {
    get_f64(object, "Opacity").expect("an opacity")
}

#[cfg(feature = "animations")]
fn fade(duration: f64) -> FerroHandle {
    let animation = ferro_animation_create(duration);
    assert_ne!(animation, 0, "{}", last_error());
    let property = property_id("Opacity");
    assert_eq!(ferro_animation_key_frame(animation, 0.0, property, 0.0), FERRO_OK);
    assert_eq!(ferro_animation_key_frame(animation, 1.0, property, 1.0), FERRO_OK);
    animation
}

#[test]
#[cfg(feature = "animations")]
fn a_run_follows_the_manual_clock_and_is_paused_sought_and_completed() {
    ui(|| {
        assert_eq!(ferro_animation_clock_manual(true), FERRO_OK);
        let border = create("Border");
        assert_eq!(ferro_set_f64(border, property_id("Opacity"), 0.3), FERRO_OK);
        let animation = fade(1.0);
        // SAFETY: a NUL-terminated literal.
        assert_eq!(unsafe { ferro_animation_set_easing(animation, c"LinearEasing".as_ptr(), -1) }, FERRO_OK);
        assert_eq!(
            ferro_animation_set_timing(animation, 0.0, 1, FERRO_DIRECTION_NORMAL, FERRO_ANIMATION_FILL_FORWARD, 1.0),
            FERRO_OK
        );
        let before = COMPLETED.load(Ordering::Relaxed);
        let run = ferro_animation_start(animation, border, Some(completed), 7);
        assert!(run > 0, "{}", last_error());
        assert_eq!(ferro_animation_clock_advance(0.0), FERRO_OK);
        assert_eq!(ferro_animation_clock_advance(0.5), FERRO_OK);
        assert!((opacity(border) - 0.5).abs() < 1e-6, "{}", opacity(border));
        // Paused, the run stands still.
        assert_eq!(ferro_animation_pause(run), FERRO_OK);
        assert_eq!(ferro_animation_clock_advance(0.25), FERRO_OK);
        assert!((opacity(border) - 0.5).abs() < 1e-6, "{}", opacity(border));
        assert_eq!(ferro_animation_resume(run), FERRO_OK);
        assert_eq!(ferro_animation_clock_advance(0.25), FERRO_OK);
        assert!((opacity(border) - 0.75).abs() < 1e-6, "{}", opacity(border));
        // A seek applies at once.
        assert_eq!(ferro_animation_seek(run, 0.1), FERRO_OK);
        assert!((opacity(border) - 0.1).abs() < 1e-6, "{}", opacity(border));
        assert_eq!(COMPLETED.load(Ordering::Relaxed), before);
        assert_eq!(ferro_animation_clock_advance(1.0), FERRO_OK);
        assert_eq!(COMPLETED.load(Ordering::Relaxed), before + 7, "the completion callback ran");
        assert!((opacity(border) - 1.0).abs() < 1e-6, "the fill keeps the last value: {}", opacity(border));
        assert_eq!(ferro_animation_pause(run), FERRO_NOT_FOUND, "a completed run is gone");
        for handle in [animation, border] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

#[test]
#[cfg(feature = "animations")]
fn a_stopped_run_gives_the_element_its_values_back() {
    ui(|| {
        assert_eq!(ferro_animation_clock_manual(true), FERRO_OK);
        let border = create("Border");
        let animation = fade(1.0);
        // A key frame written as text, converted as `ferro_set_str` converts.
        let width = property_id("Width");
        // SAFETY: NUL-terminated literals.
        unsafe {
            assert_eq!(ferro_animation_key_frame_str(animation, 0.0, width, c"10".as_ptr(), -1), FERRO_OK);
            assert_eq!(ferro_animation_key_frame_str(animation, 1.0, width, c"30".as_ptr(), -1), FERRO_OK);
            assert_eq!(ferro_animation_set_easing(animation, c"0.25,0.1,0.25,1".as_ptr(), -1), FERRO_OK);
        }
        let before = COMPLETED.load(Ordering::Relaxed);
        let run = ferro_animation_start(animation, border, Some(completed), 100);
        assert!(run > 0, "{}", last_error());
        assert_eq!(ferro_animation_clock_advance(0.0), FERRO_OK);
        assert_eq!(ferro_animation_clock_advance(0.5), FERRO_OK);
        let midway = get_f64(border, "Width").expect("a width");
        assert!(midway > 10.0 && midway < 30.0, "{midway}");
        assert_eq!(ferro_animation_stop(run), FERRO_OK);
        assert_eq!(ferro_animation_stop(run), FERRO_NOT_FOUND);
        assert_eq!(opacity(border), 1.0);
        assert!(get_f64(border, "Width").expect("a width").is_nan(), "the width is unset again");
        assert_eq!(ferro_animation_clock_advance(2.0), FERRO_OK);
        assert_eq!(COMPLETED.load(Ordering::Relaxed), before, "a stopped run does not complete");
        for handle in [animation, border] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

#[test]
#[cfg(feature = "animations")]
fn animation_calls_are_checked() {
    ui(|| {
        let border = create("Border");
        assert_eq!(ferro_animation_clock_manual(false), FERRO_OK);
        assert_eq!(ferro_animation_clock_advance(1.0), FERRO_INVALID_STATE);
        assert_eq!(ferro_animation_clock_attach(border, true), FERRO_INVALID_STATE);
        assert_eq!(ferro_animation_clock_attach(0, true), FERRO_INVALID_STATE);
        let animation = fade(1.0);
        // No clock of a platform in the tests, and the manual clock is off.
        assert_eq!(ferro_animation_start(animation, border, None, 0), i64::from(FERRO_NOT_SUPPORTED));
        assert_eq!(ferro_animation_clock_manual(true), FERRO_OK);
        assert_eq!(ferro_animation_clock_attach(border, true), FERRO_OK);
        assert_eq!(ferro_animation_clock_attach(border, false), FERRO_OK);
        // The clock of all elements, which is what it was once the manual one is not: none here.
        let global = || FerroLocator::current().get_service::<dyn IGlobalClock>();
        for _ in 0..2 {
            assert_eq!(ferro_animation_clock_attach(0, true), FERRO_OK);
            assert!(global().is_some());
        }
        for _ in 0..2 {
            assert_eq!(ferro_animation_clock_attach(0, false), FERRO_OK);
            assert!(global().is_none());
        }
        let empty = ferro_animation_create(1.0);
        assert_eq!(ferro_animation_start(empty, border, None, 0), i64::from(FERRO_INVALID_STATE));
        assert_eq!(ferro_animation_create(-1.0), 0);
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_animation_key_frame(animation, 1.5, property_id("Opacity"), 0.0), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_animation_set_timing(animation, 0.0, 1, 9, 0, 1.0), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_animation_set_timing(animation, 0.0, -1, 0, 0, 1.0), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_animation_set_timing(animation, 0.0, 1, 0, 0, 0.0), FERRO_INVALID_ARGUMENT);
        // SAFETY: a NUL-terminated literal.
        assert_eq!(unsafe { ferro_animation_set_easing(animation, c"NoSuchEasing".as_ptr(), -1) }, FERRO_INVALID_ARGUMENT);
        let row = create("RowDefinition");
        assert_eq!(ferro_animation_start(animation, row, None, 0), i64::from(FERRO_TYPE_MISMATCH));
        assert_eq!(ferro_animation_pause(0), FERRO_NOT_FOUND);
        assert_eq!(ferro_animation_seek(-3, 0.0), FERRO_NOT_FOUND);

        for handle in [animation, empty, row, border] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

#[test]
#[cfg(feature = "transitions")]
fn transition_calls_are_checked() {
    ui(|| {
        let border = create("Border");
        // Transitions: a number has one, a text has none.
        // SAFETY: a NUL-terminated literal.
        unsafe {
            assert_eq!(ferro_transition_add(border, property_id("Opacity"), 0.2, 0.0, c"CubicEaseOut".as_ptr(), -1), FERRO_OK);
            assert_eq!(ferro_transition_add(border, property_id("Width"), 0.2, 0.1, std::ptr::null(), 0), FERRO_OK);
            assert_eq!(ferro_transition_add(border, property_id("Name"), 0.2, 0.0, std::ptr::null(), 0), FERRO_NOT_SUPPORTED);
        }
        assert_eq!(ferro_transition_clear(border), FERRO_OK);

        assert_eq!(ferro_release(border), FERRO_OK);
    });
}

#[test]
#[cfg(feature = "composition-animations")]
fn composition_calls_are_checked() {
    ui(|| {
        let border = create("Border");
        // Composition: only an element in a shown window has a composition visual.
        let (keys, values) = ([0.0, 1.0], [0.0, 1.0]);
        // SAFETY: NUL-terminated literals and two keys and values.
        unsafe {
            let code = ferro_composition_animate(border, c"Opacity".as_ptr(), -1, keys.as_ptr(), values.as_ptr(), 2, 1.0, 0, std::ptr::null(), 0);
            assert_eq!(code, FERRO_INVALID_STATE);
            let code = ferro_composition_animate(border, c"Opacity".as_ptr(), -1, keys.as_ptr(), values.as_ptr(), 0, 1.0, 0, std::ptr::null(), 0);
            assert_eq!(code, FERRO_INVALID_ARGUMENT);
            assert_eq!(ferro_composition_stop(border, c"Opacity".as_ptr(), -1), FERRO_INVALID_STATE);
        }
        assert_eq!(ferro_release(border), FERRO_OK);
    });
}
