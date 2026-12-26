//! FerroUI `AppBuilder` and `Window` integration for [`ferroui_headless_vnc`].

use crate::headless::{FerroHeadlessPlatformExtensions, HeadlessWindowExtensions};
use ferroui_base::input::{Key, MouseButton, PhysicalKey, RawInputModifiers};
use ferroui_base::logging::{LogArea, LogEventLevel, Logger};
use ferroui_base::platform::PixelFormats;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::ThreadBound;
use ferroui_base::{PixelRect, Point, Ref, Vector};
use ferroui_controls::{AppBuilder, Application, ShutdownMode, Window};
use ferroui_headless::FerroHeadlessPlatformOptions;
use ferroui_headless_vnc::remote_viewing::logging::ILogger;
use ferroui_headless_vnc::remote_viewing::vnc::server::{VncServerSession, VncServerSessionOptions};
use ferroui_headless_vnc::remote_viewing::vnc::{
    AuthenticationMethod, ExtendedDesktopSizeStatus, IVncFramebufferSource, KeyChangedEventArgs, KeySym,
    VncFramebuffer, VncPasswordChallenge, VncPixelFormat,
};
use ferroui_headless_vnc::{translate_key, FerroVncLogger};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::Duration;

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct VncButton: i32 {
        const LEFT = 1;
        const MIDDLE = 2;
        const RIGHT = 4;
        const SCROLL_UP = 8;
        const SCROLL_DOWN = 16;
    }
}

const CHECKED_BUTTONS: [VncButton; 3] = [VncButton::LEFT, VncButton::MIDDLE, VncButton::RIGHT];

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type PendingInput = Box<dyn FnOnce(&HeadlessVncFramebufferSource) + Send>;

/// The framebuffer source of a VNC server session that shows a FerroUI [`Window`].
pub struct HeadlessVncFramebufferSource {
    this: Weak<HeadlessVncFramebufferSource>,
    window: ThreadBound<RefCell<Option<Ref<Window>>>>,
    framebuffer: Mutex<Arc<VncFramebuffer>>,
    previous_buttons: Mutex<VncButton>,
    key_state: Mutex<RawInputModifiers>,
    pending_input: Mutex<VecDeque<PendingInput>>,
    delivering_input: ThreadBound<Cell<bool>>,
}

impl HeadlessVncFramebufferSource {
    /// Creates the source of `session` for `window`, and handles the pointer and key events of the session.
    pub fn new(session: &VncServerSession, window: Ref<Window>) -> Arc<HeadlessVncFramebufferSource> {
        let source = Arc::new_cyclic(|this| HeadlessVncFramebufferSource {
            this: this.clone(),
            window: ThreadBound::new(RefCell::new(Some(window))),
            framebuffer: Mutex::new(VncFramebuffer::new("FerroUI", 1, 1, VncPixelFormat::RGB32)),
            previous_buttons: Mutex::new(VncButton::empty()),
            key_state: Mutex::new(RawInputModifiers::NONE),
            pending_input: Mutex::new(VecDeque::new()),
            delivering_input: ThreadBound::new(Cell::new(false)),
        });

        let weak = Arc::downgrade(&source);
        session.pointer_changed().add(move |_, args| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            let pt = Point::new(f64::from(args.x()), f64::from(args.y()));
            let buttons = VncButton::from_bits_retain(args.pressed_buttons());

            fn translate_button(vnc_button: VncButton) -> MouseButton {
                if vnc_button == VncButton::LEFT {
                    MouseButton::Left
                } else if vnc_button == VncButton::MIDDLE {
                    MouseButton::Middle
                } else if vnc_button == VncButton::RIGHT {
                    MouseButton::Right
                } else {
                    MouseButton::None
                }
            }

            let modifiers = RawInputModifiers::from_bits_retain((buttons.bits() & 7) << 4);

            this.post_input(move |this| {
                let window = this.window();
                let Some(window) = window else {
                    *lock(&this.previous_buttons) = buttons;
                    return;
                };
                let previous_buttons = *lock(&this.previous_buttons);
                window.mouse_move(pt, RawInputModifiers::NONE);
                for btn in CHECKED_BUTTONS {
                    if previous_buttons.contains(btn) && !buttons.contains(btn) {
                        window.mouse_up(pt, translate_button(btn), modifiers);
                    }
                }
                for btn in CHECKED_BUTTONS {
                    if !previous_buttons.contains(btn) && buttons.contains(btn) {
                        window.mouse_down(pt, translate_button(btn), modifiers);
                    }
                }
                if buttons == VncButton::SCROLL_UP {
                    window.mouse_wheel(pt, Vector::ONE, modifiers);
                } else if buttons == VncButton::SCROLL_DOWN {
                    window.mouse_wheel(pt, Vector::ONE.negate(), modifiers);
                }
                *lock(&this.previous_buttons) = buttons;
            });
        });

