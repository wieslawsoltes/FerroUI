//! UI-agnostic raw input events emitted by platform windowing backends.
//!
//! Standalone consumers (such as `ferroui-window`) receive [`PlatformRawInputEvent`]
//! directly without `IInputRoot`, `IInputDevice`, or routed UI events. FerroUI's
//! `PresentationSource` adapts these events centrally into UI `IRawInputEventArgs`.

use super::{
    DragDropEffects, IDataTransfer, IntermediatePoints, Key, KeyDeviceType, KeyModifiers, PhysicalKey,
    PlatformKeyInfo, PlatformWheelDelta, PointerType, RawInputModifiers,
};
#[cfg(feature = "trackpad-scroll")]
use super::PointerWheelGesture;
use ferroui_geometry::{Point, Rect, Size, Vector};
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Unique identifier for a platform top-level window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WindowId(pub u64);

impl WindowId {
    /// Sentinel value representing no window.
    pub const NONE: WindowId = WindowId(0);

    /// Allocates a new process-unique non-zero [`WindowId`].
    pub fn next() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        Self(NEXT_ID.fetch_add(1, Ordering::Relaxed))
    }

    /// Constructs a stable identifier from an object address.
    #[inline]
    pub fn from_ptr(ptr: *const ()) -> Self {
        Self(ptr as usize as u64)
    }

    /// Returns the raw numeric identifier.
    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// Identifier of an input device reported by a platform backend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct InputDeviceId(pub u64);

impl InputDeviceId {
    /// Default primary device of a given [`InputDeviceKind`].
    pub const PRIMARY: InputDeviceId = InputDeviceId(0);

    /// Constructs a device identifier from a raw numeric value.
    #[inline]
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    /// Returns the raw numeric identifier.
    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// The category of input device that produced a [`PlatformRawInputEvent`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InputDeviceKind {
    #[default]
    Mouse,
    Keyboard,
    Touch,
    Pen,
    DragDrop,
}

/// Information describing the pointer interaction that initiated a window
/// move/resize drag or an OS drag-and-drop session.
///
/// Replaces `&PointerPressedEventArgs` on `IWindowImpl::begin_move_drag`,
/// `IWindowImpl::begin_resize_drag`, and `IPlatformDragSource::do_drag_drop_async`.
#[derive(Clone)]
pub struct WindowDragTrigger {
    /// Pointer position in top-level client DIPs, if known.
    pub pointer_position: Option<Point>,
    /// Whether the triggering pointer is the primary pointer of its kind.
    pub is_primary: bool,
    /// Kind of pointer that triggered the drag (mouse, touch, pen).
    pub pointer_type: PointerType,
    /// Keyboard modifiers held when the drag began.
    pub key_modifiers: KeyModifiers,
    /// Raw input modifiers (including pressed mouse buttons) held when the drag began.
    pub input_modifiers: RawInputModifiers,
    /// Optional numeric platform event serial/cookie.
    pub platform_event_cookie: Option<u64>,
    /// Optional opaque platform event cookie (e.g. Wayland serial/seat cookie).
    pub platform_cookie_data: Option<Rc<dyn Any>>,
}

impl Default for WindowDragTrigger {
    fn default() -> Self {
        Self {
            pointer_position: None,
            is_primary: true,
            pointer_type: PointerType::Mouse,
            key_modifiers: KeyModifiers::NONE,
            input_modifiers: RawInputModifiers::NONE,
            platform_event_cookie: None,
            platform_cookie_data: None,
        }
    }
}

impl std::fmt::Debug for WindowDragTrigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WindowDragTrigger")
            .field("pointer_position", &self.pointer_position)
            .field("is_primary", &self.is_primary)
            .field("pointer_type", &self.pointer_type)
            .field("key_modifiers", &self.key_modifiers)
            .field("input_modifiers", &self.input_modifiers)
            .field("platform_event_cookie", &self.platform_event_cookie)
            .field("has_platform_cookie_data", &self.platform_cookie_data.is_some())
            .finish()
    }
}

/// The kinds of raw key events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RawKeyEventType {
    KeyDown,
    KeyUp,
}

/// The kinds of raw pointer events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RawPointerEventType {
    LeaveWindow,
    LeftButtonDown,
    LeftButtonUp,
    RightButtonDown,
    RightButtonUp,
    MiddleButtonDown,
    MiddleButtonUp,
    XButton1Down,
    XButton1Up,
    XButton2Down,
    XButton2Up,
    Move,
    Wheel,
    NonClientLeftButtonDown,
    TouchBegin,
    TouchUpdate,
    TouchEnd,
    TouchCancel,
    Magnify,
    Rotate,
    Swipe,
    CancelCapture,
}

/// The kinds of raw drag-and-drop events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RawDragEventType {
    DragEnter,
    DragOver,
    DragLeave,
    Drop,
}

/// The position and pen state of a raw pointer event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawPointerPoint {
    /// Pointer position, in client DIPs.
    pub position: Point,
    pub twist: f32,
    pub pressure: f32,
    pub x_tilt: f32,
    pub y_tilt: f32,
    contact_rect: Option<Rect>,
}

