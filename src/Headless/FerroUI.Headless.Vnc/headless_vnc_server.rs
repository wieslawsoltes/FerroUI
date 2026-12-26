//! Standalone headless VNC (RFB) server and framebuffer source with zero
//! `ferroui-base`, `ferroui-controls`, or `AppBuilder` dependencies.

use crate::ferro_vnc_logger::FerroVncLogger;
use crate::remote_viewing::logging::ILogger;
use crate::remote_viewing::vnc::server::{VncServerSession, VncServerSessionOptions};
use crate::remote_viewing::vnc::{
    AuthenticationMethod, ExtendedDesktopSizeStatus, IVncFramebufferSource, KeyChangedEventArgs, KeySym,
    VncFramebuffer, VncPasswordChallenge, VncPixelFormat,
};
use ferroui_geometry::{Point, Size, Vector};
use ferroui_headless::HeadlessWindowImpl;
use ferroui_platform_core::logging::{LogArea, LogEventLevel, Logger};
use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
use ferroui_platform_core::utilities::{NumberFormatInfo, ThreadBound};
use ferroui_windowing_contracts::input::{Key, MouseButton, PhysicalKey, RawInputModifiers};
use ferroui_windowing_contracts::platform::{IWindowImpl, WindowResizeReason};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::{self, JoinHandle};
use std::time::Duration;

