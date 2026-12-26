pub use ferroui_rendering_contracts::media::{IImageBrush, IImageBrushSource};

use crate::media::ref_adapter::RefAdapter;
use crate::media::{Brush, ImageBrush};
use crate::{ObjectType, Upcast};
use std::rc::Rc;

impl<T: ObjectType + Upcast<Brush>> IImageBrush for RefAdapter<T> {
    fn source(&self) -> Option<Rc<dyn IImageBrushSource>> {
        self.class::<ImageBrush>().source()
    }
}
