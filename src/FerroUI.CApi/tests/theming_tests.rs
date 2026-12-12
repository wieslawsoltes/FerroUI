//! Themes, resources and styles at run time (#2075): theme variants of a theme variant root,
//! resources and theme dictionaries read for custom drawing, change notifications, style classes,
//! pseudo-classes and styles added at run time.

use super::support::*;
use crate::*;
use std::ffi::CStr;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;

/// The tests share the counters below: one at a time.
static THEMING_TESTS: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    THEMING_TESTS.lock().unwrap_or_else(|error| error.into_inner())
}

fn set_variant(target: FerroHandle, variant: &str) -> FerroStatus {
    // SAFETY: a pointer and the length of a Rust string.
    unsafe { ferro_theme_set_variant(target, variant.as_ptr().cast(), variant.len() as i64) }
}

fn variant(element: FerroHandle) -> String {
    // SAFETY: never NULL, NUL-terminated.
    unsafe { CStr::from_ptr(ferro_theme_variant(element)) }.to_string_lossy().into_owned()
}

fn set_color(target: FerroHandle, key: &str, argb: i64) -> FerroStatus {
    // SAFETY: a pointer and the length of a Rust string.
    unsafe { ferro_resource_set_color(target, key.as_ptr().cast(), key.len() as i64, argb) }
}

fn find_color(element: FerroHandle, key: &str) -> Result<i64, FerroStatus> {
    let mut argb = 0i64;
    // SAFETY: a Rust string and a pointer to a local.
    match unsafe { ferro_resource_find_color(element, key.as_ptr().cast(), key.len() as i64, &mut argb) } {
        FERRO_OK => Ok(argb),
        code => Err(code),
    }
}

fn add_dictionary(target: FerroHandle, dictionary: FerroHandle, variant: &str) -> FerroStatus {
    // SAFETY: a pointer and the length of a Rust string.
    unsafe { ferro_resources_add_dictionary(target, dictionary, variant.as_ptr().cast(), variant.len() as i64) }
}

fn has_class(element: FerroHandle, name: &str) -> bool {
    // SAFETY: a pointer and the length of a Rust string.
    unsafe { ferro_style_class_has(element, name.as_ptr().cast(), name.len() as i64) }
}

/// A theme variant root with an element in it.
fn scope_with_child() -> (FerroHandle, FerroHandle) {
    let scope = create("ThemeVariantScope");
    let border = create("Border");
    assert_eq!(ferro_add_child(scope, border), FERRO_OK, "{}", last_error());
    (scope, border)
}

