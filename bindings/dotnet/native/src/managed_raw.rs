//! The raw events of .NET. A device of FerroUI takes them as it takes those of a platform: a whole event crosses in one [`InputEvent`], whose `kind` is
//! the class of the event (`raw` of `bridge.json`), and nothing of it stays.

use crate::managed::{not_supported, status_of};
use crate::managed_events::{self as events, InputEvent};
use crate::managed_input::{platform_key_of, remember_pointer, text_at};
use ferroui_base::input::raw::{
    IRawInputEventArgs, RawDragEvent, RawKeyEventArgs, RawKeyEventType, RawMouseWheelEventArgs, RawPointerEventArgs, RawPointerGestureEventArgs, RawPointerPoint,
    RawTextInputEventArgs,
};
use ferroui_base::input::text_input::ITextInputMethodImpl;
use ferroui_base::input::{
    DragDropDevice, FocusManager, IDataTransfer, IInputDevice, IInputRoot, InputElement, KeyDeviceType, KeyboardDevice, MouseDevice, PenDevice, RawInputModifiers, TouchDevice,
};
use ferroui_base::{Point, Rect, Ref, Vector};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_NULL_POINTER, FERRO_TYPE_MISMATCH};
use ferroui_capi_base::{enums, opaque};
use ferroui_controls::TopLevel;
use std::ffi::c_void;
use std::rc::Rc;

/// The root of a raw event of .NET, where FerroUI has no root with these elements: an element within a window can be one. What is over it and its input
/// method are those of the window.
struct GivenRoot {
    root: Ref<InputElement>,
    focus: Ref<InputElement>,
    around: Option<Rc<dyn IInputRoot>>,
}

impl IInputRoot for GivenRoot {
    fn focus_manager(&self) -> Option<Rc<FocusManager>> {
        self.around.as_ref()?.focus_manager()
    }

    fn pointer_over_element(&self) -> Option<Ref<InputElement>> {
        self.around.as_ref()?.pointer_over_element()
    }

    fn set_pointer_over_element(&self, value: Option<Ref<InputElement>>) {
        if let Some(around) = &self.around {
            around.set_pointer_over_element(value);
        }
    }

    fn cursor_element(&self) -> Option<Ref<InputElement>> {
        self.around.as_ref()?.cursor_element()
    }

    fn set_cursor_element(&self, value: Option<Ref<InputElement>>) {
        if let Some(around) = &self.around {
            around.set_cursor_element(value);
        }
    }

    fn input_method(&self) -> Option<Rc<dyn ITextInputMethodImpl>> {
        self.around.as_ref()?.input_method()
    }

    fn root_element(&self) -> Ref<InputElement> {
        self.root.clone()
    }

    fn focus_root(&self) -> Ref<InputElement> {
        self.focus.clone()
    }

    fn pointer_over_invalidated(&self) {
        if let Some(around) = &self.around {
            around.pointer_over_invalidated();
        }
    }
}

/// The root with these elements, that of FerroUI where it has one. A window of FerroUI has its host as its root element, for which .NET has the window.
fn root_of(root: Option<Ref<InputElement>>, focus: Option<Ref<InputElement>>) -> Option<Rc<dyn IInputRoot>> {
    let within = root.as_ref().or(focus.as_ref())?;
    let around = within.get_input_root();
    let is_own = |found: &Rc<dyn IInputRoot>| {
        focus.as_ref().is_none_or(|focus| found.focus_root() == *focus) && (root.is_none() || root == focus || found.try_root_element() == root)
    };
    if let Some(found) = around.as_ref().filter(|found| is_own(found)) {
        return Some(found.clone());
    }
    let (root, focus) = (root.clone().unwrap_or_else(|| within.clone()), focus.clone().unwrap_or_else(|| within.clone()));
    Some(Rc::new(GivenRoot { root, focus, around }))
}

