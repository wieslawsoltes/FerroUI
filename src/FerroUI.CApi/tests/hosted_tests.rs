//! The host-driven mode (#1490): the loop of the UI thread pumped by a host
//! (`ferro_app_init_hosted`, `ferro_app_pump`, `ferro_app_next_wake`, `ferro_app_set_wake`).
//!
//! The tests that set the mode up run without the desktop platform, where the hosted loop is the
//! managed loop of the framework (`FERRO_LOOP_PUMPED`): the platform of the system wants the main
//! thread on macOS, and the UI thread of the tests is another one. The mode is set up once per
//! process; every test that needs it asks for it, and the first one sets it up.

use super::support::*;
use crate::*;

#[test]
fn unknown_flags_are_refused_before_anything_is_set_up() {
    assert_eq!(ferro_app_init_hosted(1 << 3), FERRO_INVALID_ARGUMENT);
    assert_eq!(ferro_app_init_hosted(-1), FERRO_INVALID_ARGUMENT);
}

#[test]
fn browser_hosted_flags_decode_accessibility_and_webgl_options() {
    assert_eq!(crate::hosted::browser_options_from_flags(0), (false, true));
    assert_eq!(
        crate::hosted::browser_options_from_flags(FERRO_HOSTED_ACCESSIBILITY_ENABLED),
        (true, true)
    );
    assert_eq!(
        crate::hosted::browser_options_from_flags(FERRO_HOSTED_ALLOW_SOFTWARE_WEBGL),
        (false, false)
    );
    assert_eq!(
        crate::hosted::browser_options_from_flags(
            FERRO_HOSTED_GLIB | FERRO_HOSTED_ACCESSIBILITY_ENABLED | FERRO_HOSTED_ALLOW_SOFTWARE_WEBGL
        ),
        (true, false)
    );
}

#[test]
fn view_functions_check_the_handle_and_the_pointers() {
    ui(|| {
        assert_eq!(ferro_view_set_bounds(0, 0.0, 0.0, 10.0, 10.0), FERRO_BAD_HANDLE);
        assert_eq!(ferro_view_close(0), FERRO_BAD_HANDLE);
        let panel = create("StackPanel");
        // SAFETY: a NULL pointer, which the function checks first.
        assert_eq!(unsafe { ferro_view_native_handle(panel, std::ptr::null_mut()) }, FERRO_NULL_POINTER);
        let mut native = std::ptr::null_mut();
        // SAFETY: a pointer to a local pointer.
        assert_eq!(unsafe { ferro_view_native_handle(panel, &mut native) }, FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_view_set_bounds(panel, 0.0, 0.0, f64::NAN, 1.0), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_view_set_bounds(panel, 0.0, 0.0, -1.0, 1.0), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_view_set_bounds(panel, 0.0, 0.0, 1.0, 1.0), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_view_close(panel), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_release(panel), FERRO_OK);
    });
}

/// The mode over the managed loop of the framework (a build without a platform).
#[cfg(not(feature = "desktop-base"))]
mod pumped {
    use super::super::support::*;
    use crate::*;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::time::{Duration, Instant};

    /// Sets the mode up on the UI thread of the tests, once.
    fn hosted() {
        ui(|| {
            let code = ferro_app_init_hosted(0);
            assert!(code == FERRO_OK || code == FERRO_INVALID_STATE, "ferro_app_init_hosted: {code} {}", last_error());
            assert_eq!(ferro_app_loop_kind(), FERRO_LOOP_PUMPED);
        });
    }

    static WAKES: AtomicI64 = AtomicI64::new(0);

    unsafe extern "C" fn wake(token: i64) {
        WAKES.fetch_add(token, Ordering::SeqCst);
    }

    static RAN: AtomicI64 = AtomicI64::new(0);

    unsafe extern "C" fn work(token: i64) -> i64 {
        assert!(ferro_is_ui_thread());
        RAN.fetch_add(token, Ordering::SeqCst);
        0
    }

    #[test]
    fn the_mode_is_set_up_once_and_on_the_ui_thread() {
        hosted();
        ui(|| {
            assert_eq!(ferro_app_init_hosted(0), FERRO_INVALID_STATE);
            // A loop of the framework's own without a descriptor.
            assert_eq!(ferro_app_wait_handle(), i64::from(FERRO_NOT_SUPPORTED));
            // Without a platform there are no views.
            // SAFETY: a detached view takes no parent.
            assert_eq!(unsafe { ferro_view_create(std::ptr::null_mut(), FERRO_VIEW_DETACHED) }, 0);
            assert_eq!(ferro_last_error_code(), FERRO_NOT_SUPPORTED);
            // SAFETY: a NULL parent, which the function checks first.
            assert_eq!(unsafe { ferro_view_create(std::ptr::null_mut(), FERRO_VIEW_HWND) }, 0);
            assert_eq!(ferro_last_error_code(), FERRO_NULL_POINTER);
        });
        let codes = std::thread::spawn(|| {
            (ferro_app_init_hosted(0), ferro_app_pump(0), ferro_app_next_wake(), ferro_app_set_wake(None, 0))
        })
        .join()
        .unwrap();
        assert_eq!(codes.0, FERRO_WRONG_THREAD);
        assert_eq!(codes.1, FERRO_WRONG_THREAD);
        assert_eq!(codes.2, i64::from(FERRO_WRONG_THREAD));
        assert_eq!(codes.3, FERRO_WRONG_THREAD);
    }

