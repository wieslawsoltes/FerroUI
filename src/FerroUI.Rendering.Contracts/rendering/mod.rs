//! Backend-neutral rendering contracts: coalesced primitive batches, 3D scene snapshots,
//! tile brush calculator, first-frame pipeline hints, and render contract test doubles.

pub mod composition;
mod first_frame;
pub mod primitive_batch;
pub mod scene3d;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod utilities;

pub use ferroui_platform_core::rendering::{
    FramePacer, IRenderLoop, IRenderLoopTask, IRenderTimer, OwnedDisposable,
    OwnedDisposableValue, RenderLoop, SharedCompositorClock, UiThreadRenderTimer,
};
pub use first_frame::FirstFramePipelines;
pub use primitive_batch::{
    color_to_rgba_f32, glyph_run_font_key, matrix_to_affine_f32, replay_primitive_batches_default, rgba_f32_to_color,
    CustomDrawSlice, PaddedBool32, UiGlyphRunHeader, UiGlyphRunItem, UiPrimitiveBatch, UiQuad, UiShadow,
    UiSpriteHeader, UiSpriteItem, UI_PRIMITIVE_HAS_CLIP, UI_QUAD_HAS_BORDER, UI_QUAD_HAS_CLIP, UI_QUAD_HAS_FILL,
    UI_QUAD_IS_ROUNDED,
};

impl OwnedDisposableValue for dyn crate::platform::IPlatformRenderInterfaceContext {
    fn dispose_owned(&self) {
        self.dispose();
    }
}
