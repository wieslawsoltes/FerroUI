//! The drags that enter a surface (the port of `WindowImplBase.DragDrop.cs`):
//! the events of the data device become the standalone raw drag events,
//! and what the consumer answers goes back to the offer.
//!
//! The reference guards the pending motion with a lock, from a time when the
//! worker wrote to it. Every member of a sink runs on the UI thread (the
//! proxy posts them), so the port has plain cells.

use crate::clipboard::wayland_data_transfer::WaylandDataTransfer;
use crate::clipboard::wayland_outgoing_transfer::WaylandOutgoingTransfer;
use crate::server::transient::clipboard::wayland_offer_cookie::WaylandOfferCookie;
use crate::window_impl_base::{RawEvent, Sink, WaylandInternalEvent};
use ferroui_geometry::Point;
use ferroui_windowing_contracts::input::raw::{
    InputDeviceId, InputDeviceKind, PlatformRawDragEvent, PlatformRawInputEvent, PlatformRawInputEventKind,
    PlatformRawTextEvent, RawDragEventType, WindowId,
};
use ferroui_windowing_contracts::input::{DragDropEffects, IDataTransfer, RawInputModifiers};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// DnD session state of a sink.
#[derive(Default)]
pub(crate) struct DragDropState {
    current_drag_data_transfer: RefCell<Option<Rc<dyn IDataTransfer>>>,
    current_drag_source_effects: Cell<DragDropEffects>,
    pending_drag_motion: RefCell<Option<Rc<WaylandDragMotionState>>>,
    current_dnd_cookie: RefCell<Option<Arc<WaylandOfferCookie>>>,
}

/// Mutable state for DnD motion debouncing.
///
/// While an instance is in the dispatch queue and not consumed, a later motion updates
/// its position and modifiers in place. When the event is dispatched, the latest values
/// are read and `consumed` is set: a motion after that makes a new instance.
pub(crate) struct WaylandDragMotionState {
    position: Cell<Point>,
    modifiers: Cell<RawInputModifiers>,
    consumed: Cell<bool>,
    data_transfer: Rc<dyn IDataTransfer>,
    source_effects: DragDropEffects,
    offer_cookie: Option<Arc<WaylandOfferCookie>>,
}

fn drag_event(
    window_id: WindowId,
    event_type: RawDragEventType,
    location: Point,
    data_transfer: Rc<dyn IDataTransfer>,
    effects: DragDropEffects,
    input_modifiers: RawInputModifiers,
    offer_cookie: Option<Arc<WaylandOfferCookie>>,
) -> RawEvent {
    let mut event = PlatformRawInputEvent::new(
        window_id,
        InputDeviceId::PRIMARY,
        InputDeviceKind::DragDrop,
        0,
        PlatformRawInputEventKind::Drag(PlatformRawDragEvent {
            event_type,
            location: Cell::new(location),
            data_transfer,
            effects: Cell::new(effects),
            input_modifiers,
        }),
    );
    if let Some(cookie) = offer_cookie {
        event = event.with_device_hint(Some(Rc::new(WaylandInternalEvent::DragOffer(cookie)) as Rc<dyn Any>));
    }
    Rc::new(event)
}

impl Sink {
    /// Handles DnD-related dispatch in `dispatch_input`.
    /// Returns true if the event was DnD motion and was fully handled.
    pub(crate) fn handle_drag_drop_dispatch(&self, args: &RawEvent) -> bool {
        let Some(WaylandInternalEvent::DragMotion(drag_motion)) =
            args.device_hint.as_deref().and_then(|hint| hint.downcast_ref::<WaylandInternalEvent>())
        else {
            return false;
        };

        let position = drag_motion.position.get();
        let modifiers = drag_motion.modifiers.get();
        drag_motion.consumed.set(true);

        let Some(parent) = self.parent() else {
            return true;
        };
        let over_event = drag_event(
            parent.base().window_id,
            RawDragEventType::DragOver,
            position,
            drag_motion.data_transfer.clone(),
            drag_motion.source_effects,
            modifiers,
            None,
        );
        parent.base().raise_input(over_event.clone());

        if let PlatformRawInputEventKind::Drag(drag) = over_event.kind() {
            let effects = drag.effects.get();
            if let Some(offer_cookie) = &drag_motion.offer_cookie {
                offer_cookie.post_update_feedback(effects);
            }
        }
        true
    }