#[test]
fn a_theme_variant_root_sets_the_variant_of_what_it_holds() {
    let _serial = serial();
    ui(|| {
        let (scope, border) = scope_with_child();
        assert_eq!(set_variant(scope, "Dark"), FERRO_OK, "{}", last_error());
        assert_eq!(variant(border), "Dark");
        assert_eq!(set_variant(scope, "Light"), FERRO_OK);
        assert_eq!(variant(border), "Light");
        // An object without the property takes no variant.
        let brush = create("SolidColorBrush");
        assert_eq!(set_variant(brush, "Dark"), FERRO_NOT_FOUND);
        assert_eq!(ferro_release(brush), FERRO_OK);
        assert_eq!(set_variant(scope, ""), FERRO_INVALID_ARGUMENT);
        assert_eq!(set_variant(scope, "HighContrast"), FERRO_NOT_SUPPORTED, "no theme with a high contrast variant");
        assert_eq!(set_variant(0, "Dark") == FERRO_OK, ferroui_controls::Application::current().is_some());
        for handle in [border, scope] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

#[test]
fn resources_are_set_and_found_in_the_variant_of_an_element() {
    let _serial = serial();
    ui(|| {
        let (scope, border) = scope_with_child();
        assert_eq!(set_color(scope, "TrackColor", 0xFF11_2233), FERRO_OK, "{}", last_error());
        assert_eq!(find_color(border, "TrackColor"), Ok(0xFF11_2233));
        assert_eq!(find_color(border, "NoSuchKey"), Err(FERRO_NOT_FOUND));
        // SAFETY: NUL-terminated literals.
        assert_eq!(unsafe { ferro_resource_set_f64(scope, c"MeterWidth".as_ptr(), -1, 12.5) }, FERRO_OK);
        let mut width = 0.0;
        // SAFETY: a NUL-terminated literal and a pointer to a local.
        assert_eq!(unsafe { ferro_resource_find_f64(border, c"MeterWidth".as_ptr(), -1, &mut width) }, FERRO_OK);
        assert_eq!(width, 12.5);
        assert_eq!(find_color(border, "MeterWidth"), Err(FERRO_TYPE_MISMATCH));
        // SAFETY: NUL-terminated literals.
        assert_eq!(unsafe { ferro_resource_set_str(scope, c"Label".as_ptr(), -1, c"Gain".as_ptr(), -1) }, FERRO_OK);

        // A brush: its colour, and the object itself.
        let brush = create("SolidColorBrush");
        assert_eq!(set_str(brush, "Color", "#FF00FF00"), FERRO_OK, "{}", last_error());
        // SAFETY: a NUL-terminated literal.
        assert_eq!(unsafe { ferro_resource_set_handle(scope, c"Fill".as_ptr(), -1, brush) }, FERRO_OK);
        assert_eq!(find_color(border, "Fill"), Ok(0xFF00_FF00));
        let mut found = 0;
        // SAFETY: a NUL-terminated literal and a pointer to a local.
        assert_eq!(unsafe { ferro_resource_find_handle(border, c"Fill".as_ptr(), -1, &mut found) }, FERRO_OK);
        assert_eq!(found, brush, "the brush has one handle");
        assert_eq!(ferro_release(found), FERRO_OK);

        // SAFETY: a NUL-terminated literal.
        assert_eq!(unsafe { ferro_resource_remove(scope, c"TrackColor".as_ptr(), -1) }, FERRO_OK);
        assert_eq!(find_color(border, "TrackColor"), Err(FERRO_NOT_FOUND));
        // SAFETY: as above.
        assert_eq!(unsafe { ferro_resource_remove(scope, c"TrackColor".as_ptr(), -1) }, FERRO_NOT_FOUND);
        assert_eq!(set_color(scope, "", 0), FERRO_INVALID_ARGUMENT);
        assert_eq!(set_color(scope, "Bad", -5), FERRO_INVALID_ARGUMENT);
        for handle in [brush, border, scope] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

#[test]
fn merged_and_theme_dictionaries_follow_the_variant() {
    let _serial = serial();
    ui(|| {
        let (scope, border) = scope_with_child();
        let merged = create("ResourceDictionary");
        assert_eq!(set_color(merged, "Shared", 0xFF01_0101), FERRO_OK);
        assert_eq!(add_dictionary(scope, merged, ""), FERRO_OK, "{}", last_error());
        assert_eq!(find_color(border, "Shared"), Ok(0xFF01_0101));

        let light = create("ResourceDictionary");
        let dark = create("ResourceDictionary");
        assert_eq!(set_color(light, "Ink", 0xFF00_0000), FERRO_OK);
        assert_eq!(set_color(dark, "Ink", 0xFFFF_FFFF), FERRO_OK);
        assert_eq!(add_dictionary(scope, light, "Light"), FERRO_OK, "{}", last_error());
        assert_eq!(add_dictionary(scope, dark, "Dark"), FERRO_OK);
        assert_eq!(set_variant(scope, "Dark"), FERRO_OK);
        assert_eq!(find_color(border, "Ink"), Ok(0xFFFF_FFFF));
        assert_eq!(set_variant(scope, "Light"), FERRO_OK);
        assert_eq!(find_color(border, "Ink"), Ok(0xFF00_0000));
        assert_eq!(add_dictionary(scope, dark, "Default"), FERRO_INVALID_ARGUMENT);

        // SAFETY: NULL with a length of 0 is no variant; NUL-terminated literals.
        unsafe {
            assert_eq!(ferro_resources_remove_dictionary(scope, merged, std::ptr::null(), 0), FERRO_OK);
            assert_eq!(ferro_resources_remove_dictionary(scope, merged, std::ptr::null(), 0), FERRO_NOT_FOUND);
            assert_eq!(ferro_resources_remove_dictionary(scope, light, c"Light".as_ptr(), -1), FERRO_OK);
        }
        assert_eq!(find_color(border, "Shared"), Err(FERRO_NOT_FOUND));
        assert_eq!(find_color(border, "Ink"), Err(FERRO_NOT_FOUND));
        assert_eq!(add_dictionary(scope, border, ""), FERRO_TYPE_MISMATCH);
        for handle in [merged, light, dark, border, scope] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

static CHANGES: AtomicI64 = AtomicI64::new(0);
static LAST_ARG: AtomicI64 = AtomicI64::new(0);

unsafe extern "C" fn on_changed(token: i64, sender: FerroHandle, arg: i64) -> i64 {
    assert_eq!(token, 3);
    assert_ne!(sender, 0);
    CHANGES.fetch_add(1, Ordering::SeqCst);
    LAST_ARG.store(arg, Ordering::SeqCst);
    0
}

#[test]
fn custom_drawing_hears_of_variant_and_resource_changes() {
    let _serial = serial();
    ui(|| {
        CHANGES.store(0, Ordering::SeqCst);
        let (scope, border) = scope_with_child();
        let subscription = ferro_theme_on_changed(border, Some(on_changed), 3);
        assert!(subscription > 0, "{}", last_error());
        assert_eq!(set_variant(scope, "Dark"), FERRO_OK);
        assert_eq!(ferro_run_jobs(), FERRO_OK);
        assert!(CHANGES.load(Ordering::SeqCst) >= 1);
        assert!(LAST_ARG.load(Ordering::SeqCst) == 1 || LAST_ARG.load(Ordering::SeqCst) == 2);
        let before = CHANGES.load(Ordering::SeqCst);
        assert_eq!(set_color(scope, "TrackColor", 0xFF12_3456), FERRO_OK);
        assert_eq!(ferro_run_jobs(), FERRO_OK);
        assert!(CHANGES.load(Ordering::SeqCst) > before, "a resource of an ancestor changed");
        assert_eq!(LAST_ARG.load(Ordering::SeqCst), 2);

        assert_eq!(ferro_unsubscribe(subscription), FERRO_OK);
        let after = CHANGES.load(Ordering::SeqCst);
        assert_eq!(set_variant(scope, "Light"), FERRO_OK);
        assert_eq!(set_color(scope, "TrackColor", 0xFF00_0001), FERRO_OK);
        assert_eq!(ferro_run_jobs(), FERRO_OK);
        assert_eq!(CHANGES.load(Ordering::SeqCst), after);
        assert_eq!(ferro_theme_on_changed(border, None, 0), i64::from(FERRO_NULL_POINTER));
        for handle in [border, scope] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

#[test]
fn classes_pseudo_classes_and_styles_change_at_run_time() {
    let _serial = serial();
    ui(|| {
        let border = create("Border");
        // SAFETY: NUL-terminated literals.
        unsafe {
            assert_eq!(ferro_style_class_add(border, c"meter".as_ptr(), -1), FERRO_OK);
            assert!(has_class(border, "meter"));
            assert_eq!(ferro_style_class_remove(border, c"meter".as_ptr(), -1), FERRO_OK);
            assert!(!has_class(border, "meter"));
            assert_eq!(ferro_style_class_remove(border, c"meter".as_ptr(), -1), FERRO_NOT_FOUND);
            assert_eq!(ferro_style_class_add(border, c"two words".as_ptr(), -1), FERRO_INVALID_ARGUMENT);
            assert_eq!(ferro_style_class_add(border, c":pressed".as_ptr(), -1), FERRO_INVALID_ARGUMENT);

            assert_eq!(ferro_pseudo_class_set(border, c":recording".as_ptr(), -1, true), FERRO_OK);
            assert!(has_class(border, ":recording"));
            assert_eq!(ferro_pseudo_class_set(border, c":recording".as_ptr(), -1, false), FERRO_OK);
            assert!(!has_class(border, ":recording"));
            assert_eq!(ferro_pseudo_class_set(border, c"recording".as_ptr(), -1, true), FERRO_INVALID_ARGUMENT);
        }

        let styles = create("Styles");
        assert_eq!(ferro_styles_add(border, styles), FERRO_OK, "{}", last_error());
        assert_eq!(ferro_styles_remove(border, styles), FERRO_OK);
        assert_eq!(ferro_styles_remove(border, styles), FERRO_NOT_FOUND);
        assert_eq!(ferro_styles_add(border, border), FERRO_TYPE_MISMATCH);
        for handle in [styles, border] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}
