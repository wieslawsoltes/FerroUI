//! Strongly-typed windowing, input, IME, drag-and-drop, and lifecycle events.

use ferroui_geometry::{PixelPoint, PixelSize, Point, Rect, Size, Vector};
use ferroui_windowing_contracts::input::{
    DragDropEffects, IDataTransfer, InputDeviceId, InputDeviceKind, Key, KeyDeviceType, PhysicalKey,
    PlatformRawInputEvent, PlatformRawInputEventKind, RawDragEventType, RawInputModifiers, RawKeyEventType,
    RawPointerEventType, RawPointerPoint, WindowId,
};
use ferroui_windowing_contracts::platform::{
    PlatformThemeVariant, WindowCloseReason, WindowResizeReason, WindowState,
};
use std::rc::Rc;
use std::time::Instant;

/// Whether a key or button was pressed or released.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ElementState {
    Pressed,
    Released,
}

/// Mouse or pointer button identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    Other(u16),
}

/// Lifecycle phase of a touch contact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TouchPhase {
    Started,
    Moved,
    Ended,
    Cancelled,
}

/// Phase of an OS drag-and-drop operation over a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DragDropEventKind {
    Entered,
    Moved,
    Left,
    Dropped,
}

/// Input Method Editor (IME) composition lifecycle event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImeEvent {
    /// IME composition became active for the window.
    Enabled,
    /// Preedit (composing) string and optional UTF-16 cursor/selection range.
    Preedit { text: String, cursor: Option<(usize, usize)> },
    /// Committed text produced by the IME.
    Commit(String),
    /// IME composition ended / was disabled.
    Disabled,
}

/// Strongly-typed keyboard key press/release event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyboardEvent {
    pub state: ElementState,
    pub key: Key,
    pub physical_key: PhysicalKey,
    pub modifiers: RawInputModifiers,
    pub device_id: InputDeviceId,
    pub device_type: KeyDeviceType,
    pub key_symbol: Option<String>,
    pub text: Option<String>,
    pub timestamp: u64,
}

/// Committed text input event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextInputEvent {
    pub text: String,
    pub from_input_method: bool,
    pub device_id: InputDeviceId,
    pub timestamp: u64,
}

/// Pointer motion or window-leave event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerMovedEvent {
    pub position: Point,
    pub point: RawPointerPoint,
    pub pointer_id: i64,
    pub device_id: InputDeviceId,
    pub device_kind: InputDeviceKind,
    pub modifiers: RawInputModifiers,
    pub left_window: bool,
    pub timestamp: u64,
}

/// Pointer button press or release event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerButtonEvent {
    pub button: MouseButton,
    pub state: ElementState,
    pub position: Point,
    pub point: RawPointerPoint,
    pub pointer_id: i64,
    pub device_id: InputDeviceId,
    pub device_kind: InputDeviceKind,
    pub modifiers: RawInputModifiers,
    pub timestamp: u64,
}

/// Mouse wheel or trackpad scroll event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerWheelEvent {
    pub position: Point,
    pub delta: Vector,
    pub pointer_id: i64,
    pub device_id: InputDeviceId,
    pub modifiers: RawInputModifiers,
    pub timestamp: u64,
}

/// Multi-touch contact event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchEvent {
    pub phase: TouchPhase,
    pub pointer_id: i64,
    pub position: Point,
    pub point: RawPointerPoint,
    pub device_id: InputDeviceId,
    pub modifiers: RawInputModifiers,
    pub timestamp: u64,
}

/// Trackpad / touchscreen pinch, rotate, or swipe gesture event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinchGestureEvent {
    pub kind: RawPointerEventType,
    pub position: Point,
    pub delta: Vector,
    pub device_id: InputDeviceId,
    pub modifiers: RawInputModifiers,
    pub timestamp: u64,
}

/// OS drag-and-drop target event delivered to a window.
#[derive(Clone)]
pub struct DragDropEvent {
    pub kind: DragDropEventKind,
    pub position: Point,
    pub effects: DragDropEffects,
    pub data_transfer: Rc<dyn IDataTransfer>,
    pub modifiers: RawInputModifiers,
    pub timestamp: u64,
}

impl std::fmt::Debug for DragDropEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DragDropEvent")
            .field("kind", &self.kind)
            .field("position", &self.position)
            .field("effects", &self.effects)
            .field("modifiers", &self.modifiers)
            .field("timestamp", &self.timestamp)
            .finish()
    }
}

