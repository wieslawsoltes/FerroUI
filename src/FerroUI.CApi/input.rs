//! Complete input events (docs/c-abi.md, section 34; #2070): what a routed event or an input
//! callback of a class carries beyond a position, a button and a key name. A handler receives
//! scalars only (section 5), so it reads the data of the event being handled from inside the
//! handler, as `ferro_event_x` does: [`ferro_event_value`] reads one field (modifiers, key codes,
//! repeat, the pointer and its pen state, wheel deltas, gesture scale and angle, the routing
//! state), [`ferro_event_text`] the text of text input and of an input method's composition.
//!
//! The event can be marked handled ([`ferro_event_set_handled`]), the pointer of a pointer event
//! captured ([`ferro_event_capture`]), and its original source read ([`ferro_event_source`]).
//! [`ferro_focus_move`] moves the focus as the keyboard, a gamepad or a remote does (tab order
//! and XY navigation).
//!
//! **Repeats.** The platforms report a held key as key-down events without a key-up between
//! them; the library tells a repeat from the first press by the keys it saw go down
//! ([`track_keys`]), from the first subscription to a key event or the first class with a key or
//! input callback on.

use crate::error::{guard, status, Error, Result};
use crate::event_data::{args_of, with_current};
use crate::handles;
use crate::thread::{self, UiCell};
use crate::{
    FerroFocusAdornerFn, FerroHandle, FerroReleaseFn, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE,
    FERRO_NOT_SUPPORTED, FERRO_TYPE_MISMATCH,
};
use ferroui_base::input::{
    FocusChangedEventArgs, FocusManager, InputElement, KeyDeviceType, KeyEventArgs, KeyModifiers, NavigationDirection,
    NavigationMethod, PhysicalKey, PinchEventArgs, PlatformWheelDelta, PointerDeltaEventArgs, PointerEventArgs,
    PointerPressedEventArgs, PointerType, PointerWheelEventArgs, ScrollGestureEventArgs, TextInputEventArgs,
};
use ferroui_base::interactivity::{IRoutedEventArgs, Interactive, RoutingStrategies};
use ferroui_base::{FerroObject, Ref, Upcast, WeakRef};
use ferroui_base::styling::ITemplate;
use ferroui_controls::templates::ITemplateOf;
use ferroui_controls::Control;
use std::ffi::c_void;
use std::rc::Rc;
use std::ffi::c_char;

/// The Alt key (Option on macOS) is held ([`FERRO_EVENT_MODIFIERS`]).
pub const FERRO_MODIFIER_ALT: i64 = 1;
/// The Control key is held.
pub const FERRO_MODIFIER_CONTROL: i64 = 2;
/// The Shift key is held.
pub const FERRO_MODIFIER_SHIFT: i64 = 4;
/// The Meta key (Command on macOS, Windows on Windows) is held.
pub const FERRO_MODIFIER_META: i64 = 8;

/// [`FERRO_EVENT_POINTER_TYPE`]: a mouse.
pub const FERRO_POINTER_MOUSE: i64 = 0;
/// [`FERRO_EVENT_POINTER_TYPE`]: a touch contact.
pub const FERRO_POINTER_TOUCH: i64 = 1;
/// [`FERRO_EVENT_POINTER_TYPE`]: a pen.
pub const FERRO_POINTER_PEN: i64 = 2;

/// [`FERRO_EVENT_KEY_DEVICE`]: a keyboard.
pub const FERRO_KEY_DEVICE_KEYBOARD: i64 = 0;
/// [`FERRO_EVENT_KEY_DEVICE`]: a gamepad (its buttons arrive as keys).
pub const FERRO_KEY_DEVICE_GAMEPAD: i64 = 1;
/// [`FERRO_EVENT_KEY_DEVICE`]: a remote control.
pub const FERRO_KEY_DEVICE_REMOTE: i64 = 2;

