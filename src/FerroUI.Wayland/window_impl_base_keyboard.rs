//! The keyboard events of a sink and the key repeat (the port of
//! `WindowImplBase.Keyboard.cs`). On Wayland the client repeats a key that is
//! held: the compositor only says at which rate and after which delay.

use crate::server::persistent::wayland_key_info::WaylandKeyInfo;
use crate::window_impl_base::{RawEvent, Sink, WaylandInternalEvent};
use ferroui_platform_core::IDisposable;
use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_windowing_contracts::input::raw::{
    InputDeviceId, InputDeviceKind, PlatformRawInputEvent, PlatformRawInputEventKind, PlatformRawKeyEvent,
    PlatformRawTextEvent, RawKeyEventType, WindowId,
};
use ferroui_windowing_contracts::input::{Key, KeyDeviceType, RawInputModifiers};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// Creates an internal sentinel event carried through `RawEventGrouper` in FIFO order.
fn internal_sentinel(window_id: WindowId, marker: WaylandInternalEvent) -> RawEvent {
    Rc::new(
        PlatformRawInputEvent::new(
            window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Keyboard,
            0,
            PlatformRawInputEventKind::Text(PlatformRawTextEvent::new(String::new())),
        )
        .with_device_hint(Some(Rc::new(marker) as Rc<dyn Any>)),
    )
}

/// The standalone raw key event of a resolved key (`CreateKeyEventArgs`).
pub(crate) fn key_event_args(
    window_id: WindowId,
    timestamp: u64,
    type_: RawKeyEventType,
    modifiers: RawInputModifiers,
    key: &WaylandKeyInfo,
) -> RawEvent {
    let mut event = PlatformRawKeyEvent {
        event_type: type_,
        key: key.key,
        modifiers,
        physical_key: key.physical_key,
        key_device_type: KeyDeviceType::Keyboard,
        key_symbol: key.key_symbol.clone(),
        key_text: None,
        alternate_key_text: None,
        consumed_modifiers: None,
        platform_key_info: None,
        platform_event_cookie: None,
        platform_cookie_data: key.native.clone().map(|native| Rc::new(native) as Rc<dyn Any>),
    };
    key.apply_to(&mut event);
    Rc::new(PlatformRawInputEvent::new(
        window_id,
        InputDeviceId::PRIMARY,
        InputDeviceKind::Keyboard,
        timestamp,
        PlatformRawInputEventKind::Key(event),
    ))
}

/// Whether a key event is of the key `repeat` repeats: keys are matched by their key code
/// (12.2.0), since the key of a held key can change with the modifiers.
pub(crate) fn is_repeated_key(repeat: &WaylandKeyInfo, args: &PlatformRawKeyEvent) -> bool {
    args.platform_key_info.as_ref().is_some_and(|info| info.scan_code == repeat.platform_key_info.scan_code)
}

/// The interval between two repeats of a key at a rate in keys a second.
pub(crate) fn repeat_interval(rate: i32) -> Duration {
    Duration::from_millis((1000 / rate.max(1)).max(1) as u64)
}

/// Whether a key repeats while it is held: modifier keys don't.
pub(crate) fn key_repeats(key: Key) -> bool {
    !matches!(
        key,
        Key::LeftShift | Key::RightShift | Key::LeftCtrl | Key::RightCtrl | Key::LeftAlt | Key::RightAlt | Key::LWin | Key::RWin
    )
}

struct RepeatTimer {
    timer: Rc<DispatcherTimer>,
    tick: Rc<dyn IDisposable>,
}

/// Key repeat state (managed on UI thread via a dispatcher timer).
pub(crate) struct KeyRepeat {
    sink: Weak<Sink>,
    key_repeat_timer: RefCell<Option<RepeatTimer>>,
    repeat_key: RefCell<Option<WaylandKeyInfo>>,
    repeat_modifiers: Cell<RawInputModifiers>,
    key_repeat_delay: Cell<i32>,
    key_repeat_rate: Cell<i32>,
}

