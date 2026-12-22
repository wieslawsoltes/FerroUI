//! The capture of a shown window (#2257, the area `capture`, docs/c-abi.md, section 37.11): the
//! refusals of `ferro_window_capture_png` and how the call waits for the frame of the renderer and
//! maps what it answers. The frame of a window on the GPU is captured by
//! `samples/CApi/capture_window_test.c`, which needs a display.

use super::support::*;
use crate::capture::frame_of;
use crate::*;
use ferroui_base::rendering::composition::{FrameCaptureError, ServerJobError, ServerJobTask};
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn not_ready() -> ServerJobError {
    Arc::new(FrameCaptureError::not_ready("the target has not drawn a frame"))
}

fn not_supported() -> ServerJobError {
    Arc::new(FrameCaptureError::not_supported("this backend cannot read its frame back"))
}

fn later() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

/// The status and message of a failed capture.
fn failure<T: std::fmt::Debug>(result: crate::error::Result<T>) -> (FerroStatus, String) {
    let error = result.expect_err("the capture failed");
    (error.code, error.message.clone().into_owned())
}

#[test]
fn the_call_refuses_bad_handles_paths_and_objects() {
    ui(|| {
        let button = create("Button");
        // SAFETY: NUL-terminated strings and a NULL path, as the ABI takes them.
        unsafe {
            assert_eq!(ferro_window_capture_png(0, c"frame.png".as_ptr(), -1), FERRO_BAD_HANDLE);
            assert_eq!(ferro_window_capture_png(button, std::ptr::null(), -1), FERRO_NULL_POINTER);
            assert_eq!(ferro_window_capture_png(button, c"frame.png".as_ptr(), -1), FERRO_TYPE_MISMATCH);
            assert!(last_error().contains("not a window"), "{}", last_error());
        }
        assert_eq!(ferro_release(button), FERRO_OK);
    });
}

#[test]
fn a_frame_read_back_is_the_result() {
    let asked = Cell::new(0);
    let frame = frame_of(
        || {
            asked.set(asked.get() + 1);
            ServerJobTask::from_result(7)
        },
        |_, _| {},
        later(),
    );
    assert_eq!(frame.expect("the frame"), 7);
    assert_eq!(asked.get(), 1);
}

#[test]
fn a_backend_that_cannot_read_back_is_not_supported() {
    let request = || ServerJobTask::<()>::from_exception(not_supported());
    let (status, message) = failure(frame_of(request, |_, _| {}, later()));
    assert_eq!(status, FERRO_NOT_SUPPORTED);
    assert!(message.contains("cannot read its frame back"), "{message}");
}

#[test]
fn a_target_without_a_frame_is_asked_again_for_the_next_one() {
    // The render thread answers each request in the wait: first without a frame, then with one.
    let answers = RefCell::new(vec![Ok(5), Err(not_ready())]);
    let asked = Cell::new(0);
    let frame = frame_of(
        || {
            asked.set(asked.get() + 1);
            ServerJobTask::pending_for_tests()
        },
        |task, _| task.complete_for_tests(answers.borrow_mut().pop().expect("an answer")),
        later(),
    );
    assert_eq!(frame.expect("the frame of the second batch"), 5);
    assert_eq!(asked.get(), 2);
}

#[test]
fn a_target_that_draws_no_frame_until_the_deadline_is_an_invalid_state() {
    let asked = Cell::new(0);
    let (status, message) = failure(frame_of(
        || {
            asked.set(asked.get() + 1);
            ServerJobTask::<()>::pending_for_tests()
        },
        |task, _| task.complete_for_tests(Err(not_ready())),
        Instant::now(),
    ));
    assert_eq!(status, FERRO_INVALID_STATE);
    assert!(message.contains("drew no frame"), "{message}");
    assert_eq!(asked.get(), 1);
}

#[test]
fn a_target_that_fails_at_once_is_not_asked_again() {
    let asked = Cell::new(0);
    let (status, _) = failure(frame_of(
        || {
            asked.set(asked.get() + 1);
            ServerJobTask::<()>::from_exception(not_ready())
        },
        |_, _| {},
        later(),
    ));
    assert_eq!(status, FERRO_INVALID_STATE);
    assert_eq!(asked.get(), 1);
}

#[test]
fn a_renderer_that_does_not_answer_times_out() {
    let (status, message) = failure(frame_of(ServerJobTask::<()>::pending_for_tests, |_, _| {}, Instant::now()));
    assert_eq!(status, FERRO_ERROR);
    assert!(message.contains("did not answer"), "{message}");
}

#[test]
fn a_wait_that_ends_before_the_answer_and_the_deadline_is_an_invalid_state() {
    // The loop of the call ended early: the application is closing.
    let (status, _) = failure(frame_of(ServerJobTask::<()>::pending_for_tests, |_, _| {}, later()));
    assert_eq!(status, FERRO_INVALID_STATE);
}

#[test]
fn another_error_of_the_job_is_an_error() {
    let error: ServerJobError = Arc::new(std::io::Error::other("the device was lost"));
    let request = || ServerJobTask::<()>::from_exception(error.clone());
    let (status, message) = failure(frame_of(request, |_, _| {}, later()));
    assert_eq!(status, FERRO_ERROR);
    assert!(message.contains("the device was lost"), "{message}");
}