/// [`FERRO_EVENT_BUTTONS`]: the left button is down.
pub const FERRO_BUTTON_LEFT: i64 = 1;
/// [`FERRO_EVENT_BUTTONS`]: the right button is down.
pub const FERRO_BUTTON_RIGHT: i64 = 2;
/// [`FERRO_EVENT_BUTTONS`]: the middle button is down.
pub const FERRO_BUTTON_MIDDLE: i64 = 4;
/// [`FERRO_EVENT_BUTTONS`]: the barrel button of a pen is down.
pub const FERRO_BUTTON_BARREL: i64 = 8;
/// [`FERRO_EVENT_BUTTONS`]: the pen is its eraser.
pub const FERRO_BUTTON_ERASER: i64 = 16;

/// [`FERRO_EVENT_ROUTE`], [`ferro_subscribe_routes`]: on the element itself.
pub const FERRO_ROUTE_DIRECT: i32 = 1;
/// [`FERRO_EVENT_ROUTE`], [`ferro_subscribe_routes`]: from the root down to the source, before the
/// bubbling.
pub const FERRO_ROUTE_TUNNEL: i32 = 2;
/// [`FERRO_EVENT_ROUTE`], [`ferro_subscribe_routes`]: from the source up to the root.
pub const FERRO_ROUTE_BUBBLE: i32 = 4;

/// [`ferro_event_value`]: the key modifiers held (`FERRO_MODIFIER_*`).
pub const FERRO_EVENT_MODIFIERS: i32 = 1;
/// [`ferro_event_value`]: the key, the value of the `Key` enumeration of the model.
pub const FERRO_EVENT_KEY: i32 = 2;
/// [`ferro_event_value`]: the physical key, where it is on the keyboard whatever the layout (the
/// value of `PhysicalKey`).
pub const FERRO_EVENT_PHYSICAL_KEY: i32 = 3;
/// [`ferro_event_value`]: the device of a key event (`FERRO_KEY_DEVICE_*`).
pub const FERRO_EVENT_KEY_DEVICE: i32 = 4;
/// [`ferro_event_value`]: `1` for a key-down event of a key held down (a repeat), `0` for its
/// first press.
pub const FERRO_EVENT_REPEAT: i32 = 5;
/// [`ferro_event_value`]: the ID of the pointer: each touch contact has its own.
pub const FERRO_EVENT_POINTER_ID: i32 = 6;
/// [`ferro_event_value`]: the kind of pointer (`FERRO_POINTER_*`).
pub const FERRO_EVENT_POINTER_TYPE: i32 = 7;
/// [`ferro_event_value`]: `1` for the primary pointer (the first touch contact).
pub const FERRO_EVENT_PRIMARY: i32 = 8;
/// [`ferro_event_value`]: the pressure of a pen or a touch, from `0` to `1` (`0.5` without one).
pub const FERRO_EVENT_PRESSURE: i32 = 9;
/// [`ferro_event_value`]: the twist of a pen, in degrees.
pub const FERRO_EVENT_TWIST: i32 = 10;
/// [`ferro_event_value`]: the tilt of a pen along x, in degrees.
pub const FERRO_EVENT_TILT_X: i32 = 11;
/// [`ferro_event_value`]: the tilt of a pen along y, in degrees.
pub const FERRO_EVENT_TILT_Y: i32 = 12;
/// [`ferro_event_value`]: the width of the contact of a touch.
pub const FERRO_EVENT_CONTACT_WIDTH: i32 = 13;
/// [`ferro_event_value`]: the height of the contact of a touch.
pub const FERRO_EVENT_CONTACT_HEIGHT: i32 = 14;
/// [`ferro_event_value`]: the buttons down (`FERRO_BUTTON_*`).
pub const FERRO_EVENT_BUTTONS: i32 = 15;
/// [`ferro_event_value`]: the number of clicks of a press (`2` for a double click).
pub const FERRO_EVENT_CLICK_COUNT: i32 = 16;
/// [`ferro_event_value`]: the time of a pointer event in milliseconds.
pub const FERRO_EVENT_TIMESTAMP: i32 = 17;
/// [`ferro_event_value`]: the horizontal delta of a wheel, in lines.
pub const FERRO_EVENT_WHEEL_X: i32 = 18;
/// [`ferro_event_value`]: the vertical delta of a wheel, in lines.
pub const FERRO_EVENT_WHEEL_Y: i32 = 19;
/// [`ferro_event_value`]: the horizontal delta of a wheel in pixels, from a device that reports
/// them (a trackpad); [`FERRO_NOT_SUPPORTED`] otherwise.
pub const FERRO_EVENT_WHEEL_PIXELS_X: i32 = 20;
/// [`ferro_event_value`]: the vertical delta of a wheel in pixels; see
/// [`FERRO_EVENT_WHEEL_PIXELS_X`].
pub const FERRO_EVENT_WHEEL_PIXELS_Y: i32 = 21;
/// [`ferro_event_value`]: the scale of a pinch since it started.
pub const FERRO_EVENT_SCALE: i32 = 22;
/// [`ferro_event_value`]: the angle of a pinch (a rotation) since it started, in degrees.
pub const FERRO_EVENT_ANGLE: i32 = 23;
/// [`ferro_event_value`]: the angle of a pinch since its last event, in degrees.
pub const FERRO_EVENT_ANGLE_DELTA: i32 = 24;
/// [`ferro_event_value`]: the horizontal delta of a pan (a scroll gesture) or of a touchpad
/// gesture.
pub const FERRO_EVENT_DELTA_X: i32 = 25;
/// [`ferro_event_value`]: the vertical delta of a pan or of a touchpad gesture.
pub const FERRO_EVENT_DELTA_Y: i32 = 26;
/// [`ferro_event_value`]: `1` when the event is handled.
pub const FERRO_EVENT_HANDLED: i32 = 27;
/// [`ferro_event_value`]: the route the event is on (`FERRO_ROUTE_*`).
pub const FERRO_EVENT_ROUTE: i32 = 28;
/// [`ferro_event_value`]: how the focus moved, for a focus event: `0` unspecified, `1` tab, `2` a
/// directional key (XY navigation), `3` a pointer.
pub const FERRO_EVENT_NAVIGATION_METHOD: i32 = 29;
/// [`ferro_event_value`]: the caret in the composition of an input method, a byte offset into
/// [`ferro_event_text`] (`-1` without one).
pub const FERRO_EVENT_CARET: i32 = 30;
/// [`ferro_event_value`]: `1` when text input comes from an input method (a composition that was
/// committed) rather than from a key.
pub const FERRO_EVENT_FROM_INPUT_METHOD: i32 = 31;

