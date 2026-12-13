//! The frame a composition target shows, read back from the renderer that drew it (#2257): what a
//! test of a window on screen compares with a golden image, and what the C ABI writes as a PNG.
//!
//! The frame is never drawn again by another renderer. A target that keeps its frame in a layer
//! (every target whose surface does not keep the previous frame, such as the swapchains of the
//! GPU backends) gives the pixels of that layer, read back from the device that drew them. A target
//! that draws straight onto a surface that keeps its frame has its tree drawn again by the same
//! backend into an offscreen target: on the device when the backend has one, and only then. A
//! backend with a graphics device whose offscreen targets are not on that device cannot be read
//! back, and the capture says so ([`FrameCaptureErrorKind::NotSupported`]).
//!
//! Behind the feature `frame-capture`: an application that does not capture links none of it.

use super::server::ServerCompositionTarget;
use super::{CompositionTarget, ServerJobError, ServerJobTask};
use crate::media::imaging::Bitmap;
use std::sync::Arc;

/// Why a frame could not be captured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrameCaptureErrorKind {
    /// The target has no frame to give yet: it has drawn none, it waits for its surface, it is not
    /// enabled (a minimized window) or it has not drawn its new size yet. A later frame may give
    /// one.
    NotReady,
    /// The backend cannot read its frames back without drawing them on another renderer.
    NotSupported,
}

/// The error of a frame capture ([`CompositionTarget::capture_frame`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameCaptureError {
    kind: FrameCaptureErrorKind,
    message: &'static str,
}

impl FrameCaptureError {
    /// A capture without a frame yet, for `message`; public for the tests of the layers above, which
    /// complete a capture task with it.
    pub const fn not_ready(message: &'static str) -> Self {
        Self { kind: FrameCaptureErrorKind::NotReady, message }
    }

    /// A capture the backend cannot make, for `message`.
    pub const fn not_supported(message: &'static str) -> Self {
        Self { kind: FrameCaptureErrorKind::NotSupported, message }
    }

    /// Why the frame could not be captured.
    pub fn kind(&self) -> FrameCaptureErrorKind {
        self.kind
    }

    /// The error of a failed capture task, if it is one of these.
    pub fn of(error: &ServerJobError) -> Option<&FrameCaptureError> {
        error.downcast_ref::<FrameCaptureError>()
    }
}

impl std::fmt::Display for FrameCaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message)
    }
}

impl std::error::Error for FrameCaptureError {}

impl CompositionTarget {
    /// Captures the frame of the target: a bitmap of its size in device pixels, with the pixels the
    /// renderer drew. The task completes on the thread that renders, after the targets have
    /// rendered the next batch, which carries every change made before the call; its continuations
    /// run on this thread.
    ///
    /// The task is faulted with a [`FrameCaptureError`]: [`NotReady`](FrameCaptureErrorKind::NotReady)
    /// when the target has no frame for that batch (the caller may ask again for a later one), and
    /// [`NotSupported`](FrameCaptureErrorKind::NotSupported) when the backend cannot read its frames
    /// back.
    pub fn capture_frame(&self) -> ServerJobTask<Bitmap> {
        if self.is_disposed() {
            return ServerJobTask::from_exception(Arc::new(FrameCaptureError::not_ready("the target is disposed")));
        }
        let server = self.server();
        self.compositor().invoke_server_job_async(
            move |compositor| {
                let Some(target) = compositor.get::<ServerCompositionTarget>(server) else {
                    let error: ServerJobError = Arc::new(FrameCaptureError::not_ready("the target no longer exists"));
                    return Err(error);
                };
                match target.capture_frame(compositor) {
                    Ok(frame) => Ok(Bitmap::from_impl(frame)),
                    Err(error) => Err(Arc::new(error)),
                }
            },
            true,
        )
    }
}