/// Strongly-typed window event covering lifecycle, geometry, rendering, input,
/// gestures, drag-and-drop, theme changes, occlusion, and IME.
#[derive(Clone, Debug)]
pub enum WindowEvent {
    /// Window client size changed (logical DIPs + physical pixels + resize reason).
    Resized { size: Size, physical_size: PixelSize, reason: WindowResizeReason },
    /// Window top-left position changed in physical desktop pixels.
    Moved(PixelPoint),
    /// Display scale factor changed for the window.
    ScaleFactorChanged { scale_factor: f64, new_inner_size: Size },
    /// Window gained (`true`) or lost (`false`) keyboard focus.
    Focused(bool),
    /// User or OS requested that the window close.
    CloseRequested { reason: WindowCloseReason },
    /// Underlying native window was destroyed.
    Destroyed,
    /// Window needs a redraw over `dirty_rect` (logical client coordinates).
    RedrawRequested { dirty_rect: Rect },
    /// Keyboard press or release.
    KeyboardInput(KeyboardEvent),
    /// Committed text input.
    TextInput(TextInputEvent),
    /// Pointer movement (or pointer leaving the window).
    PointerMoved(PointerMovedEvent),
    /// Pointer button press or release.
    PointerButton(PointerButtonEvent),
    /// Mouse wheel or trackpad scroll.
    PointerWheel(PointerWheelEvent),
    /// Multi-touch contact event.
    Touch(TouchEvent),
    /// Pinch / magnify / rotate / swipe gesture.
    PinchGesture(PinchGestureEvent),
    /// OS drag-and-drop enter/over/leave/drop event.
    DragDrop(DragDropEvent),
    /// System theme variant changed (Light/Dark).
    ThemeChanged(PlatformThemeVariant),
    /// Window became occluded (`true`) or visible again (`false`).
    Occluded(bool),
    /// Window minimized/maximized/fullscreen/normal state changed.
    WindowStateChanged(WindowState),
    /// Pointer entered the window client area.
    PointerEntered {
        position: Point,
        pointer_id: i64,
        device_id: InputDeviceId,
        device_kind: InputDeviceKind,
        timestamp: u64,
    },
    /// Pointer left the window client area.
    PointerLeft {
        position: Point,
        pointer_id: i64,
        device_id: InputDeviceId,
        device_kind: InputDeviceKind,
        timestamp: u64,
    },
    /// Input Method Editor composition event.
    Ime(ImeEvent),
    /// Host-posted custom numeric user event `(tag, payload)` via [`EventLoopProxy::post_user_event`](crate::EventLoopProxy::post_user_event).
    UserEvent(u64, u64),
}

/// Controls how [`EventLoop::run_app`](crate::EventLoop::run_app) waits between iterations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlFlow {
    /// Continuously poll without sleeping (suited to real-time game/render loops).
    Poll,
    /// Sleep until the next OS, timer, or [`EventLoopProxy`](crate::EventLoopProxy) event arrives.
    #[default]
    Wait,
    /// Sleep until `Instant` or until an event arrives earlier.
    WaitUntil(Instant),
    /// Exit the event loop cleanly after draining pending events.
    Exit,
}

/// Unified event enum yielded by [`EventLoop::pump_events_collect`](crate::EventLoop::pump_events_collect).
#[derive(Clone, Debug)]
pub enum Event<T = ()> {
    /// Application resumed and is ready to create windows and render.
    Resumed,
    /// Application suspended (e.g. mobile backgrounding).
    Suspended,
    /// Event delivered to a specific window.
    WindowEvent { window_id: WindowId, event: WindowEvent },
    /// Custom user event sent through [`EventLoopProxy`](crate::EventLoopProxy).
    UserEvent(T),
    /// All currently queued events have been processed; the loop is about to wait.
    AboutToWait,
    /// OS requested trimming memory caches.
    MemoryWarning,
    /// Event loop is terminating.
    Exiting,
}

/// Result returned by [`EventLoop::pump_events`](crate::EventLoop::pump_events).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PumpStatus {
    /// The event loop is still active and can be pumped again.
    Continue,
    /// The application requested exit (e.g. via [`ActiveEventLoop::exit`](crate::ActiveEventLoop::exit)).
    Exit,
}

