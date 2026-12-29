pub use ferroui_rendering_contracts::media::{ISceneBrush, ISceneBrushContent, ImmutableSceneBrush};

use crate::media::ref_adapter::RefAdapter;
use crate::media::{Brush, DrawingBrush, VisualBrush};
use crate::reactive::Subscription;
use crate::{ObjectType, Ref, Upcast, Visual};
use std::rc::Rc;

/// Extension trait providing [`Visual`] access on [`ISceneBrush`].
pub trait SceneBrushExt {
    /// The visual a [`VisualBrush`] paints with, or `None` for any other scene brush.
    fn scene_visual(&self) -> Option<Ref<Visual>>;
}

impl SceneBrushExt for dyn ISceneBrush {
    fn scene_visual(&self) -> Option<Ref<Visual>> {
        let brush = self.as_any().downcast_ref::<Brush>()?;
        let object: &crate::FerroObject = brush.upcast();
        object.downcast_ref::<VisualBrush>()?.visual()
    }
}

impl<T: ObjectType + Upcast<Brush>> ISceneBrush for RefAdapter<T> {
    fn create_content(&self) -> Option<Rc<dyn ISceneBrushContent>> {
        match self.object().downcast_ref::<VisualBrush>() {
            Some(visual_brush) => visual_brush.create_content(),
            None => self.class::<DrawingBrush>().create_content(),
        }
    }

    fn subscribe_content_changed(&self, handler: Rc<dyn Fn()>) -> Option<Subscription> {
        let drawing = self.object().downcast_ref::<DrawingBrush>()?.drawing()?;
        Some(drawing.invalidated(move || handler()))
    }
}