/// [`ferro_focus_move`]: the next element of the tab order.
pub const FERRO_NAVIGATE_NEXT: i32 = 0;
/// [`ferro_focus_move`]: the previous element of the tab order.
pub const FERRO_NAVIGATE_PREVIOUS: i32 = 1;
/// [`ferro_focus_move`]: the first element of the tab order.
pub const FERRO_NAVIGATE_FIRST: i32 = 2;
/// [`ferro_focus_move`]: the last element of the tab order.
pub const FERRO_NAVIGATE_LAST: i32 = 3;
/// [`ferro_focus_move`]: the nearest element to the left (XY navigation).
pub const FERRO_NAVIGATE_LEFT: i32 = 4;
/// [`ferro_focus_move`]: the nearest element to the right.
pub const FERRO_NAVIGATE_RIGHT: i32 = 5;
/// [`ferro_focus_move`]: the nearest element above.
pub const FERRO_NAVIGATE_UP: i32 = 6;
/// [`ferro_focus_move`]: the nearest element below.
pub const FERRO_NAVIGATE_DOWN: i32 = 7;

/// The composition of an input method being handled (`foreign.rs`): its text and caret.
pub(crate) struct Composition {
    pub(crate) text: String,
    pub(crate) caret: i64,
}

struct State {
    /// The composition while the input callback of a class handles it.
    composition: Option<Composition>,
    /// The text the last `ferro_event_text` of the thread returned, with its NUL.
    text: Vec<u8>,
    /// The physical keys down, for repeats; `None` until something listens to keys.
    keys: Option<Vec<PhysicalKey>>,
    /// The last key-down event seen (its arguments) and whether it was a repeat.
    last: Option<(usize, bool)>,
}