        let weak = Arc::downgrade(&source);
        session.key_changed().add(move |_, args| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            if this.check_key_is_input_modifier(args) {
                return;
            }
            let (key, key_symbol) = translate_key(args.keysym());
            if key == Key::None {
                return;
            }
            let key_state = *lock(&this.key_state);
            let input_text = if args.pressed()
                || key_state.contains(RawInputModifiers::CONTROL)
                || key_state.contains(RawInputModifiers::ALT)
            {
                None
            } else {
                key_symbol.clone()
            };
            let pressed = args.pressed();
            this.post_input(move |this| {
                let Some(window) = this.window() else {
                    return;
                };
                let key_state = *lock(&this.key_state);
                if pressed {
                    window.key_press(key, key_state, PhysicalKey::None, key_symbol.as_deref());
                } else {
                    window.key_release(key, key_state, PhysicalKey::None, key_symbol.as_deref());
                }
                if let Some(input_text) = &input_text {
                    window.key_text_input(input_text);
                }
            });
        });

        source
    }

    fn post_input(&self, input: impl FnOnce(&HeadlessVncFramebufferSource) + Send + 'static) {
        lock(&self.pending_input).push_back(Box::new(input));
        let this = self.arc();
        Dispatcher::ui_thread().post(move || this.deliver_input(), DispatcherPriority::INPUT);
    }

    fn deliver_input(&self) {
        struct Delivering<'a>(&'a Cell<bool>);
        impl Drop for Delivering<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let delivering = self.delivering_input.get();
        if delivering.replace(true) {
            return;
        }
        let _delivering = Delivering(delivering);
        while let Some(input) = lock(&self.pending_input).pop_front() {
            input(self);
        }
    }

    fn arc(&self) -> Arc<HeadlessVncFramebufferSource> {
        self.this.upgrade().expect("the source is alive while it is used")
    }

    pub fn window(&self) -> Option<Ref<Window>> {
        self.window.get().borrow().clone()
    }

    pub fn set_window(&self, value: Option<Ref<Window>>) {
        let old = self.window.get().replace(value);
        drop(old);
    }

    pub fn framebuffer(&self) -> Arc<VncFramebuffer> {
        lock(&self.framebuffer).clone()
    }

    fn check_key_is_input_modifier(&self, args: &KeyChangedEventArgs) -> bool {
        let toggle_modifier = match args.keysym() {
            KeySym::ShiftLeft | KeySym::ShiftRight => Some(RawInputModifiers::SHIFT),
            KeySym::ControlLeft | KeySym::ControlRight => Some(RawInputModifiers::CONTROL),
            KeySym::AltLeft | KeySym::AltRight => Some(RawInputModifiers::ALT),
            _ => None,
        };
        let Some(toggle_modifier) = toggle_modifier else {
            return false;
        };
        let mut key_state = lock(&self.key_state);
        if args.pressed() {
            *key_state |= toggle_modifier;
        } else {
            *key_state &= !toggle_modifier;
        }
        true
    }

    fn capture_on_ui_thread(&self) -> Arc<VncFramebuffer> {
        let mut framebuffer = lock(&self.framebuffer);
        let Some(bmp) = self.window().and_then(|window| window.get_last_rendered_frame()) else {
            return framebuffer.clone();
        };
        let pixel_size = bmp.pixel_size();
        if pixel_size.width != framebuffer.width() || pixel_size.height != framebuffer.height() {
            *framebuffer = VncFramebuffer::new("FerroUI", pixel_size.width, pixel_size.height, VncPixelFormat::RGB32);
        }
        {
            let mut buffer = framebuffer.get_buffer();
            bmp.copy_pixels(PixelRect::from_size(pixel_size), &mut buffer[..], framebuffer.stride());
        }
        bmp.dispose();
        framebuffer.clone()
    }
}

impl IVncFramebufferSource for HeadlessVncFramebufferSource {
    fn supports_resizing(&self) -> bool {
        true
    }

    fn capture(&self) -> Option<Arc<VncFramebuffer>> {
        let this = self.arc();
        match Dispatcher::ui_thread().invoke(move || this.capture_on_ui_thread()) {
            Ok(framebuffer) => Some(framebuffer),
            Err(_) => Some(self.framebuffer()),
        }
    }

    fn set_desktop_size(&self, width: i32, height: i32) -> ExtendedDesktopSizeStatus {
        let this = self.arc();
        Dispatcher::ui_thread().post(
            move || {
                if let Some(window) = this.window() {
                    window.set_width(f64::from(width));
                    window.set_height(f64::from(height));
                }
            },
            DispatcherPriority::NORMAL,
        );
        ExtendedDesktopSizeStatus::Success
    }
}

/// The extensions of [`AppBuilder`] that start an application on the headless platform with a VNC server.
pub trait HeadlessVncPlatformExtensions {
    /// Starts the application with the headless VNC platform without password.
    fn start_with_headless_vnc_platform(
        &self,
        host: Option<&str>,
        port: u16,
        args: &[String],
        shutdown_mode: ShutdownMode,
    ) -> i32;

