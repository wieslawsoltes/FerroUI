use crate::input::{DragDropEffects, IDataTransfer, LocalBoxFuture, WindowDragTrigger};
use crate::platform::ITopLevelImpl;
use std::rc::Rc;

/// Starts drag-and-drop operations on the platform.
///
/// Decoupled from UI `PointerPressedEventArgs`: callers pass the originating
/// platform top-level (if any) and a [`WindowDragTrigger`].
pub trait IPlatformDragSource {
    /// Starts a drag-and-drop operation with the given data and returns a
    /// future that resolves to the effect of the operation when it ends.
    fn do_drag_drop_async(
        &self,
        top_level: Option<&dyn ITopLevelImpl>,
        trigger: &WindowDragTrigger,
        data_transfer: Rc<dyn IDataTransfer>,
        allowed_effects: DragDropEffects,
    ) -> LocalBoxFuture<DragDropEffects>;
}