/// The device behind a handle, whatever its class.
fn device_of(device: FerroHandle) -> Option<Rc<dyn IInputDevice>> {
    fn known<T: IInputDevice + 'static>(device: FerroHandle) -> Option<Rc<dyn IInputDevice>> {
        opaque::get_rc::<T>(device).ok().map(|device| device as Rc<dyn IInputDevice>)
    }
    known::<MouseDevice>(device)
        .or_else(|| known::<TouchDevice>(device))
        .or_else(|| known::<PenDevice>(device))
        .or_else(|| known::<KeyboardDevice>(device))
        .or_else(|| known::<DragDropDevice>(device))
}

/// The data of a drag, whose handle an event gives away.
fn data_of(event: &InputEvent) -> Option<Rc<dyn IDataTransfer>> {
    if event.kind != events::RAW_DRAG_EVENT {
        return None;
    }
    let data = opaque::get_rc_dyn(event.transfer as FerroHandle);
    opaque::ferro_opaque_release(event.transfer as FerroHandle);
    data.ok()
}

/// The arguments of a raw event of .NET, with the data of a drag.
///
/// # Safety
/// The texts of the event have the bytes their lengths say.
unsafe fn raw_args(event: &InputEvent, data: Option<Rc<dyn IDataTransfer>>, device: Rc<dyn IInputDevice>, root: Rc<dyn IInputRoot>) -> Option<Rc<dyn IRawInputEventArgs>> {
    let modifiers = RawInputModifiers::from_bits_truncate(event.modifiers);
    let (time, position, delta) = (event.timestamp, Point::new(event.x, event.y), Vector::new(event.delta_x, event.delta_y));
    let kind = enums::raw_pointer_event_type_from(event.count);
    let element = |handle: *mut c_void| object_of(handle as FerroHandle).and_then(|object| object.cast::<InputElement>());
    let pointed = |args: &RawPointerEventArgs| {
        let state = &event.properties;
        let mut point = RawPointerPoint::new();
        (point.position, point.twist, point.pressure, point.x_tilt, point.y_tilt) = (position, state.twist, state.pressure, state.x_tilt, state.y_tilt);
        point.set_contact_rect(Rect::new(state.contact_rect.x, state.contact_rect.y, state.contact_rect.width, state.contact_rect.height));
        args.set_point(point);
        args.set_raw_pointer_id(event.transfer);
        args.set_input_hit_test_result(element(event.old_focus), element(event.new_focus));
    };
    let args: Rc<dyn IRawInputEventArgs> = match event.kind {
        events::RAW_KEY_EVENT_ARGS => {
            let type_ = if event.count == 0 { RawKeyEventType::KeyDown } else { RawKeyEventType::KeyUp };
            let (key, physical_key) = (enums::key_from(event.key).unwrap_or_default(), enums::physical_key_from(event.physical_key).unwrap_or_default());
            let device_type = enums::key_device_type_from(event.device).unwrap_or(KeyDeviceType::Keyboard);
            // SAFETY: the caller's.
            let args = RawKeyEventArgs::new(device, time, root, type_, key, modifiers, physical_key, unsafe { text_at(event.text, event.text_length) }, device_type);
            // SAFETY: the caller's, for all of them.
            unsafe {
                args.set_key_text(text_at(event.key_text, event.key_text_length));
                args.set_alternate_key_text(text_at(event.alternate_text, event.alternate_text_length));
                args.set_platform_key_info(platform_key_of(event));
            }
            args.set_consumed_modifiers((event.consumed >= 0).then(|| RawInputModifiers::from_bits_truncate(event.consumed)));
            Rc::new(args)
        }
        // SAFETY: the caller's.
        events::RAW_TEXT_INPUT_EVENT_ARGS => Rc::new(RawTextInputEventArgs::new(device, time, root, unsafe { text_at(event.text, event.text_length) }.unwrap_or_default())),
        events::RAW_MOUSE_WHEEL_EVENT_ARGS => {
            let args = RawMouseWheelEventArgs::new(device, time, root, position, delta, modifiers);
            pointed(&args);
            Rc::new(args)
        }
        events::RAW_POINTER_GESTURE_EVENT_ARGS => {
            let args = RawPointerGestureEventArgs::new(device, time, root, kind.ok()?, position, delta, modifiers);
            pointed(&args);
            Rc::new(args)
        }
        events::RAW_POINTER_EVENT_ARGS => {
            let args = RawPointerEventArgs::new(device, time, root, kind.ok()?, position, modifiers);
            pointed(&args);
            Rc::new(args)
        }
        events::RAW_DRAG_EVENT => {
            let (kind, effects) = (enums::raw_drag_event_type_from(event.count).ok()?, enums::drag_drop_effects_from(event.button).ok()?);
            Rc::new(RawDragEvent::new(DragDropDevice::instance(), kind, root, position, data?, effects, modifiers))
        }
        _ => return None,
    };
    Some(args)
}

