pub use ferroui_rendering_contracts::media::{IImageBrush, IImageBrushSource};

use crate::media::ref_adapter::RefAdapter;
use crate::media::ImageBrush;
use std::rc::Rc;

impl IImageBrush for RefAdapter<ImageBrush> {
    fn source(&self) -> Option<Rc<dyn IImageBrushSource>> {
        self.0.source()
    }
}