    #[test]
    fn work_posted_from_another_thread_wakes_the_host_and_runs_in_a_pump() {
        hosted();
        // No other test posts from another thread meanwhile: its post would leave the queue signaled,
        // and this test's post would then call no wake.
        let _posts = cross_thread_posts();
        // All of it inside one job of the UI thread the tests share: another test that runs the jobs
        // of that thread (`ferro_run_jobs`) would otherwise run the posted work before this test's
        // pump. The work is still posted from another thread, which the UI thread waits for.
        ui(|| {
            // The work that earlier jobs of the UI thread left queued runs first, so the queue is not
            // signaled when this test posts.
            assert_eq!(ferro_app_pump(0), FERRO_OK, "{}", last_error());
            assert_eq!(ferro_app_set_wake(Some(wake), 1), FERRO_OK);
            let before = WAKES.load(Ordering::SeqCst);
            std::thread::spawn(|| assert_eq!(ferro_post(Some(work), 100), FERRO_OK)).join().unwrap();
            assert!(WAKES.load(Ordering::SeqCst) > before, "the wake callback was called on the posting thread");
            assert_eq!(ferro_app_next_wake(), 0, "posted work is ready");
            let ran = RAN.load(Ordering::SeqCst);
            assert_eq!(ferro_app_pump(0), FERRO_OK, "{}", last_error());
            assert_eq!(RAN.load(Ordering::SeqCst), ran + 100, "the pump ran the posted work");
            assert_eq!(ferro_app_set_wake(None, 0), FERRO_OK);
            let before = WAKES.load(Ordering::SeqCst);
            std::thread::spawn(|| assert_eq!(ferro_post(Some(work), 1), FERRO_OK)).join().unwrap();
            assert_eq!(WAKES.load(Ordering::SeqCst), before, "a removed wake callback is not called");
            assert_eq!(ferro_app_pump(0), FERRO_OK);
        });
    }

    static TICKS: AtomicI64 = AtomicI64::new(0);

    unsafe extern "C" fn tick(_token: i64, _elapsed: i64) -> i64 {
        TICKS.fetch_add(1, Ordering::SeqCst);
        // One tick.
        1
    }

    #[test]
    fn a_timer_is_the_next_wake_and_a_pump_waits_for_it() {
        hosted();
        ui(|| {
            TICKS.store(0, Ordering::SeqCst);
            let timer = ferro_timer_start(30, Some(tick), 0);
            assert!(timer > 0, "{}", last_error());
            let next = ferro_app_next_wake();
            assert!((0..=30).contains(&next), "the next wake is the timer: {next}");
            let start = Instant::now();
            while TICKS.load(Ordering::SeqCst) == 0 && start.elapsed() < Duration::from_secs(5) {
                assert_eq!(ferro_app_pump(100), FERRO_OK, "{}", last_error());
            }
            assert_eq!(TICKS.load(Ordering::SeqCst), 1, "the timer ticked in a pump");
            assert!(start.elapsed() >= Duration::from_millis(25), "the timer ticked when it was due");
            // The timer stopped itself after its tick; its entry goes in the next pump.
            assert_eq!(ferro_app_pump(0), FERRO_OK);
        });
    }

    #[test]
    fn an_idle_pump_returns_by_its_timeout() {
        hosted();
        ui(|| {
            let start = Instant::now();
            assert_eq!(ferro_app_pump(20), FERRO_OK);
            assert!(start.elapsed() < Duration::from_secs(2), "the pump returned by its timeout");
        });
    }

    static NESTED: AtomicI64 = AtomicI64::new(0);

    unsafe extern "C" fn pump_inside(_token: i64) -> i64 {
        NESTED.store(i64::from(ferro_app_pump(0)), Ordering::SeqCst);
        0
    }

    #[test]
    fn a_pump_inside_a_pump_is_refused() {
        hosted();
        ui(|| {
            NESTED.store(1, Ordering::SeqCst);
            assert_eq!(ferro_post(Some(pump_inside), 0), FERRO_OK);
            assert_eq!(ferro_app_pump(0), FERRO_OK);
            assert_eq!(NESTED.load(Ordering::SeqCst), i64::from(FERRO_INVALID_STATE));
        });
    }
}