static STATE: UiCell<State> = UiCell::new(State { composition: None, text: Vec::new(), keys: None, last: None });

/// Runs `body` (an input callback of a class) with `composition` as the composition being
/// handled.
pub(crate) fn composing<R>(composition: Composition, body: impl FnOnce() -> R) -> R {
    let previous = STATE.with(|state| state.composition.replace(composition)).ok().flatten();
    struct Restore(Option<Composition>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            let _ = STATE.with(|state| state.composition = previous);
        }
    }
    let _restore = Restore(previous);
    body()
}

fn address(args: &dyn IRoutedEventArgs) -> usize {
    args as *const dyn IRoutedEventArgs as *const () as usize
}

/// Starts telling repeats from first presses: a class handler of every key-down and key-up event
/// of every input element, on the element the event is raised on, which runs before the handlers
/// of the event on that element and its ancestors. Once per process.
pub(crate) fn track_keys() {
    let started = STATE.with(|state| {
        if state.keys.is_some() {
            return false;
        }
        state.keys = Some(Vec::new());
        true
    });
    if !matches!(started, Ok(true)) {
        return;
    }
    let routes = RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE;
    InputElement::key_down_event()
        .add_class_handler_untyped(
            InputElement::TYPE,
            |sender: &Interactive, args: &dyn IRoutedEventArgs| {
                let Some(key) = args_of::<KeyEventArgs>(args) else {
                    return;
                };
                let source: &ferroui_base::FerroObject = sender.upcast();
                if !args.as_routed_event_args().is_source(source) {
                    return;
                }
                let seen = address(args);
                let _ = STATE.with(|state| {
                    let keys = state.keys.get_or_insert_with(Vec::new);
                    let repeat = keys.contains(&key.physical_key);
                    if !repeat {
                        keys.push(key.physical_key);
                    }
                    state.last = Some((seen, repeat));
                });
            },
            routes,
            true,
        )
        .detach();
    InputElement::key_up_event()
        .add_class_handler_untyped(
            InputElement::TYPE,
            |sender: &Interactive, args: &dyn IRoutedEventArgs| {
                let source: &ferroui_base::FerroObject = sender.upcast();
                if !args.as_routed_event_args().is_source(source) {
                    return;
                }
                if let Some(key) = args_of::<KeyEventArgs>(args) {
                    let _ = STATE.with(|state| {
                        if let Some(keys) = state.keys.as_mut() {
                            keys.retain(|down| *down != key.physical_key);
                        }
                    });
                }
            },
            routes,
            true,
        )
        .detach();
}

#[cold]
fn no_field(field: i32) -> Error {
    Error::new(FERRO_NOT_SUPPORTED, format!("the event being handled has no field {field}"))
}

fn modifiers(args: &dyn IRoutedEventArgs) -> Option<KeyModifiers> {
    if let Some(key) = args_of::<KeyEventArgs>(args) {
        return Some(key.key_modifiers);
    }
    if let Some(pointer) = args_of::<PointerEventArgs>(args) {
        return Some(pointer.key_modifiers());
    }
    if let Some(focus) = args_of::<FocusChangedEventArgs>(args) {
        return Some(focus.key_modifiers);
    }
    None
}

