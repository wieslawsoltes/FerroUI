//! Bridge converting legacy UI [`IRawInputEventArgs`] into UI-agnostic
//! [`PlatformRawInputEvent`] for incremental backend migration across Phases 3–7.

use super::{
    IRawInputEventArgs, InputDeviceId, InputDeviceKind, PlatformRawDragEvent, PlatformRawGestureEvent,
    PlatformRawInputEvent, PlatformRawInputEventKind, PlatformRawKeyEvent, PlatformRawPointerEvent,
    PlatformRawTextEvent, PlatformRawTouchEvent, PlatformRawWheelEvent, RawDragEvent, RawKeyEventArgs,
    RawMouseWheelEventArgs, RawPointerEventArgs, RawPointerGestureEventArgs, RawTextInputEventArgs, RawTouchEventArgs,
    WindowId,
};
use crate::input::{IInputDevice, KeyboardDevice, PenDevice, TouchDevice};
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

fn device_id_of(device: &Rc<dyn IInputDevice>) -> InputDeviceId {
    InputDeviceId::new(Rc::as_ptr(device) as *const () as usize as u64)
}

fn device_kind_for_pointer(device: &Rc<dyn IInputDevice>) -> InputDeviceKind {
    if device.as_any().is::<PenDevice>() {
        InputDeviceKind::Pen
    } else if device.as_any().is::<TouchDevice>() {
        InputDeviceKind::Touch
    } else {
        InputDeviceKind::Mouse
    }
}

