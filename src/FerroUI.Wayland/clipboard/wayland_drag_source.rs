//! The source of a drag that starts in a window of the application (the
//! port of `WaylandDragSource.cs`).

use super::wayland_outgoing_transfer::WaylandOutgoingTransfer;
use crate::server::persistent::wayland_input_event_cookie::WaylandInputEventCookie;
use crate::window_impl::worker_cookie;
use ferroui_windowing_contracts::input::platform::IPlatformDragSource;
use ferroui_windowing_contracts::input::LocalBoxFuture;
use ferroui_windowing_contracts::input::{DragDropEffects, IDataTransfer};
use std::future::ready;
use std::rc::Rc;

/// Implements the platform drag source for the Wayland backend.
/// Delegates to [`WaylandOutgoingTransfer::set_as_drag`] to create a
/// `wl_data_source` and call `wl_data_device.start_drag`.
#[derive(Default)]
pub struct WaylandDragSource;

impl WaylandDragSource {
    pub fn new() -> Self {
        Self
    }
}

impl IPlatformDragSource for WaylandDragSource {
    fn do_drag_drop_async(
        &self,
        _top_level: Option<&dyn ferroui_windowing_contracts::platform::ITopLevelImpl>,
        trigger: &ferroui_windowing_contracts::input::raw::WindowDragTrigger,
        data_transfer: Rc<dyn IDataTransfer>,
        allowed_effects: DragDropEffects,
    ) -> LocalBoxFuture<DragDropEffects> {
        let Some(async_transfer) = data_transfer.clone().as_async_data_transfer() else {
            return Box::pin(ready(DragDropEffects::NONE));
        };

        let input_cookie = worker_cookie(trigger.platform_cookie_data.as_ref())
            .and_then(|cookie| cookie.downcast::<WaylandInputEventCookie>().ok());
        let Some(input_cookie) = input_cookie else {
            return Box::pin(ready(DragDropEffects::NONE));
        };

        let outgoing = WaylandOutgoingTransfer::new(async_transfer);
        outgoing.set_as_drag(data_transfer, input_cookie, allowed_effects)
    }
}