fn pointer_value(field: i32, pointer: &PointerEventArgs, args: &dyn IRoutedEventArgs) -> Option<f64> {
    let properties = pointer.properties();
    Some(match field {
        FERRO_EVENT_POINTER_ID => f64::from(pointer.pointer().id()),
        FERRO_EVENT_POINTER_TYPE => match pointer.pointer().type_() {
            PointerType::Mouse => FERRO_POINTER_MOUSE as f64,
            PointerType::Touch => FERRO_POINTER_TOUCH as f64,
            PointerType::Pen => FERRO_POINTER_PEN as f64,
        },
        FERRO_EVENT_PRIMARY => f64::from(u8::from(pointer.pointer().is_primary())),
        FERRO_EVENT_PRESSURE => f64::from(properties.pressure),
        FERRO_EVENT_TWIST => f64::from(properties.twist),
        FERRO_EVENT_TILT_X => f64::from(properties.x_tilt),
        FERRO_EVENT_TILT_Y => f64::from(properties.y_tilt),
        FERRO_EVENT_CONTACT_WIDTH => properties.contact_rect.width,
        FERRO_EVENT_CONTACT_HEIGHT => properties.contact_rect.height,
        FERRO_EVENT_BUTTONS => {
            let mut buttons = 0;
            for (down, bit) in [
                (properties.is_left_button_pressed, FERRO_BUTTON_LEFT),
                (properties.is_right_button_pressed, FERRO_BUTTON_RIGHT),
                (properties.is_middle_button_pressed, FERRO_BUTTON_MIDDLE),
                (properties.is_barrel_button_pressed, FERRO_BUTTON_BARREL),
                (properties.is_eraser, FERRO_BUTTON_ERASER),
            ] {
                if down {
                    buttons |= bit;
                }
            }
            buttons as f64
        }
        FERRO_EVENT_CLICK_COUNT => f64::from(args_of::<PointerPressedEventArgs>(args)?.click_count()),
        FERRO_EVENT_TIMESTAMP => pointer.timestamp() as f64,
        _ => return None,
    })
}

fn value(field: i32, args: &dyn IRoutedEventArgs) -> Result<f64> {
    let routed = args.as_routed_event_args();
    match field {
        FERRO_EVENT_HANDLED => return Ok(f64::from(u8::from(routed.handled()))),
        FERRO_EVENT_ROUTE => return Ok(f64::from(routed.route().bits())),
        FERRO_EVENT_MODIFIERS => {
            return modifiers(args).map(|keys| f64::from(keys.bits())).ok_or_else(|| no_field(field));
        }
        _ => {}
    }
    if let Some(key) = args_of::<KeyEventArgs>(args) {
        match field {
            FERRO_EVENT_KEY => return Ok(key.key as i64 as f64),
            FERRO_EVENT_PHYSICAL_KEY => return Ok(key.physical_key as i64 as f64),
            FERRO_EVENT_KEY_DEVICE => {
                return Ok(match key.key_device_type {
                    KeyDeviceType::Keyboard => FERRO_KEY_DEVICE_KEYBOARD,
                    KeyDeviceType::Gamepad => FERRO_KEY_DEVICE_GAMEPAD,
                    KeyDeviceType::Remote => FERRO_KEY_DEVICE_REMOTE,
                } as f64)
            }
            FERRO_EVENT_REPEAT => {
                let seen = address(args);
                let repeat = STATE.with(|state| {
                    state.keys.as_ref()?;
                    Some(state.last.is_some_and(|(known, repeat)| known == seen && repeat))
                })?;
                return repeat.map(|repeat| f64::from(u8::from(repeat))).ok_or_else(|| {
                    Error::new(FERRO_INVALID_STATE, "repeats are told once a key event is subscribed or a class takes keys")
                });
            }
            _ => {}
        }
    }
    if let Some(wheel) = args_of::<PointerWheelEventArgs>(args) {
        match field {
            FERRO_EVENT_WHEEL_X => return Ok(wheel.delta().x),
            FERRO_EVENT_WHEEL_Y => return Ok(wheel.delta().y),
            FERRO_EVENT_WHEEL_PIXELS_X | FERRO_EVENT_WHEEL_PIXELS_Y => {
                return match wheel.platform_delta() {
                    Some(PlatformWheelDelta::MacOS { delta, is_precise: true }) => {
                        Ok(if field == FERRO_EVENT_WHEEL_PIXELS_X { delta.x } else { delta.y })
                    }
                    _ => Err(Error::new(FERRO_NOT_SUPPORTED, "the device of the wheel reports no pixels")),
                };
            }
            _ => {}
        }
    }
    if let Some(pointer) = args_of::<PointerEventArgs>(args) {
        if let Some(value) = pointer_value(field, pointer, args) {
            return Ok(value);
        }
    }
    if let Some(pinch) = args_of::<PinchEventArgs>(args) {
        match field {
            FERRO_EVENT_SCALE => return Ok(pinch.scale()),
            FERRO_EVENT_ANGLE => return Ok(pinch.angle()),
            FERRO_EVENT_ANGLE_DELTA => return Ok(pinch.angle_delta()),
            _ => {}
        }
    }
    let delta = args_of::<ScrollGestureEventArgs>(args)
        .map(|gesture| gesture.delta())
        .or_else(|| args_of::<PointerDeltaEventArgs>(args).map(|gesture| gesture.delta()));
    if let Some(delta) = delta {
        match field {
            FERRO_EVENT_DELTA_X => return Ok(delta.x),
            FERRO_EVENT_DELTA_Y => return Ok(delta.y),
            _ => {}
        }
    }
    if let Some(focus) = args_of::<FocusChangedEventArgs>(args) {
        if field == FERRO_EVENT_NAVIGATION_METHOD {
            return Ok(focus.navigation_method as i64 as f64);
        }
    }
    if let Some(text) = args_of::<TextInputEventArgs>(args) {
        if field == FERRO_EVENT_FROM_INPUT_METHOD {
            return Ok(f64::from(u8::from(text.is_from_input_method())));
        }
    }
    Err(no_field(field))
}