/// Translates a low-level [`PlatformRawInputEvent`] from `ferroui-windowing-contracts`
/// into a high-level [`WindowEvent`].
pub fn translate_raw_input(raw: &PlatformRawInputEvent) -> Option<WindowEvent> {
    let device_id = raw.device_id();
    let device_kind = raw.device_kind();
    let timestamp = raw.timestamp();

    match raw.kind() {
        PlatformRawInputEventKind::Key(k) => Some(WindowEvent::KeyboardInput(KeyboardEvent {
            state: match k.event_type {
                RawKeyEventType::KeyDown => ElementState::Pressed,
                RawKeyEventType::KeyUp => ElementState::Released,
            },
            key: k.key,
            physical_key: k.physical_key,
            modifiers: k.modifiers,
            device_id,
            device_type: k.key_device_type,
            key_symbol: k.key_symbol.clone(),
            text: k.key_text.clone(),
            timestamp,
        })),
        PlatformRawInputEventKind::Text(t) => {
            if t.from_input_method {
                Some(WindowEvent::Ime(ImeEvent::Commit(t.text.clone())))
            } else {
                Some(WindowEvent::TextInput(TextInputEvent {
                    text: t.text.clone(),
                    from_input_method: false,
                    device_id,
                    timestamp,
                }))
            }
        }
        PlatformRawInputEventKind::Pointer(p) => match p.event_type {
            RawPointerEventType::Move | RawPointerEventType::LeaveWindow | RawPointerEventType::CancelCapture => {
                Some(WindowEvent::PointerMoved(PointerMovedEvent {
                    position: p.point.position,
                    point: p.point,
                    pointer_id: p.raw_pointer_id,
                    device_id,
                    device_kind,
                    modifiers: p.input_modifiers,
                    left_window: matches!(
                        p.event_type,
                        RawPointerEventType::LeaveWindow | RawPointerEventType::CancelCapture
                    ),
                    timestamp,
                }))
            }
            RawPointerEventType::LeftButtonDown | RawPointerEventType::NonClientLeftButtonDown => {
                Some(WindowEvent::PointerButton(PointerButtonEvent {
                    button: MouseButton::Left,
                    state: ElementState::Pressed,
                    position: p.point.position,
                    point: p.point,
                    pointer_id: p.raw_pointer_id,
                    device_id,
                    device_kind,
                    modifiers: p.input_modifiers,
                    timestamp,
                }))
            }
            RawPointerEventType::LeftButtonUp => Some(WindowEvent::PointerButton(PointerButtonEvent {
                button: MouseButton::Left,
                state: ElementState::Released,
                position: p.point.position,
                point: p.point,
                pointer_id: p.raw_pointer_id,
                device_id,
                device_kind,
                modifiers: p.input_modifiers,
                timestamp,
            })),
            RawPointerEventType::RightButtonDown => Some(WindowEvent::PointerButton(PointerButtonEvent {
                button: MouseButton::Right,
                state: ElementState::Pressed,
                position: p.point.position,
                point: p.point,
                pointer_id: p.raw_pointer_id,
                device_id,
                device_kind,
                modifiers: p.input_modifiers,
                timestamp,
            })),
            RawPointerEventType::RightButtonUp => Some(WindowEvent::PointerButton(PointerButtonEvent {
                button: MouseButton::Right,
                state: ElementState::Released,
                position: p.point.position,
                point: p.point,
                pointer_id: p.raw_pointer_id,
                device_id,
                device_kind,
                modifiers: p.input_modifiers,
                timestamp,
            })),
            RawPointerEventType::MiddleButtonDown => Some(WindowEvent::PointerButton(PointerButtonEvent {
                button: MouseButton::Middle,
                state: ElementState::Pressed,
                position: p.point.position,
                point: p.point,
                pointer_id: p.raw_pointer_id,
                device_id,
                device_kind,
                modifiers: p.input_modifiers,
                timestamp,
            })),
            RawPointerEventType::MiddleButtonUp => Some(WindowEvent::PointerButton(PointerButtonEvent {
                button: MouseButton::Middle,
                state: ElementState::Released,
                position: p.point.position,
                point: p.point,
                pointer_id: p.raw_pointer_id,
                device_id,
                device_kind,
                modifiers: p.input_modifiers,
                timestamp,
            })),
            RawPointerEventType::XButton1Down => Some(WindowEvent::PointerButton(PointerButtonEvent {
                button: MouseButton::Back,
                state: ElementState::Pressed,
                position: p.point.position,
                point: p.point,
                pointer_id: p.raw_pointer_id,
                device_id,
                device_kind,
                modifiers: p.input_modifiers,
                timestamp,
            })),
            RawPointerEventType::XButton1Up => Some(WindowEvent::PointerButton(PointerButtonEvent {
                button: MouseButton::Back,
                state: ElementState::Released,
                position: p.point.position,
                point: p.point,
                pointer_id: p.raw_pointer_id,
                device_id,
                device_kind,
                modifiers: p.input_modifiers,
                timestamp,
            })),
            RawPointerEventType::XButton2Down => Some(WindowEvent::PointerButton(PointerButtonEvent {
                button: MouseButton::Forward,
                state: ElementState::Pressed,
                position: p.point.position,
                point: p.point,
                pointer_id: p.raw_pointer_id,
                device_id,
                device_kind,
                modifiers: p.input_modifiers,
                timestamp,
            })),
            RawPointerEventType::XButton2Up => Some(WindowEvent::PointerButton(PointerButtonEvent {
                button: MouseButton::Forward,
                state: ElementState::Released,
                position: p.point.position,
                point: p.point,
                pointer_id: p.raw_pointer_id,
                device_id,
                device_kind,
                modifiers: p.input_modifiers,
                timestamp,
            })),
            RawPointerEventType::TouchBegin
            | RawPointerEventType::TouchUpdate
            | RawPointerEventType::TouchEnd
            | RawPointerEventType::TouchCancel => Some(WindowEvent::Touch(TouchEvent {
                phase: match p.event_type {
                    RawPointerEventType::TouchBegin => TouchPhase::Started,
                    RawPointerEventType::TouchUpdate => TouchPhase::Moved,
                    RawPointerEventType::TouchEnd => TouchPhase::Ended,
                    _ => TouchPhase::Cancelled,
                },
                pointer_id: p.raw_pointer_id,
                position: p.point.position,
                point: p.point,
                device_id,
                modifiers: p.input_modifiers,
                timestamp,
            })),
            RawPointerEventType::Magnify | RawPointerEventType::Rotate | RawPointerEventType::Swipe => {
                Some(WindowEvent::PinchGesture(PinchGestureEvent {
                    kind: p.event_type,
                    position: p.point.position,
                    delta: Vector::default(),
                    device_id,
                    modifiers: p.input_modifiers,
                    timestamp,
                }))
            }
            RawPointerEventType::Wheel => None,
        },
        PlatformRawInputEventKind::Wheel(w) => Some(WindowEvent::PointerWheel(PointerWheelEvent {
            position: w.point.position,
            delta: w.delta,
            pointer_id: w.raw_pointer_id,
            device_id,
            modifiers: w.input_modifiers,
            timestamp,
        })),
        PlatformRawInputEventKind::Touch(t) => Some(WindowEvent::Touch(TouchEvent {
            phase: match t.event_type {
                RawPointerEventType::TouchBegin => TouchPhase::Started,
                RawPointerEventType::TouchUpdate => TouchPhase::Moved,
                RawPointerEventType::TouchEnd => TouchPhase::Ended,
                _ => TouchPhase::Cancelled,
            },
            pointer_id: t.raw_pointer_id,
            position: t.point.position,
            point: t.point,
            device_id,
            modifiers: t.input_modifiers,
            timestamp,
        })),
        PlatformRawInputEventKind::Gesture(g) => Some(WindowEvent::PinchGesture(PinchGestureEvent {
            kind: g.event_type,
            position: g.position,
            delta: g.delta,
            device_id,
            modifiers: g.input_modifiers,
            timestamp,
        })),
        PlatformRawInputEventKind::Drag(d) => Some(WindowEvent::DragDrop(DragDropEvent {
            kind: match d.event_type {
                RawDragEventType::DragEnter => DragDropEventKind::Entered,
                RawDragEventType::DragOver => DragDropEventKind::Moved,
                RawDragEventType::DragLeave => DragDropEventKind::Left,
                RawDragEventType::Drop => DragDropEventKind::Dropped,
            },
            position: d.location.get(),
            effects: d.effects.get(),
            data_transfer: d.data_transfer.clone(),
            modifiers: d.input_modifiers,
            timestamp,
        })),
    }
}
