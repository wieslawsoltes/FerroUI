//! What the drag and drop classes ask of a window (the port of
//! `IXdndWindow.cs`).

use crate::xlib::XID;
use ferroui_geometry::{PixelPoint, Point};
use ferroui_windowing_contracts::input::raw::{PlatformRawInputEvent, WindowId};
use ferroui_windowing_contracts::input::DragDropEffects;

pub trait IXdndWindow {
    fn handle(&self) -> XID;

    fn window_id(&self) -> WindowId;

    fn has_input_handler(&self) -> bool;

    fn dispatch_drag_event(&self, event: PlatformRawInputEvent) -> DragDropEffects;

    fn point_to_client(&self, point: PixelPoint) -> Point;
}
