//! The pointer and touch events of a sink (the port of
//! `WindowImplBase.Pointer.cs`): each becomes a standalone raw input event
//! queued for the dispatcher.

use crate::server::persistent::i_w_surface_event_sink::PlatformInputEventCookie;
use crate::window_impl_base::Sink;
use ferroui_geometry::{Point, Vector};
use ferroui_windowing_contracts::input::raw::{
    InputDeviceId, InputDeviceKind, PlatformRawInputEvent, PlatformRawInputEventKind, PlatformRawPointerEvent,
    PlatformRawTouchEvent, PlatformRawWheelEvent, RawPointerEventType, RawPointerPoint,
};
use ferroui_windowing_contracts::input::RawInputModifiers;
use std::any::Any;
use std::rc::Rc;

/// The cookie as the raw event carries it: the shared value behind a handle of the UI thread.
fn cookie_of(platform_cookie: Option<PlatformInputEventCookie>) -> Option<Rc<dyn Any>> {
    platform_cookie.map(|cookie| Rc::new(cookie) as Rc<dyn Any>)
}

impl Sink {
    pub(crate) fn on_pointer_enter(&self, timestamp: u64, _serial: u32, position: Point) {
        let Some(parent) = self.parent() else {
            return;
        };
        let event = PlatformRawPointerEvent::new(
            RawPointerEventType::Move,
            RawPointerPoint::at(position),
            RawInputModifiers::NONE,
        );
        self.schedule_input(Rc::new(PlatformRawInputEvent::new(
            parent.base().window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Mouse,
            timestamp,
            PlatformRawInputEventKind::Pointer(event),
        )));
    }

    pub(crate) fn on_pointer_leave(&self, _serial: u32) {
        let Some(parent) = self.parent() else {
            return;
        };
        let event = PlatformRawPointerEvent::new(
            RawPointerEventType::LeaveWindow,
            RawPointerPoint::at(Point::default()),
            RawInputModifiers::NONE,
        );
        self.schedule_input(Rc::new(PlatformRawInputEvent::new(
            parent.base().window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Mouse,
            0,
            PlatformRawInputEventKind::Pointer(event),
        )));
    }

    pub(crate) fn on_pointer_motion(&self, timestamp: u64, position: Point, modifiers: RawInputModifiers) {
        let Some(parent) = self.parent() else {
            return;
        };
        let event = PlatformRawPointerEvent::new(RawPointerEventType::Move, RawPointerPoint::at(position), modifiers);
        self.schedule_input(Rc::new(PlatformRawInputEvent::new(
            parent.base().window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Mouse,
            timestamp,
            PlatformRawInputEventKind::Pointer(event),
        )));
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn on_pointer_button(
        &self,
        timestamp: u64,
        _serial: u32,
        type_: RawPointerEventType,
        modifiers: RawInputModifiers,
        position: Point,
        platform_cookie: Option<PlatformInputEventCookie>,
    ) {
        let Some(parent) = self.parent() else {
            return;
        };
        let mut event = PlatformRawPointerEvent::new(type_, RawPointerPoint::at(position), modifiers);
        event.platform_cookie_data = cookie_of(platform_cookie);
        self.schedule_input(Rc::new(PlatformRawInputEvent::new(
            parent.base().window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Mouse,
            timestamp,
            PlatformRawInputEventKind::Pointer(event),
        )));
    }

    pub(crate) fn on_pointer_axis(&self, timestamp: u64, delta: Vector, modifiers: RawInputModifiers, position: Point) {
        let Some(parent) = self.parent() else {
            return;
        };
        let event = PlatformRawWheelEvent::new(RawPointerPoint::at(position), delta, modifiers);
        self.schedule_input(Rc::new(PlatformRawInputEvent::new(
            parent.base().window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Mouse,
            timestamp,
            PlatformRawInputEventKind::Wheel(event),
        )));
    }

    pub(crate) fn on_touch_down(
        &self,
        timestamp: u64,
        touch_id: i32,
        position: Point,
        platform_cookie: Option<PlatformInputEventCookie>,
    ) {
        let Some(parent) = self.parent() else {
            return;
        };
        let mut event = PlatformRawTouchEvent::new(
            RawPointerEventType::TouchBegin,
            RawPointerPoint::at(position),
            i64::from(touch_id),
            RawInputModifiers::NONE,
        );
        event.platform_cookie_data = cookie_of(platform_cookie);
        self.schedule_input(Rc::new(PlatformRawInputEvent::new(
            parent.base().window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Touch,
            timestamp,
            PlatformRawInputEventKind::Touch(event),
        )));
    }

    pub(crate) fn on_touch_move(&self, timestamp: u64, touch_id: i32, position: Point) {
        let Some(parent) = self.parent() else {
            return;
        };
        let event = PlatformRawTouchEvent::new(
            RawPointerEventType::TouchUpdate,
            RawPointerPoint::at(position),
            i64::from(touch_id),
            RawInputModifiers::NONE,
        );
        self.schedule_input(Rc::new(PlatformRawInputEvent::new(
            parent.base().window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Touch,
            timestamp,
            PlatformRawInputEventKind::Touch(event),
        )));
    }

    pub(crate) fn on_touch_up(&self, timestamp: u64, touch_id: i32, position: Point) {
        let Some(parent) = self.parent() else {
            return;
        };
        let event = PlatformRawTouchEvent::new(
            RawPointerEventType::TouchEnd,
            RawPointerPoint::at(position),
            i64::from(touch_id),
            RawInputModifiers::NONE,
        );
        self.schedule_input(Rc::new(PlatformRawInputEvent::new(
            parent.base().window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Touch,
            timestamp,
            PlatformRawInputEventKind::Touch(event),
        )));
    }

    pub(crate) fn on_touch_cancel(&self, touch_id: i32, position: Point) {
        let Some(parent) = self.parent() else {
            return;
        };
        let event = PlatformRawTouchEvent::new(
            RawPointerEventType::TouchCancel,
            RawPointerPoint::at(position),
            i64::from(touch_id),
            RawInputModifiers::NONE,
        );
        self.schedule_input(Rc::new(PlatformRawInputEvent::new(
            parent.base().window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Touch,
            0,
            PlatformRawInputEventKind::Touch(event),
        )));
    }
}