/// One field of the event being handled (`FERRO_EVENT_*`), as a number: integers (key codes, IDs,
/// bits) are exact. From inside the handler of a routed event or an input callback of a class;
/// NaN on a failure (recorded: [`FERRO_INVALID_STATE`] outside a handler, [`FERRO_NOT_SUPPORTED`]
/// for a field the event does not have). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_event_value(field: i32) -> f64 {
    guard(f64::NAN, || {
        let composed = if field == FERRO_EVENT_CARET {
            STATE.with(|state| state.composition.as_ref().map(|composition| composition.caret as f64)).ok().flatten()
        } else {
            None
        };
        let read = match composed {
            Some(caret) => Ok(caret),
            None => with_current(|args| value(field, args)),
        };
        read.unwrap_or_else(|error| {
            error.record();
            f64::NAN
        })
    })
}

/// The text of the event being handled: the text of text input (`TextInput`, a committed
/// composition), the composition of an input method (`FERRO_INPUT_COMPOSITION` of a class), or the
/// character of a key event (its symbol); NUL-terminated, owned by the library until the next call
/// of `ferro_event_text` on the thread. `NULL` on a failure (recorded). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_event_text() -> *const c_char {
    guard(std::ptr::null(), || {
        let composed = STATE.with(|state| state.composition.as_ref().map(|composition| composition.text.clone()));
        let text = match composed {
            Ok(Some(text)) => Ok(text),
            Ok(None) => with_current(|args| {
                if let Some(input) = args_of::<TextInputEventArgs>(args) {
                    return Ok(input.text.clone().unwrap_or_default());
                }
                if let Some(key) = args_of::<KeyEventArgs>(args) {
                    return Ok(key.key_symbol.clone().unwrap_or_default());
                }
                Err(Error::new(FERRO_NOT_SUPPORTED, "the event being handled has no text"))
            }),
            Err(error) => Err(error),
        };
        let stored = text.and_then(|text| {
            // A NUL inside the text ends it, as in every string the library hands out.
            let text = text.split('\0').next().unwrap_or_default().to_owned();
            STATE.with(|state| {
                state.text.clear();
                state.text.extend_from_slice(text.as_bytes());
                state.text.push(0);
                state.text.as_ptr().cast::<c_char>()
            })
        });
        stored.unwrap_or_else(|error| {
            error.record();
            std::ptr::null()
        })
    })
}