impl Default for RawPointerPoint {
    fn default() -> Self {
        Self::new()
    }
}

impl RawPointerPoint {
    /// Creates a raw pointer point at the origin with default pressure.
    pub fn new() -> Self {
        Self { position: Point::default(), twist: 0.0, pressure: 0.5, x_tilt: 0.0, y_tilt: 0.0, contact_rect: None }
    }

    /// Creates a raw pointer point at the given position with default pressure.
    pub fn at(position: Point) -> Self {
        Self { position, ..Self::new() }
    }

    /// The contact rectangle of the pointer, defaulting to a zero-size rect at [`position`](Self::position).
    pub fn contact_rect(&self) -> Rect {
        self.contact_rect.unwrap_or_else(|| Rect::from_position_size(self.position, Size::default()))
    }

    /// Sets the contact rectangle of the pointer.
    pub fn set_contact_rect(&mut self, value: Rect) {
        self.contact_rect = Some(value);
    }
}

/// Arguments of a raw size change event.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawSizeEventArgs {
    size: Size,
}

impl RawSizeEventArgs {
    pub const fn new(size: Size) -> Self {
        Self { size }
    }

    pub const fn from_width_height(width: f64, height: f64) -> Self {
        Self { size: Size::new(width, height) }
    }

    pub const fn size(&self) -> Size {
        self.size
    }
}

/// Payload for a keyboard press or release event.
pub struct PlatformRawKeyEvent {
    pub event_type: RawKeyEventType,
    pub key: Key,
    pub modifiers: RawInputModifiers,
    pub physical_key: PhysicalKey,
    pub key_device_type: KeyDeviceType,
    pub key_symbol: Option<String>,
    pub key_text: Option<String>,
    pub alternate_key_text: Option<String>,
    pub consumed_modifiers: Option<RawInputModifiers>,
    pub platform_key_info: Option<PlatformKeyInfo>,
    pub platform_event_cookie: Option<u64>,
    pub platform_cookie_data: Option<Rc<dyn Any>>,
}

/// Payload for a committed text input event.
pub struct PlatformRawTextEvent {
    pub text: String,
    pub from_input_method: bool,
    /// Opaque managed IME commit token (used by FerroUI's `TextInputMethodConnection`).
    pub input_method_commit: Option<Rc<dyn Any>>,
}

impl PlatformRawTextEvent {
    /// Creates a plain committed text input event.
    pub fn new(text: String) -> Self {
        Self { text, from_input_method: false, input_method_commit: None }
    }
}

/// Payload for a mouse or pen pointer event.
pub struct PlatformRawPointerEvent {
    pub event_type: RawPointerEventType,
    pub point: RawPointerPoint,
    pub raw_pointer_id: i64,
    pub input_modifiers: RawInputModifiers,
    pub intermediate_points: Option<IntermediatePoints>,
    pub platform_event_cookie: Option<u64>,
    pub platform_cookie_data: Option<Rc<dyn Any>>,
}

impl PlatformRawPointerEvent {
    /// Creates a pointer event with default pointer ID and no intermediate points or cookie.
    pub fn new(event_type: RawPointerEventType, point: RawPointerPoint, input_modifiers: RawInputModifiers) -> Self {
        Self {
            event_type,
            point,
            raw_pointer_id: 0,
            input_modifiers,
            intermediate_points: None,
            platform_event_cookie: None,
            platform_cookie_data: None,
        }
    }
}

/// Payload for a mouse wheel or trackpad scroll event.
pub struct PlatformRawWheelEvent {
    pub point: RawPointerPoint,
    pub raw_pointer_id: i64,
    pub delta: Vector,
    pub platform_delta: Option<PlatformWheelDelta>,
    pub input_modifiers: RawInputModifiers,
    #[cfg(feature = "trackpad-scroll")]
    pub gesture: Option<PointerWheelGesture>,
    pub platform_event_cookie: Option<u64>,
    pub platform_cookie_data: Option<Rc<dyn Any>>,
}

impl PlatformRawWheelEvent {
    /// Creates a wheel event without trackpad gesture metadata.
    pub fn new(point: RawPointerPoint, delta: Vector, input_modifiers: RawInputModifiers) -> Self {
        Self {
            point,
            raw_pointer_id: 0,
            delta,
            platform_delta: None,
            input_modifiers,
            #[cfg(feature = "trackpad-scroll")]
            gesture: None,
            platform_event_cookie: None,
            platform_cookie_data: None,
        }
    }

    /// Returns the trackpad scroll gesture phase when the `trackpad-scroll` feature is enabled.
    #[cfg(feature = "trackpad-scroll")]
    #[inline]
    pub fn gesture(&self) -> Option<PointerWheelGesture> {
        self.gesture
    }
}