bitflags::bitflags! {
    /// The buttons of a pointer event of the RFB protocol.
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

/// Translates an X11/RFB [`KeySym`] into a standalone FerroUI [`Key`] and optional text symbol.
pub fn translate_key(key: KeySym) -> (Key, Option<String>) {
    let (key, symbol): (Key, Option<&str>) = match key {
        KeySym::Backspace => (Key::Back, Some("\u{8}")),
        KeySym::Tab => (Key::Tab, Some("\t")),
        KeySym::LineFeed => (Key::LineFeed, None),
        KeySym::Clear => (Key::Clear, None),
        KeySym::Return => (Key::Return, Some("\r")),
        KeySym::Pause => (Key::Pause, None),
        KeySym::Escape => (Key::Escape, Some("\u{1B}")),
        KeySym::Delete => (Key::Delete, None),
        KeySym::Home => (Key::Home, None),
        KeySym::Left => (Key::Left, None),
        KeySym::Up => (Key::Up, None),
        KeySym::Right => (Key::Right, None),
        KeySym::Down => (Key::Down, None),
        KeySym::PageUp => (Key::PageUp, None),
        KeySym::PageDown => (Key::PageDown, None),
        KeySym::End => (Key::End, None),
        KeySym::Begin => (Key::Home, None),
        KeySym::Select => (Key::Select, None),
        KeySym::Print => (Key::Print, None),
        KeySym::Execute => (Key::Execute, None),
        KeySym::Insert => (Key::Insert, None),
        KeySym::Cancel => (Key::Cancel, None),
        KeySym::Help => (Key::Help, None),
        KeySym::Break => (Key::Pause, None),
        KeySym::Num_Lock => (Key::NumLock, None),
        KeySym::NumPadSpace => (Key::Space, None),
        KeySym::NumPadTab => (Key::Tab, None),
        KeySym::NumPadEnter => (Key::Enter, None),
        KeySym::NumPadF1 => (Key::F1, None),
        KeySym::NumPadF2 => (Key::F2, None),
        KeySym::NumPadF3 => (Key::F3, None),
        KeySym::NumPadF4 => (Key::F4, None),
        KeySym::NumPadHome => (Key::Home, None),
        KeySym::NumPadLeft => (Key::Left, None),
        KeySym::NumPadUp => (Key::Up, None),
        KeySym::NumPadRight => (Key::Right, None),
        KeySym::NumPadDown => (Key::Down, None),
        KeySym::NumPadPageUp => (Key::PageUp, None),
        KeySym::NumPadPageDown => (Key::PageDown, None),
        KeySym::NumPadEnd => (Key::End, None),
        KeySym::NumPadBegin => (Key::Home, None),
        KeySym::NumPadInsert => (Key::Insert, None),
        KeySym::NumPadDelete => (Key::Delete, None),
        KeySym::NumPadEqual => (Key::Enter, Some("=")),
        KeySym::NumPadMultiply => (Key::Multiply, Some("*")),
        KeySym::NumPadAdd => (Key::Add, Some("+")),
        KeySym::NumPadSeparator => {
            return (
                Key::Separator,
                Some(NumberFormatInfo::current_info().number_group_separator().to_owned()),
            )
        }
        KeySym::NumPadSubtract => (Key::Subtract, Some("-")),
        KeySym::NumPadDecimal => {
            return (
                Key::Decimal,
                Some(NumberFormatInfo::current_info().number_decimal_separator().to_owned()),
            )
        }
        KeySym::NumPadDivide => (Key::Divide, Some("/")),
        KeySym::NumPad0 => (Key::NumPad0, Some("0")),
        KeySym::NumPad1 => (Key::NumPad1, Some("1")),
        KeySym::NumPad2 => (Key::NumPad2, Some("2")),
        KeySym::NumPad3 => (Key::NumPad3, Some("3")),
        KeySym::NumPad4 => (Key::NumPad4, Some("4")),
        KeySym::NumPad5 => (Key::NumPad5, Some("5")),
        KeySym::NumPad6 => (Key::NumPad6, Some("6")),
        KeySym::NumPad7 => (Key::NumPad7, Some("7")),
        KeySym::NumPad8 => (Key::NumPad8, Some("8")),
        KeySym::NumPad9 => (Key::NumPad9, Some("9")),
        KeySym::F1 => (Key::F1, None),
        KeySym::F2 => (Key::F2, None),
        KeySym::F3 => (Key::F3, None),
        KeySym::F4 => (Key::F4, None),
        KeySym::F5 => (Key::F5, None),
        KeySym::F6 => (Key::F6, None),
        KeySym::F7 => (Key::F7, None),
        KeySym::F8 => (Key::F8, None),
        KeySym::F9 => (Key::F9, None),
        KeySym::F10 => (Key::F10, None),
        KeySym::F11 => (Key::F11, None),
        KeySym::F12 => (Key::F12, None),
        KeySym::F13 => (Key::F13, None),
        KeySym::F14 => (Key::F14, None),
        KeySym::F15 => (Key::F15, None),
        KeySym::F16 => (Key::F16, None),
        KeySym::F17 => (Key::F17, None),
        KeySym::F18 => (Key::F18, None),
        KeySym::F19 => (Key::F19, None),
        KeySym::F20 => (Key::F20, None),
        KeySym::F21 => (Key::F21, None),
        KeySym::F22 => (Key::F22, None),
        KeySym::F23 => (Key::F23, None),
        KeySym::F24 => (Key::F24, None),
        KeySym::ShiftLeft => (Key::LeftShift, None),
        KeySym::ShiftRight => (Key::RightShift, None),
        KeySym::ControlLeft => (Key::LeftCtrl, None),
        KeySym::ControlRight => (Key::RightCtrl, None),
        KeySym::CapsLock => (Key::CapsLock, None),
        KeySym::AltLeft => (Key::LeftAlt, None),
        KeySym::AltRight => (Key::RightAlt, None),
        KeySym::Space => (Key::Space, Some(" ")),
        KeySym::Exclamation => (Key::D1, Some("!")),
        KeySym::Quote => (Key::D2, Some("\"")),
        KeySym::NumberSign => (Key::D3, Some("#")),
        KeySym::Dollar => (Key::D4, Some("$")),
        KeySym::Percent => (Key::D5, Some("%")),
        KeySym::Ampersand => (Key::D7, Some("&")),
        KeySym::Apostrophe => (Key::Oem3, Some("'")),
        KeySym::ParenthesisLeft => (Key::D9, Some("(")),
        KeySym::ParenthesisRight => (Key::D0, Some(")")),
        KeySym::Asterisk => (Key::D8, Some("*")),
        KeySym::Plus => (Key::OemPlus, Some("+")),
        KeySym::Comma => (Key::OemComma, Some(",")),
        KeySym::Minus => (Key::OemMinus, Some("-")),
        KeySym::Period => (Key::OemPeriod, Some(".")),
        KeySym::Slash => (Key::OemQuestion, Some("/")),
        KeySym::D0 => (Key::D0, Some("0")),
        KeySym::D1 => (Key::D1, Some("1")),
        KeySym::D2 => (Key::D2, Some("2")),
        KeySym::D3 => (Key::D3, Some("3")),
        KeySym::D4 => (Key::D4, Some("4")),
        KeySym::D5 => (Key::D5, Some("5")),
        KeySym::D6 => (Key::D6, Some("6")),
        KeySym::D7 => (Key::D7, Some("7")),
        KeySym::D8 => (Key::D8, Some("8")),
        KeySym::D9 => (Key::D9, Some("9")),
        KeySym::Colon => (Key::OemSemicolon, Some(":")),
        KeySym::Semicolon => (Key::OemSemicolon, Some(";")),
        KeySym::Less => (Key::OemComma, Some("<")),
        KeySym::Equal => (Key::OemPlus, Some("=")),
        KeySym::Greater => (Key::OemPeriod, Some(">")),
        KeySym::Question => (Key::OemQuestion, Some("?")),
        KeySym::At => (Key::Oem3, Some("@")),
        KeySym::A => (Key::A, Some("A")),
        KeySym::B => (Key::B, Some("B")),
        KeySym::C => (Key::C, Some("C")),
        KeySym::D => (Key::D, Some("D")),
        KeySym::E => (Key::E, Some("E")),
        KeySym::F => (Key::F, Some("F")),
        KeySym::G => (Key::G, Some("G")),
        KeySym::H => (Key::H, Some("H")),
        KeySym::I => (Key::I, Some("I")),
        KeySym::J => (Key::J, Some("J")),
        KeySym::K => (Key::K, Some("K")),
        KeySym::L => (Key::L, Some("L")),
        KeySym::M => (Key::M, Some("M")),
        KeySym::N => (Key::N, Some("N")),
        KeySym::O => (Key::O, Some("O")),
        KeySym::P => (Key::P, Some("P")),
        KeySym::Q => (Key::Q, Some("Q")),
        KeySym::R => (Key::R, Some("R")),
        KeySym::S => (Key::S, Some("S")),
        KeySym::T => (Key::T, Some("T")),
        KeySym::U => (Key::U, Some("U")),
        KeySym::V => (Key::V, Some("V")),
        KeySym::W => (Key::W, Some("W")),
        KeySym::X => (Key::X, Some("X")),
        KeySym::Y => (Key::Y, Some("Y")),
        KeySym::Z => (Key::Z, Some("Z")),
        KeySym::BracketLeft => (Key::OemOpenBrackets, Some("[")),
        KeySym::Backslash => (Key::OemPipe, Some("\\")),
        KeySym::Bracketright => (Key::OemCloseBrackets, Some("]")),
        KeySym::Underscore => (Key::OemMinus, Some("_")),
        KeySym::Grave => (Key::Oem8, Some("`")),
        KeySym::a => (Key::A, Some("a")),
        KeySym::b => (Key::B, Some("b")),
        KeySym::c => (Key::C, Some("c")),
        KeySym::d => (Key::D, Some("d")),
        KeySym::e => (Key::E, Some("e")),
        KeySym::f => (Key::F, Some("f")),
        KeySym::g => (Key::G, Some("g")),
        KeySym::h => (Key::H, Some("h")),
        KeySym::i => (Key::I, Some("i")),
        KeySym::j => (Key::J, Some("j")),
        KeySym::k => (Key::K, Some("k")),
        KeySym::l => (Key::L, Some("l")),
        KeySym::m => (Key::M, Some("m")),
        KeySym::n => (Key::M, Some("n")),
        KeySym::o => (Key::O, Some("o")),
        KeySym::p => (Key::P, Some("p")),
        KeySym::q => (Key::Q, Some("q")),
        KeySym::r => (Key::R, Some("r")),
        KeySym::s => (Key::S, Some("s")),
        KeySym::t => (Key::T, Some("t")),
        KeySym::u => (Key::U, Some("u")),
        KeySym::v => (Key::V, Some("v")),
        KeySym::w => (Key::W, Some("w")),
        KeySym::x => (Key::X, Some("x")),
        KeySym::y => (Key::Y, Some("y")),
        KeySym::z => (Key::Z, Some("z")),
        KeySym::BraceLeft => (Key::OemOpenBrackets, Some("{")),
        KeySym::Bar => (Key::OemPipe, Some("|")),
        KeySym::BraceRight => (Key::OemCloseBrackets, Some("}")),
        KeySym::AsciiTilde => (Key::OemTilde, Some("~")),
        _ => (Key::None, None),
    };

    (key, symbol.map(str::to_owned))
}

/// Configuration for a standalone [`HeadlessVncServer`].
#[derive(Clone, Debug)]
pub struct HeadlessVncServerOptions {
    /// IP address to bind to (`None` or empty defaults to `127.0.0.1`).
    pub host: Option<String>,
    /// TCP port to listen on (`0` chooses an ephemeral port).
    pub port: u16,
    /// Optional VNC password (`None` or blank disables authentication).
    pub password: Option<String>,
    /// Desktop name announced in the RFB `ServerInit` message.
    pub framebuffer_name: String,
}

impl Default for HeadlessVncServerOptions {
    fn default() -> Self {
        Self {
            host: None,
            port: 5901,
            password: None,
            framebuffer_name: "FerroUI".to_owned(),
        }
    }
}

type PendingInput = Box<dyn FnOnce(&StandaloneVncFramebufferSource) + Send>;

/// Standalone [`IVncFramebufferSource`] backed directly by a [`HeadlessWindowImpl`]
/// with zero `ferroui-controls::Window` dependency.
pub struct StandaloneVncFramebufferSource {
    this: Weak<StandaloneVncFramebufferSource>,
    window: ThreadBound<RefCell<Option<Rc<HeadlessWindowImpl>>>>,
    framebuffer_name: String,
    framebuffer: Mutex<Arc<VncFramebuffer>>,
    previous_buttons: Mutex<VncButton>,
    key_state: Mutex<RawInputModifiers>,
    pending_input: Mutex<VecDeque<PendingInput>>,
    delivering_input: ThreadBound<Cell<bool>>,
}

impl StandaloneVncFramebufferSource {
    /// Creates a framebuffer source bound to `window` and attaches pointer/key listeners to `session`.
    ///
    /// Must be called on the UI thread that owns `window`.
    pub fn new(
        session: &VncServerSession,
        window: Rc<HeadlessWindowImpl>,
        framebuffer_name: impl Into<String>,
    ) -> Arc<Self> {
        let framebuffer_name = framebuffer_name.into();
        let initial_fb = VncFramebuffer::new(&framebuffer_name, 1, 1, VncPixelFormat::RGB32);
        let source = Arc::new_cyclic(|this| Self {
            this: this.clone(),
            window: ThreadBound::new(RefCell::new(Some(window))),
            framebuffer_name,
            framebuffer: Mutex::new(initial_fb),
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
            let modifiers = RawInputModifiers::from_bits_retain((buttons.bits() & 7) << 4);

            this.post_input(move |this| {
                let Some(window) = this.window() else {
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
                    window.text_input(input_text);
                }
            });
        });

        source
    }

    /// Returns the headless window associated with this source (UI thread only).
    pub fn window(&self) -> Option<Rc<HeadlessWindowImpl>> {
        self.window.get().borrow().clone()
    }

    /// Replaces the headless window associated with this source (UI thread only).
    pub fn set_window(&self, value: Option<Rc<HeadlessWindowImpl>>) {
        let old = self.window.get().replace(value);
        drop(old);
    }

    /// Returns the last captured [`VncFramebuffer`].
    pub fn framebuffer(&self) -> Arc<VncFramebuffer> {
        lock(&self.framebuffer).clone()
    }

    fn arc(&self) -> Arc<Self> {
        self.this.upgrade().expect("the source is alive while it is used")
    }

    fn post_input(&self, input: impl FnOnce(&Self) + Send + 'static) {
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
        let _guard = Delivering(delivering);
        while let Some(input) = lock(&self.pending_input).pop_front() {
            input(self);
        }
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
        let Some(frame) = self.window().and_then(|window| window.last_frame()) else {
            return framebuffer.clone();
        };

        let pixel_size = frame.size();
        if pixel_size.width != framebuffer.width() || pixel_size.height != framebuffer.height() {
            *framebuffer = VncFramebuffer::new(
                &self.framebuffer_name,
                pixel_size.width,
                pixel_size.height,
                VncPixelFormat::RGB32,
            );
        }

        let src = frame.pixels();
        let src_stride = frame.row_bytes().max(0) as usize;
        let dst_stride = framebuffer.stride().max(0) as usize;
        let copy_row_bytes = src_stride.min(dst_stride);
        {
            let mut buffer = framebuffer.get_buffer();
            for y in 0..(pixel_size.height.max(0) as usize) {
                let src_off = y * src_stride;
                let dst_off = y * dst_stride;
                if src_off + copy_row_bytes <= src.len() && dst_off + copy_row_bytes <= buffer.len() {
                    buffer[dst_off..dst_off + copy_row_bytes]
                        .copy_from_slice(&src[src_off..src_off + copy_row_bytes]);
                }
            }
        }

        framebuffer.clone()
    }
}

impl IVncFramebufferSource for StandaloneVncFramebufferSource {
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
                    IWindowImpl::resize(
                        window.as_ref(),
                        Size::new(f64::from(width), f64::from(height)),
                        WindowResizeReason::User,
                    );
                }
            },
            DispatcherPriority::NORMAL,
        );
        ExtendedDesktopSizeStatus::Success
    }
}