/// Has a device process a raw event of .NET, and tells whether it is handled; or with `asks` only finds the pointer the device has for it, whose number is
/// `pointer` then, −1 for none. `root` and `focus` are the elements of the root the event names, 0 for one .NET does not know: the one the input goes to and
/// the one that gets the keys where nothing has the focus. With `window` the event is one of the platform that window has in .NET: it takes the way of the
/// events of its own platform, by the element at the place and the input manager; one that is closed takes none. [`FERRO_NOT_SUPPORTED`](ferroui_capi::FERRO_NOT_SUPPORTED): FerroUI
/// has no such event; [`FERRO_TYPE_MISMATCH`]: it is none for the device. The event of a drag has the effects that are left in `button`, and the handle of
/// its data is released. UI thread only.
///
/// # Safety
/// `event` points to an event whose texts live through the call.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_device_process(device: FerroHandle, event: *mut InputEvent, root: FerroHandle, focus: FerroHandle, window: FerroHandle, asks: bool) -> FerroStatus {
    if event.is_null() {
        return FERRO_NULL_POINTER;
    }
    // SAFETY: the caller's.
    let event = unsafe { &mut *event };
    let data = data_of(event);
    let element = |handle| object_of(handle).and_then(|object| object.cast::<InputElement>());
    let (Some(device), Some(root)) = (device_of(device), root_of(element(root), element(focus))) else {
        return FERRO_BAD_HANDLE;
    };
    let platform = object_of(window).and_then(|object| object.cast::<TopLevel>()).map(|window| window.platform_impl());
    // SAFETY: the caller's.
    let Some(args) = (unsafe { raw_args(event, data, device.clone(), root) }) else {
        return not_supported("FerroUI has no such raw event");
    };
    let pointed = args.downcast_ref::<RawPointerEventArgs>();
    if pointed.is_none() && device.as_any().is::<TouchDevice>() {
        return FERRO_TYPE_MISMATCH;
    }
    let state = args.as_raw_input_event_args();
    state.set_handled(event.handled & 1 != 0);
    status_of(|| {
        if asks {
            let found = device.as_pointer_device().zip(pointed).and_then(|(device, args)| device.try_get_pointer(args));
            event.pointer = -1;
            if let Some(pointer) = found {
                remember_pointer(event, &pointer);
            }
        } else {
            match platform {
                None => device.process_raw_event(&*args),
                Some(platform) => {
                    if let Some(input) = platform.and_then(|platform| platform.input()) {
                        ferroui_base::input::raw::dispatch_legacy_raw_input_event(
                            &*input,
                            ferroui_base::input::raw::WindowId::default(),
                            &args,
                        );
                    }
                }
            }
            event.handled = i32::from(state.handled());
            if let Some(drag) = args.downcast_ref::<RawDragEvent>() {
                event.button = enums::drag_drop_effects_to(drag.effects());
            }
        }
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::managed_input::empty_event;
    #[cfg(all(feature = "headless", feature = "skia"))]
    use ferroui_base::input::raw::RawPointerEventType;
    use ferroui_base::input::{DataTransfer, Key, KeyModifiers, NavigationMethod};
    use ferroui_capi::{handle_of, FERRO_OK};
    use std::cell::RefCell;

    /// A device gets a raw event of .NET with all it has, and one that is not for it is refused. Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn a_device_takes_raw_events_of_dotnet() {
        let button = ferroui_controls::Button::new();
        let element: Ref<InputElement> = button.clone().upcast();
        let told = Rc::new(RefCell::new(Vec::new()));
        let heard = told.clone();
        let _heard = element.key_down(move |_, e| heard.borrow_mut().push((e.key, e.key_text.clone(), e.platform_key_info.map(|info| (info.format, info.scan_code)))));
        let keyboard = KeyboardDevice::new();
        keyboard.set_focused_element(Some(&element), NavigationMethod::Unspecified, KeyModifiers::empty());
        let (keyboard, touch, root) = (opaque::insert_rc(keyboard), opaque::insert_rc(TouchDevice::new()), handle_of(button.upcast()).unwrap());
        let (text, name) = ("a", "Own");
        let mut event = InputEvent {
            kind: events::RAW_KEY_EVENT_ARGS, key: Key::A as i32, consumed: -1, key_text: text.as_ptr(), key_text_length: 1, reported: 3, scan_code: 0,
            platform: name.as_ptr(), platform_length: name.len() as i64, ..empty_event()
        };
        // SAFETY: the event and its texts live through the calls.
        let process = |device, event: &mut InputEvent, asks| unsafe { ferro_avalonia_device_process(device, event, root, root, 0, asks) };
        assert_eq!(process(keyboard, &mut event, false), FERRO_OK);
        assert_eq!(*told.borrow(), [(Key::A, Some("a".to_owned()), Some(("Own", Some(0))))]);
        assert_eq!(process(touch, &mut event, false), FERRO_TYPE_MISMATCH);
        assert_eq!(process(root, &mut event, false), FERRO_BAD_HANDLE);
        let mut touched = InputEvent { kind: events::RAW_POINTER_EVENT_ARGS, pointer: 7, transfer: 3, ..empty_event() };
        assert_eq!((process(touch, &mut touched, true), touched.pointer), (FERRO_OK, -1));
        // Nothing takes a drag over a button that is nowhere, and the handle of the data is given away.
        let (drags, data) = (opaque::insert_rc(DragDropDevice::instance()), opaque::insert_rc_dyn::<dyn IDataTransfer>(DataTransfer::new()));
        let mut dragged = InputEvent { kind: events::RAW_DRAG_EVENT, button: 3, transfer: data as i64, ..empty_event() };
        assert_eq!((process(drags, &mut dragged, false), dragged.button), (FERRO_OK, 0));
        assert!(opaque::get_rc_dyn::<dyn IDataTransfer>(data).is_err());
    }

    /// The input of a platform of .NET takes the way of that of the window's own platform: a press of the first extra button asks to go back, and an event of
    /// the device alone does not. Needs the UI thread and a platform of windows.
    #[cfg(all(feature = "headless", feature = "skia"))]
    pub(crate) fn the_input_of_a_platform_of_dotnet_takes_the_way_of_the_window() {
        let (window, mouse) = (ferroui_controls::Window::new(), opaque::insert_rc(MouseDevice::new()));
        let asked = Rc::new(std::cell::Cell::new(0));
        let heard = asked.clone();
        let _heard = window.back_requested(move |_, _| heard.set(heard.get() + 1));
        let of = handle_of(window.clone().upcast()).unwrap();
        let mut event = InputEvent { kind: events::RAW_POINTER_EVENT_ARGS, count: RawPointerEventType::XButton1Down as i32, ..empty_event() };
        // SAFETY: the event lives through the calls.
        let mut process = |platform| unsafe { ferro_avalonia_device_process(mouse, &mut event, of, of, platform, false) };
        assert_eq!((process(0), asked.get()), (FERRO_OK, 0));
        assert_eq!((process(of), asked.get()), (FERRO_OK, 1));
        window.close();
        assert_eq!((process(of), asked.get()), (FERRO_OK, 1));
    }
}
