//! The cursor factory of a platform without cursors (the port of
//! `Stubs.cs`).

use ferroui_geometry::PixelPoint;
use ferroui_rendering_contracts::media::imaging::Bitmap;
use ferroui_windowing_contracts::input::StandardCursorType;
use ferroui_windowing_contracts::platform::{ICursorFactory, ICursorImpl};
use std::rc::Rc;

#[derive(Default)]
pub(crate) struct CursorFactoryStub;

struct CursorStub;

impl ICursorImpl for CursorStub {
    fn dispose(&self) {}

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl ICursorFactory for CursorFactoryStub {
    fn get_cursor(&self, _cursor_type: StandardCursorType) -> Rc<dyn ICursorImpl> {
        Rc::new(CursorStub)
    }

    fn create_cursor(&self, _cursor: &Bitmap, _hot_spot: PixelPoint) -> Rc<dyn ICursorImpl> {
        Rc::new(CursorStub)
    }
}
