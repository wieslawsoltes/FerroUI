//! The capture of a shown window on the platform of the operating system (#2257, the area
//! `capture`, docs/c-abi.md, section 37.11): `ferro_window_capture_png` asks the composition target of
//! the window for the frame it draws next (`CompositionTarget::capture_frame`, the feature
//! `frame-capture` of `ferroui-base`), waits for it in a `DispatcherFrame` inside the call, and writes
//! it as a PNG.
//!
//! The frame is read back from the renderer that drew it: the layer of the target, on the GPU of a
//! GPU backend. Nothing is drawn again by another renderer, and a backend that cannot read its frames
//! back is `FERRO_NOT_SUPPORTED`, never a capture drawn on the CPU.

use crate::error::{Error, Result};
use crate::{FERRO_ERROR, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NOT_SUPPORTED};
use ferroui_base::media::imaging::{Bitmap, PngBitmapEncoderOptions};
use ferroui_base::rendering::composition::{
    CompositingRenderer, FrameCaptureError, FrameCaptureErrorKind, FrameComparison, ServerJobTask,
};
use ferroui_base::threading::{Dispatcher, DispatcherFrame, DispatcherPriority, DispatcherTimer};
use ferroui_base::Ref;
use ferroui_controls::Window;
use std::time::{Duration, Instant};

/// How long the call waits for a frame.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(10);

/// Writes the frame of the shown window `window` to the file at `path` as a PNG, read back from the
/// renderer that drew it. UI thread.
pub(crate) fn capture_shown(window: &Ref<Window>, path: &str) -> Result<()> {
    if !window.is_visible() {
        return Err(Error::new(FERRO_INVALID_STATE, "the window is not shown (ferro_show)"));
    }
    let renderer = window.presentation_source().typed_renderer().clone();
    let Some(renderer) = renderer.as_any().downcast_ref::<CompositingRenderer>() else {
        return Err(Error::new(FERRO_NOT_SUPPORTED, "the window does not render through a composition target"));
    };
    let target = renderer.composition_target().clone();
    let dispatcher = Dispatcher::ui_thread();
    if !dispatcher.supports_run_loops() {
        return Err(Error::new(
            FERRO_NOT_SUPPORTED,
            "the loop of this platform cannot run inside a call, so the call cannot wait for the frame",
        ));
    }
    // The layout of the changes made before the call is part of the frame.
    window.update_layout();
    let deadline = Instant::now() + TIMEOUT;
    let frame = frame_of(|| target.capture_frame(), |task, deadline| wait(&dispatcher, task, deadline), deadline)?;
    frame
        .save_to_file(path, &PngBitmapEncoderOptions::default().into())
        .map_err(|error| Error::new(FERRO_ERROR, format!("{path}: {error}")))
}

/// Compares the next rendered frame of the shown window `window` against `reference` on the GPU
/// when supported (skipping full-frame readback on a match), falling back to an in-memory pixel
/// comparison without PNG encoding (#2368). UI thread.
pub(crate) fn compare_shown(
    window: &Ref<Window>,
    reference: &Bitmap,
    tolerance: u8,
    want_diff_image: bool,
) -> Result<FrameComparison> {
    if !window.is_visible() {
        return Err(Error::new(FERRO_INVALID_STATE, "the window is not shown (ferro_show)"));
    }
    let renderer = window.presentation_source().typed_renderer().clone();
    let Some(renderer) = renderer.as_any().downcast_ref::<CompositingRenderer>() else {
        return Err(Error::new(FERRO_NOT_SUPPORTED, "the window does not render through a composition target"));
    };
    let target = renderer.composition_target().clone();
    let dispatcher = Dispatcher::ui_thread();
    if !dispatcher.supports_run_loops() {
        return Err(Error::new(
            FERRO_NOT_SUPPORTED,
            "the loop of this platform cannot run inside a call, so the call cannot wait for the frame",
        ));
    }
    window.update_layout();
    let deadline = Instant::now() + TIMEOUT;
    frame_of(
        || target.compare_frame(reference, tolerance, want_diff_image),
        |task, deadline| wait(&dispatcher, task, deadline),
        deadline,
    )
}

/// The frame of a target: asks for it with `request` (the frame of the next batch) and waits for the
/// answer with `wait`, until `deadline`. A target that has no frame for that batch yet (it waits for
/// its surface, it has not drawn its new size) is asked again for the next one.
pub(crate) fn frame_of<T: Send + 'static>(
    mut request: impl FnMut() -> ServerJobTask<T>,
    wait: impl Fn(&ServerJobTask<T>, Instant),
    deadline: Instant,
) -> Result<T> {
    loop {
        let task = request();
        // A task that fails at once (a target that is gone) gives no later frame either.
        let at_once = task.is_completed();
        wait(&task, deadline);
        let error = match task.take_result() {
            Some(Ok(frame)) => return Ok(frame),
            Some(Err(error)) => error,
            None if Instant::now() < deadline => {
                // The frame of the call ended before the task did: the application is closing.
                return Err(Error::new(FERRO_INVALID_STATE, "the application stopped before the window drew its frame"));
            }
            None => {
                return Err(Error::new(
                    FERRO_ERROR,
                    format!("the renderer did not answer within {} seconds", TIMEOUT.as_secs()),
                ));
            }
        };
        let Some(capture) = FrameCaptureError::of(&error) else {
            return Err(Error::new(FERRO_ERROR, error.to_string()));
        };
        match capture.kind() {
            FrameCaptureErrorKind::NotSupported => {
                return Err(Error::new(FERRO_NOT_SUPPORTED, capture.to_string()));
            }
            FrameCaptureErrorKind::InvalidArgument => {
                return Err(Error::new(FERRO_INVALID_ARGUMENT, capture.to_string()));
            }
            FrameCaptureErrorKind::NotReady if at_once => {
                return Err(Error::new(FERRO_INVALID_STATE, capture.to_string()));
            }
            FrameCaptureErrorKind::NotReady if Instant::now() >= deadline => {
                return Err(Error::new(
                    FERRO_INVALID_STATE,
                    format!("the window drew no frame within {} seconds: {capture}", TIMEOUT.as_secs()),
                ));
            }
            FrameCaptureErrorKind::NotReady => {}
        }
    }
}

/// Runs the loop in a `DispatcherFrame` until `task` completes or `deadline` passes; at once when the
/// task has completed.
fn wait<T: Send + 'static>(dispatcher: &Dispatcher, task: &ServerJobTask<T>, deadline: Instant) {
    if task.is_completed() {
        return;
    }
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return;
    }
    let frame = DispatcherFrame::new();
    let done = frame.clone();
    task.on_completed(move || done.set_continue(false));
    let expired = frame.clone();
    let _timeout =
        DispatcherTimer::run_once(move || expired.set_continue(false), remaining, DispatcherPriority::NORMAL);
    dispatcher.push_frame(&frame);
}