/// Payload for a touch contact event.
pub struct PlatformRawTouchEvent {
    pub event_type: RawPointerEventType,
    pub point: RawPointerPoint,
    pub raw_pointer_id: i64,
    pub input_modifiers: RawInputModifiers,
    pub intermediate_points: Option<IntermediatePoints>,
    pub platform_event_cookie: Option<u64>,
    pub platform_cookie_data: Option<Rc<dyn Any>>,
}

impl PlatformRawTouchEvent {
    /// Creates a touch contact event with no intermediate points or cookie.
    pub fn new(
        event_type: RawPointerEventType,
        point: RawPointerPoint,
        raw_pointer_id: i64,
        input_modifiers: RawInputModifiers,
    ) -> Self {
        Self {
            event_type,
            point,
            raw_pointer_id,
            input_modifiers,
            intermediate_points: None,
            platform_event_cookie: None,
            platform_cookie_data: None,
        }
    }
}

/// Payload for a touchpad gesture event (magnify, rotate, swipe).
pub struct PlatformRawGestureEvent {
    pub event_type: RawPointerEventType,
    pub position: Point,
    pub delta: Vector,
    pub input_modifiers: RawInputModifiers,
}

/// Payload for a platform drag-and-drop target event.
pub struct PlatformRawDragEvent {
    pub event_type: RawDragEventType,
    pub location: Cell<Point>,
    pub data_transfer: Rc<dyn IDataTransfer>,
    pub effects: Cell<DragDropEffects>,
    pub input_modifiers: RawInputModifiers,
}

/// Discriminated payload of a [`PlatformRawInputEvent`].
pub enum PlatformRawInputEventKind {
    Key(PlatformRawKeyEvent),
    Text(PlatformRawTextEvent),
    Pointer(PlatformRawPointerEvent),
    Wheel(PlatformRawWheelEvent),
    Touch(PlatformRawTouchEvent),
    Gesture(PlatformRawGestureEvent),
    Drag(PlatformRawDragEvent),
}

/// A UI-agnostic raw input event produced by an OS windowing backend.
pub struct PlatformRawInputEvent {
    window_id: WindowId,
    device_id: InputDeviceId,
    device_kind: InputDeviceKind,
    timestamp: Cell<u64>,
    handled: Cell<bool>,
    kind: PlatformRawInputEventKind,
    /// Optional opaque device identity hint used during incremental migration
    /// so UI adapters can preserve exact input-device references when provided.
    #[doc(hidden)]
    pub device_hint: Option<Rc<dyn Any>>,
}

impl PlatformRawInputEvent {
    /// Creates a new platform raw input event.
    pub fn new(
        window_id: WindowId,
        device_id: InputDeviceId,
        device_kind: InputDeviceKind,
        timestamp: u64,
        kind: PlatformRawInputEventKind,
    ) -> Self {
        Self {
            window_id,
            device_id,
            device_kind,
            timestamp: Cell::new(timestamp),
            handled: Cell::new(false),
            kind,
            device_hint: None,
        }
    }

    /// Attaches an opaque device identity hint.
    #[doc(hidden)]
    pub fn with_device_hint(mut self, hint: Option<Rc<dyn Any>>) -> Self {
        self.device_hint = hint;
        self
    }

    /// Identifier of the window that received the event.
    #[inline]
    pub fn window_id(&self) -> WindowId {
        self.window_id
    }

    /// Identifier of the input device that originated the event.
    #[inline]
    pub fn device_id(&self) -> InputDeviceId {
        self.device_id
    }

    /// Category of the input device that originated the event.
    #[inline]
    pub fn device_kind(&self) -> InputDeviceKind {
        self.device_kind
    }

    /// Platform timestamp associated with the event.
    #[inline]
    pub fn timestamp(&self) -> u64 {
        self.timestamp.get()
    }

    /// Updates the platform timestamp associated with the event.
    #[inline]
    pub fn set_timestamp(&self, value: u64) {
        self.timestamp.set(value);
    }

    /// Whether the consumer marked this event as handled.
    #[inline]
    pub fn handled(&self) -> bool {
        self.handled.get()
    }

    /// Marks this event as handled or unhandled.
    #[inline]
    pub fn set_handled(&self, value: bool) {
        self.handled.set(value);
    }

    /// The event payload.
    #[inline]
    pub fn kind(&self) -> &PlatformRawInputEventKind {
        &self.kind
    }

    /// Mutable access to the event payload before wrapping in `Rc`.
    #[inline]
    pub fn kind_mut(&mut self) -> &mut PlatformRawInputEventKind {
        &mut self.kind
    }

    /// Convenience helper for reading accepted drag effects on a `Drag` event.
    #[inline]
    pub fn drag_effects(&self) -> Option<DragDropEffects> {
        match &self.kind {
            PlatformRawInputEventKind::Drag(drag) => Some(drag.effects.get()),
            _ => None,
        }
    }

    /// Convenience helper for updating accepted drag effects on a `Drag` event.
    #[inline]
    pub fn set_drag_effects(&self, effects: DragDropEffects) {
        if let PlatformRawInputEventKind::Drag(drag) = &self.kind {
            drag.effects.set(effects);
        }
    }
}
