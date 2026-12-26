//! The input backend over event devices (the port of `EvDevBackend.cs`).
//!
//! A thread waits for the devices and reads their events. The reference
//! handles them on that thread and the top-level posts the raw events to
//! the UI thread; raw events hold objects of the UI thread here, so the
//! thread posts what it read and the handlers run on the UI thread
//! (docs/porting/linux-framebuffer-platform.md, section 4).

use super::ev_dev_touch_screen::handle_events;
use super::{
    EvDevDevice, EvDevDeviceDescription, EvDevDeviceHandler, EvDevKeyboard, EvDevMouse, EvDevMultiTouchScreen,
    EvDevRawEvent, EvDevSingleTouchScreen,
};
use crate::input::{IInputBackend, IScreenInfoProvider};
use crate::native_unsafe_methods::input_event;
use crate::raw_event_grouping::RawEvent;
use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
use ferroui_windowing_contracts::input::raw::{
    InputDeviceId, InputDeviceKind, PlatformRawInputEvent, PlatformRawInputEventKind, PlatformRawKeyEvent,
    PlatformRawPointerEvent, PlatformRawTextEvent, PlatformRawTouchEvent, PlatformRawWheelEvent, RawPointerPoint,
};
use ferroui_windowing_contracts::input::{KeyDeviceType, RawInputModifiers};
use std::cell::RefCell;
use std::collections::HashMap;
use std::os::fd::RawFd;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;

/// The prefix of the environment variables that name devices.
const DEVICE_VARIABLE_PREFIX: &str = "FERROUI_EVDEV_DEVICE_";

struct DeviceEntry {
    /// Keeps the device open for the thread that reads it.
    device: EvDevDevice,
    handler: Box<dyn EvDevDeviceHandler>,
    /// Whether the kernel dropped events and the next report is awaited.
    dropped: bool,
    /// Stable device identity and kind for emitted [`PlatformRawInputEvent`]s.
    device_id: InputDeviceId,
    device_kind: InputDeviceKind,
}

#[derive(Default)]
struct State {
    handlers: RefCell<Vec<DeviceEntry>>,
    on_input: RefCell<Option<Rc<dyn Fn(RawEvent)>>>,
    screen: RefCell<Option<Rc<dyn IScreenInfoProvider>>>,
}

ferroui_platform_core::ferro_thread_local! {
    /// The backends of the UI thread, by the number their input threads
    /// post with.
    static BACKENDS: RefCell<HashMap<u64, Weak<State>>> = RefCell::new(HashMap::new());
}

static NEXT_BACKEND: AtomicU64 = AtomicU64::new(1);
static NEXT_DEVICE: AtomicU64 = AtomicU64::new(1);

pub struct EvDevBackend {
    device_descriptions: Vec<EvDevDeviceDescription>,
    state: Rc<State>,
}

impl State {
    /// `HandleEvents` of the handler of device `index`, on the UI thread.
    fn handle(&self, index: usize, events: &[input_event]) {
        let Some(screen) = self.screen.borrow().clone() else {
            return;
        };
        let mut out = Vec::new();
        let (device_id, device_kind) = {
            let mut handlers = self.handlers.borrow_mut();
            let Some(entry) = handlers.get_mut(index) else {
                return;
            };
            handle_events(entry.handler.as_mut(), &mut entry.dropped, events, screen.scaled_size(), &mut out);
            (entry.device_id, entry.device_kind)
        };
        if out.is_empty() {
            return;
        }

        let Some(on_input) = self.on_input.borrow().clone() else {
            return;
        };
        let window_id = screen.window_id();

        for event in out {
            let args: RawEvent = match event {
                EvDevRawEvent::Touch { type_, timestamp, position, raw_pointer_id } => Rc::new(
                    PlatformRawInputEvent::new(
                        window_id,
                        device_id,
                        InputDeviceKind::Touch,
                        timestamp,
                        PlatformRawInputEventKind::Touch(PlatformRawTouchEvent::new(
                            type_,
                            RawPointerPoint::at(position),
                            raw_pointer_id,
                            RawInputModifiers::empty(),
                        )),
                    ),
                ),
                EvDevRawEvent::Pointer { type_, timestamp, position, modifiers } => Rc::new(
                    PlatformRawInputEvent::new(
                        window_id,
                        device_id,
                        device_kind,
                        timestamp,
                        PlatformRawInputEventKind::Pointer(PlatformRawPointerEvent::new(
                            type_,
                            RawPointerPoint::at(position),
                            modifiers,
                        )),
                    ),
                ),
                EvDevRawEvent::Wheel { timestamp, position, delta, modifiers } => Rc::new(
                    PlatformRawInputEvent::new(
                        window_id,
                        device_id,
                        InputDeviceKind::Mouse,
                        timestamp,
                        PlatformRawInputEventKind::Wheel(PlatformRawWheelEvent::new(
                            RawPointerPoint::at(position),
                            delta,
                            modifiers,
                        )),
                    ),
                ),
                EvDevRawEvent::Key { type_, timestamp, key, modifiers, physical_key, key_symbol } => Rc::new(
                    PlatformRawInputEvent::new(
                        window_id,
                        device_id,
                        InputDeviceKind::Keyboard,
                        timestamp,
                        PlatformRawInputEventKind::Key(PlatformRawKeyEvent {
                            event_type: type_,
                            key,
                            modifiers,
                            physical_key,
                            key_device_type: KeyDeviceType::Keyboard,
                            key_symbol,
                            key_text: None,
                            alternate_key_text: None,
                            consumed_modifiers: None,
                            platform_key_info: None,
                            platform_event_cookie: None,
                            platform_cookie_data: None,
                        }),
                    ),
                ),
                EvDevRawEvent::Text { timestamp, text } => Rc::new(PlatformRawInputEvent::new(
                    window_id,
                    device_id,
                    InputDeviceKind::Keyboard,
                    timestamp,
                    PlatformRawInputEventKind::Text(PlatformRawTextEvent::new(text)),
                )),
            };
            on_input(args);
        }
    }
}