/// Marks the event being handled as handled (`true`), so the handlers further along its route that
/// do not ask for handled events do not see it, or as not handled. UI thread only, in a handler.
#[no_mangle]
pub extern "C" fn ferro_event_set_handled(handled: bool) -> FerroStatus {
    status(|| {
        with_current(|args| {
            args.set_handled(handled);
            Ok(())
        })
    })
}

/// The object the event being handled was raised on first (its original source, which a handler
/// on an ancestor tells apart from the sender), with one reference counted (release it), or `0`
/// (recorded). UI thread only, in a handler.
#[no_mangle]
pub extern "C" fn ferro_event_source() -> FerroHandle {
    guard(0, || {
        let found = with_current(|args| {
            args.as_routed_event_args()
                .source()
                .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "the event being handled has no source"))
        })
        .and_then(handles::insert);
        found.unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

/// Captures the pointer of the pointer event being handled to `object` (an input element): its
/// moves and its release go to the object until the capture ends, also outside the object (a
/// drag of a fader). `0` releases the capture. A `PointerCaptureLost` event (or
/// `FERRO_INPUT_CAPTURE_LOST` of a class) tells when it ends. UI thread only, in a handler.
#[no_mangle]
pub extern "C" fn ferro_event_capture(object: FerroHandle) -> FerroStatus {
    status(|| {
        thread::check()?;
        let target = match object {
            0 => None,
            handle => {
                let object = handles::get(handle)?;
                Some(object.cast::<InputElement>().ok_or_else(|| {
                    Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not an input element", object.get_type().name()))
                })?)
            }
        };
        with_current(|args| {
            let pointer = args_of::<PointerEventArgs>(args)
                .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "the event being handled is not a pointer event"))?;
            pointer.pointer().capture(target.as_ref());
            Ok(())
        })
    })
}

/// Moves the keyboard focus from the focus of the window of `from` (an element of that window) in
/// `direction` (`FERRO_NAVIGATE_*`): the tab order (next, previous, first, last), or XY navigation
/// to the nearest element in a direction, as the arrow keys of a keyboard, the directional pad of
/// a gamepad or a remote move it. [`FERRO_INVALID_STATE`] when nothing takes the focus that way.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_focus_move(from: FerroHandle, direction: i32) -> FerroStatus {
    status(|| {
        thread::check()?;
        let direction = match direction {
            FERRO_NAVIGATE_NEXT => NavigationDirection::Next,
            FERRO_NAVIGATE_PREVIOUS => NavigationDirection::Previous,
            FERRO_NAVIGATE_FIRST => NavigationDirection::First,
            FERRO_NAVIGATE_LAST => NavigationDirection::Last,
            FERRO_NAVIGATE_LEFT => NavigationDirection::Left,
            FERRO_NAVIGATE_RIGHT => NavigationDirection::Right,
            FERRO_NAVIGATE_UP => NavigationDirection::Up,
            FERRO_NAVIGATE_DOWN => NavigationDirection::Down,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{direction} is not a direction"))),
        };
        let object = handles::get(from)?;
        let element = object.cast::<InputElement>().ok_or_else(|| {
            Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not an input element", object.get_type().name()))
        })?;
        let manager = FocusManager::get_focus_manager(&element)
            .ok_or_else(|| Error::new(FERRO_INVALID_STATE, "the element is not in a window"))?;
        let focus_tab_stop = |target| manager.focus(Some(&target), NavigationMethod::Tab, KeyModifiers::NONE);
        let moved = match direction {
            NavigationDirection::First => manager.find_first_focusable_element().is_some_and(focus_tab_stop),
            NavigationDirection::Last => manager.find_last_focusable_element().is_some_and(focus_tab_stop),
            _ => manager.try_move_focus(direction, None),
        };
        if moved {
            Ok(())
        } else {
            Err(Error::new(FERRO_INVALID_STATE, "no element takes the focus in that direction"))
        }
    })
}

