//! A solid compositing command, recorded through the native custom-draw path.
use super::ICustomDrawOperation;
use crate::media::{Color, ImmediateDrawingContext, imaging::BitmapBlendingMode};
use crate::{Point, Rect};

/// A solid color compositing command recorded through the custom-draw path.
pub struct ColorDrawOperation {
    pub color: Color,
    pub blend: BitmapBlendingMode,
    pub bounds: Rect,
}

impl ICustomDrawOperation for ColorDrawOperation {
    fn bounds(&self) -> Rect {
        self.bounds
    }
    fn hit_test(&self, _point: Point) -> bool {
        false
    }
    fn render(&self, context: &mut ImmediateDrawingContext<'_>) {
        context.platform_impl().draw_color(self.color, self.blend);
    }
    fn equals(&self, other: &dyn ICustomDrawOperation) -> bool {
        std::ptr::eq(self as &dyn ICustomDrawOperation, other)
    }
    fn dispose(&self) {
        // Only Copy values are retained. The native draw list owns this
        // operation through Arc; dropping it releases all of its storage.
    }
}