    /// Post-dispatch feedback for DnD enter/drop events.
    /// Called after the input callback of the window has processed the event.
    /// Returns true if the event was DnD and feedback was sent.
    pub(crate) fn handle_drag_drop_post_dispatch(&self, args: &RawEvent) -> bool {
        let PlatformRawInputEventKind::Drag(drag_event) = args.kind() else {
            return false;
        };
        let offer_cookie = match args.device_hint.as_deref().and_then(|hint| hint.downcast_ref::<WaylandInternalEvent>()) {
            Some(WaylandInternalEvent::DragOffer(cookie)) => Some(cookie),
            _ => None,
        };
        let Some(offer_cookie) = offer_cookie else {
            return false;
        };

        // Route DnD feedback through the session cookie, which resolves
        // the correct data device on the Wayland thread.
        match drag_event.event_type {
            RawDragEventType::DragEnter => {
                offer_cookie.post_update_feedback(drag_event.effects.get());
            }
            RawDragEventType::Drop => {
                offer_cookie.post_finish();
            }
            _ => {}
        }

        true
    }

    pub(crate) fn on_drag_enter(
        &self,
        position: Point,
        mime_types: Vec<String>,
        offer_cookie: Arc<WaylandOfferCookie>,
        source_effects: DragDropEffects,
        modifiers: RawInputModifiers,
    ) {
        let Some(parent) = self.parent() else {
            return;
        };

        let state = &self.drag_drop;
        *state.current_dnd_cookie.borrow_mut() = Some(offer_cookie.clone());

        // Check for in-process drag source to avoid deadlock: if the offer contains
        // our sentinel MIME type, use the original data transfer directly instead of
        // creating a pipe-based one (whose reads would deadlock because
        // the source's send handler dispatches to the same UI thread).
        let data_transfer: Rc<dyn IDataTransfer> = WaylandOutgoingTransfer::try_get_in_process_transfer(&mime_types)
            .unwrap_or_else(|| WaylandDataTransfer::new(mime_types, offer_cookie.clone()));
        *state.current_drag_data_transfer.borrow_mut() = Some(data_transfer.clone());
        state.current_drag_source_effects.set(source_effects);
        *state.pending_drag_motion.borrow_mut() = None;

        self.schedule_input(drag_event(
            parent.base().window_id,
            RawDragEventType::DragEnter,
            position,
            data_transfer,
            source_effects,
            modifiers,
            Some(offer_cookie),
        ));
    }

    pub(crate) fn on_drag_motion(&self, position: Point, modifiers: RawInputModifiers) {
        let state = &self.drag_drop;
        if let Some(pending) = state.pending_drag_motion.borrow().as_ref() {
            if !pending.consumed.get() {
                pending.position.set(position);
                pending.modifiers.set(modifiers);
                return;
            }
        }

        let (Some(parent), Some(data_transfer)) = (self.parent(), state.current_drag_data_transfer.borrow().clone()) else {
            return;
        };

        let motion = Rc::new(WaylandDragMotionState {
            position: Cell::new(position),
            modifiers: Cell::new(modifiers),
            consumed: Cell::new(false),
            data_transfer,
            source_effects: state.current_drag_source_effects.get(),
            offer_cookie: state.current_dnd_cookie.borrow().clone(),
        });
        *state.pending_drag_motion.borrow_mut() = Some(motion.clone());
        self.schedule_input(Rc::new(
            PlatformRawInputEvent::new(
                parent.base().window_id,
                InputDeviceId::PRIMARY,
                InputDeviceKind::DragDrop,
                0,
                PlatformRawInputEventKind::Text(PlatformRawTextEvent::new(String::new())),
            )
            .with_device_hint(Some(Rc::new(WaylandInternalEvent::DragMotion(motion)) as Rc<dyn Any>)),
        ));
    }

    pub(crate) fn on_drag_leave(&self) {
        let state = &self.drag_drop;
        let (Some(parent), Some(data_transfer)) = (self.parent(), state.current_drag_data_transfer.borrow().clone()) else {
            return;
        };

        *state.pending_drag_motion.borrow_mut() = None;
        self.schedule_input(drag_event(
            parent.base().window_id,
            RawDragEventType::DragLeave,
            Point::default(),
            data_transfer,
            DragDropEffects::NONE,
            RawInputModifiers::NONE,
            None,
        ));
        *state.current_drag_data_transfer.borrow_mut() = None;
        *state.current_dnd_cookie.borrow_mut() = None;
    }

    pub(crate) fn on_drop(&self, position: Point, modifiers: RawInputModifiers) {
        let state = &self.drag_drop;
        let (Some(parent), Some(data_transfer)) = (self.parent(), state.current_drag_data_transfer.borrow().clone()) else {
            return;
        };

        *state.pending_drag_motion.borrow_mut() = None;
        let offer_cookie = state.current_dnd_cookie.borrow().clone();
        self.schedule_input(drag_event(
            parent.base().window_id,
            RawDragEventType::Drop,
            position,
            data_transfer,
            state.current_drag_source_effects.get(),
            modifiers,
            offer_cookie,
        ));
        *state.current_drag_data_transfer.borrow_mut() = None;
        *state.current_dnd_cookie.borrow_mut() = None;
    }
}
