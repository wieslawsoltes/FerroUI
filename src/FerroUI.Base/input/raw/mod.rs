//! Raw input events: input as reported by the platform, before it is
//! turned into routed events by the input devices.

mod i_drag_drop_device;
mod raw_drag_event;
mod raw_input_event_args;
mod raw_input_helpers;
mod raw_key_event_args;
mod raw_mouse_wheel_event_args;
mod raw_pointer_event_args;
mod raw_pointer_gesture_event_args;
mod raw_text_input_event_args;
mod raw_touch_event_args;

pub use ferroui_windowing_contracts::input::raw::{
    InputDeviceId, InputDeviceKind, PlatformRawDragEvent, PlatformRawGestureEvent, PlatformRawInputEvent,
    PlatformRawInputEventKind, PlatformRawKeyEvent, PlatformRawPointerEvent, PlatformRawTextEvent,
    PlatformRawTouchEvent, PlatformRawWheelEvent, RawDragEventType, RawKeyEventType, RawPointerEventType,
    RawPointerPoint, RawSizeEventArgs, WindowDragTrigger, WindowId,
};
pub use i_drag_drop_device::IDragDropDevice;
pub use raw_drag_event::RawDragEvent;
pub use raw_input_event_args::{IRawInputEventArgs, RawInputEventArgs};
pub use raw_input_helpers::{dispatch_legacy_raw_input_event, to_platform_raw_input_event};
pub use raw_key_event_args::RawKeyEventArgs;
pub use raw_mouse_wheel_event_args::RawMouseWheelEventArgs;
pub use raw_pointer_event_args::RawPointerEventArgs;
pub use raw_pointer_gesture_event_args::RawPointerGestureEventArgs;
pub use raw_text_input_event_args::RawTextInputEventArgs;
pub use raw_touch_event_args::RawTouchEventArgs;
