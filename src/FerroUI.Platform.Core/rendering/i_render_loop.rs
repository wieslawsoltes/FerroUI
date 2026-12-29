use std::sync::Arc;
use std::time::Duration;

/// Thread-safe monotonic clock supplied by a render loop to a compositor.
pub type SharedCompositorClock = Arc<dyn Fn() -> Duration + Send + Sync>;

use super::IRenderLoopTask;

/// The application render loop.
///
/// The render loop is responsible for advancing the animation timer and
/// updating the scene graph for visible windows.
pub trait IRenderLoop: Send + Sync {
    /// Adds an update task.
    ///
    /// Registered update tasks will be polled on each tick of the render loop
    /// after the animation timer has been pulsed.
    fn add(&self, i: Arc<dyn IRenderLoopTask>);

    /// Removes an update task.
    fn remove(&self, i: &Arc<dyn IRenderLoopTask>);

    /// Indicates if the rendering is done on a non-UI thread.
    fn runs_in_background(&self) -> bool;

    /// Wakes up the render loop to schedule the next tick.
    /// Thread-safe: can be called from any thread.
    fn wakeup(&self);

    /// Asks for a frame out of turn: a tick as soon as the thread that ticks
    /// can produce one. Not from upstream.
    ///
    /// Called by the thread of a compositor before it blocks until a batch
    /// has been processed or rendered by the render thread, after the batch
    /// was committed (which wakes the loop up). The frame is never rendered
    /// on the calling thread. The default does nothing: the caller then
    /// waits for the next tick of the loop.
    fn request_frame_out_of_turn(&self) {}

    /// An external clock paired with this render loop (for example, a host-driven loop whose
    /// timestamps come from the embedding application, #2260). Not from upstream.
    ///
    /// The default returns `None`, in which case the compositor uses its own monotonic clock.
    fn compositor_clock(&self) -> Option<SharedCompositorClock> {
        None
    }

    /// Adaptive [`FramePacer`](super::FramePacer) driving this render loop, if available.
    fn frame_pacer(&self) -> Option<Arc<super::FramePacer>> {
        None
    }
}
