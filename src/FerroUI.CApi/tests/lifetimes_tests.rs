//! Handle lifetimes for languages with a garbage collector (#2112): releases from any thread, weak
//! handles, wrappers with a destroy function, leak counts.

use super::support::*;
use crate::*;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn a_release_on_the_ui_thread_is_the_release() {
    ui(|| {
        let text = create("TextBlock");
        assert_eq!(ferro_retain(text), FERRO_OK);
        assert_eq!(ferro_release_any(text), FERRO_OK);
        assert_eq!(ferro_release_any(text), FERRO_OK);
        assert_eq!(ferro_release_any(text), FERRO_BAD_HANDLE, "the handle is gone at once");
    });
}

#[test]
fn a_release_from_another_thread_is_given_back_on_the_ui_thread() {
    let _posts = cross_thread_posts();
    let text = ui(|| create("TextBlock"));
    // A finalizer of a collector, on a thread of its own.
    std::thread::spawn(move || {
        assert!(!ferro_is_ui_thread());
        assert_eq!(ferro_release_any(text), FERRO_OK);
        // A handle that is not valid is queued too, and ignored on the UI thread.
        assert_eq!(ferro_release_any(0xDEAD_0000_0001), FERRO_OK);
    })
    .join()
    .expect("the finalizer thread");
    ui(move || {
        // The job posted for the batch may have run already (another test ran the jobs).
        let drained = ferro_release_drain();
        assert!((0..=2).contains(&drained), "{drained}");
        assert_eq!(ferro_release_pending(), 0);
        assert!(object_of(text).is_none(), "given back on the UI thread");
        assert_eq!(ferro_run_jobs(), FERRO_OK);
        assert_eq!(ferro_release_drain(), 0);
    });
}

#[test]
fn the_job_of_a_batch_gives_the_releases_back() {
    let _posts = cross_thread_posts();
    let handles = ui(|| (0..10).map(|_| create("TextBlock")).collect::<Vec<_>>());
    let queued = handles.clone();
    std::thread::spawn(move || {
        for handle in queued {
            assert_eq!(ferro_release_any(handle), FERRO_OK);
        }
    })
    .join()
    .expect("the finalizer thread");
    ui(move || {
        assert_eq!(ferro_run_jobs(), FERRO_OK);
        assert_eq!(ferro_release_pending(), 0);
        assert!(handles.iter().all(|&handle| object_of(handle).is_none()));
    });
}

#[test]
fn a_weak_handle_does_not_keep_its_object() {
    ui(|| {
        let panel = create("StackPanel");
        let text = create("TextBlock");
        assert_eq!(ferro_add_child(panel, text), FERRO_OK);
        let weak = ferro_weak_new(text);
        assert!(weak > 0, "{}", last_error());
        assert_eq!(ferro_weak_get(weak), text, "the handle the object has, with one more reference");
        assert_eq!(ferro_release(text), FERRO_OK);
        assert_eq!(ferro_release(text), FERRO_OK);
        // The panel holds the text block: the weak handle gives it a new handle.
        let again = ferro_weak_get(weak);
        assert_ne!(again, 0, "{}", last_error());
        assert_eq!(ferro_release(again), FERRO_OK);
        // The panel and its child go.
        assert_eq!(ferro_release(panel), FERRO_OK);
        assert_eq!(ferro_weak_get(weak), 0);
        assert_eq!(ferro_last_error_code(), FERRO_NOT_FOUND);
        assert_eq!(ferro_weak_free(weak), FERRO_OK);
        assert_eq!(ferro_weak_free(weak), FERRO_NOT_FOUND, "freed once");
        assert_eq!(ferro_weak_get(weak), 0);
        assert_eq!(ferro_weak_new(0), i64::from(FERRO_BAD_HANDLE));
    });
}

static DESTROYED: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn destroy(data: *mut c_void) {
    DESTROYED.fetch_add(data as usize, Ordering::SeqCst);
}

#[test]
fn a_wrapper_is_found_from_every_handle_and_destroyed_with_its_object() {
    ui(|| {
        DESTROYED.store(0, Ordering::SeqCst);
        let button = create("Button");
        let text = create("TextBlock");
        assert_eq!(ferro_set_handle(button, property_id("Content"), text), FERRO_OK);
        assert!(ferro_wrapper_get(text).is_null(), "no wrapper yet");
        assert_eq!(ferro_wrapper_set(text, std::ptr::without_provenance_mut::<c_void>(1), Some(destroy)), FERRO_OK);
        assert_eq!(ferro_wrapper_set(text, std::ptr::without_provenance_mut::<c_void>(10), Some(destroy)), FERRO_OK);
        assert_eq!(DESTROYED.load(Ordering::SeqCst), 1, "a replaced wrapper is destroyed");
        assert_eq!(ferro_release(text), FERRO_OK);
        // Another handle of the same object finds the same wrapper.
        let content = get_handle(button, "Content").expect("the content");
        assert_eq!(ferro_wrapper_get(content), std::ptr::without_provenance_mut::<c_void>(10));
        assert_eq!(ferro_release(content), FERRO_OK);
        assert_eq!(DESTROYED.load(Ordering::SeqCst), 1, "alive while the button holds it");
        assert_eq!(ferro_release(button), FERRO_OK);
        assert_eq!(DESTROYED.load(Ordering::SeqCst), 11, "destroyed with its object");
        // NULL removes a wrapper; NULL with a destroy function is refused.
        let other = create("TextBlock");
        assert_eq!(ferro_wrapper_set(other, std::ptr::without_provenance_mut::<c_void>(100), Some(destroy)), FERRO_OK);
        assert_eq!(ferro_wrapper_set(other, std::ptr::null_mut(), Some(destroy)), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_wrapper_set(other, std::ptr::null_mut(), None), FERRO_OK);
        assert_eq!(DESTROYED.load(Ordering::SeqCst), 111);
        assert!(ferro_wrapper_get(other).is_null());
        assert_eq!(ferro_release(other), FERRO_OK);
        assert!(ferro_wrapper_get(0).is_null());
        assert_eq!(ferro_last_error_code(), FERRO_BAD_HANDLE);
    });
}

#[test]
fn live_handles_are_counted_by_class() {
    ui(|| {
        let counts = || {
            // SAFETY: NULL arrays with a capacity of 0 ask for the number of classes.
            let classes = unsafe { ferro_handle_counts(0, std::ptr::null_mut(), std::ptr::null_mut()) };
            assert!(classes >= 0);
            let mut types = vec![0i64; classes as usize];
            let mut counts = vec![0i64; classes as usize];
            // SAFETY: arrays of `classes` elements.
            let written = unsafe { ferro_handle_counts(classes, types.as_mut_ptr(), counts.as_mut_ptr()) };
            assert_eq!(written, classes);
            types.into_iter().zip(counts).collect::<std::collections::HashMap<i64, i64>>()
        };
        let before = counts();
        let total = ferro_handle_count();
        let made: Vec<FerroHandle> = (0..3).map(|_| create("Canvas")).collect();
        let after = counts();
        let canvas = type_id("Canvas");
        assert_eq!(after.get(&canvas).copied().unwrap_or(0), before.get(&canvas).copied().unwrap_or(0) + 3);
        assert_eq!(ferro_handle_count(), total + 3);
        for handle in made {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
        // SAFETY: a capacity without arrays is refused.
        assert_eq!(
            unsafe { ferro_handle_counts(1, std::ptr::null_mut(), std::ptr::null_mut()) },
            i64::from(FERRO_NULL_POINTER)
        );
    });
}
