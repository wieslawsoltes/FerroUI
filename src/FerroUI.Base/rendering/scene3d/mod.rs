//! Immutable 3D scene snapshots and UI-thread scene brush recording / frame-provider registry.

pub use ferroui_rendering_contracts::rendering::scene3d::{
    draw_scene_3d, scenes_not_drawn, IScene3DBrushContentImpl, IScene3DFrameProvider, MeshData, Scene3DBounds,
    Scene3DBrushContent, Scene3DCamera, Scene3DCameraKind, Scene3DFrame, Scene3DFrameSlot, Scene3DLight,
    Scene3DMaterialKind, Scene3DMaterialLayer, Scene3DModel, Scene3DSnapshot,
};

mod brush_content;
mod video_frame;

#[cfg(any(test, feature = "testing", feature = "language-binding"))]
pub(crate) use brush_content::record_brush_content;
#[doc(hidden)]
pub use brush_content::BRUSH_CONTENT_RECORDER;
pub use video_frame::{find_frame_provider, register_frame_provider};

#[cfg(test)]
mod tests;