/// Standalone RFB / VNC server with explicit [`HeadlessVncServer::new`] constructor and zero
/// `AppBuilder`, `FerroLocator`, or `Compositor` coupling.
pub struct HeadlessVncServer {
    listener: TcpListener,
    password: Option<String>,
    framebuffer_name: String,
    logger: Arc<dyn ILogger>,
    stop: Arc<AtomicBool>,
    accept_thread: Mutex<Option<JoinHandle<()>>>,
}

impl HeadlessVncServer {
    /// Binds a new standalone VNC server listener using `options`.
    pub fn new(options: HeadlessVncServerOptions) -> io::Result<Self> {
        let address = match options.host.as_deref() {
            None | Some("") => IpAddr::V4(Ipv4Addr::LOCALHOST),
            Some(host) => host
                .parse::<IpAddr>()
                .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, format!("{host}: {err}")))?,
        };
        let listener = TcpListener::bind((address, options.port))?;
        let password = options
            .password
            .filter(|password| !password.trim().is_empty());
        Ok(Self {
            listener,
            password,
            framebuffer_name: options.framebuffer_name,
            logger: Arc::new(FerroVncLogger),
            stop: Arc::new(AtomicBool::new(false)),
            accept_thread: Mutex::new(None),
        })
    }

    /// Returns the local socket address the VNC server is bound to.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Returns the configured desktop name.
    pub fn framebuffer_name(&self) -> &str {
        &self.framebuffer_name
    }

    /// Starts accepting client connections on a background thread and attaches each session
    /// on the UI thread using `source_factory`.
    pub fn start<F>(&self, source_factory: F) -> io::Result<()>
    where
        F: Fn(&VncServerSession) -> Result<Arc<dyn IVncFramebufferSource>, String> + Send + Sync + 'static,
    {
        let listener = self.listener.try_clone()?;
        listener.set_nonblocking(true)?;
        let logger = self.logger.clone();
        let password = self.password.clone();
        let stop = self.stop.clone();
        let source_factory = Arc::new(source_factory);

        let handle = thread::Builder::new()
            .name("VNC server".to_owned())
            .spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((client, _)) => {
                            let _ = client.set_nonblocking(false);
                            let logger = logger.clone();
                            let password = password.clone();
                            let factory = source_factory.clone();
                            Dispatcher::ui_thread().post(
                                move || {
                                    if let Err(error) = start_vnc_session(client, logger, password, &*factory) {
                                        log_error(&error);
                                    }
                                },
                                DispatcherPriority::NORMAL,
                            );
                        }
                        Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(20));
                        }
                        Err(error) => {
                            log_error(&error.to_string());
                            thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            })?;

        *lock(&self.accept_thread) = Some(handle);
        Ok(())
    }

    /// Starts serving a single [`HeadlessWindowImpl`] (must be called on the UI thread owning `window`).
    pub fn start_for_window(&self, window: Rc<HeadlessWindowImpl>) -> io::Result<()> {
        let bound_window = Arc::new(ThreadBound::new(window));
        let framebuffer_name = self.framebuffer_name.clone();
        self.start(move |session| {
            let window = bound_window.get().clone();
            Ok(StandaloneVncFramebufferSource::new(session, window, framebuffer_name.clone()))
        })
    }

    /// Signals the accept loop thread to stop and joins it if started.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = lock(&self.accept_thread).take() {
            let _ = handle.join();
        }
    }
}

