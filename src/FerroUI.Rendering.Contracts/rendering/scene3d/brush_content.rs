//! The content of a visual or drawing brush of a 3D material (#608, step D6 of
//! `docs/porting/media3d.md`, section 3.18): what the render thread renders offscreen into the
//! texture the material samples.

use crate::media::ISceneBrush;
use crate::platform::IDrawingContextImpl;
use crate::{Matrix, Rect};
use std::sync::{Arc, OnceLock};

/// Backend-agnostic recorded 2D scene content that can be replayed on the render thread.
pub trait IScene3DBrushContentImpl: Send + Sync {
    /// The identity of the recorded brush.
    fn id(&self) -> u64;
    /// The generation of the recording.
    fn generation(&self) -> u64;
    /// The bounds of the recorded content.
    fn rect(&self) -> Rect;
    /// Replays the recorded operations into `canvas`.
    fn render(&self, canvas: &mut dyn IDrawingContextImpl, transform: Matrix);
}

type BrushContentRecorder = fn(&dyn ISceneBrush, u64, u64) -> Option<Scene3DBrushContent>;

static RECORDER: OnceLock<BrushContentRecorder> = OnceLock::new();

/// Registers the scene brush recorder implemented by `ferroui-base`.
#[doc(hidden)]
pub fn register_scene3d_brush_content_recorder(recorder: BrushContentRecorder) {
    let _ = RECORDER.set(recorder);
}

/// The recorded content of a visual or drawing brush, shared with the render thread.
#[derive(Clone)]
pub struct Scene3DBrushContent(Arc<dyn IScene3DBrushContentImpl>);

impl std::panic::UnwindSafe for Scene3DBrushContent {}
impl std::panic::RefUnwindSafe for Scene3DBrushContent {}

impl Scene3DBrushContent {
    /// Wraps a concrete [`IScene3DBrushContentImpl`].
    pub fn from_impl(inner: Arc<dyn IScene3DBrushContentImpl>) -> Self {
        Self(inner)
    }

    /// Records the current content of `brush` as content `id` at `generation`.
    pub fn record(brush: &dyn ISceneBrush, id: u64, generation: u64) -> Option<Scene3DBrushContent> {
        RECORDER.get().and_then(|record| record(brush, id, generation))
    }

    /// The identity of the brush: the same brush keeps the same identity across generations.
    pub fn id(&self) -> u64 {
        self.0.id()
    }

    /// The generation of the recording: increases when the content of the brush is recorded again.
    pub fn generation(&self) -> u64 {
        self.0.generation()
    }

    /// The bounds of the recorded content, in the brush's coordinate space.
    pub fn rect(&self) -> Rect {
        self.0.rect()
    }

    /// Replays the recorded operations into `canvas` under `transform`.
    pub fn render(&self, canvas: &mut dyn IDrawingContextImpl, transform: Matrix) {
        self.0.render(canvas, transform)
    }
}

impl std::fmt::Debug for Scene3DBrushContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scene3DBrushContent")
            .field("id", &self.id())
            .field("generation", &self.generation())
            .field("rect", &self.rect())
            .finish()
    }
}

const _: fn() = || {
    fn shared<T: Send + Sync>() {}
    shared::<Scene3DBrushContent>();
};
