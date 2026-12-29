//! HTTP test access to a UWP view. The listener only handles TCP and timing.
//! WinRT injection and inspection of the live view stay on the UI thread.

mod gamepad;
mod http;

use self::gamepad::{Gamepad, MAY_BE_HELD};
use crate::framework_view::{is_ui_thread, run_on_ui_thread};
use crate::interop::GamepadReading;
use crate::uwp_log;
use ferroui_base::threading::{CancellationToken, Dispatcher, DispatcherPriority};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PORT: u16 = 8791;

ferroui_base::ferro_thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

struct Session {
    gamepad: Option<Rc<Gamepad>>,
    state: Box<dyn Fn() -> Value>,
    pages: Box<dyn Fn() -> Value>,
    version: &'static str,
    last_input: Option<LastInput>,
    suspended: bool,
    worker: Arc<WorkerState>,
}

struct LastInput {
    virtual_key: i32,
    time_unix_ms: u64,
    down: bool,
    repeat: bool,
    repeat_count: u64,
}

#[derive(Default)]
struct WorkerState {
    stopped: AtomicBool,
    // A command accepted before suspension must never resume injecting after it.
    generation: AtomicU64,
}

/// Starts the test server from the UWP view thread. The callbacks inspect
/// application state on that same thread. Their JSON is returned to the client.
pub fn start(
    version: &'static str,
    state: impl Fn() -> Value + 'static,
    pages: impl Fn() -> Value + 'static,
) -> io::Result<()> {
    if !is_ui_thread() {
        return Err(io::Error::other(
            "start the debug server on the UWP view thread",
        ));
    }
    if SESSION.with_borrow(Option::is_some) {
        return Err(io::Error::other("the debug server is already running"));
    }

    let gamepad = match Gamepad::initialize() {
        Ok(gamepad) => {
            uwp_log::info("debug server: gamepad injection ready");
            Some(Rc::new(gamepad))
        }
        Err(error) => {
            uwp_log::error(&format!(
                "debug server: gamepad injection unavailable: {error}"
            ));
            None
        }
    };
    let worker = Arc::new(WorkerState::default());
    let dispatcher = Dispatcher::ui_thread();
    let worker_thread = worker.clone();
    thread::Builder::new()
        .name("uwp-debug-server".to_owned())
        .spawn(move || {
            if let Err(error) = listen(&dispatcher, &worker_thread) {
                uwp_log::error(&format!("debug server: listener failed: {error}"));
            }
        })?;

    SESSION.with_borrow_mut(|slot| {
        *slot = Some(Session {
            gamepad,
            state: Box::new(state),
            pages: Box::new(pages),
            version,
            last_input: None,
            suspended: false,
            worker,
        });
    });
    Ok(())
}

fn listen(dispatcher: &Dispatcher, worker: &WorkerState) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT))?;
    listener.set_nonblocking(true)?;
    uwp_log::info(&format!("debug server: listening on TCP port {PORT}"));
    while !worker.stopped.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => http::serve(stream, dispatcher, worker),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::park_timeout(Duration::from_millis(20));
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn on_ui<T: Send + 'static>(
    dispatcher: &Dispatcher,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, &'static str> {
    dispatcher
        .invoke_with_timeout(
            work,
            DispatcherPriority::SEND,
            &CancellationToken::none(),
            Duration::from_secs(3),
        )
        .map_err(|_| "the UWP view is unavailable")
}

fn inject(reading: GamepadReading, generation: u64) -> Result<(), String> {
    let gamepad = SESSION.with_borrow(|slot| {
        let session = slot.as_ref().ok_or("the debug server has stopped")?;
        if session.suspended || session.worker.generation.load(Ordering::Acquire) != generation {
            return Err("input command canceled by application suspension");
        }
        session
            .gamepad
            .clone()
            .ok_or("gamepad injection unavailable")
    })?;
    gamepad.inject(reading).map_err(|error| error.to_string())
}

fn neutral() -> Result<(), String> {
    // The panic hook uses this path too. Avoid panicking over a thread-local
    // borrow during cleanup, and hold no borrow while invoking WinRT.
    let gamepad = SESSION
        .try_with(|slot| slot.try_borrow().ok()?.as_ref()?.gamepad.clone())
        .ok()
        .flatten();
    gamepad.map_or(Ok(()), |gamepad| {
        gamepad.release().map_err(|error| error.to_string())
    })
}

pub(crate) fn set_suspended(suspended: bool) {
    SESSION.with_borrow_mut(|slot| {
        if let Some(session) = slot {
            session.suspended = suspended;
            if suspended {
                session.worker.generation.fetch_add(1, Ordering::AcqRel);
            }
        }
    });
    if suspended {
        if let Err(error) = neutral() {
            uwp_log::warn(&format!("debug server: neutral on suspend failed: {error}"));
        }
    }
}

pub(crate) fn stop() {
    if let Some(session) = SESSION.with_borrow_mut(Option::take) {
        session.worker.stopped.store(true, Ordering::Release);
        session.worker.generation.fetch_add(1, Ordering::AcqRel);
        // Dropping the gamepad sends neutral before unregistering the device.
    }
}

pub(crate) fn release_on_panic() {
    if !MAY_BE_HELD.load(Ordering::Acquire) {
        return;
    }
    if is_ui_thread() {
        let _ = neutral();
    } else {
        // xbox-test aborts after the panic hook. Give the view thread a chance
        // to release even if the panic originated on a background thread.
        let (done, wait) = mpsc::channel();
        run_on_ui_thread("debug gamepad panic cleanup", move || {
            let _ = neutral();
            let _ = done.send(());
        });
        let _ = wait.recv_timeout(Duration::from_millis(250));
    }
}

pub(crate) fn record_key(virtual_key: i32, down: bool, repeat: bool) {
    SESSION.with_borrow_mut(|slot| {
        let Some(session) = slot else {
            return;
        };
        let previous_repeats = session
            .last_input
            .as_ref()
            .filter(|input| input.virtual_key == virtual_key)
            .map_or(0, |input| input.repeat_count);
        let repeat_count = if down && !repeat {
            0
        } else {
            previous_repeats + u64::from(repeat)
        };
        let time_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_millis() as u64);
        session.last_input = Some(LastInput {
            virtual_key,
            time_unix_ms,
            down,
            repeat,
            repeat_count,
        });
    });
}

fn health() -> Option<Value> {
    SESSION.with_borrow(|slot| {
        let session = slot.as_ref()?;
        Some(json!({
            "status": "ok",
            "version": session.version,
            "gamepad_injection": session.gamepad.is_some(),
        }))
    })
}

fn state() -> Option<Value> {
    SESSION.with_borrow(|slot| {
        let session = slot.as_ref()?;
        Some(json!({
            "catalog": (session.state)(),
            "last_input": session.last_input.as_ref().map(|input| json!({
                "virtual_key": input.virtual_key,
                "time_unix_ms": input.time_unix_ms,
                "down": input.down,
                "repeat": input.repeat,
                "repeat_count": input.repeat_count,
            })),
            "app_memory_usage_bytes": crate::app_memory_usage(),
            "uptime_ms": uwp_log::uptime_ms(),
        }))
    })
}

fn pages() -> Option<Value> {
    SESSION.with_borrow(|slot| slot.as_ref().map(|session| (session.pages)()))
}