/// `InputThread`: waits for the devices and posts what it reads.
fn input_thread(epoll: RawFd, fds: Vec<RawFd>, backend: u64, dispatcher: Arc<Dispatcher>) {
    const MAX_EVENTS: usize = 16;
    let mut events = [libc::epoll_event { events: 0, u64: 0 }; MAX_EVENTS];
    loop {
        // SAFETY: `events` has room for `MAX_EVENTS` events.
        let event_count = unsafe { libc::epoll_wait(epoll, events.as_mut_ptr(), MAX_EVENTS as i32, 1000) };
        let event_count = event_count.clamp(0, MAX_EVENTS as i32) as usize;
        for ev in &events[..event_count] {
            let index = ev.u64 as usize;
            let Some(&fd) = fds.get(index) else {
                continue;
            };
            let read = EvDevDevice::read_events(fd);
            if read.is_empty() {
                continue;
            }
            dispatcher.post(
                move || {
                    let state = BACKENDS.with(|backends| backends.borrow().get(&backend).and_then(Weak::upgrade));
                    if let Some(state) = state {
                        state.handle(index, &read);
                    }
                },
                DispatcherPriority::SEND,
            );
        }
    }
}

impl EvDevBackend {
    pub fn new(devices: Vec<EvDevDeviceDescription>) -> Self {
        Self { device_descriptions: devices, state: Rc::new(State::default()) }
    }

    /// The backend of the devices the environment names: one variable
    /// `FERROUI_EVDEV_DEVICE_{name}` per device, with the format
    /// `(path):type=(touchscreen|multitouch|keyboard|mouse):[calibration=..]`.
    pub fn create_from_environment() -> Result<Self, String> {
        EvDevDeviceDescription::from_environment(DEVICE_VARIABLE_PREFIX).map(Self::new)
    }

    /// Opens the devices, which [`initialize`](IInputBackend::initialize)
    /// does when nobody did before. An addition: a device that is not there,
    /// or is not of the kind its description names, is an error here.
    #[doc(hidden)]
    pub fn open(&self) -> Result<(), String> {
        if !self.state.handlers.borrow().is_empty() {
            return Ok(());
        }

        let mut handlers = Vec::with_capacity(self.device_descriptions.len());
        for description in &self.device_descriptions {
            let path = description.path().unwrap_or_default();
            let device = EvDevDevice::open(path).map_err(|error| error.to_string())?;
            let failed = |error: String| format!("{error}: {path}");
            let device_id = InputDeviceId(NEXT_DEVICE.fetch_add(1, Ordering::Relaxed));
            let (handler, device_kind): (Box<dyn EvDevDeviceHandler>, InputDeviceKind) = match description {
                EvDevDeviceDescription::TouchScreen(touch) => (
                    Box::new(EvDevSingleTouchScreen::new(device.info(), touch).map_err(failed)?),
                    InputDeviceKind::Touch,
                ),
                EvDevDeviceDescription::MultiTouchScreen(touch) => (
                    Box::new(EvDevMultiTouchScreen::new(device.info(), touch).map_err(failed)?),
                    InputDeviceKind::Touch,
                ),
                EvDevDeviceDescription::Keyboard(_) => (Box::new(EvDevKeyboard::new()), InputDeviceKind::Keyboard),
                EvDevDeviceDescription::Mouse(_) => (Box::new(EvDevMouse::new(device.info())), InputDeviceKind::Mouse),
            };
            handlers.push(DeviceEntry { device, handler, dropped: false, device_id, device_kind });
        }
        *self.state.handlers.borrow_mut() = handlers;
        Ok(())
    }
}

impl IInputBackend for EvDevBackend {
    /// # Panics
    /// Panics when a device cannot be opened or is not of the kind its
    /// description names.
    fn initialize(&self, info: Rc<dyn IScreenInfoProvider>, on_input: Rc<dyn Fn(RawEvent)>) {
        self.open().unwrap_or_else(|error| panic!("{error}"));
        *self.state.on_input.borrow_mut() = Some(on_input);
        *self.state.screen.borrow_mut() = Some(info);
        // SAFETY: a plain system call.
        let epoll = unsafe { libc::epoll_create1(0) };
        let mut fds = Vec::new();

        for (c, entry) in self.state.handlers.borrow().iter().enumerate() {
            let fd = entry.device.fd();
            fds.push(fd);

            let mut ev = libc::epoll_event { events: libc::EPOLLIN as u32, u64: c as u64 };
            // SAFETY: `ev` is valid for the call; the descriptors are open.
            unsafe {
                libc::epoll_ctl(epoll, libc::EPOLL_CTL_ADD, fd, &mut ev);
            }
        }

        let backend = NEXT_BACKEND.fetch_add(1, Ordering::Relaxed);
        BACKENDS.with(|backends| backends.borrow_mut().insert(backend, Rc::downgrade(&self.state)));
        let dispatcher = Dispatcher::ui_thread();
        thread::Builder::new()
            .name("evdev input".to_owned())
            .spawn(move || input_thread(epoll, fds, backend, dispatcher))
            .unwrap_or_else(|error| panic!("Unable to start the input thread: {error}"));
    }
}