/// Converts a legacy [`IRawInputEventArgs`] into a UI-agnostic [`PlatformRawInputEvent`],
/// carrying an opaque device hint so `PresentationSource` preserves exact device identity.
pub fn to_platform_raw_input_event(window_id: WindowId, args: &Rc<dyn IRawInputEventArgs>) -> Rc<PlatformRawInputEvent> {
    let device = args.device().clone();
    let device_id = device_id_of(&device);
    let timestamp = args.timestamp();
    let device_hint: Option<Rc<dyn Any>> = Some(Rc::new(device.clone()));

    let (device_kind, kind) = if let Some(key) = args.downcast_ref::<RawKeyEventArgs>() {
        (
            InputDeviceKind::Keyboard,
            PlatformRawInputEventKind::Key(PlatformRawKeyEvent {
                event_type: key.type_(),
                key: key.key(),
                modifiers: key.modifiers(),
                physical_key: key.physical_key(),
                key_device_type: key.key_device_type(),
                key_symbol: key.key_symbol(),
                key_text: key.key_text(),
                alternate_key_text: key.alternate_key_text(),
                consumed_modifiers: key.consumed_modifiers(),
                platform_key_info: key.platform_key_info(),
                platform_event_cookie: None,
                platform_cookie_data: key.platform_input_event_cookie().cloned(),
            }),
        )
    } else if let Some(text) = args.downcast_ref::<RawTextInputEventArgs>() {
        (
            InputDeviceKind::Keyboard,
            PlatformRawInputEventKind::Text(PlatformRawTextEvent {
                text: text.text().to_owned(),
                from_input_method: text.is_from_input_method(),
                input_method_commit: text.input_method_commit().map(|c| c.clone() as Rc<dyn Any>),
            }),
        )
    } else if let Some(wheel) = args.downcast_ref::<RawMouseWheelEventArgs>() {
        (
            device_kind_for_pointer(&device),
            PlatformRawInputEventKind::Wheel(PlatformRawWheelEvent {
                point: wheel.point(),
                raw_pointer_id: wheel.raw_pointer_id(),
                delta: wheel.delta(),
                platform_delta: wheel.platform_delta(),
                input_modifiers: wheel.input_modifiers(),
                #[cfg(feature = "trackpad-scroll")]
                gesture: wheel.gesture(),
                platform_event_cookie: None,
                platform_cookie_data: wheel.platform_input_event_cookie(),
            }),
        )
    } else if let Some(gesture) = args.downcast_ref::<RawPointerGestureEventArgs>() {
        (
            device_kind_for_pointer(&device),
            PlatformRawInputEventKind::Gesture(PlatformRawGestureEvent {
                event_type: gesture.type_(),
                position: gesture.position(),
                delta: gesture.delta(),
                input_modifiers: gesture.input_modifiers(),
            }),
        )
    } else if let Some(touch) = args.downcast_ref::<RawTouchEventArgs>() {
        (
            InputDeviceKind::Touch,
            PlatformRawInputEventKind::Touch(PlatformRawTouchEvent {
                event_type: touch.type_(),
                point: touch.point(),
                raw_pointer_id: touch.raw_pointer_id(),
                input_modifiers: touch.input_modifiers(),
                intermediate_points: touch.intermediate_points(),
                platform_event_cookie: None,
                platform_cookie_data: touch.platform_input_event_cookie(),
            }),
        )
    } else if let Some(pointer) = args.downcast_ref::<RawPointerEventArgs>() {
        (
            device_kind_for_pointer(&device),
            PlatformRawInputEventKind::Pointer(PlatformRawPointerEvent {
                event_type: pointer.type_(),
                point: pointer.point(),
                raw_pointer_id: pointer.raw_pointer_id(),
                input_modifiers: pointer.input_modifiers(),
                intermediate_points: pointer.intermediate_points(),
                platform_event_cookie: None,
                platform_cookie_data: pointer.platform_input_event_cookie(),
            }),
        )
    } else if let Some(drag) = args.downcast_ref::<RawDragEvent>() {
        (
            InputDeviceKind::DragDrop,
            PlatformRawInputEventKind::Drag(PlatformRawDragEvent {
                event_type: drag.type_(),
                location: Cell::new(drag.location()),
                data_transfer: drag.data_transfer().clone(),
                effects: Cell::new(drag.effects()),
                input_modifiers: {
                    let mut mods = crate::input::RawInputModifiers::NONE;
                    let km = drag.key_modifiers();
                    if km.contains(crate::input::KeyModifiers::ALT) {
                        mods |= crate::input::RawInputModifiers::ALT;
                    }
                    if km.contains(crate::input::KeyModifiers::CONTROL) {
                        mods |= crate::input::RawInputModifiers::CONTROL;
                    }
                    if km.contains(crate::input::KeyModifiers::SHIFT) {
                        mods |= crate::input::RawInputModifiers::SHIFT;
                    }
                    if km.contains(crate::input::KeyModifiers::META) {
                        mods |= crate::input::RawInputModifiers::META;
                    }
                    mods
                },
            }),
        )
    } else {
        let kind = if device.as_any().is::<KeyboardDevice>() {
            InputDeviceKind::Keyboard
        } else {
            InputDeviceKind::Mouse
        };
        (
            kind,
            PlatformRawInputEventKind::Text(PlatformRawTextEvent {
                text: String::new(),
                from_input_method: false,
                input_method_commit: None,
            }),
        )
    };

    let ev = PlatformRawInputEvent::new(window_id, device_id, device_kind, timestamp, kind).with_device_hint(device_hint);
    ev.set_handled(args.handled());
    Rc::new(ev)
}

/// Dispatches a legacy [`IRawInputEventArgs`] through a `PlatformRawInputEvent` callback
/// and mirrors the resulting `handled` flag (and drag `effects`, if applicable) back onto `args`.
pub fn dispatch_legacy_raw_input_event(
    callback: &(impl Fn(Rc<PlatformRawInputEvent>) + ?Sized),
    window_id: WindowId,
    args: &Rc<dyn IRawInputEventArgs>,
) {
    let ev = to_platform_raw_input_event(window_id, args);
    callback(ev.clone());
    if ev.handled() {
        args.set_handled(true);
    }
    if let (Some(drag), PlatformRawInputEventKind::Drag(platform_drag)) =
        (args.downcast_ref::<RawDragEvent>(), ev.kind())
    {
        drag.set_effects(platform_drag.effects.get());
    }
}