impl Drop for HeadlessVncServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn start_vnc_session(
    client: TcpStream,
    logger: Arc<dyn ILogger>,
    password: Option<String>,
    source_factory: &(dyn Fn(&VncServerSession) -> Result<Arc<dyn IVncFramebufferSource>, String> + Send + Sync),
) -> Result<(), String> {
    let options = VncServerSessionOptions {
        authentication_method: if password.is_none() {
            AuthenticationMethod::None
        } else {
            AuthenticationMethod::Password
        },
    };
    let session = VncServerSession::new_with(Arc::new(VncPasswordChallenge::new()), Some(logger));
    if let Some(password) = password {
        let password: Vec<char> = password.chars().collect();
        session.password_provided().add(move |_, e| {
            e.accept_chars(&password);
        });
    }
    let source = source_factory(&session)?;
    session.set_framebuffer_source(Some(source));
    session.connect(Arc::new(client), Some(options));
    Ok(())
}

fn log_error(error: &str) {
    if let Some(logger) = Logger::try_get(LogEventLevel::Error, LogArea::VNC_PLATFORM) {
        logger.log(None, &format!("Error accepting client:{error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_digits_and_control_keys_translate_to_keys_and_text() {
        assert_eq!((Key::A, Some("a".to_owned())), translate_key(KeySym::a));
        assert_eq!((Key::A, Some("A".to_owned())), translate_key(KeySym::A));
        assert_eq!((Key::D7, Some("7".to_owned())), translate_key(KeySym::D7));
        assert_eq!((Key::Return, Some("\r".to_owned())), translate_key(KeySym::Return));
        assert_eq!((Key::Left, None), translate_key(KeySym::Left));
        assert_eq!((Key::Decimal, Some(".".to_owned())), translate_key(KeySym::NumPadDecimal));
        assert_eq!((Key::None, None), translate_key(KeySym::VoidSymbol));
        // As upstream: the small letter n is the key M.
        assert_eq!((Key::M, Some("n".to_owned())), translate_key(KeySym::n));
    }

    #[test]
    fn standalone_server_binds_ephemeral_loopback_port() {
        let server = HeadlessVncServer::new(HeadlessVncServerOptions {
            host: Some("127.0.0.1".to_owned()),
            port: 0,
            password: None,
            framebuffer_name: "StandaloneTest".to_owned(),
        })
        .expect("binds ephemeral port");
        assert!(server.local_addr().unwrap().port() > 0);
        assert_eq!("StandaloneTest", server.framebuffer_name());
    }
}