/// Owned `user_data` + `release` guard for [`ferro_focus_set_adorner`], ensuring `release` runs
/// once whether the adorner template is later dropped or installation fails early.
struct AdornerUserData {
    user_data: *mut c_void,
    release: FerroReleaseFn,
}

impl Drop for AdornerUserData {
    fn drop(&mut self) {
        if let Some(release) = self.release {
            // SAFETY: the caller gave `release` for `user_data`.
            unsafe { release(self.user_data) };
        }
    }
}

/// A focus adorner template backed by a C callback ([`ferro_focus_set_adorner`], #2384).
struct ForeignFocusAdorner {
    build: unsafe extern "C" fn(*mut c_void, FerroHandle) -> FerroHandle,
    data: AdornerUserData,
    target: WeakRef<Control>,
}

impl ForeignFocusAdorner {
    fn make(&self) -> Option<Ref<Control>> {
        let target = self.target.upgrade()?;
        let object: &FerroObject = (*target).upcast();
        let (target_handle, made) = match handles::find(handles::address(object)) {
            Some(handle) => (handle, false),
            None => (handles::insert(object.to_ref()).ok()?, true),
        };
        // SAFETY: the caller gave a `FerroFocusAdornerFn` callback and its `user_data`.
        let returned = unsafe { (self.build)(self.data.user_data, target_handle) };
        let adorner = match returned {
            0 => None,
            handle => handles::get(handle).ok().and_then(|object| object.cast::<Control>()),
        };
        if returned != 0 && returned != target_handle {
            // Take over the reference the callback returned, matching `ferro_items_set_template`.
            let _ = handles::release(returned);
        }
        if made {
            let _ = handles::release(target_handle);
        }
        adorner
    }
}

impl ITemplate for ForeignFocusAdorner {
    fn build(&self) -> ferroui_base::BoxedValue {
        Rc::new(self.make())
    }
}

impl ITemplateOf<Option<Ref<Control>>> for ForeignFocusAdorner {
    fn build_typed(&self) -> Option<Ref<Control>> {
        self.make()
    }
}

/// Sets a custom focus adorner template on `control` (a [`Control`], including C-registered
/// controls derived from `FERRO_BASE_CONTROL`, across desktop, mobile, and browser WebAssembly;
/// #2384).
///
/// When `build` is non-NULL, FerroUI calls `build(user_data, control)` whenever keyboard or
/// directional focus enters `control` and places the returned `Control` handle in the window's
/// `AdornerLayer` (taking ownership of the returned handle; returning `0` paints no adorner).
/// When `build` is NULL, the control's focus adorner is suppressed (`FocusAdorner = None`),
/// overriding the layer's default adorner. Call `ferro_clear(control, ferro_property_id("FocusAdorner", -1))`
/// to restore the layer's default focus adorner. `release` (which may be NULL) is called with
/// `user_data` once the template is replaced, cleared, dropped with the control, or if this call
/// fails. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_focus_set_adorner(
    control: FerroHandle,
    build: FerroFocusAdornerFn,
    user_data: *mut c_void,
    release: FerroReleaseFn,
) -> FerroStatus {
    let data = AdornerUserData { user_data, release };
    status(|| {
        thread::check()?;
        let object = handles::get(control)?;
        let control = object.cast::<Control>().ok_or_else(|| {
            Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not a control", object.get_type().name()))
        })?;
        match build {
            Some(build) => {
                let template: Rc<dyn ITemplateOf<Option<Ref<Control>>>> =
                    Rc::new(ForeignFocusAdorner { build, data, target: control.downgrade() });
                control.set_focus_adorner(Some(template));
            }
            None => {
                drop(data);
                control.set_focus_adorner(None);
            }
        }
        Ok(())
    })
}