impl KeyRepeat {
    pub(crate) fn new(sink: Weak<Sink>) -> Self {
        Self {
            sink,
            key_repeat_timer: RefCell::new(None),
            repeat_key: RefCell::new(None),
            repeat_modifiers: Cell::new(RawInputModifiers::NONE),
            key_repeat_delay: Cell::new(0),
            key_repeat_rate: Cell::new(0),
        }
    }

    pub(crate) fn set_info(&self, rate: i32, delay: i32) {
        self.key_repeat_rate.set(rate);
        self.key_repeat_delay.set(delay);
    }

    /// Looks at an event of the queue before it is raised. Returns whether the event is
    /// consumed.
    pub(crate) fn handle_keyboard_dispatch(&self, args: &RawEvent) -> bool {
        if let Some(internal) = args.device_hint.as_deref().and_then(|hint| hint.downcast_ref::<WaylandInternalEvent>()) {
            match internal {
                WaylandInternalEvent::KeyboardLeave => {
                    self.stop();
                    return true;
                }
                WaylandInternalEvent::HeldKeyChanged { modifiers, key } => {
                    let mut repeat_key = self.repeat_key.borrow_mut();
                    let scan_code = key.platform_key_info.scan_code;
                    if repeat_key.as_ref().is_some_and(|k| k.platform_key_info.scan_code == scan_code) {
                        let mut updated = key.clone();
                        if let Some(native) = updated.native.as_mut() {
                            native.repeat = true;
                        }
                        *repeat_key = Some(updated);
                        self.repeat_modifiers.set(*modifiers);
                    }
                    return true;
                }
                _ => {}
            }
        }

        if let PlatformRawInputEventKind::Key(key_args) = args.kind() {
            if key_args.event_type == RawKeyEventType::KeyDown {
                self.start(key_args);
            } else if key_args.event_type == RawKeyEventType::KeyUp
                && self.repeat_key.borrow().as_ref().is_some_and(|repeat| is_repeated_key(repeat, key_args))
            {
                self.stop();
            }
        }

        false
    }

    fn start(&self, key_args: &PlatformRawKeyEvent) {
        self.stop();

        if self.key_repeat_rate.get() <= 0 {
            return;
        }

        // Modifier keys don't repeat
        if !key_repeats(key_args.key) {
            return;
        }

        // Every key of this backend has its platform data; one without is not repeated.
        let Some(platform_key_info) = key_args.platform_key_info.clone() else {
            return;
        };
        let native = key_args.platform_cookie_data.as_ref().and_then(|cookie| {
            let key = cookie.downcast_ref::<crate::WaylandKeyEvent>()?;
            Some(crate::WaylandKeyEvent { repeat: true, ..key.clone() })
        });
        *self.repeat_key.borrow_mut() = Some(WaylandKeyInfo {
            key: key_args.key,
            physical_key: key_args.physical_key,
            key_symbol: key_args.key_symbol.clone(),
            key_text: key_args.key_text.clone(),
            alternate_key_text: key_args.alternate_key_text.clone(),
            consumed_modifiers: key_args.consumed_modifiers,
            platform_key_info,
            native,
        });
        self.repeat_modifiers.set(key_args.modifiers);

        let timer = DispatcherTimer::with_interval(
            repeat_interval(self.key_repeat_rate.get()),
            // Ensure it doesn't block any actual input events that would stop the repeat
            DispatcherPriority::from_value(DispatcherPriority::INPUT.value() - 1),
            &Dispatcher::ui_thread(),
        );
        let sink = self.sink.clone();
        let tick = timer
            .tick(move |_| {
                if let Some(sink) = sink.upgrade() {
                    sink.key_repeat.on_tick();
                }
            })
            .detach();
        // Start with the initial delay, then switch to repeat interval on first tick
        timer.set_interval(Duration::from_millis(self.key_repeat_delay.get().max(0) as u64));
        timer.start();
        *self.key_repeat_timer.borrow_mut() = Some(RepeatTimer { timer, tick });
    }

