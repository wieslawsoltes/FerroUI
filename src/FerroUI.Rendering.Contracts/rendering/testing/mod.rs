mod mock_drawing_context_impl;
mod mock_platform_render_interface;

pub use mock_drawing_context_impl::{
    DrawingLog, MockDrawingContextImpl, MockDrawingContextLayerImpl, MockRenderTargetBitmapImpl,
};
pub use mock_platform_render_interface::{
    MockGeometryImpl, MockGlyphRunImpl, MockPlatformRenderInterface, MockPlatformRenderInterfaceContext, MockRegion,
    MockRenderTarget, MockStreamGeometryBuilder, MockStreamGeometryImpl,
};

use crate::rendering::{IRenderLoop, IRenderLoopTask};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// A render loop that never ticks by itself: tests drive frames explicitly.
#[derive(Default)]
pub struct ManualRenderLoop {
    tasks: Mutex<Vec<Arc<dyn IRenderLoopTask>>>,
    runs_in_background: bool,
    frames_out_of_turn: AtomicUsize,
}

impl ManualRenderLoop {
    pub fn new() -> Arc<ManualRenderLoop> {
        Arc::new(ManualRenderLoop::default())
    }

    /// A loop that a test ticks from a thread of its own: it reports that it
    /// runs in the background.
    pub fn background() -> Arc<ManualRenderLoop> {
        Arc::new(ManualRenderLoop { runs_in_background: true, ..ManualRenderLoop::default() })
    }

    /// Runs every registered task once, on the calling thread.
    pub fn tick(&self) {
        let tasks = self.tasks.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for task in tasks {
            task.render();
        }
    }

    /// The number of registered tasks.
    pub fn task_count(&self) -> usize {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// How often a frame out of turn was asked for. The loop does not
    /// render one: whoever ticks it does.
    pub fn frames_requested_out_of_turn(&self) -> usize {
        self.frames_out_of_turn.load(Ordering::SeqCst)
    }
}

impl IRenderLoop for ManualRenderLoop {
    fn add(&self, i: Arc<dyn IRenderLoopTask>) {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner()).push(i);
    }

    fn remove(&self, i: &Arc<dyn IRenderLoopTask>) {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner()).retain(|t| !Arc::ptr_eq(t, i));
    }

    fn runs_in_background(&self) -> bool {
        self.runs_in_background
    }

    fn wakeup(&self) {}

    fn request_frame_out_of_turn(&self) {
        self.frames_out_of_turn.fetch_add(1, Ordering::SeqCst);
    }
}