    /// Starts the application with the headless VNC platform with optional password.
    fn start_with_headless_vnc_platform_with_password(
        &self,
        host: Option<&str>,
        port: u16,
        password: Option<&str>,
        args: &[String],
        shutdown_mode: ShutdownMode,
    ) -> i32;
}

impl HeadlessVncPlatformExtensions for AppBuilder {
    fn start_with_headless_vnc_platform(
        &self,
        host: Option<&str>,
        port: u16,
        args: &[String],
        shutdown_mode: ShutdownMode,
    ) -> i32 {
        self.start_with_headless_vnc_platform_with_password(host, port, None, args, shutdown_mode)
    }

    fn start_with_headless_vnc_platform_with_password(
        &self,
        host: Option<&str>,
        port: u16,
        password: Option<&str>,
        args: &[String],
        shutdown_mode: ShutdownMode,
    ) -> i32 {
        let vnc_logger: Arc<dyn ILogger> = Arc::new(FerroVncLogger);
        let address = match host {
            None | Some("") => IpAddr::V4(Ipv4Addr::LOCALHOST),
            Some(host) => host
                .parse::<IpAddr>()
                .unwrap_or_else(|error| panic!("{host}: {error}")),
        };
        let tcp_server =
            TcpListener::bind((address, port)).unwrap_or_else(|error| panic!("{address}:{port}: {error}"));
        let password = password
            .filter(|password| !password.trim().is_empty())
            .map(str::to_owned);

        self.use_headless(FerroHeadlessPlatformOptions {
            use_headless_drawing: false,
            frame_buffer_format: PixelFormats::BGRA8888,
            ..FerroHeadlessPlatformOptions::default()
        })
        .after_application_setup(move |builder| {
            let lifetime = builder
                .instance()
                .and_then(|instance| instance.application_lifetime());
            let Some(lt) = lifetime
                .as_ref()
                .and_then(|lt| lt.as_controlled_application_lifetime())
            else {
                panic!("The application lifetime is not a classic desktop style lifetime.");
            };

            let tcp_server = tcp_server
                .try_clone()
                .expect("the listener of the VNC server is shared");
            let vnc_logger = vnc_logger.clone();
            let password = password.clone();
            lt.startup(Rc::new(move |_| {
                let tcp_server = tcp_server
                    .try_clone()
                    .expect("the listener of the VNC server is shared");
                let vnc_logger = vnc_logger.clone();
                let password = password.clone();
                thread::Builder::new()
                    .name("VNC server".to_owned())
                    .spawn(move || accept_clients(tcp_server, vnc_logger, password))
                    .expect("the thread of the VNC server starts");
            }))
            .detach();
        })
        .start_with_classic_desktop_lifetime_and_shutdown_mode(args, shutdown_mode)
    }
}

fn accept_clients(tcp_server: TcpListener, vnc_logger: Arc<dyn ILogger>, password: Option<String>) {
    loop {
        match tcp_server.accept() {
            Ok((client, _)) => {
                let vnc_logger = vnc_logger.clone();
                let password = password.clone();
                Dispatcher::ui_thread().post(
                    move || {
                        if let Err(error) = start_session(client, vnc_logger, password) {
                            log_error(&error);
                        }
                    },
                    DispatcherPriority::NORMAL,
                );
            }
            Err(error) => log_error(&error.to_string()),
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn start_session(
    client: TcpStream,
    vnc_logger: Arc<dyn ILogger>,
    password: Option<String>,
) -> Result<(), String> {
    let lt = Application::current()
        .and_then(|application| application.application_lifetime())
        .ok_or_else(|| "The application has no lifetime".to_owned())?;
    let lt = lt
        .as_classic_desktop_style_application_lifetime()
        .ok_or_else(|| "The application lifetime is not a classic desktop style lifetime".to_owned())?;

    let options = VncServerSessionOptions {
        authentication_method: if password.is_none() {
            AuthenticationMethod::None
        } else {
            AuthenticationMethod::Password
        },
    };
    let session = VncServerSession::new_with(Arc::new(VncPasswordChallenge::new()), Some(vnc_logger));
    if let Some(password) = password {
        let password: Vec<char> = password.chars().collect();
        session.password_provided().add(move |_, e| {
            e.accept_chars(&password);
        });
    }

    let main_window = lt
        .main_window()
        .ok_or_else(|| "MainWindow wasn't initialized".to_owned())?;
    let source: Arc<dyn IVncFramebufferSource> = HeadlessVncFramebufferSource::new(&session, main_window);
    session.set_framebuffer_source(Some(source));
    session.connect(Arc::new(client), Some(options));
    Ok(())
}

fn log_error(error: &str) {
    if let Some(logger) = Logger::try_get(LogEventLevel::Error, LogArea::VNC_PLATFORM) {
        logger.log(None, &format!("Error accepting client:{error}"));
    }
}