    pub(crate) fn stop(&self) {
        let timer = self.key_repeat_timer.borrow_mut().take();
        if let Some(timer) = timer {
            timer.timer.stop();
            timer.tick.dispose();
        }
        *self.repeat_key.borrow_mut() = None;
    }

    fn on_tick(&self) {
        let Some(sink) = self.sink.upgrade() else {
            self.stop();
            return;
        };
        let Some(parent) = sink.parent() else {
            self.stop();
            return;
        };
        let Some(timer) = self.key_repeat_timer.borrow().as_ref().map(|timer| timer.timer.clone()) else {
            return;
        };
        let Some(repeat_key) = self.repeat_key.borrow().clone() else {
            self.stop();
            return;
        };

        // After first tick (initial delay), switch to repeat interval
        let interval = repeat_interval(self.key_repeat_rate.get());
        if timer.interval() != interval {
            timer.set_interval(interval);
        }

        // Deviation (12.2.0 `8dae868308`): the repeat is raised on the window directly, as
        // before, so it never reaches `handle_keyboard_dispatch` and needs no marker type
        // (upstream's `RepeatedRawKeyEventArgs`) to keep it from restarting the repeat.
        parent.base().raise_input(key_event_args(
            parent.base().window_id,
            0,
            RawKeyEventType::KeyDown,
            self.repeat_modifiers.get(),
            &repeat_key,
        ));
    }
}

impl Sink {
    pub(crate) fn on_key_down(&self, timestamp: u64, modifiers: RawInputModifiers, key: WaylandKeyInfo) {
        if self.is_disposed() {
            return;
        }
        let Some(parent) = self.parent() else {
            return;
        };
        let args = key_event_args(parent.base().window_id, timestamp, RawKeyEventType::KeyDown, modifiers, &key);
        self.schedule_input(args);
    }

    pub(crate) fn on_key_up(&self, timestamp: u64, modifiers: RawInputModifiers, key: WaylandKeyInfo) {
        if self.is_disposed() {
            return;
        }
        let Some(parent) = self.parent() else {
            return;
        };
        let args = key_event_args(parent.base().window_id, timestamp, RawKeyEventType::KeyUp, modifiers, &key);
        self.schedule_input(args);
    }

    pub(crate) fn on_held_key_changed(&self, modifiers: RawInputModifiers, key: WaylandKeyInfo) {
        if self.is_disposed() {
            return;
        }
        let Some(parent) = self.parent() else {
            return;
        };
        self.schedule_input(internal_sentinel(
            parent.base().window_id,
            WaylandInternalEvent::HeldKeyChanged { modifiers, key },
        ));
    }

    pub(crate) fn on_keyboard_leave(&self) {
        let Some(parent) = self.parent() else {
            return;
        };
        self.schedule_input(internal_sentinel(parent.base().window_id, WaylandInternalEvent::KeyboardLeave));
    }

    pub(crate) fn on_key_repeat_info(&self, rate: i32, delay: i32) {
        self.key_repeat.set_info(rate, delay);
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests for this file.
    use super::*;

    #[test]
    fn the_repeat_interval_follows_the_rate_and_is_never_zero() {
        assert_eq!(repeat_interval(25), Duration::from_millis(40));
        assert_eq!(repeat_interval(1), Duration::from_millis(1000));
        assert_eq!(repeat_interval(5000), Duration::from_millis(1));
    }

    #[test]
    fn modifier_keys_do_not_repeat() {
        assert!(key_repeats(Key::A));
        assert!(key_repeats(Key::Return));
        assert!(!key_repeats(Key::LeftShift));
        assert!(!key_repeats(Key::RightAlt));
        assert!(!key_repeats(Key::LWin));
    }
}
